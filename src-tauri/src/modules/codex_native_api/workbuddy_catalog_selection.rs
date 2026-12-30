//! Resolve model selection before sending a prompt. A failed catalog fetch
//! must not masquerade as an absent model or an authorization failure.
use super::{antigravity_acp, error, Actor, Duration, Path, ServiceError};
use serde_json::{json, Value};

pub(super) const FETCH_FAILED: &str = "workbuddy_catalog_fetch_failed";

impl Actor {
    /// Mark a catalog failure as pre-prompt only after the initializing
    /// process exits. The registry separately verifies this is a new thread.
    pub(super) async fn configure_initial_selection(
        &self,
        model: &str,
        effort: &str,
    ) -> Result<(), ServiceError> {
        let Err(failure) = self.configure_selection(model, effort).await else {
            return Ok(());
        };
        if failure.code != FETCH_FAILED || self.entry.upgrade().is_none() {
            return Err(failure);
        }

        // The failed actor is not published in Entry.actor. Its monitor must
        // finish closing the CLI before a new process can open this profile.
        if self.cancel.send_replace(true) || !self.wait_cleanup().await {
            return Err(failure);
        }
        if self.published.load(std::sync::atomic::Ordering::Acquire) {
            return Err(failure);
        }
        Err(failure.with_upstream_not_sent(true))
    }

    pub(super) async fn configure_selection(
        &self,
        model: &str,
        effort: &str,
    ) -> Result<(), ServiceError> {
        match self.apply_selection(model, effort).await {
            Err(failure) if !self.antigravity && self.standalone_cli.is_none() && !model.is_empty() => {
                Err(selection_failure(&self.profile_dir, model, failure).await)
            }
            other => other,
        }
    }

    async fn apply_selection(&self, model: &str, effort: &str) -> Result<(), ServiceError> {
        let (session, mut catalog) = {
            let mut core = self.core.lock().unwrap_or_else(|e| e.into_inner());
            core.model_verified = false;
            (
                core.session.clone(),
                core.rpc_results.get("catalog").cloned().unwrap_or_default(),
            )
        };
        if !model.is_empty() && antigravity_acp::current_model(&catalog) != Some(model) {
            let option_id = antigravity_acp::model_config(&catalog)
                .and_then(|option| option["id"].as_str())
                .or_else(|| self.antigravity.then_some("model"));
            if let Some(id) = option_id {
                let updated = self
                    .rpc(
                        "session/set_config_option",
                        json!({
                            "sessionId": session, "configId": id, "value": model,
                        }),
                    )
                    .await?;
                if antigravity_acp::current_model(&updated) != Some(model) {
                    return Err(error(
                        400,
                        "acp_model_unavailable",
                        "The agent did not activate the selected model",
                    ));
                }
                catalog["configOptions"] = updated["configOptions"].clone();
            } else {
                let result = self
                    .rpc(
                        "session/set_model",
                        json!({"sessionId": session, "modelId": model}),
                    )
                    .await?;
                check_model_receipt(&result, model)?;
                let core = self.core.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(updated) = core.rpc_results.get("catalog") {
                    catalog = updated.clone();
                }
            }
            catalog["models"]["currentModelId"] = json!(model);
        }
        if !effort.is_empty() {
            let unavailable = || {
                error(
                    400,
                    "acp_effort_unavailable",
                    "The selected model does not support this reasoning effort",
                )
            };
            let option = effort_config(&catalog).ok_or_else(unavailable)?;
            if option["currentValue"] != effort {
                let id = option["id"].as_str().ok_or_else(unavailable)?;
                let updated = self
                    .rpc(
                        "session/set_config_option",
                        json!({
                            "sessionId": session, "configId": id, "value": effort,
                        }),
                    )
                    .await?;
                if !effort_config(&updated).is_some_and(|option| option["currentValue"] == effort) {
                    return Err(unavailable());
                }
                catalog["configOptions"] = updated["configOptions"].clone();
            }
        }
        if !self.antigravity && !model.is_empty() {
            validate_catalog(&catalog, model, effort)?;
        }
        let mut core = self.core.lock().unwrap_or_else(|e| e.into_inner());
        if !core.model.is_empty() && core.model != model {
            core.context = Default::default();
            core.runtime_info_sent = false;
        }
        if core.context.max_tokens.is_none() {
            core.context.max_tokens = catalog["models"]["availableModels"]
                .as_array()
                .and_then(|models| models.iter().find(|entry| entry["modelId"] == model))
                .and_then(crate::models::codex_local_access::AcpPoolModel::advertised_window)
                .map(|window| window as u64);
        }
        core.rpc_results.insert("catalog".into(), catalog);
        core.model = model.to_owned();
        core.effort = effort.to_owned();
        core.model_verified = true;
        Ok(())
    }
}

