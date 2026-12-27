use super::*;
use crate::modules::codex_proxy_engine as engine;
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

#[test]
fn preview_preserves_manual_credentials_and_wrapped_base64_link_lists() {
    use base64::Engine as _;
    let mixed =
        "127.0.0.1:1234:user:pw\nanytls://secret@127.0.0.1:443?sni=example.invalid#A\nbad line";
    let manual = manual::prepare(mixed, &Default::default(), &HashSet::new()).unwrap();
    assert_eq!((manual.preview.valid, manual.preview.invalid), (2, 1));
    assert!(!parser::native::links::pending(&manual.catalog.nodes[0]));
    assert!(parser::native::links::pending(&manual.catalog.nodes[1]));
    assert_eq!(manual.preview.rows[0].authenticated, Some(true));
    assert_eq!(manual.preview.rows[1].authenticated, None);
    let public = serde_json::to_string(&manual.preview).unwrap();
    assert!(!public.contains("secret") && !public.contains("pw"));
    let input = "anytls://private@127.0.0.1:443#Tokyo\nsocks5://127.0.0.1:1001#Tokyo";
    let base64 = base64::engine::general_purpose::STANDARD.encode(input);
    let wrapped = format!("\u{feff}{}\r\n{}", &base64[..11], &base64[11..]);
    let prepared = manual::prepare(&wrapped, &Default::default(), &HashSet::new()).unwrap();
    assert_eq!(prepared.preview.valid, 2);
    assert_ne!(prepared.catalog.nodes[0].id, prepared.catalog.nodes[1].id);
    assert_ne!(
        prepared.catalog.nodes[0].name,
        prepared.catalog.nodes[1].name
    );
    assert!(parser::native::links::candidate("file:///tmp/invalid").is_none());
    let named = parser::parse("SOCKS5://127.0.0.1:9090#DIRECT").unwrap();
    assert_eq!(named.nodes[0].name, "DIRECT (2)");
    assert!(named.nodes[0].error.is_none());
}

#[test]
fn resolves_clash_links_without_losing_inner_query_or_exposing_it_as_a_title() {
    let url = "https://example.invalid:9443/path?token=AA+B%2FC%3D&flag=1&name=inner";
    let encoded = urlencoding::encode(url);
    for input in [
        format!("clash://install-config?name=Work%20VPN&url={url}"),
        format!("clash-verge://install-config?url={encoded}&name=Work+VPN"),
        format!(
            "clash://install-config?url={}&name=Work+VPN",
            urlencoding::encode(&encoded)
        ),
    ] {
        let result = subscription_url::parse(&input).unwrap();
        assert_eq!(result.url.as_str(), url);
        assert_eq!(result.name.as_deref(), Some("Work VPN"));
    }
    let plain = subscription_url::parse(&format!("clash://install-config?url={url}")).unwrap();
    assert_eq!(plain.url.as_str(), url);
    assert!(plain.name.is_none());
    let secret = subscription_url::parse(
        "clash://install-config?name=private-123&url=https://example.invalid/sub?key=private-123",
    )
    .unwrap();
    assert!(secret.name.is_none());
    let partial = subscription_url::parse(
        "clash://install-config?url=https%3A%2F%2Fexample.invalid/a&b/file?token=1",
    )
    .unwrap();
    assert_eq!(
        partial.url.as_str(),
        "https://example.invalid/a&b/file?token=1"
    );
    let fixed =
        subscription_url::parse(" https://example.invalid/sub&target=clash&x=%2B+%2F#notes ")
            .unwrap();
    assert_eq!(
        fixed.url.as_str(),
        "https://example.invalid/sub?target=clash&x=%2B+%2F"
    );
    for input in [
        "clash://install-config?name=myurl=https://example.invalid",
        "clash-verge://install-config?url=file%3A%2F%2F%2Ftmp%2Fignored",
        "clash://install-config?url=socks5://example.invalid:1080",
        "clash://install-config?url=",
        "not-clash://install-config?url=https://example.invalid",
    ] {
        assert_eq!(
            subscription_url::parse(input).err().as_deref(),
            Some("CATALOG_URL")
        );
    }
}

