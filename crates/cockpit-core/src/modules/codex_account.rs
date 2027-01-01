// cockpit-core Codex 账号模块统一入口。
// 按 provider、Token/index、authority、runtime/import 和 mutations/quota 职责拆分，
// 通过 include! 保持原模块作用域与调用路径不变。
include!("codex_account_core_provider.rs");
include!("codex_account_core_tokens.rs");
#[path = "codex_login_metadata.rs"]
mod codex_login_metadata;
#[path = "codex_reauth_identity.rs"]
mod reauth_identity;
include!("codex_account_core_authority.rs");
#[path = "codex_profile_commit.rs"]
mod profile_commit;
include!("codex_account_core_runtime_import.rs");

include!("codex_account_core_mutations_quota.rs");