// Older ACP versions report success with an empty result. If the CLI
// explicitly reports another active model, never replace that fact locally.
fn check_model_receipt(result: &Value, model: &str) -> Result<(), ServiceError> {
    let active =
        antigravity_acp::current_model(result).or_else(|| result["currentModelId"].as_str());
    if active.is_some_and(|id| !id.is_empty() && id != model) {
        return Err(error(
            400,
            "workbuddy_model_not_active",
            "WorkBuddy did not activate the selected model",
        ));
    }
    Ok(())
}

async fn selection_failure(profile: &Path, model: &str, failure: ServiceError) -> ServiceError {
    if !matches!(
        failure.code,
        "workbuddy_model_unavailable"
            | "workbuddy_model_not_active"
            | "acp_model_unavailable"
            | "acp_effort_unavailable"
            | "workbuddy_effort_unavailable"
    ) || ["auto", "default", "enabled"]
        .iter()
        .any(|a| model.eq_ignore_ascii_case(a))
    {
        return failure;
    }
    // The bundled CLI stores this timestamp in milliseconds in the actor's
    // own profile. Only an ongoing cooldown is evidence of a transient fetch.
    let path = profile.join("config-fetch-cooldown.json");
    let recent = tokio::time::timeout(
        Duration::from_millis(300),
        tokio::task::spawn_blocking(move || {
            use std::io::Read;
            let meta = std::fs::symlink_metadata(&path).ok()?;
            if !meta.is_file() || meta.len() > 4096 {
                return None;
            }
            let value: Value =
                serde_json::from_reader(std::fs::File::open(path).ok()?.take(4097)).ok()?;
            let age = chrono::Utc::now()
                .timestamp_millis()
                .checked_sub(value["failedAt"].as_i64()?)?;
            (0..15_000).contains(&age).then_some(age)
        }),
    )
    .await;
    let Ok(Ok(Some(age_ms))) = recent else {
        return failure;
    };
    let delay = Duration::from_secs(((15_000 - age_ms) as u64).div_ceil(1000));
    // The CLI exposes a timestamp, not the remote HTTP status or cause.
    tracing::info!(target: "codex_api", selection = failure.code, age_ms,
        "[NativeAPI][workbuddy] catalog=fetch_failed");
    let reason = match failure.code {
        "workbuddy_model_unavailable" => "the model is missing from the temporary catalog",
        "workbuddy_model_not_active" | "acp_model_unavailable" => "the model was not activated",
        _ => "the reasoning effort could not be verified",
    };
    ServiceError::new(
        503,
        FETCH_FAILED,
        format!(
            "WorkBuddy could not fetch its configuration and {reason}. Retry in {}s.",
            delay.as_secs()
        ),
    )
    .with_retry_after(Some(delay))
}

fn effort_config(new: &Value) -> Option<&Value> {
    new["configOptions"].as_array().and_then(|options| {
        options.iter().find(|item| {
            item["id"].as_str().is_some_and(|id| {
                matches!(
                    id,
                    "thinking" | "thought_level" | "reasoning_effort" | "effort" | "thinkingLevel"
                )
            }) || item["category"].as_str().is_some_and(|category| {
                matches!(
                    category,
                    "thought_level" | "thinking" | "reasoning" | "effort"
                )
            })
        })
    })
}