#[tokio::test]
async fn wrapped_and_plain_downloads_share_a_cancellable_operation() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let direct = format!("http://{}/plan?token=test", listener.local_addr().unwrap());
    let request = uuid::Uuid::new_v4().to_string();
    let mut options = manual::ImportOptions::default();
    options.subscription.direct = true;
    let first = tokio::spawn(import(
        request.clone(),
        String::new(),
        format!(
            "clash://install-config?name=first&url={}",
            urlencoding::encode(&direct)
        ),
        "subscription".into(),
        options.clone(),
    ));
    let _connection = tokio::time::timeout(Duration::from_secs(3), listener.accept())
        .await
        .unwrap()
        .unwrap();
    let result = tokio::time::timeout(
        Duration::from_secs(2),
        import(
            uuid::Uuid::new_v4().to_string(),
            String::new(),
            direct.clone(),
            "subscription".into(),
            options,
        ),
    )
    .await
    .unwrap();
    assert_eq!(result.err().as_deref(), Some("CATALOG_BUSY"));
    cancel(request).unwrap();
    let result = tokio::time::timeout(Duration::from_secs(2), first)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result.err().as_deref(), Some("CATALOG_CANCELLED"));
    let mut retry = manual::ImportOptions::default();
    retry.subscription.direct = true;
    let server = receive(
        &listener,
        b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n",
    );
    let second = import(
        uuid::Uuid::new_v4().to_string(),
        String::new(),
        direct,
        "subscription".into(),
        retry,
    );
    let (_, result) = tokio::time::timeout(Duration::from_secs(3), async {
        tokio::join!(server, second)
    })
    .await
    .unwrap();
    assert_eq!(result.err().as_deref(), Some("CATALOG_DOWNLOAD_DENIED"));
}

async fn receive(listener: &TcpListener, response: &[u8]) -> String {
    let (socket, _) = listener.accept().await.unwrap();
    let mut reader = BufReader::new(socket);
    let headers = read_headers(&mut reader).await;
    reader.get_mut().write_all(response).await.unwrap();
    headers
}

async fn read_headers(reader: &mut BufReader<tokio::net::TcpStream>) -> String {
    let mut headers = String::new();
    while !headers.ends_with("\r\n\r\n") {
        assert!(reader.read_line(&mut headers).await.unwrap() > 0);
    }
    headers
}

async fn mock_exit(listener: &TcpListener) {
    let (socket, _) = listener.accept().await.unwrap();
    let mut reader = BufReader::new(socket);
    assert!(read_headers(&mut reader)
        .await
        .starts_with("CONNECT 127.0.0.1:9 "));
    reader
        .get_mut()
        .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
        .await
        .unwrap();
    assert!(read_headers(&mut reader).await.starts_with("GET /through "));
    reader
        .get_mut()
        .write_all(&ok("through-mihomo"))
        .await
        .unwrap();
}

fn ok(body: &str) -> Vec<u8> {
    format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\
        X-OSS-Meta-Subscription-Userinfo: upload=1.5; download=2345.67; total=4000; expire=1800801383\r\n\
        Content-Disposition: attachment; filename*=UTF-8''My%20Nodes.yaml\r\n\r\n{body}", body.len()).into_bytes()
}

