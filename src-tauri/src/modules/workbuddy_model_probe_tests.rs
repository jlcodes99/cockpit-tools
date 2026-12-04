use super::*;
use axum::{
    http::{HeaderMap, StatusCode},
    routing::get,
    Router,
};
use std::sync::{Arc, Mutex};

fn account() -> crate::models::workbuddy::WorkbuddyAccount {
    serde_json::from_value(json!({"id":"fixture","email":"synthetic@example.invalid",
        "access_token":"synthetic-access-token","uid":"synthetic-user","created_at":0,"last_used":0})).unwrap()
}

struct CloudModelsFixture {
    requests: Arc<Mutex<Vec<(String, HeaderMap)>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for CloudModelsFixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn cloud_models_server(status: StatusCode, body: String) -> (String, CloudModelsFixture) {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let recorded = requests.clone();
    let app = Router::new().route(
        "/console/enterprises/{scope}/models",
        get(
            move |axum::extract::OriginalUri(uri): axum::extract::OriginalUri,
                  headers: HeaderMap| {
                let recorded = recorded.clone();
                let body = body.clone();
                async move {
                    recorded.lock().unwrap().push((uri.to_string(), headers));
                    (status, [("content-type", "application/json")], body)
                }
            },
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (base, CloudModelsFixture { requests, task })
}

#[tokio::test]
async fn cloud_models_fetch_uses_personal_or_encoded_enterprise_scope_and_billing_headers() {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for enterprise in [None, Some("   "), Some(" team/one ")] {
        let (base, fixture) = cloud_models_server(
            StatusCode::OK,
            json!({"code": 0, "data": {"models": [{"id": " actual-model "}]}}).to_string(),
        )
        .await;
        let mut source = account();
        source.enterprise_id = enterprise.map(str::to_owned);
        source.domain = Some("synthetic-domain".into());
        let result =
            fetch_cloud_models_with_client(&client, &base, &ProbeAccount::from_workbuddy(&source))
                .await
                .unwrap();
        assert_eq!(result[0].id, "actual-model");
        let requests = fixture.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        let (path, headers) = &requests[0];
        assert_eq!(headers["authorization"], "Bearer synthetic-access-token");
        assert_eq!(headers["x-user-id"], "synthetic-user");
        assert_eq!(headers["x-domain"], "synthetic-domain");
        assert_eq!(headers["accept"], "application/json");
        assert_eq!(headers["accept-language"], "zh");
        if enterprise == Some(" team/one ") {
            assert_eq!(path, "/console/enterprises/team%2Fone/models");
            assert_eq!(headers["x-enterprise-id"], "team/one");
            assert_eq!(headers["x-tenant-id"], "team/one");
        } else {
            assert_eq!(path, "/console/enterprises/personal/models");
            assert!(!headers.contains_key("x-enterprise-id"));
            assert!(!headers.contains_key("x-tenant-id"));
        }
    }
}

#[tokio::test]
async fn cloud_models_fetch_rejects_http_json_schema_and_business_errors() {
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let source = account();
    for (status, body, expected) in [
        (StatusCode::UNAUTHORIZED, "{}".to_string(), "401"),
        (StatusCode::OK, "not-json".to_string(), "decod"),
        (StatusCode::OK, json!({"code": 17, "message": "synthetic denied", "data": {"models": [{"id": "not-authorized"}]}}).to_string(), "code=17"),
        (StatusCode::OK, json!({"data": {"error": {"message": "synthetic nested error"}, "models": [{"id": "not-authorized"}]}}).to_string(), "synthetic nested error"),
        (StatusCode::OK, json!({"models": {}}).to_string(), "WORKBUDDY_PROBE_INVALID_RESPONSE"),
        (StatusCode::OK, json!({"models": []}).to_string(), "WORKBUDDY_PROBE_INVALID_RESPONSE"),
        (StatusCode::OK, json!({"data": {"models": [{"id": " "}, {"id": 17}]}}).to_string(), "WORKBUDDY_PROBE_INVALID_RESPONSE"),
    ] {
        let (base, fixture) = cloud_models_server(status, body).await;
        let error = fetch_cloud_models_with_client(
            &client, &base, &ProbeAccount::from_workbuddy(&source),
        ).await.err().expect("invalid catalogs must not become successful empty lists");
        assert!(error.contains(expected), "{error}");
        assert!(!error.contains("synthetic-access-token"));
        assert!(!error.contains(&base));
        assert_eq!(fixture.requests.lock().unwrap().len(), 1);
    }
}

#[test]
fn cloud_models_parser_normalizes_ids_and_promotes_only_the_first_default_stably() {
    let parsed = parse_cloud_models(&json!({"code": "0", "data": {"models": [
        {"id": " first ", "name": "First", "description": "fallback description"},
        {"id": "second", "isDefault": true, "name": "Second", "credits": "x0.15", "descriptionZh": "描述", "supportsImages": true},
        {"id": " first ", "name": "duplicate loses", "isDefault": true},
        {"id": "third", "isDefault": true},
        {"id": "\t "}, {"id": 17}, {}, null,
        {"id": "fourth"}
    ]}})).unwrap();
    assert_eq!(
        parsed
            .iter()
            .map(|model| model.id.as_str())
            .collect::<Vec<_>>(),
        ["second", "first", "third", "fourth"]
    );
    assert_eq!(parsed.iter().filter(|model| model.is_default).count(), 1);
    assert!(parsed[0].is_default);
    assert_eq!(parsed[0].name.as_deref(), Some("Second"));
    assert_eq!(parsed[0].credits.as_deref(), Some("x0.15"));
    assert_eq!(parsed[0].description.as_deref(), Some("描述"));
    assert!(parsed[0].supports_images);
    assert_eq!(parsed[1].name.as_deref(), Some("First"));
    assert_eq!(
        parsed[1].description.as_deref(),
        Some("fallback description")
    );
    assert!(!parsed[1].supports_images);
    assert!(!parsed[2].is_default);
    let public = serde_json::to_value(&parsed[0]).unwrap();
    assert_eq!(public["supportsImages"], true);
    assert_eq!(public["isDefault"], true);
}

#[test]
fn cloud_models_parser_preserves_order_without_a_default_and_first_duplicate_metadata() {
    let parsed = parse_cloud_models(&json!({"models": [
        {"id": " b "}, {"id": "a"}, {"id": "b", "isDefault": true}
    ]}))
    .unwrap();
    assert_eq!(
        parsed
            .iter()
            .map(|model| model.id.as_str())
            .collect::<Vec<_>>(),
        ["b", "a"]
    );
    assert!(parsed.iter().all(|model| !model.is_default));
}

#[test]
fn cloud_models_parser_fails_closed_for_invalid_envelopes_or_empty_valid_models() {
    for value in [
        json!(null),
        json!([]),
        json!({}),
        json!({"models": []}),
        json!({"data": null, "models": [{"id": "must-not-fallback"}]}),
        json!({"data": []}),
        json!({"data": {"models": "bad"}}),
        json!({"code": "bad", "models": [{"id": "must-not-fallback"}]}),
        json!({"models": [{"id": "\n\t"}, {"id": false}, {}]}),
    ] {
        assert!(parse_cloud_models(&value).is_err(), "{value}");
    }
}