fn validate_catalog(new: &Value, model: &str, effort: &str) -> Result<(), ServiceError> {
    // A catalog alias is not a pinned upstream model, even when the CLI marks
    // that alias as current and advertises supported efforts for it.
    if ["auto", "default", "enabled"]
        .iter()
        .any(|alias| model.eq_ignore_ascii_case(alias))
    {
        return Err(error(400, "workbuddy_model_unavailable", "Select an explicit WorkBuddy model; automatic or default model aliases are not permitted"));
    }
    let selected_model = new["models"]["availableModels"]
        .as_array()
        .and_then(|models| models.iter().find(|item| item["modelId"] == model));
    let selected_model = selected_model.ok_or_else(|| {
        error(
            400,
            "workbuddy_model_unavailable",
            "The selected model is missing from the WorkBuddy CLI catalog",
        )
    })?;
    if new["models"]["currentModelId"] != model {
        return Err(error(
            400,
            "workbuddy_model_not_active",
            "WorkBuddy did not activate the selected model",
        ));
    }
    if effort.is_empty() {
        return Ok(());
    }
    if matches!(effort, "enabled" | "default" | "auto")
        || !selected_model["_meta"]["effortOptions"]
            .as_array()
            .is_some_and(|options| {
                options
                    .iter()
                    .any(|value| value.as_str() == Some(effort) || value["value"] == effort)
            })
    {
        return Err(error(
            400,
            "workbuddy_effort_unavailable",
            "The explicitly selected effort is not supported by this actual model",
        ));
    }
    let choice = effort_config(new);
    let allowed = choice.is_some_and(|choice| {
        choice["options"]
            .as_array()
            .is_some_and(|options| options.iter().any(|option| option["value"] == effort))
            && choice["currentValue"] == effort
    });
    if !allowed {
        return Err(error(
            400,
            "workbuddy_effort_unavailable",
            "The explicitly selected effort is absent or not active in the current model catalog",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_model_mismatch_cannot_be_replaced_by_requested_id() {
        for result in [json!({}), json!(null), json!({"currentModelId":"wanted"})] {
            check_model_receipt(&result, "wanted").unwrap();
        }
        for result in [
            json!({"currentModelId":"other"}),
            json!({"models":{"currentModelId":"other"}}),
        ] {
            assert_eq!(
                check_model_receipt(&result, "wanted").unwrap_err().code,
                "workbuddy_model_not_active"
            );
        }
    }

    #[tokio::test]
    async fn only_recent_local_fetch_failures_are_retryable_and_auth_stays_distinct() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config-fetch-cooldown.json");
        let absent = || validate_catalog(&json!({}), "wanted", "").unwrap_err();
        let inactive = json!({"models":{"availableModels":[{"modelId":"wanted"}],"currentModelId":"different"}});
        assert_eq!(
            validate_catalog(&inactive, "wanted", "").unwrap_err().code,
            "workbuddy_model_not_active"
        );
        let now = chrono::Utc::now().timestamp_millis();
        for data in [
            json!({}),
            json!({"failedAt":now-16000}),
            json!({"failedAt":now+60000}),
        ] {
            std::fs::write(&path, data.to_string()).unwrap();
            let failure = selection_failure(dir.path(), "wanted", absent()).await;
            assert_eq!(
                (failure.status, failure.code),
                (400, "workbuddy_model_unavailable")
            );
        }
        std::fs::write(&path, json!({"failedAt":now-1000}).to_string()).unwrap();
        let failure = selection_failure(dir.path(), "wanted", absent()).await;
        assert_eq!(
            (failure.status, failure.code),
            (503, "workbuddy_catalog_fetch_failed")
        );
        assert!(failure
            .retry_after
            .is_some_and(|d| d.as_secs() > 0 && d.as_secs() <= 14));
        assert!(!super::super::pool::rejected(&failure));
        let auth = error(401, "acp_authentication_failed", "expired");
        assert_eq!(
            selection_failure(dir.path(), "wanted", auth).await.status,
            401
        );
        assert_eq!(
            selection_failure(dir.path(), "auto", absent()).await.status,
            400
        );
        let other = tempfile::tempdir().unwrap();
        assert_eq!(
            selection_failure(other.path(), "wanted", absent())
                .await
                .status,
            400
        );
    }
}