#[tokio::test]
async fn downloads_with_verge_ua_basic_auth_redirect_metadata_and_size_boundary() {
    let start = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let end = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = url::Url::parse(&format!(
        "http://u:p%2B@{}/sub",
        start.local_addr().unwrap()
    ))
    .unwrap();
    let redirect = format!("HTTP/1.1 302 Found\r\nLocation: http://{}/data\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",end.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let first = receive(&start, redirect.as_bytes())
            .await
            .to_ascii_lowercase();
        assert!(first.contains("user-agent: clash-verge/v2.6.0\r\n"));
        assert!(first.contains("authorization: basic dtpwkw==\r\n"));
        let mut body = "\u{feff}proxy-providers: {}\n#".to_owned();
        body.push_str(&"x".repeat(MAX_BODY - body.len()));
        let last = receive(&end, &ok(&body)).await.to_ascii_lowercase();
        assert!(!last.contains("authorization:"));
        assert!(!last.contains("cookie:"));
    });
    let download = fetch(
        url,
        &manual::SubscriptionRequest {
            direct: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    server.await.unwrap();
    assert_eq!(download.title.as_deref(), Some("My Nodes"));
    let usage = download.usage.unwrap();
    assert_eq!(
        (usage.upload, usage.download, usage.total, usage.expire_at),
        (1, 2345, 4000, Some(1800801383000))
    );
    assert!(parser::native::document(&download.body).unwrap().is_some());
    assert_eq!(
        parser::native::document(&"x".repeat(MAX_BODY + 1))
            .err()
            .as_deref(),
        Some("CATALOG_LIMIT")
    );
}

#[tokio::test]
async fn same_origin_absolute_redirect_keeps_credentials_and_uses_response_charset() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let url = url::Url::parse(&format!("http://u:p%2B@{addr}/one")).unwrap();
    let server = tokio::spawn(async move {
        let redirect = format!("HTTP/1.1 302 Found\r\nLocation: http://{addr}/two\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
        receive(&listener, redirect.as_bytes()).await;
        let req = receive(&listener, b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/yaml; charset=gbk\r\nContent-Disposition: attachment; filename*=UTF-8'en'%FF; filename=\"A; B.yaml\"\r\n\r\nproxies: []\n#\xd6\xd0\xce\xc4").await;
        assert!(req
            .to_ascii_lowercase()
            .contains("authorization: basic dtpwkw==\r\n"));
    });
    let download = fetch(
        url,
        &manual::SubscriptionRequest {
            direct: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    server.await.unwrap();
    assert_eq!(download.body, "proxies: []\n#中文");
    assert_eq!(download.title.as_deref(), Some("A; B"));
}

#[tokio::test]
async fn compressed_subscription_limits_apply_after_decompression() {
    use std::io::Write;
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gzip.write_all(&vec![b'x'; MAX_BODY + 1]).unwrap();
    let data = gzip.finish().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = url::Url::parse(&format!("http://{}/sub", listener.local_addr().unwrap())).unwrap();
    let server = tokio::spawn(async move {
        let mut response = format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\r\n",data.len()).into_bytes();
        response.extend(data);
        receive(&listener, &response).await;
    });
    let result = fetch(
        url,
        &manual::SubscriptionRequest {
            direct: true,
            ..Default::default()
        },
    )
    .await;
    server.await.unwrap();
    assert_eq!(result.err().as_deref(), Some("CATALOG_LIMIT"));
}

#[tokio::test]
async fn custom_subscription_download_path_and_ua_are_scoped_to_the_source() {
    let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let options = manual::SubscriptionRequest {
        user_agent: "custom-profile/1".into(),
        proxy: format!("http://{}", proxy.local_addr().unwrap()),
        direct: false,
    };
    let server = tokio::spawn(async move {
        let req = receive(&proxy, &ok("proxies: []")).await;
        assert!(req.starts_with("GET http://subscription.invalid/profile HTTP/1.1"));
        assert!(req
            .to_ascii_lowercase()
            .contains("user-agent: custom-profile/1\r\n"));
    });
    fetch(
        url::Url::parse("http://subscription.invalid/profile").unwrap(),
        &options,
    )
    .await
    .unwrap();
    server.await.unwrap();
}

#[test]
fn profile_retains_anchors_provider_options_and_rules_but_not_user_listeners() {
    use base64::Engine as _;
    let yaml = r#"
base: &base {type: hysteria, alpn: h3, server: test.invalid, port: 443}
Proxies:
  - {<<: *base, name: A}
proxy-groups:
  - {name: Choice, type: select, proxies: [A, stale, DIRECT]}
proxy-providers:
  P: {type: inline, payload: [{<<: *base, name: B}], override: {additional-prefix: 'x-'}}
rules: ['MATCH,Choice']
tun: {enable: true}
mixed-port: 7890
external-controller: 0.0.0.0:9090
dns: {listen: '0.0.0.0:53', enable: true, nameserver: [system]}
"#;
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(yaml);
    let wrapped = format!("\u{feff}{}\r\n\t{}", &encoded[..32], &encoded[32..]);
    let config = parser::native::document(&wrapped).unwrap().unwrap();
    assert_eq!(config["proxies"][0]["server"], "test.invalid");
    let profile = serde_json::from_value(json!({"config":config,"files":{}})).unwrap();
    let runtime =
        parser::native::configuration(&profile, &json!({"rules":true}), 8080, "u", "p").unwrap();
    assert_eq!(runtime["mixed-port"], 8080);
    assert_eq!(runtime["bind-address"], "127.0.0.1");
    assert_eq!(runtime["authentication"], json!(["u:p"]));
    assert_eq!(runtime["tun"]["enable"], false);
    assert!(runtime.get("external-controller").is_none());
    assert!(runtime["dns"].get("listen").is_none());
    assert_eq!(runtime["rules"], json!(["MATCH,Choice"]));
    assert_eq!(
        runtime["proxy-providers"]["P"]["override"]["additional-prefix"],
        "x-"
    );
}

async fn assert_http_exit(binding: &str, exit: &TcpListener) -> Option<String> {
    let tunnel = engine::start(binding).await.unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .proxy(reqwest::Proxy::all(tunnel.proxy_url()).unwrap())
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    let target = "http://127.0.0.1:9/through";
    let (_, response) = tokio::time::timeout(Duration::from_secs(5), async {
        tokio::join!(mock_exit(exit), client.get(target).send())
    })
    .await
    .unwrap();
    assert_eq!(response.unwrap().text().await.unwrap(), "through-mihomo");
    let selected = tunnel.selected_node().await.unwrap();
    tunnel.stop().await.unwrap();
    selected
}

// Run explicitly with a copy of the pinned engine in a disposable, empty
// COCKPIT_TOOLS_DATA_DIR. No account, real subscription or system proxy is used.
async fn require_isolated_engine() -> tokio::sync::MutexGuard<'static, ()> {
    static TEST_ENGINE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let guard = TEST_ENGINE.lock().await;
    let root = std::env::var("COCKPIT_TOOLS_TEST_DATA_DIR").unwrap();
    assert!(!root.trim().is_empty());
    assert_eq!(std::env::var("COCKPIT_TOOLS_DATA_DIR").unwrap(), root);
    assert_eq!(path().unwrap().parent().unwrap(), Path::new(&root));
    assert!(read(&path().unwrap()).unwrap().sources.is_empty());
    guard
}

#[tokio::test]
#[ignore = "requires the pinned Mihomo in an isolated test data directory"]
async fn native_import_refresh_snapshot_and_real_proxy_round_trip() {
    let _guard = require_isolated_engine().await;
    let exit = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = exit.local_addr().unwrap().port();
    let files = tempfile::tempdir().unwrap();
    std::fs::create_dir(files.path().join("providers")).unwrap();
    std::fs::write(
        files.path().join("providers/local.yaml"),
        format!("proxies:\n  - {{name: 'A+B [1]', type: http, server: 127.0.0.1, port: {port}}}\n"),
    )
    .unwrap();
    let sub = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let inner = format!(
        "http://{}/sub?token=private-token&target=clash",
        sub.local_addr().unwrap()
    );
    let input = format!(
        "clash-verge://install-config?url={}&name=Lab",
        urlencoding::encode(&inner)
    );
    let body = r#"proxy-providers:
  files:
    type: file
    path: ./providers/local.yaml
    override: {additional-prefix: 'LAB '}
proxy-groups:
  - {name: 'Group / 线路', type: select, proxies: [REJECT], use: [files]}
rules: ['MATCH,Group / 线路']
"#;
    let server = tokio::spawn(async move {
        for response in [
            ok(body),
            ok(body),
            ok("proxy-groups: [{name: stale, type: select, proxies: [DIRECT]}]"),
        ] {
            let request = receive(&sub, &response).await;
            assert!(request.starts_with("GET /sub?token=private-token&target=clash "));
            assert!(request
                .to_ascii_lowercase()
                .contains("user-agent: test-agent/1\r\n"));
        }
    });
    let mut options = manual::ImportOptions::default();
    options.resource_directory = files.path().to_str().unwrap().to_owned();
    options.subscription.direct = true;
    options.subscription.user_agent = "test-agent/1".into();
    let job = || uuid::Uuid::new_v4().to_string();
    let imported = import(job(), String::new(), input, "subscription".into(), options)
        .await
        .unwrap();
    let public = serde_json::to_string(&imported).unwrap();
    for secret in ["private-token", "test-agent/1", "local.yaml"] {
        assert!(!public.contains(secret));
        assert!(!fs::read_to_string(path().unwrap())
            .unwrap()
            .contains(secret));
    }
    let source = &imported.sources[0];
    assert_eq!(source.name, "Lab");
    let id = &source.id;
    let group = source
        .groups
        .iter()
        .find(|g| g.name == "Group / 线路")
        .unwrap();
    let node = source
        .nodes
        .iter()
        .find(|n| n.name == "LAB A+B [1]")
        .unwrap();
    let rules = source
        .nodes
        .iter()
        .find(|n| n.protocol == "profile")
        .unwrap();
    let selections = BTreeMap::from([(group.id.clone(), node.name.clone())]);
    set_default(
        id.clone(),
        group.id.clone(),
        selections.clone(),
        Some(group.id.clone()),
    )
    .await
    .unwrap();
    let refreshed = refresh(job(), id.clone()).await.unwrap();
    assert!(refreshed.sources[0].default.is_some());
    assert!(refresh(job(), id.clone()).await.is_err());
    server.await.unwrap();
    let retained = list().await.unwrap();
    assert_eq!(retained.sources[0].revision, refreshed.sources[0].revision);
    drop(files);
    for (item, parent) in [
        (&node.id, None),
        (&node.id, Some(group.id.clone())),
        (&group.id, None),
        (&rules.id, None),
    ] {
        let binding = snapshot_with_group(id.clone(), item.clone(), selections.clone(), parent)
            .await
            .unwrap();
        let selected = assert_http_exit(&binding, &exit).await;
        assert_eq!(
            selected.as_deref(),
            (item != &rules.id).then_some(node.name.as_str())
        );
    }
    remove(id.clone()).await.unwrap();
}

#[tokio::test]
#[ignore = "requires the pinned Mihomo in an isolated test data directory"]
async fn large_profile_reads_declared_providers_without_expanding_every_group() {
    let _guard = require_isolated_engine().await;
    let nodes: Vec<_> = (0..800)
        .map(|i| {
            json!({
                "name":format!("Proxy-{i}"), "type":"http", "server":"127.0.0.1", "port":9
            })
        })
        .collect();
    let groups: Vec<_> = (0..48)
        .map(|i| {
            json!({
                "name":format!("Zone-{i}"), "type":"select", "include-all":true
            })
        })
        .collect();
    let profile = json!({
        "proxies":nodes, "proxy-groups":groups,
        "proxy-providers": { "account-node": { "type":"inline","payload":[
            {"name":"extra","type":"socks5","server":"127.0.0.1","port":9999}
        ]}}
    });
    let catalog = parser::native::inspect(profile, String::new(), "Rules".into())
        .await
        .unwrap();
    assert_eq!(
        catalog
            .groups
            .iter()
            .find(|g| g.name == "Zone-47")
            .unwrap()
            .members
            .len(),
        801
    );
    let node = catalog.nodes.iter().find(|n| n.name == "extra").unwrap();
    let binding = binding::encode("id", "test", &node.id, &catalog, &BTreeMap::new()).unwrap();
    engine::start(&binding).await.unwrap().stop().await.unwrap();
}

#[tokio::test]
#[ignore = "requires the pinned Mihomo in an isolated test data directory"]
async fn remote_provider_cache_keeps_its_own_node_when_names_overlap() {
    let _guard = require_isolated_engine().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let exit = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = exit.local_addr().unwrap().port();
    let url = format!("http://{}/nodes", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let body =
            format!("proxies:\n  - {{name: HK, type: http, server: 127.0.0.1, port: {port}}}\n");
        let headers = receive(&listener, &ok(&body)).await;
        assert!(headers
            .to_ascii_lowercase()
            .contains("x-provider-token: local-fixture"));
    });
    let config = json!({
        "proxies":[
            {"name":"HK","type":"http","server":"127.0.0.1","port":9},
            {"name":"HK (机场 / A)","type":"http","server":"127.0.0.1","port":9}
        ],
        "proxy-providers": {
            "机场 / A": {
                "type":"http","url":url,"path":"./providers/a.yaml","interval":3600,
                "header":{"X-Provider-Token":["local-fixture"]}
            }
        },
        "proxy-groups":[{"name":"Remote","type":"select","use":["机场 / A"],"filter":"^HK$"}],
        "rules":["MATCH,Remote"]
    });
    let catalog = parser::native::inspect(config, String::new(), "Rules".into())
        .await
        .unwrap();
    server.await.unwrap();
    let ids: HashSet<_> = catalog.nodes.iter().map(|n| &n.id).collect();
    assert_eq!(ids.len(), catalog.nodes.len());
    let node = catalog.nodes.iter().find(|n| n.name == "HK").unwrap();
    let unique = catalog
        .nodes
        .iter()
        .find(|n| n.name == "HK (机场 / A 2)")
        .unwrap();
    let group = catalog.groups.iter().find(|g| g.name == "Remote").unwrap();
    for (id, context) in [
        (&node.id, Some(group.id.as_str())),
        (&unique.id, None),
        (&group.id, None),
    ] {
        let saved =
            binding::encode_with_group("source", "test", id, &catalog, &BTreeMap::new(), context)
                .unwrap();
        assert_eq!(
            assert_http_exit(&saved, &exit).await.as_deref(),
            Some(if id == &unique.id {
                "HK (机场 / A 2)"
            } else {
                "HK"
            })
        );
    }
}

#[tokio::test]
#[ignore = "requires the pinned Mihomo in an isolated test data directory"]
async fn share_links_use_the_native_converter_and_reopen_as_individual_nodes() {
    use tokio::io::AsyncReadExt;
    let _guard = require_isolated_engine().await;
    let exit = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let share = format!("socks://{}#Office", exit.local_addr().unwrap());
    let input = format!("\
http://127.0.0.1:3456\n\
anytls://private@127.0.0.1:443?sni=example.invalid#Tokyo\n\
hy2://secret@127.0.0.1:443,8443-8445?insecure=1\n\
vless://f11c5339-e72d-422a-8f98-fc3ea2eabd66@127.0.0.1:443?packetEncoding=xudp&type=ws&path=%2Fconnect#Tokyo\n\
{share}");
    let options = manual::ImportOptions::default();
    let job = || uuid::Uuid::new_v4().to_string();
    let preview = preview(input.clone(), options.clone()).await.unwrap();
    assert!(preview.native_profile);
    let view = import(
        job(),
        String::new(),
        input,
        "manual".into(),
        options.clone(),
    )
    .await
    .unwrap();
    let source = view.sources.last().unwrap();
    assert_eq!(source.nodes.len(), 5);
    assert!(source.nodes.iter().all(|node| node.supported));
    assert!(source.nodes.iter().any(|node| node.protocol == "anytls"));
    assert!(source.nodes.iter().any(|node| node.protocol == "hysteria2"));
    assert!(source.nodes.iter().any(|node| node.protocol == "vless"));
    assert!(!serde_json::to_string(&view).unwrap().contains("private"));
    let duplicate = import(job(), String::new(), share, "manual".into(), options).await;
    assert_eq!(duplicate.err().as_deref(), Some("IMPORT_EMPTY"));
    let socks = source
        .nodes
        .iter()
        .find(|node| node.name == "Office")
        .unwrap();
    let saved = snapshot(source.id.clone(), socks.id.clone(), BTreeMap::new())
        .await
        .unwrap();
    let tunnel = engine::start(&saved).await.unwrap();
    assert_eq!(
        tunnel.selected_node().await.unwrap().as_deref(),
        Some("Office")
    );
    let proxy = async {
        let (mut socket, _) = exit.accept().await.unwrap();
        let mut greeting = [0; 2];
        socket.read_exact(&mut greeting).await.unwrap();
        assert_eq!(greeting[0], 5);
        socket
            .read_exact(&mut vec![0; greeting[1] as usize])
            .await
            .unwrap();
        socket.write_all(&[5, 0]).await.unwrap();
        let mut request = [0; 10];
        socket.read_exact(&mut request).await.unwrap();
        assert_eq!(request, [5, 1, 0, 1, 127, 0, 0, 1, 0, 9]);
        socket
            .write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 9])
            .await
            .unwrap();
        let mut reader = BufReader::new(socket);
        assert!(read_headers(&mut reader).await.starts_with("GET /through "));
        reader
            .get_mut()
            .write_all(&ok("through-socks"))
            .await
            .unwrap();
    };
    let client = reqwest::Client::builder()
        .no_proxy()
        .proxy(reqwest::Proxy::all(tunnel.proxy_url()).unwrap())
        .build()
        .unwrap();
    let (_, response) = tokio::time::timeout(Duration::from_secs(4), async {
        tokio::join!(proxy, client.get("http://127.0.0.1:9/through").send())
    })
    .await
    .unwrap();
    assert_eq!(response.unwrap().text().await.unwrap(), "through-socks");
    tunnel.stop().await.unwrap();
    remove(source.id.clone()).await.unwrap();
}

