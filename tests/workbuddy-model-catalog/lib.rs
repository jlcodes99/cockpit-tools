//! Isolated host for the real WorkBuddy model fetch/parser and ACP tests.
#![allow(dead_code)]

#[path = "../../src-tauri/src/models/codebuddy.rs"]
pub mod codebuddy_model;
#[path = "../../src-tauri/src/models/workbuddy.rs"]
pub mod workbuddy_model;

pub mod models {
    pub use crate::codebuddy_model as codebuddy;
    pub use crate::workbuddy_model as workbuddy;

    pub mod codex {
        #[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        pub struct CodexAccount {
            pub id: String,
            pub api_key_auth: bool,
            pub api_credential_kind: Option<String>,
            pub api_credential_ref: Option<String>,
            pub api_base_url: Option<String>,
            pub api_model_catalog: Vec<String>,
            pub api_model_mappings: Vec<String>,
            pub workbuddy_model_catalog_scope: Option<String>,
            pub token_generation: u64,
            // Non-model user/maintenance metadata: commit must preserve the latest values.
            pub account_name: Option<String>,
            pub egress_proxy_url: Option<String>,
            pub api_startup_model: Option<String>,
            pub quota_marker: i64,
        }
        impl CodexAccount {
            pub fn is_api_key_auth(&self) -> bool {
                self.api_key_auth
            }
        }
    }
}

pub mod workbuddy_oauth {
    include!(concat!(env!("OUT_DIR"), "/billing_headers.rs"));
}

pub mod modules {
    pub use crate::codex_account;
    pub use crate::workbuddy_account;
    pub use crate::workbuddy_model_probe;
    pub use crate::workbuddy_oauth;

    // The real DTOs mention this skipped index bookkeeping field. No account
    // index/store is loaded or implemented by this isolated test host.
    pub mod provider_account_index {
        #[derive(Debug, Clone, Default)]
        pub struct Revision;
    }
}

// This includes its own real ACP child module and both real test modules.
#[path = "../../src-tauri/src/modules/workbuddy_model_probe.rs"]
pub mod workbuddy_model_probe;

pub mod catalog_host;
pub use catalog_host::{codex_account, workbuddy_account};
mod projection_host;
pub mod refresh_host;
