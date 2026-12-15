use super::*;

const FETCH_AVAILABLE_MODELS_PATH: &str = "v1internal:fetchAvailableModels";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(in crate::modules) struct QuotaFetchError {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<u16>,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validation_url: Option<String>,
}

fn parse_google_api_error(status: u16, text: &str, email: Option<&str>) -> QuotaFetchError {
    let mut message = if text.trim().is_empty() {
        format!("API returned status {}", status)
    } else {
        text.to_string()
    };
    let mut reason: Option<String> = None;
    let mut validation_url: Option<String> = None;

    if let Ok(val) = serde_json::from_str::<serde_json::Value>(text) {
        if let Some(err_obj) = val.get("error") {
            if let Some(msg) = err_obj.get("message").and_then(|v| v.as_str()) {
                message = msg.to_string();
            }
            if let Some(details) = err_obj.get("details").and_then(|v| v.as_array()) {
                for detail in details {
                    if reason.is_none() {
                        if let Some(r) = detail.get("reason").and_then(|v| v.as_str()) {
                            reason = Some(r.to_string());
                        }
                    }
                    if validation_url.is_none() {
                        if let Some(metadata) = detail.get("metadata") {
                            if let Some(url) =
                                metadata.get("validation_url").and_then(|v| v.as_str())
                            {
                                validation_url = Some(url.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    if status == 403 && (is_tos_denial(&message)
        || matches!(reason.as_deref(), Some("TOS_VIOLATION" | "TERMS_OF_SERVICE"))) {
        reason = Some("TOS_VIOLATION".into());
    } else if reason.is_none() {
        if message.contains("Verify your account") {
            reason = Some("VALIDATION_REQUIRED".to_string());
        } else if message.contains("Subscription required") {
            reason = Some("SUBSCRIPTION_REQUIRED".to_string());
        }
    }

    if let Some(url) = validation_url.as_ref() {
        if let Some(email) = email {
            validation_url = Some(format_google_validation_url(url, email));
        }
    }

    QuotaFetchError {
        code: Some(status),
        message,
        reason,
        validation_url,
    }
}

#[derive(Debug, Clone)]
pub(in crate::modules) struct QuotaFetchResult {
    pub quota: QuotaData,
    pub error: Option<QuotaFetchError>,
}

pub(in crate::modules) async fn fetch_quota_for_token(
    client: &reqwest::Client,
    token: &TokenData,
    email: &str,
    cached_quota: Option<QuotaData>,
) -> (
    ProjectMetadataResult,
    crate::error::AppResult<QuotaFetchResult>,
) {
    let ctx = QuotaCloudCodeContext::from_token(token);
    let meta =
        fetch_project_metadata_with_context_and_client(client, &token.access_token, email, &ctx)
            .await;
    let resolved_context = QuotaCloudCodeContext {
        preferred_project_id: valid_cloud_code_project_id(meta.project_id.as_deref())
            .map(str::to_owned)
            .or_else(|| ctx.preferred_project_id.clone()),
        is_gcp_tos: meta.is_gcp_tos.unwrap_or(ctx.is_gcp_tos),
    };
    let base_url = resolve_cloud_code_base_url(&resolved_context);
    let route_changed = base_url != resolve_cloud_code_base_url(&ctx);
    let quota = fetch_quota_with_project_metadata(
        client,
        &token.access_token,
        email,
        cached_quota.filter(|_| !route_changed),
        &resolved_context,
        &meta,
        &base_url,
    )
    .await;
    (meta, quota)
}

async fn fetch_quota_with_project_metadata(
    client: &reqwest::Client,
    access_token: &str,
    email: &str,
    cached_quota: Option<QuotaData>,
    ctx: &QuotaCloudCodeContext,
    meta: &ProjectMetadataResult,
    base_url: &str,
) -> crate::error::AppResult<QuotaFetchResult> {
    use crate::error::AppError;

    let resolved_project_id =
        valid_cloud_code_project_id(meta.project_id.as_deref()).map(ToOwned::to_owned);
    let subscription_tier = meta.subscription_tier.clone();
    let credits = meta.credits.clone();
    let is_gcp_tos = meta.is_gcp_tos;
    let effective_project_id = resolved_project_id
        .clone()
        .or_else(|| ctx.preferred_project_id.clone())
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty() && id != "aicode-consumers");

    // Discovery still runs before reusing a snapshot, since it can change the project.
    if let Some(mut quota) = cached_quota.filter(|quota| quota.project_id == effective_project_id) {
        quota.subscription_tier = subscription_tier;
        quota.credits = credits;
        quota.is_gcp_tos = is_gcp_tos;
        return Ok(QuotaFetchResult { quota, error: None });
    }

    let payload = effective_project_id
        .as_ref()
        .filter(|id| !id.trim().is_empty() && id.trim() != "aicode-consumers")
        .map(|id| json!({ "project": id }))
        .unwrap_or_else(|| json!({}));
    let cloud_code_user_agent = build_cloud_code_user_agent();

    let max_retries = 3;

    for attempt in 1..=max_retries {
        match client
            .post(format!("{}/{}", base_url, FETCH_AVAILABLE_MODELS_PATH))
            .bearer_auth(access_token)
            .header(reqwest::header::USER_AGENT, &cloud_code_user_agent)
            .header(reqwest::header::ACCEPT_ENCODING, "gzip")
            .json(&payload)
            .send()
            .await
        {
            Ok(response) => {
                let status = response.status();
                let mut models_error = None;
                let payload_value = if status == reqwest::StatusCode::FORBIDDEN {
                    let text = response.text().await.unwrap_or_default();
                    let error = parse_google_api_error(status.as_u16(), &text, Some(email));
                    if is_explicit_quota_denial(
                        error.reason.as_deref(),
                        error.validation_url.as_deref(),
                    ) {
                        let mut quota = QuotaData::new();
                        quota.is_forbidden = true;
                        quota.subscription_tier = subscription_tier.clone();
                        quota.credits = credits.clone();
                        quota.is_gcp_tos = is_gcp_tos;
                        quota.project_id = effective_project_id.clone();
                        return Ok(QuotaFetchResult {
                            quota,
                            error: Some(error),
                        });
                    }
                    crate::modules::logger::log_warn(
                        "[Quota] fetchAvailableModels 返回 403，继续检查配额摘要",
                    );
                    models_error = Some(error);
                    json!({"models": {}})
                } else {
                    if response.error_for_status_ref().is_err() {
                        if attempt < max_retries {
                            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                            continue;
                        }
                        let text = response.text().await.unwrap_or_default();
                        return Err(AppError::Unknown(format!(
                            "API 错误: {} - {}",
                            status, text
                        )));
                    }
                    let body = response.text().await.map_err(AppError::Network)?;
                    serde_json::from_str::<serde_json::Value>(&body)
                        .map_err(|e| AppError::Unknown(format!("API 响应解析失败: {}", e)))?
                };

                // Fetch retrieveUserQuotaSummary to get weekly and 5h buckets
                let mut quota_summary_val: Option<serde_json::Value> = None;
                let mut quota_summary_error: Option<QuotaFetchError> = None;
                let summary_url = format!("{}/v1internal:retrieveUserQuotaSummary", base_url);
                crate::modules::logger::log_info(&format!(
                    "[Quota] 发送 retrieveUserQuotaSummary, url: {}",
                    summary_url
                ));
                match client
                    .post(&summary_url)
                    .bearer_auth(access_token)
                    .header(reqwest::header::USER_AGENT, &cloud_code_user_agent)
                    .header(reqwest::header::ACCEPT_ENCODING, "gzip")
                    .json(&payload)
                    .send()
                    .await
                {
                    Ok(res) => {
                        let status = res.status();
                        crate::modules::logger::log_info(&format!(
                            "[Quota] retrieveUserQuotaSummary 返回状态码: {}",
                            status
                        ));
                        if status.is_success() {
                            if let Ok(summary_body) = res.text().await {
                                crate::modules::logger::log_info(&format!(
                                    "[Quota] retrieveUserQuotaSummary 响应长度: {}",
                                    summary_body.len()
                                ));
                                if let Ok(val) =
                                    serde_json::from_str::<serde_json::Value>(&summary_body)
                                {
                                    quota_summary_val = Some(val);
                                } else {
                                    crate::modules::logger::log_error(
                                        "[Quota] retrieveUserQuotaSummary JSON 解析失败",
                                    );
                                }
                            } else {
                                crate::modules::logger::log_error(
                                    "[Quota] retrieveUserQuotaSummary 读取 body 失败",
                                );
                            }
                        } else {
                            let err_text = res.text().await.unwrap_or_default();
                            crate::modules::logger::log_warn(&format!(
                                "[Quota] retrieveUserQuotaSummary 请求未成功: {}",
                                status
                            ));
                            let parsed =
                                parse_google_api_error(status.as_u16(), &err_text, Some(email));
                            let explicitly_denied = if models_error.is_some() {
                                is_explicit_quota_denial(
                                    parsed.reason.as_deref(),
                                    parsed.validation_url.as_deref(),
                                )
                            } else {
                                matches!(parsed.reason.as_deref(), Some("VALIDATION_REQUIRED" | "TOS_VIOLATION"))
                                    || parsed.validation_url.is_some()
                                    || parsed.message.contains("Verify your account")
                            };
                            if explicitly_denied {
                                quota_summary_error = Some(parsed);
                            }
                        }
                    }
                    Err(e) => {
                        crate::modules::logger::log_warn(&format!(
                            "[Quota] retrieveUserQuotaSummary 发送失败: {}",
                            e
                        ));
                    }
                }

                let quota_response: QuotaResponse = serde_json::from_value(payload_value)
                    .map_err(|e| AppError::Unknown(format!("API 响应解析失败: {}", e)))?;
                let mut quota_data = build_quota_data_from_response(
                    quota_response,
                    subscription_tier.clone(),
                    credits.clone(),
                    quota_summary_val,
                    is_gcp_tos,
                    effective_project_id.clone(),
                );

                if quota_summary_error.as_ref().and_then(|err| err.reason.as_deref()) == Some("TOS_VIOLATION") {
                    quota_data.is_forbidden = true;
                }
                if models_error.is_some() {
                    quota_data.is_forbidden = quota_summary_error.is_some();
                    if quota_data.models.is_empty() {
                        quota_data.quota_summary_stale = true;
                        quota_data.quota_summary_updated_at = None;
                        quota_data.quota_summary_groups = None;
                    }
                }
                return Ok(QuotaFetchResult {
                    error: quota_summary_error
                        .or_else(|| models_error.filter(|_| quota_data.models.is_empty())),
                    quota: quota_data,
                });
            }
            Err(e) => {
                if attempt < max_retries {
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                } else {
                    return Err(AppError::Network(e));
                }
            }
        }
    }

    Err(AppError::Unknown("配额查询失败".to_string()))
}

#[cfg(test)]
mod antigravity_quota_query_tests {
    use super::*;
    use axum::{http::HeaderMap, routing::post, Json, Router};

    async fn query_from(router: Router) -> QuotaFetchResult {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(2))
            .build()
            .unwrap();
        let meta = ProjectMetadataResult {
            project_id: Some("test-project".into()),
            subscription_tier: Some("PRO".into()),
            credits: Vec::new(),
            is_gcp_tos: None,
        };
        let result = fetch_quota_with_project_metadata(
            &client,
            "test-token",
            "quota@example.invalid",
            None,
            &QuotaCloudCodeContext::default(),
            &meta,
            &base_url,
        )
        .await;
        server.abort();
        result.unwrap()
    }

    #[tokio::test]
    async fn legacy_query_reads_model_and_window_quota() {
        let router = Router::new()
            .route(
                "/v1internal:fetchAvailableModels",
                post(|headers: HeaderMap, Json(body): Json<Value>| async move {
                    assert_eq!(headers["authorization"], "Bearer test-token");
                    assert_eq!(body["project"], "test-project");
                    Json(json!({"models": {"gemini-test": {"quotaInfo": {"remainingFraction": 0.7}}}}))
                }),
            )
            .route(
                "/v1internal:retrieveUserQuotaSummary",
                post(|| async {
                    Json(json!({"groups": [{"displayName": "Gemini", "buckets": [
                        {"bucketId": "gemini-5h", "window": "5h", "remainingFraction": 0.4}
                    ]}]}))
                }),
            );

        let result = query_from(router).await;
        assert!(result.error.is_none());
        assert_eq!(result.quota.subscription_tier.as_deref(), Some("PRO"));
        assert_eq!(result.quota.models[0].name, "gemini-test");
        assert_eq!(result.quota.models[1].percentage, 40);
    }

    #[tokio::test]
    async fn legacy_query_returns_the_verification_link() {
        let router = Router::new().route(
            "/v1internal:fetchAvailableModels",
            post(|| async {
                (
                    axum::http::StatusCode::FORBIDDEN,
                    Json(
                        json!({"error": {"message": "Verify your account", "details": [
                            {"reason": "VALIDATION_REQUIRED", "metadata": {
                                "validation_url": "https://accounts.google.com/verify"
                            }}
                        ]}}),
                    ),
                )
            }),
        );

        let result = query_from(router).await;
        assert!(result.quota.is_forbidden);
        let error = result.error.unwrap();
        assert_eq!(error.reason.as_deref(), Some("VALIDATION_REQUIRED"));
        assert!(error
            .validation_url
            .unwrap()
            .starts_with("https://accounts.google.com/verify"));
    }
}

#[cfg(test)]
#[path = "quota_summary_tests.rs"]
mod summary_tests;