#[tokio::test]
#[ignore = "requires the pinned Mihomo in an isolated test data directory"]
async fn provider_names_can_be_blank_contain_filter_separators_or_shadow_global() {
    let _guard = require_isolated_engine().await;
    let exit = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = exit.local_addr().unwrap().port();
    let config = json!({
        "proxy-providers":{"Pool":{"type":"inline","payload":[
            {"name":"", "type":"http", "server":"127.0.0.1", "port":port},
            {"name":"East-other", "type":"http", "server":"127.0.0.1", "port":9},
            {"name":"East`1", "type":"http", "server":"127.0.0.1", "port":port},
            {"name":"GLOBAL", "type":"http", "server":"127.0.0.1", "port":port}
        ]}},
        "proxy-groups":[{"name":"Choice", "type":"select", "use":["Pool"]}]
    });
    let parsed = parser::native::inspect(config, String::new(), "Rules".into())
        .await
        .unwrap();
    let group = parsed.groups.iter().find(|g| g.name == "Choice").unwrap();
    let selected = group.native.as_ref().unwrap()["default-selected"]
        .as_str()
        .unwrap();
    assert!(!selected.is_empty());
    assert!(group.members.contains(&selected.to_string()));
    let choices = BTreeMap::from([(group.id.clone(), selected.to_string())]);
    let (_, restored) = parser::native::binding_target(&parsed, &group.id, &choices).unwrap();
    assert_eq!(restored["Choice"], "");
    for name in [selected, "East`1", "GLOBAL (Pool)"] {
        let node = parsed.nodes.iter().find(|node| node.name == name).unwrap();
        let parent = (name == selected).then_some(group.id.as_str());
        let saved =
            binding::encode_with_group("id", "test", &node.id, &parsed, &choices, parent).unwrap();
        assert_eq!(assert_http_exit(&saved, &exit).await.as_deref(), Some(name));
    }
}

