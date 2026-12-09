use super::*;
use std::future::Future;
use tokio::time::{timeout_at, Instant};

const MAX_DEPENDENCY_START_TIME: Duration = Duration::from_secs(20);

fn child(
    binary: PathBuf,
    outbound: Value,
) -> std::pin::Pin<Box<dyn Future<Output = Result<NodeTunnel, String>> + Send>> {
    Box::pin(async move { start_with_binary(&binary, outbound).await })
}

pub(super) async fn dependencies(
    binary: &Path,
    outbound: Value,
) -> Result<(Value, Vec<NodeTunnel>), String> {
    dependencies_with(outbound, |item| async move {
        let tunnel = child(binary.to_owned(), item).await?;
        let url = url::Url::parse(tunnel.proxy_url()).map_err(|_| "PROXY_ENGINE_CONFIG_INVALID")?;
        let bridge = json!({
            "type": "mihomo",
            "proxy": {
                "type": "socks5",
                "server": "127.0.0.1",
                "port": url.port(),
                "username": url.username(),
                "password": url.password().unwrap_or_default(),
            },
        });
        Ok((tunnel, bridge))
    })
    .await
}

async fn dependencies_with<T, F>(
    mut outbound: Value,
    mut start_child: impl FnMut(Value) -> F,
) -> Result<(Value, Vec<T>), String>
where
    F: Future<Output = Result<(T, Value), String>>,
{
    let mut children = Vec::new();
    let Some(items) = outbound.as_array_mut().filter(|v| v.len() > 1) else {
        return Ok((outbound, children));
    };
    // Native profiles retain independent DNS, provider and routing namespaces.
    // A composite strategy reaches them through authenticated loopback bridges.
    // Each distinct child gets its own startup window, up to one bounded group
    // deadline. The caller can still cancel the whole startup by dropping it.
    let group_deadline = Instant::now() + MAX_DEPENDENCY_START_TIME;
    let mut bridges = BTreeMap::<String, Value>::new();
    for item in items {
        if !native_profile::valid_reference(item) {
            continue;
        }
        let tag = item["tag"].clone();
        let mut key = item.clone();
        key.as_object_mut()
            .ok_or("PROXY_ENGINE_CONFIG_INVALID")?
            .remove("tag");
        let key = key.to_string();
        let bridge = if let Some(bridge) = bridges.get(&key) {
            bridge.clone()
        } else {
            let now = Instant::now();
            if now >= group_deadline {
                return Err("PROXY_ENGINE_TIMEOUT".into());
            }
            let deadline = group_deadline.min(now + START_TIMEOUT);
            let (tunnel, bridge) = timeout_at(deadline, start_child(item.clone()))
                .await
                .map_err(|_| "PROXY_ENGINE_TIMEOUT")??;
            children.push(tunnel);
            bridges.insert(key, bridge.clone());
            bridge
        };
        *item = bridge;
        item["tag"] = tag;
    }
    Ok((outbound, children))
}

#[cfg(test)]
mod dependency_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tokio::time::sleep;

    fn native_member(tag: &str, name: &str) -> Value {
        json!({
            "type": native_profile::KIND,
            "tag": tag,
            "profileId": "a".repeat(64),
            "target": { "name": name },
            "selections": {},
        })
    }

    #[tokio::test(start_paused = true)]
    async fn distinct_children_can_take_more_than_one_startup_window() {
        let group = json!({"type": "url-test", "tag": "account-node"});
        let ordinary = json!({"type": "mihomo", "tag": "ordinary"});
        let outbound = json!([
            group,
            native_member("member-1", "native-1"),
            native_member("member-1-alias", "native-1"),
            ordinary,
            native_member("member-2", "native-2"),
        ]);
        let (outbound, children) = dependencies_with(outbound, |item| async move {
            sleep(Duration::from_secs(5)).await;
            let name = item["target"]["name"].as_str().unwrap();
            Ok((name.to_owned(), json!({"type": "mihomo", "node": name})))
        })
        .await
        .unwrap();

        assert_eq!(children, ["native-1", "native-2"]);
        assert_eq!(outbound[0], group);
        assert_eq!(outbound[1]["tag"], "member-1");
        assert_eq!(outbound[2]["tag"], "member-1-alias");
        assert_eq!(outbound[2]["node"], "native-1");
        assert_eq!(outbound[3], ordinary);
        assert_eq!(outbound[4]["node"], "native-2");
    }

    struct TestChild(Arc<AtomicUsize>);

    impl Drop for TestChild {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn child_timeout_drops_completed_and_pending_children() {
        let outbound = json!([
            native_member("member-1", "native-1"),
            native_member("member-2", "native-2"),
        ]);
        let dropped = Arc::new(AtomicUsize::new(0));
        let result = dependencies_with(outbound, |item| {
            let child = TestChild(dropped.clone());
            async move {
                let delay = if item["tag"] == "member-1" { 1 } else { 9 };
                sleep(Duration::from_secs(delay)).await;
                Ok((child, json!({})))
            }
        })
        .await;
        assert_eq!(result.err().as_deref(), Some("PROXY_ENGINE_TIMEOUT"));
        assert_eq!(dropped.load(Ordering::Relaxed), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn group_timeout_caps_the_total_and_drops_children() {
        let outbound = json!([
            native_member("member-1", "native-1"),
            native_member("member-2", "native-2"),
            native_member("member-3", "native-3"),
        ]);
        let dropped = Arc::new(AtomicUsize::new(0));
        let start = Instant::now();
        let result = dependencies_with(outbound, |_| {
            let child = TestChild(dropped.clone());
            async move {
                sleep(Duration::from_secs(7)).await;
                Ok((child, json!({})))
            }
        })
        .await;
        assert_eq!(result.err().as_deref(), Some("PROXY_ENGINE_TIMEOUT"));
        assert!(start.elapsed() < Duration::from_secs(21));
        assert_eq!(dropped.load(Ordering::Relaxed), 3);
    }
}

pub(crate) async fn start_native_inspection(
    binary: &Path,
    mut outbound: Value,
) -> Result<NodeTunnel, String> {
    // Provider startup has its own bounded import deadline. No listener is
    // published to account consumers while inspection is running.
    if let Some(items) = outbound.as_array_mut() {
        if let Some(item) = items.first_mut() {
            item["inspection"] = json!(true);
        }
    } else {
        outbound["inspection"] = json!(true);
    }
    start_with_binary(binary, outbound).await
}

pub(crate) async fn native_request(
    controller: &EngineController,
    path: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|_| "PROXY_STATUS_FAILED")?;
    let url = format!("{}/{path}", controller.endpoint);
    let request = if let Some(body) = body {
        client.put(url).json(&body)
    } else {
        client.get(url)
    };
    let mut response = request
        .bearer_auth(&controller.secret)
        .send()
        .await
        .map_err(|_| "PROXY_STATUS_FAILED")?;
    if !response.status().is_success() {
        return Err("PROXY_ENGINE_CONFIG_INVALID".into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| "PROXY_STATUS_FAILED")? {
        if bytes.len() + chunk.len() > 8 * 1024 * 1024 {
            return Err("CATALOG_LIMIT".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    if bytes.is_empty() {
        Ok(Value::Null)
    } else {
        serde_json::from_slice(&bytes).map_err(|_| "PROXY_STATUS_FAILED".into())
    }
}
