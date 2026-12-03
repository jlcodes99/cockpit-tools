use super::Failure;
use crate::modules::{
    automation_protocol::switch_policy::{fields, SwitchPlatform, SwitchPolicyOperation},
    config,
};
use serde_json::{Map, Value};
use tauri::AppHandle;

fn snapshot(platform: SwitchPlatform) -> Result<Value, Failure> {
    project(platform, &config::get_user_config())
}

fn project(platform: SwitchPlatform, configuration: &config::UserConfig) -> Result<Value, Failure> {
    let current =
        serde_json::to_value(configuration).map_err(|error| Failure::host(error.to_string()))?;
    let result: Map<String, Value> = fields(platform)
        .keys()
        .map(|name| (name.clone(), current[name].clone()))
        .collect();
    Ok(Value::Object(result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_policy_projection_keeps_family_overrides_and_hides_other_configuration() {
        let mut configuration = config::UserConfig::default();
        configuration.auto_switch_claude_enabled = false;
        configuration.auto_switch_antigravity_threshold = Some(35);
        configuration.codex_auto_switch_primary_threshold = 17;
        let antigravity = project(SwitchPlatform::Antigravity, &configuration).unwrap();
        assert_eq!(antigravity["auto_switch_claude_enabled"], false);
        assert_eq!(antigravity["auto_switch_antigravity_threshold"], 35);
        assert!(antigravity["auto_switch_claude_threshold"].is_null());
        assert_eq!(antigravity.as_object().unwrap().len(), 15);
        let codex = project(SwitchPlatform::Codex, &configuration).unwrap();
        assert_eq!(codex["codex_auto_switch_primary_threshold"], 17);
        assert_eq!(codex.as_object().unwrap().len(), 5);
        for view in [antigravity, codex] {
            assert!(view.get("ws_auth_token").is_none());
            assert!(view.get("language").is_none());
        }
    }
}

pub(super) async fn execute(
    app: AppHandle,
    command: SwitchPolicyOperation,
) -> Result<Value, Failure> {
    command
        .validate()
        .map_err(|_| Failure::new("invalid_switch_policy", "common.automation.operationFailed"))?;
    match command {
        SwitchPolicyOperation::Get { platform } => snapshot(platform),
        SwitchPolicyOperation::Update { platform, settings } => {
            super::blocking(move || crate::commands::system::patch_general_config(app, settings))
                .await?;
            snapshot(platform)
        }
    }
}