#[tokio::test]
#[ignore = "requires the pinned Mihomo in an isolated test data directory"]
async fn failed_provider_warns_without_replacing_an_exit_or_a_good_snapshot() {
    let _guard = require_isolated_engine().await;
    let exit = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/unavailable", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        loop {
            receive(
                &listener,
                b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
            )
            .await;
        }
    });
    let mut config = json!({
        "proxy-providers":{"down":{"type":"http","proxy":"DIRECT","url":url}},
        "proxy-groups":[{"name":"Pool","type":"select","use":["down"]}],
        "rules":["MATCH,Pool"]
    });
    let add = |input| {
        import(
            uuid::Uuid::new_v4().to_string(),
            String::new(),
            input,
            "manual".into(),
            Default::default(),
        )
    };
    // A provider-only failure would otherwise yield builtins and a direct fallback.
    assert_eq!(
        add(config.to_string()).await.err().as_deref(),
        Some("CATALOG_DOWNLOAD")
    );
    config["proxies"] = json!([{"name":"Working","type":"http","server":"127.0.0.1","port":exit.local_addr().unwrap().port()}]);
    // A separate node must not turn the affected group's empty fallback into an exit.
    assert_eq!(
        add(config.to_string()).await.err().as_deref(),
        Some("CATALOG_DOWNLOAD")
    );
    config["proxy-groups"][0]["proxies"] = json!(["Working"]);
    let result = add(config.to_string()).await.unwrap();
    let source = &result.sources[0];
    assert_eq!(source.error.as_deref(), Some("CATALOG_PROVIDER_PARTIAL"));
    let group = source.groups.iter().find(|g| g.name == "Pool").unwrap();
    assert_eq!(group.members, ["Working"]);
    let result = refresh(uuid::Uuid::new_v4().to_string(), source.id.clone()).await;
    assert_eq!(result.err().as_deref(), Some("CATALOG_DOWNLOAD"));
    assert_eq!(list().await.unwrap().sources[0].revision, source.revision);
    server.abort();
    let saved = snapshot(source.id.clone(), group.id.clone(), BTreeMap::new())
        .await
        .unwrap();
    assert_eq!(
        assert_http_exit(&saved, &exit).await.as_deref(),
        Some("Working")
    );
    remove(source.id.clone()).await.unwrap();
}
