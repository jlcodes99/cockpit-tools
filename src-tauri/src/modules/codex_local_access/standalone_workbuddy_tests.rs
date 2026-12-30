use super::*;
use native_api::workbuddy_cli::Binding;

const FLASH: &str = "deepseek-v4.1-flash";
const MINIMAX: &str = "minimax-m4";
const MEMBER: &str = "workbuddy-oauth:fixture";
const OTHER: &str = "workbuddy-oauth:another";

pub(crate) fn standalone_fixture_route(
    cli: Arc<Binding>,
    public_model: &str,
    effort: &str,
) -> Result<native_contract::WorkbuddyDelegateSelection, native_contract::ServiceError> {
    let model = public_model
        .strip_prefix(WORKBUDDY_ACP_PREFIX)
        .ok_or_else(workbuddy_cli_member_error)?;
    standalone_workbuddy_selection(cli.clone(), &cli.member_id, model, effort.to_owned(), true)
}

fn isolated_pool(member: &str) -> CodexLocalAccessCollection {
    let mut pool: CodexLocalAccessCollection = serde_json::from_value(json!({
        "enabled": true, "port": 0, "apiKey": "", "gatewayMode": "native",
        "accountIds": [member], "createdAt": 1, "updatedAt": 1,
    }))
    .unwrap();
    let models = [FLASH, MINIMAX]
        .into_iter()
        .map(|id| AcpPoolModel {
            id: id.into(),
            name: id.into(),
            context_window: None,
            reasoning_efforts: vec!["low".into()],
            default_reasoning_effort: Some("low".into()),
            supports_images: false,
            supports_embedded_context: false,
            tool_capabilities: Default::default(),
        })
        .collect();
    pool.workbuddy_account_models.insert(member.into(), models);
    pool
}

// Opt-in HTTP fixture: use the production selection policy without loading
// a local API service, its keys, or any of the user's other pool members.
pub(crate) async fn standalone_cli_test_route(
    public_model: &str,
    effort: Option<&str>,
) -> Result<native_contract::WorkbuddyDelegateSelection, native_contract::ServiceError> {
    let cli = native_api::workbuddy_cli::binding()?.ok_or_else(workbuddy_cli_member_error)?;
    let pool = isolated_pool(&cli.member_id);
    let caller = native_contract::Caller {
        id: "isolated-workbuddy-cli".into(),
        label: "isolated-workbuddy-cli".into(),
    };
    let selected = native_acp_pool_selection(
        &NativeHostBridge::default(),
        &caller,
        &pool,
        None,
        public_model,
        Some(&cli.member_id),
        true,
        effort,
        &[],
    )
    .await
    .ok_or_else(workbuddy_cli_member_error)??;
    if selected.standalone_cli.is_none()
        || selected.route.owner_id != cli.member_id
        || selected.source_generation != cli.generation
        || !selected.access_token.is_empty()
    {
        return Err(workbuddy_cli_member_error());
    }
    Ok(selected)
}

#[test]
fn standalone_grant_keeps_member_and_rejects_other_accounts_without_a_desktop_token() {
    let cli = Binding::fixture(MEMBER);
    for shared in [false, true] {
        let selection =
            standalone_workbuddy_selection(cli.clone(), MEMBER, FLASH, "low".into(), shared)
                .unwrap();
        assert_eq!(selection.route.account_id, MEMBER);
        assert_eq!(selection.route.owner_id, MEMBER);
        assert_eq!(selection.route.model, FLASH);
        assert_eq!(selection.effort, "low");
        assert_eq!(selection.source_generation, cli.generation);
        assert_eq!(selection.shared_model_catalog, shared);
        assert!(selection.route.headers.is_empty());
        assert!(selection.access_token.is_empty());
        assert!(selection.antigravity_source.is_none());
        assert!(Arc::ptr_eq(
            selection.standalone_cli.as_ref().unwrap(),
            &cli
        ));
        let denied =
            standalone_workbuddy_selection(cli.clone(), OTHER, FLASH, "low".into(), shared);
        assert_eq!(denied.err().unwrap().code, "workbuddy_cli_member_mismatch");
    }
}

#[test]
fn standalone_member_filter_only_narrows_the_existing_pool_and_key_scope() {
    let mut pool = isolated_pool(MEMBER);
    pool.account_ids
        .extend([OTHER.to_owned(), "antigravity-oauth:ag".to_owned()]);
    pool.workbuddy_account_models
        .insert(OTHER.into(), pool.workbuddy_account_models[MEMBER].clone());
    pool.antigravity_account_models.insert(
        "antigravity-oauth:ag".into(),
        acp_instance_tests::fixture(AcpLaunchPlatform::Antigravity).acp_models,
    );
    let bound = |id: &str| id == MEMBER;
    let all = acp_pool_models_for_members(&pool, None, bound);
    assert_eq!(all.iter().filter(|(_, id, _)| *id == MEMBER).count(), 2);
    assert!(!all.iter().any(|(_, id, _)| *id == OTHER));
    assert!(all.iter().any(|(_, id, _)| *id == "antigravity-oauth:ag"));
    assert!(acp_pool_models_for_members(&pool, None, |_| false)
        .iter()
        .all(|(_, id, _)| *id == "antigravity-oauth:ag"));
    let mut key = build_local_access_api_key(None);
    key.inherit_account_pool = Some(false);
    key.account_ids = vec![OTHER.into()];
    assert!(acp_pool_models_for_members(&pool, Some(&key), bound).is_empty());
    key.account_ids.push(MEMBER.into());
    key.excluded_models = vec![MINIMAX.into()];
    let scoped = acp_pool_models_for_members(&pool, Some(&key), bound);
    assert_eq!(scoped.len(), 1);
    assert_eq!(scoped[0].2.id, FLASH);
    pool.paused_account_ids.push(MEMBER.into());
    assert!(acp_pool_models_for_members(&pool, Some(&key), bound).is_empty());
}
