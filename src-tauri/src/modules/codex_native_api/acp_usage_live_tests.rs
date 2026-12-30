use super::super::{
    lifecycle::StopSignal,
    workbuddy_delegate_runtime::{LaunchConfig, Owner, Registry},
};
use super::*;
use std::sync::Arc;

/// The only available tool is a synthetic lookup. No shell, network or file
/// operation is performed in response to an agent tool request.
#[tokio::test]
#[ignore = "uses real account credits; only run with explicit user authorization"]
async fn live_acp_multistep_usage() {
    let model = std::env::var("COCKPIT_LIVE_POOL_MODEL").expect("explicit platform model required");
    assert!(model.starts_with("workbuddy/") || model.starts_with("antigravity/"));
    let route = crate::modules::codex_local_access::live_acp_pool_test_route(&model, None, None, &[])
        .await
        .unwrap();
    let root = tempfile::tempdir().unwrap();
    let registry = Arc::new(Registry::new(
        root.path().join("ag"),
        root.path().join("wb"),
    ));
    let (_keep, stop) = tokio::sync::watch::channel(false);
    let owner = Owner {
        caller_id: "local-probe".into(),
        thread_id: "usage-test".into(),
    };
    let source = LaunchConfig {
        turn_idle_timeout: std::time::Duration::from_secs(300),
        inline_summary: false,
        shared_pool: true,
        local: None,
        image_context: None,
        account_id: route.route.account_id,
        source_generation: route.source_generation,
        model: route.route.model,
        effort: route.effort,
        access_token: route.access_token,
        standalone_cli: route.standalone_cli,
        domestic: route.domestic,
        antigravity_source: route.antigravity_source,
        turn_id: None,
    };
    let marker = format!("PROBE-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let mut body = json!({"model":model,
        "input":"这是一次工具调用测试。必须先且仅调用一次 lookup_probe 工具查询代号，然后只答工具给出的代号。不要自行生成或猜测。",
        "tools":[{"type":"function","name":"lookup_probe","description":"返回随机测试代号",
            "parameters":{"type":"object","properties":{},"additionalProperties":false}}]});
    let mut result = None;
    for step in 0..2 {
        let mut doc = tokio::time::timeout(
            Duration::from_secs(120),
            registry.respond(
                owner.clone(),
                source.clone(),
                &body,
                StopSignal(stop.clone()),
                false,
                None,
            ),
        )
        .await
        .unwrap()
        .unwrap();
        registry
            .delivery_guard(&owner.caller_id, doc["id"].as_str().unwrap())
            .unwrap()
            .commit()
            .await
            .unwrap();
        let billed = split_response_usage(&mut doc);
        let output = doc["output"].as_array().unwrap();
        if step == 0 {
            let call = output
                .iter()
                .find(|v| v["type"] == "function_call" && v["name"] == "lookup_probe")
                .expect("the agent did not request the test lookup");
            body["previous_response_id"] = doc["id"].clone();
            body["input"] =
                json!([{"type":"function_call_output","call_id":call["call_id"],"output":marker}]);
        } else {
            let matched = output.iter().any(|v| {
                v["type"] == "message"
                    && v["content"][0]["text"]
                        .as_str()
                        .is_some_and(|s| s.contains(&marker))
            });
            result = Some((matched, billed.unwrap(), doc["usage"].clone()));
        }
    }
    registry.shutdown().await;
    let (matched, ledger, client) = result.unwrap();
    eprintln!("LIVE_USAGE {model} matched={matched} ledger={} client={} input={} output={} used={} size={}",
        ledger["total_tokens"],client["total_tokens"],client["input_tokens"],client["output_tokens"],
        ledger["acp"]["context_used"],ledger["acp"]["context_window"]);
    assert!(matched);
    assert!(ledger["total_tokens"].as_u64().unwrap() > client["total_tokens"].as_u64().unwrap());
    assert_eq!(
        client["total_tokens"],
        client["input_tokens"].as_u64().unwrap() + client["output_tokens"].as_u64().unwrap()
    );
    let gauge_key = if source.antigravity_source.is_some() {
        "total_tokens"
    } else {
        "input_tokens"
    };
    assert_eq!(ledger["acp"]["context_used"], client[gauge_key]);
}
