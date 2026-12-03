//! A deliberately small host for the unmodified production reset modules.
#![allow(dead_code)]
extern crate self as tauri;

pub trait Emitter {
    fn emit<T: serde::Serialize>(&self, _event: &str, _payload: T) -> Result<(), String> {
        Ok(())
    }
}
pub struct AppHandle;
impl Emitter for AppHandle {}
pub fn get_app_handle() -> Option<AppHandle> {
    None
}
pub mod async_runtime {
    pub use tokio::spawn;
    pub use tokio::task::spawn_blocking;
}

pub mod models {
    pub mod codex {
        use serde::{Deserialize, Serialize};
        #[derive(Clone, Debug, Default, Serialize, Deserialize)]
        pub struct Tokens {
            pub access_token: String,
        }
        #[derive(Clone, Debug, Default, Serialize, Deserialize)]
        pub struct CodexAccount {
            pub id: String,
            pub tokens: Tokens,
            pub api_key_auth: bool,
            pub agent_identity_auth: bool,
            pub user_id: Option<String>,
            pub account_id: Option<String>,
            pub organization_id: Option<String>,
        }
        impl CodexAccount {
            pub fn is_api_key_auth(&self) -> bool {
                self.api_key_auth
            }
            pub fn is_agent_identity_auth(&self) -> bool {
                self.agent_identity_auth
            }
        }
        #[derive(Clone, Debug, Default, Serialize, Deserialize)]
        pub struct CodexQuota {
            pub reset_credits_available: Option<i64>,
            pub hourly_percentage: i32,
            pub hourly_window_present: Option<bool>,
            pub hourly_reset_time: Option<i64>,
            pub weekly_percentage: i32,
            pub weekly_window_present: Option<bool>,
            pub weekly_reset_time: Option<i64>,
        }
        #[derive(Clone, Debug, Default, Serialize, Deserialize)]
        pub struct CodexResetCredit {
            pub id: Option<String>,
            pub status: Option<String>,
            pub reset_type: Option<String>,
            pub granted_at: Option<i64>,
            pub expires_at: Option<i64>,
            pub redeemed_at: Option<i64>,
            pub raw_status: Option<String>,
        }
    }
}

pub mod modules;
