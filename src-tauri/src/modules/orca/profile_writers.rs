use std::fs;
use std::path::{Path, PathBuf};

use crate::models::orca::OrcaEnvVar;
use crate::modules::qoder_channel::CredentialSource;
use crate::modules::qoder_native::NativeRegion;
use crate::modules::t3code_provider_bindings::{
    self,
    extensions::{
        self, PLATFORM_CODEBUDDY, PLATFORM_CODEBUDDY_CN, PLATFORM_GROK, PLATFORM_MINIMAXCODE,
        PLATFORM_QODER, PLATFORM_QODER_CN,
    },
    DRIVER_ANTIGRAVITY, DRIVER_CLAUDE, DRIVER_CODEX,
};
use crate::modules::{
    account, antigravity_proxy, claude_account, codebuddy_account, codebuddy_cli,
    codebuddy_cn_account, codex_account, codex_instance, codex_local_access, grok_account,
    minimax_code_account, platform_account_proxy, process, qoder_cn_clients, qoder_native,
    qoder_oauth,
};

pub const ALL_ORCA_DRIVERS: &[&str] = &[
    DRIVER_ANTIGRAVITY,
    DRIVER_CODEX,
    DRIVER_CLAUDE,
    PLATFORM_CODEBUDDY,
    PLATFORM_CODEBUDDY_CN,
    PLATFORM_GROK,
    PLATFORM_MINIMAXCODE,
    PLATFORM_QODER,
    PLATFORM_QODER_CN,
];

#[derive(Debug, Clone, Copy)]
pub struct OrcaDriverMeta {
    pub driver: &'static str,
    pub orca_agent_id: &'static str,
    pub integration_mode: &'static str,
    pub shared_slot_group: Option<&'static str>,
    pub display_name: &'static str,
}

pub fn driver_meta(driver: &str) -> Option<OrcaDriverMeta> {
    Some(match driver {
        DRIVER_ANTIGRAVITY => OrcaDriverMeta {
            driver: DRIVER_ANTIGRAVITY,
            orca_agent_id: "antigravity",
            integration_mode: "acp_chat",
            shared_slot_group: None,
            display_name: "Antigravity",
        },
        DRIVER_CODEX => OrcaDriverMeta {
            driver: DRIVER_CODEX,
            orca_agent_id: "codex",
            integration_mode: "native_chat",
            shared_slot_group: None,
            display_name: "Codex",
        },
        DRIVER_CLAUDE => OrcaDriverMeta {
            driver: DRIVER_CLAUDE,
            orca_agent_id: "claude",
            integration_mode: "native_chat",
            shared_slot_group: None,
            display_name: "Claude Code",
        },
        PLATFORM_CODEBUDDY => OrcaDriverMeta {
            driver: PLATFORM_CODEBUDDY,
            orca_agent_id: "codebuddy",
            integration_mode: "acp_chat",
            shared_slot_group: Some("codebuddy"),
            display_name: "CodeBuddy",
        },
        PLATFORM_CODEBUDDY_CN => OrcaDriverMeta {
            driver: PLATFORM_CODEBUDDY_CN,
            orca_agent_id: "codebuddy",
            integration_mode: "acp_chat",
            shared_slot_group: Some("codebuddy"),
            display_name: "CodeBuddy CN",
        },
        PLATFORM_GROK => OrcaDriverMeta {
            driver: PLATFORM_GROK,
            orca_agent_id: "grok",
            integration_mode: "acp_chat",
            shared_slot_group: None,
            display_name: "Grok",
        },
        PLATFORM_MINIMAXCODE => OrcaDriverMeta {
            driver: PLATFORM_MINIMAXCODE,
            orca_agent_id: "minimax-code",
            integration_mode: "terminal_cli",
            shared_slot_group: None,
            display_name: "MiniMax Code",
        },
        PLATFORM_QODER => OrcaDriverMeta {
            driver: PLATFORM_QODER,
            orca_agent_id: "qoder",
            integration_mode: "terminal_cli",
            shared_slot_group: None,
            display_name: "Qoder",
        },
        PLATFORM_QODER_CN => OrcaDriverMeta {
            driver: PLATFORM_QODER_CN,
            orca_agent_id: "qoder-cn",
            integration_mode: "acp_chat",
            shared_slot_group: None,
            display_name: "Qoder CN",
        },
        _ => return None,
    })
}

pub struct PreparedOrcaProfile {
    pub email: String,
    pub home_path: Option<PathBuf>,
    pub wrapper_path: Option<PathBuf>,
    pub managed_env: Vec<OrcaEnvVar>,
    pub managed_remove_env: Vec<String>,
    pub reset_codex_to_system: bool,
    pub reset_claude_to_system: bool,
}

impl PreparedOrcaProfile {
    pub(super) fn command_for_orca(&self) -> Option<String> {
        self.wrapper_path.as_deref().map(quote_orca_launch_path)
    }
}

fn binding_root_dir(user_data_dir: &Path, driver: &str, binding_id: &str) -> PathBuf {
    user_data_dir
        .join("cockpit-providers")
        .join(driver)
        .join(binding_id)
}

pub fn managed_env_keys_for_driver(driver: &str) -> Vec<String> {
    let mut keys = vec![
        "HTTP_PROXY".to_string(),
        "HTTPS_PROXY".to_string(),
        "ALL_PROXY".to_string(),
        "NO_PROXY".to_string(),
        "http_proxy".to_string(),
        "https_proxy".to_string(),
        "all_proxy".to_string(),
        "no_proxy".to_string(),
    ];
    match driver {
        DRIVER_CODEX => keys.push("CODEX_HOME".to_string()),
        DRIVER_CLAUDE => keys.push("CLAUDE_CONFIG_DIR".to_string()),
        DRIVER_ANTIGRAVITY => keys.push("AGY_CLI_FORCE_FILE_TOKEN_STORAGE".to_string()),
        PLATFORM_GROK => {
            keys.push("GROK_HOME".to_string());
            keys.push("XAI_API_KEY".to_string());
        }
        PLATFORM_CODEBUDDY | PLATFORM_CODEBUDDY_CN => {
            keys.push("CODEBUDDY_CONFIG_DIR".to_string());
            keys.push("CODEBUDDY_INTERNET_ENVIRONMENT".to_string());
            keys.push("CODEBUDDY_COPILOT_INTERNET_ENVIRONMENT".to_string());
        }
        PLATFORM_MINIMAXCODE => keys.push("MINIMAX_DATA_DIR".to_string()),
        PLATFORM_QODER => {
            keys.push("QODER_CONFIG_DIR".to_string());
            keys.push("QODER_PERSONAL_ACCESS_TOKEN".to_string());
        }
        PLATFORM_QODER_CN => {
            keys.push("QODERCN_CONFIG_DIR".to_string());
            keys.push("QODERCN_PERSONAL_ACCESS_TOKEN".to_string());
        }
        _ => {}
    }
    keys
}

async fn resolve_managed_proxy_pairs(driver: &str, account_id: &str) -> Vec<(String, String)> {
    match driver {
        DRIVER_CODEX => {
            if let Ok(process::CodexLaunchProxy::Managed(port)) =
                codex_instance::resolve_egress_proxy_for_bind_account(Some(account_id)).await
            {
                if port > 0 {
                    let endpoint = format!("http://127.0.0.1:{port}");
                    return process::account_proxy_env_pairs(&endpoint)
                        .into_iter()
                        .map(|(k, v)| (k.to_string(), v))
                        .collect();
                }
            }
            Vec::new()
        }
        DRIVER_ANTIGRAVITY => {
            if let Ok(proxy) = antigravity_proxy::launch_proxy(account_id).await {
                return process::antigravity_launch_proxy_pairs(&proxy)
                    .into_iter()
                    .map(|(k, v)| (k.to_string(), v))
                    .collect();
            }
            Vec::new()
        }
        DRIVER_CLAUDE
        | PLATFORM_GROK
        | PLATFORM_CODEBUDDY
        | PLATFORM_QODER
        | PLATFORM_MINIMAXCODE => {
            let proxy_platform = if driver == DRIVER_CLAUDE {
                "claude"
            } else {
                driver
            };
            if let Ok(Some(url)) = platform_account_proxy::url(proxy_platform, account_id).await {
                return process::account_proxy_env_pairs(&url)
                    .into_iter()
                    .map(|(k, v)| (k.to_string(), v))
                    .collect();
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}

#[cfg(unix)]
fn sh_escape(raw: &str) -> String {
    raw.replace('\'', "'\\''")
}

#[cfg(unix)]
fn format_sh_exports(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("export {k}='{}'", sh_escape(v)))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(windows)]
fn format_cmd_sets(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("set \"{k}={v}\""))
        .collect::<Vec<_>>()
        .join("\r\n")
}

fn write_passthrough_wrapper(
    root: &Path,
    stem: &str,
    real_cli: &Path,
    env_exports: &[(String, String)],
    unset_keys: &[&str],
) -> Result<PathBuf, String> {
    #[cfg(unix)]
    {
        let wrapper = root.join(stem);
        let mut lines = vec!["#!/bin/sh".to_string(), "set -e".to_string()];
        if !unset_keys.is_empty() {
            lines.push(format!("unset {}", unset_keys.join(" ")));
        }
        let exports = format_sh_exports(env_exports);
        if !exports.is_empty() {
            lines.push(exports);
        }
        lines.push(format!(
            "exec '{}' \"$@\"\n",
            sh_escape(&real_cli.to_string_lossy())
        ));
        extensions::write_executable_script(&wrapper, &lines.join("\n"))?;
        return Ok(wrapper);
    }
    #[cfg(windows)]
    {
        let wrapper = root.join(format!("{stem}.cmd"));
        let mut lines = vec!["@echo off".to_string()];
        for key in unset_keys {
            lines.push(format!("set \"{key}=\""));
        }
        let sets = format_cmd_sets(env_exports);
        if !sets.is_empty() {
            lines.push(sets);
        }
        lines.push(format!("\"{}\" %*\r\n", real_cli.display()));
        extensions::write_private_file(&wrapper, &lines.join("\r\n"))?;
        return Ok(wrapper);
    }
    #[allow(unreachable_code)]
    Err("当前系统不支持创建启动包装器".to_string())
}

fn quote_orca_launch_path(path: &Path) -> String {
    #[cfg(windows)]
    return format!("\"{}\"", path.display());
    #[cfg(not(windows))]
    return format!("'{}'", sh_escape(&path.to_string_lossy()));
}

fn prepare_isolated_codex_file_auth(home: &Path) -> Result<(), String> {
    use toml_edit::{value, Document};
    let path = home.join("config.toml");
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.to_string()),
    };
    let mut config = raw.parse::<Document>().map_err(|error| error.to_string())?;
    if config
        .get("cli_auth_credentials_store")
        .and_then(|value| value.as_str())
        != Some("file")
    {
        config["cli_auth_credentials_store"] = value("file");
        crate::modules::atomic_write::write_string_atomic(&path, &config.to_string())?;
    }
    Ok(())
}

pub fn check_driver_cli_installed(driver: &str, user_data_dir: &Path) -> bool {
    match driver {
        DRIVER_CODEX => extensions::resolve_cli_binary("codex", &[".local/bin"], true).is_some(),
        DRIVER_CLAUDE => crate::commands::cli_launch_path::resolve_claude_cli().is_ok(),
        DRIVER_ANTIGRAVITY => {
            crate::commands::account::cli_launch::find_cli().is_some()
                || t3code_provider_bindings::launch_paths::managed_antigravity_runtime(
                    user_data_dir,
                )
                .is_some()
        }
        PLATFORM_GROK => {
            extensions::resolve_cli_binary("grok", &[".grok/bin", ".local/bin"], true).is_some()
        }
        PLATFORM_CODEBUDDY | PLATFORM_CODEBUDDY_CN => codebuddy_cli::find_cli().is_some(),
        PLATFORM_MINIMAXCODE => {
            extensions::resolve_cli_binary("mcode", &[".local/bin"], true).is_some()
        }
        PLATFORM_QODER => qoder_cn_clients::resolve_t3_cli(false).is_ok(),
        PLATFORM_QODER_CN => qoder_cn_clients::resolve_t3_cli(true).is_ok(),
        _ => false,
    }
}

pub async fn prepare_orca_driver_profile(
    user_data_dir: &Path,
    binding_id: &str,
    driver: &str,
    account_id: &str,
    custom_command_override: Option<&str>,
) -> Result<PreparedOrcaProfile, String> {
    let root = binding_root_dir(user_data_dir, driver, binding_id);
    fs::create_dir_all(&root).map_err(|e| format!("创建 Orca 隔离目录失败: {e}"))?;
    t3code_provider_bindings::restrict_dir(&root);

    let proxy_pairs = resolve_managed_proxy_pairs(driver, account_id).await;
    let mut managed_env: Vec<OrcaEnvVar> = proxy_pairs
        .iter()
        .map(|(k, v)| OrcaEnvVar {
            name: k.clone(),
            value: v.clone(),
        })
        .collect();
    let managed_remove_env = managed_env_keys_for_driver(driver);

    let explicit_cli = custom_command_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);

    match driver {
        DRIVER_CODEX => {
            let is_api_service = codex_instance::is_api_service_bind_account_id(account_id);
            let target_home = root.join("cockpit-home");
            let shared_home = dirs::home_dir().map(|h| h.join(".codex"));
            t3code_provider_bindings::prepare_isolated_codex_home(
                shared_home.as_deref(),
                &target_home,
            )?;

            let (email, oauth) = if is_api_service {
                if !codex_local_access::prepare_local_access_for_bound_profile_dir(&target_home)
                    .await?
                {
                    return Err(crate::modules::i18n::translate(
                        &crate::modules::config::get_user_config().language,
                        "t3code.providerWorkspace.gatewayDisabled",
                        &[],
                    ));
                }
                ("Cockpit Codex API Service".to_string(), false)
            } else {
                let acc = codex_account::load_account(account_id)
                    .ok_or_else(|| "Codex 账号不存在".to_string())?;
                let oauth = !acc.is_api_key_auth();
                if oauth {
                    prepare_isolated_codex_file_auth(&target_home)?;
                }
                codex_instance::inject_account_to_profile(&target_home, account_id).await?;
                (acc.email, oauth)
            };

            let home_str = target_home.to_string_lossy().into_owned();
            managed_env.push(OrcaEnvVar {
                name: "CODEX_HOME".to_string(),
                value: home_str.clone(),
            });

            let resolved_cli = explicit_cli
                .or_else(|| extensions::resolve_cli_binary("codex", &[".local/bin"], true));
            let wrapper_path = if let Some(ref cli) = resolved_cli {
                let mut exports = proxy_pairs.clone();
                exports.push(("CODEX_HOME".to_string(), home_str));
                Some(write_passthrough_wrapper(
                    &root,
                    "run-codex",
                    cli,
                    &exports,
                    if oauth {
                        &["OPENAI_API_KEY", "OPENAI_BASE_URL", "CODEX_API_KEY"]
                    } else {
                        &[]
                    },
                )?)
            } else {
                None
            };

            Ok(PreparedOrcaProfile {
                email,
                home_path: Some(target_home),
                wrapper_path,
                managed_env,
                managed_remove_env,
                reset_codex_to_system: true,
                reset_claude_to_system: false,
            })
        }

        DRIVER_CLAUDE => {
            let target_dir = root.join("claude-home");
            let account_id_owned = account_id.to_string();
            let target_clone = target_dir.clone();
            let email = tokio::task::spawn_blocking(move || -> Result<String, String> {
                let claude = claude_account::load_account(&account_id_owned)
                    .ok_or_else(|| "Claude 账号不存在".to_string())?;
                if matches!(
                    claude.auth_mode,
                    crate::models::claude::ClaudeAuthMode::DesktopOAuth
                        | crate::models::claude::ClaudeAuthMode::DesktopGateway
                ) {
                    return Err(crate::modules::i18n::translate(
                        &crate::modules::config::get_user_config().language,
                        "t3code.providerWorkspace.claudeCodeOnly",
                        &[],
                    ));
                }
                fs::create_dir_all(&target_clone)
                    .map_err(|e| format!("创建 Orca Claude 隔离目录失败: {e}"))?;
                t3code_provider_bindings::restrict_dir(&target_clone);
                claude_account::inject_to_claude_config(&account_id_owned, Some(&target_clone))?;
                if claude.auth_mode == crate::models::claude::ClaudeAuthMode::ApiKey {
                    t3code_provider_bindings::clear_claude_oauth_account_if_present(&target_clone);
                }
                Ok(claude.email)
            })
            .await
            .map_err(|e| format!("写入 Orca Claude 凭据失败: {e}"))??;

            let home_str = target_dir.to_string_lossy().into_owned();
            managed_env.push(OrcaEnvVar {
                name: "CLAUDE_CONFIG_DIR".to_string(),
                value: home_str.clone(),
            });

            let resolved_cli = explicit_cli
                .or_else(|| crate::commands::cli_launch_path::resolve_claude_cli().ok());
            let wrapper_path = if let Some(ref cli) = resolved_cli {
                let mut exports = proxy_pairs.clone();
                exports.push(("CLAUDE_CONFIG_DIR".to_string(), home_str));
                Some(write_passthrough_wrapper(
                    &root,
                    "run-claude",
                    cli,
                    &exports,
                    &[],
                )?)
            } else {
                None
            };

            Ok(PreparedOrcaProfile {
                email,
                home_path: Some(target_dir),
                wrapper_path,
                managed_env,
                managed_remove_env,
                reset_codex_to_system: false,
                reset_claude_to_system: true,
            })
        }

        DRIVER_ANTIGRAVITY => {
            let profile_dir = root.join("profile");
            let prepared = account::prepare_account_for_injection(account_id).await?;
            let profile_clone = profile_dir.clone();
            let email = tokio::task::spawn_blocking(move || -> Result<String, String> {
                t3code_provider_bindings::write_antigravity_acp_profile(
                    &profile_clone,
                    &prepared,
                    t3code_provider_bindings::ANTIGRAVITY_OAUTH_CLIENT_ID,
                    t3code_provider_bindings::ANTIGRAVITY_OAUTH_CLIENT_SECRET,
                )?;
                Ok(prepared.email)
            })
            .await
            .map_err(|e| format!("写入 Orca Antigravity 凭据失败: {e}"))??;

            managed_env.push(OrcaEnvVar {
                name: "AGY_CLI_FORCE_FILE_TOKEN_STORAGE".to_string(),
                value: "1".to_string(),
            });

            let agy_bin = explicit_cli
                .or_else(crate::commands::account::cli_launch::find_cli)
                .or_else(|| {
                    t3code_provider_bindings::launch_paths::managed_antigravity_runtime(
                        user_data_dir,
                    )
                });
            let wrapper_path = if let Some(ref agy) = agy_bin {
                Some(write_antigravity_orca_wrapper(&root, agy, &proxy_pairs)?)
            } else {
                None
            };

            Ok(PreparedOrcaProfile {
                email,
                home_path: Some(profile_dir),
                wrapper_path,
                managed_env,
                managed_remove_env,
                reset_codex_to_system: false,
                reset_claude_to_system: false,
            })
        }

        PLATFORM_GROK => {
            let account = grok_account::load_account(account_id)
                .ok_or_else(|| "Grok 账号不存在".to_string())?;
            let email = account.email.clone();
            let home_dir = root.join("home");
            grok_account::write_account_to_profile(&account, &home_dir)?;

            let home_str = home_dir.to_string_lossy().into_owned();
            managed_env.push(OrcaEnvVar {
                name: "GROK_HOME".to_string(),
                value: home_str.clone(),
            });

            let grok_bin = explicit_cli.or_else(|| {
                extensions::resolve_cli_binary("grok", &[".grok/bin", ".local/bin"], true)
            });

            if account.is_api_key_auth() {
                let api_key = account
                    .resolved_api_key()
                    .ok_or_else(|| "Grok API Key 账号缺少有效 api_key".to_string())?;
                let real_grok = grok_bin
                    .ok_or_else(|| "未检测到 grok CLI，请先安装 Grok Build CLI".to_string())?;
                extensions::write_private_file(&root.join("secret.key"), api_key)?;
                let wrapper = write_grok_apikey_orca_wrapper(&root, &real_grok, &proxy_pairs)?;
                Ok(PreparedOrcaProfile {
                    email,
                    home_path: Some(home_dir),
                    wrapper_path: Some(wrapper),
                    managed_env,
                    managed_remove_env,
                    reset_codex_to_system: false,
                    reset_claude_to_system: false,
                })
            } else {
                let wrapper_path = if let Some(ref cli) = grok_bin {
                    let mut exports = proxy_pairs.clone();
                    exports.push(("GROK_HOME".to_string(), home_str));
                    Some(write_passthrough_wrapper(
                        &root,
                        "run-grok",
                        cli,
                        &exports,
                        &[],
                    )?)
                } else {
                    None
                };
                Ok(PreparedOrcaProfile {
                    email,
                    home_path: Some(home_dir),
                    wrapper_path,
                    managed_env,
                    managed_remove_env,
                    reset_codex_to_system: false,
                    reset_claude_to_system: false,
                })
            }
        }

        PLATFORM_CODEBUDDY | PLATFORM_CODEBUDDY_CN => {
            let domestic = driver == PLATFORM_CODEBUDDY_CN;
            let account = if domestic {
                codebuddy_cn_account::load_account(account_id)
                    .ok_or_else(|| "CodeBuddy CN 账号不存在".to_string())?
            } else {
                codebuddy_account::load_account(account_id)
                    .ok_or_else(|| "CodeBuddy 账号不存在".to_string())?
            };
            if account.access_token.trim().is_empty() {
                return Err("所选 CodeBuddy 账号缺少有效登录凭据".to_string());
            }
            let cli_bin = explicit_cli
                .or_else(codebuddy_cli::find_cli)
                .ok_or_else(|| "CLI_PATH_NOT_FOUND:codebuddy_cli".to_string())?;

            let profile_dir = root.join("profile");
            fs::create_dir_all(&profile_dir)
                .map_err(|e| format!("创建 CodeBuddy 配置目录失败: {e}"))?;
            t3code_provider_bindings::restrict_dir(&profile_dir);
            extensions::write_private_file(
                &root.join("secret.token"),
                account.access_token.trim(),
            )?;

            managed_env.push(OrcaEnvVar {
                name: "CODEBUDDY_CONFIG_DIR".to_string(),
                value: profile_dir.to_string_lossy().into_owned(),
            });
            if domestic {
                managed_env.push(OrcaEnvVar {
                    name: "CODEBUDDY_INTERNET_ENVIRONMENT".to_string(),
                    value: "internal".to_string(),
                });
                managed_env.push(OrcaEnvVar {
                    name: "CODEBUDDY_COPILOT_INTERNET_ENVIRONMENT".to_string(),
                    value: "internal".to_string(),
                });
            }

            let wrapper = write_codebuddy_orca_wrapper(&root, &cli_bin, domestic, &proxy_pairs)?;
            Ok(PreparedOrcaProfile {
                email: account.email,
                home_path: Some(profile_dir),
                wrapper_path: Some(wrapper),
                managed_env,
                managed_remove_env,
                reset_codex_to_system: false,
                reset_claude_to_system: false,
            })
        }

        PLATFORM_MINIMAXCODE => {
            let account = minimax_code_account::load_account(account_id)
                .ok_or_else(|| "MiniMax Code 账号不存在".to_string())?;
            let email = account.email.clone();
            let data_dir = root.join("data");
            fs::create_dir_all(&data_dir)
                .map_err(|e| format!("创建 MiniMax Code 数据目录失败: {e}"))?;
            t3code_provider_bindings::restrict_dir(&data_dir);
            minimax_code_account::switch_minimax_code_account_to_data_dir(&account, &data_dir)?;

            let data_str = data_dir.to_string_lossy().into_owned();
            managed_env.push(OrcaEnvVar {
                name: "MINIMAX_DATA_DIR".to_string(),
                value: data_str.clone(),
            });

            let mcode_bin = explicit_cli
                .or_else(|| extensions::resolve_cli_binary("mcode", &[".local/bin"], true));
            let wrapper_path = if let Some(ref cli) = mcode_bin {
                let mut exports = proxy_pairs.clone();
                exports.push(("MINIMAX_DATA_DIR".to_string(), data_str));
                Some(write_passthrough_wrapper(
                    &root,
                    "run-mcode",
                    cli,
                    &exports,
                    &[],
                )?)
            } else {
                None
            };

            Ok(PreparedOrcaProfile {
                email,
                home_path: Some(data_dir),
                wrapper_path,
                managed_env,
                managed_remove_env,
                reset_codex_to_system: false,
                reset_claude_to_system: false,
            })
        }

        PLATFORM_QODER | PLATFORM_QODER_CN => {
            let domestic = driver == PLATFORM_QODER_CN;
            let source = if domestic {
                CredentialSource::PublicCn
            } else {
                CredentialSource::GlobalIde
            };
            qoder_oauth::prepare_account_for_client(account_id, source).await?;
            let executable = match explicit_cli {
                Some(cli) => cli,
                None => qoder_cn_clients::resolve_t3_cli(domestic)?,
            };
            let profile_dir = root.join("profile");
            let region = if domestic {
                NativeRegion::Cn
            } else {
                NativeRegion::Global
            };
            let email = qoder_native::write_t3_cli_profile(region, account_id, &profile_dir)?;

            let cfg_key = if domestic {
                "QODERCN_CONFIG_DIR"
            } else {
                "QODER_CONFIG_DIR"
            };
            let pat_key = if domestic {
                "QODERCN_PERSONAL_ACCESS_TOKEN"
            } else {
                "QODER_PERSONAL_ACCESS_TOKEN"
            };
            let profile_str = profile_dir.to_string_lossy().into_owned();
            managed_env.push(OrcaEnvVar {
                name: cfg_key.to_string(),
                value: profile_str.clone(),
            });
            managed_env.push(OrcaEnvVar {
                name: pat_key.to_string(),
                value: String::new(),
            });

            let mut exports = proxy_pairs.clone();
            exports.push((cfg_key.to_string(), profile_str));
            let stem = if domestic { "run-qodercn" } else { "run-qoder" };
            let wrapper =
                write_passthrough_wrapper(&root, stem, &executable, &exports, &[pat_key])?;

            Ok(PreparedOrcaProfile {
                email,
                home_path: Some(profile_dir),
                wrapper_path: Some(wrapper),
                managed_env,
                managed_remove_env,
                reset_codex_to_system: false,
                reset_claude_to_system: false,
            })
        }

        _ => Err(format!("不支持的 Orca 关联平台: {driver}")),
    }
}

fn write_antigravity_orca_wrapper(
    root: &Path,
    agy_bin: &Path,
    proxy_pairs: &[(String, String)],
) -> Result<PathBuf, String> {
    #[cfg(unix)]
    {
        let wrapper = root.join("run-agy");
        let exports = format_sh_exports(proxy_pairs);
        let agy_escaped = sh_escape(&agy_bin.to_string_lossy());
        let script = format!(
            "#!/bin/sh\nset -e\nDIR=\"$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\"\nexport AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1\nunset GEMINI_API_KEY GOOGLE_API_KEY GOOGLE_APPLICATION_CREDENTIALS GOOGLE_CLOUD_PROJECT GOOGLE_CLOUD_LOCATION GOOGLE_CLOUD_QUOTA_PROJECT GOOGLE_GENAI_USE_VERTEXAI GCLOUD_PROJECT CLOUDSDK_CORE_PROJECT AGY_ACP_CCPA_PROJECT AGY_ACP_ENABLE_OAUTH\n{exports}\nif [ \"${{1:-}}\" = \"acp\" ]; then\n  shift\n  exec '{agy_escaped}' acp --gemini-dir \"$DIR/profile\" --app-data-dir antigravity-acp \"$@\"\nfi\nexec '{agy_escaped}' \"$@\"\n"
        );
        extensions::write_executable_script(&wrapper, &script)?;
        return Ok(wrapper);
    }
    #[cfg(windows)]
    {
        let wrapper = root.join("run-agy.cmd");
        let sets = format_cmd_sets(proxy_pairs);
        let script = format!(
            "@echo off\r\nset \"AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1\"\r\nset \"GEMINI_API_KEY=\"\r\nset \"GOOGLE_API_KEY=\"\r\nset \"GOOGLE_APPLICATION_CREDENTIALS=\"\r\n{sets}\r\nif /I \"%~1\"==\"acp\" (\r\n  shift\r\n  \"{}\" acp --gemini-dir \"%~dp0profile\" --app-data-dir antigravity-acp %1 %2 %3 %4 %5 %6 %7 %8 %9\r\n  exit /b %ERRORLEVEL%\r\n)\r\n\"{}\" %*\r\n",
            agy_bin.display(),
            agy_bin.display()
        );
        extensions::write_private_file(&wrapper, &script)?;
        return Ok(wrapper);
    }
    #[allow(unreachable_code)]
    Err("当前系统不支持 Antigravity 启动包装器".to_string())
}

fn write_grok_apikey_orca_wrapper(
    root: &Path,
    real_grok: &Path,
    proxy_pairs: &[(String, String)],
) -> Result<PathBuf, String> {
    #[cfg(unix)]
    {
        let wrapper = root.join("run-grok");
        let exports = format_sh_exports(proxy_pairs);
        let cli_escaped = sh_escape(&real_grok.to_string_lossy());
        let script = format!(
            "#!/bin/sh\nset -e\nDIR=\"$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\"\nIFS= read -r GROK_KEY < \"$DIR/secret.key\"\nexport XAI_API_KEY=\"$GROK_KEY\"\nexport GROK_HOME=\"$DIR/home\"\n{exports}\nexec '{cli_escaped}' \"$@\"\n"
        );
        extensions::write_executable_script(&wrapper, &script)?;
        return Ok(wrapper);
    }
    #[cfg(windows)]
    {
        let wrapper = root.join("run-grok.cmd");
        let sets = format_cmd_sets(proxy_pairs);
        let script = format!(
            "@echo off\r\nset /p XAI_API_KEY=<\"%~dp0secret.key\"\r\nset \"GROK_HOME=%~dp0home\"\r\n{sets}\r\n\"{}\" %*\r\n",
            real_grok.display()
        );
        extensions::write_private_file(&wrapper, &script)?;
        return Ok(wrapper);
    }
    #[allow(unreachable_code)]
    Err("当前系统不支持 Grok 启动包装器".to_string())
}

fn write_codebuddy_orca_wrapper(
    root: &Path,
    cli_bin: &Path,
    domestic: bool,
    proxy_pairs: &[(String, String)],
) -> Result<PathBuf, String> {
    #[cfg(unix)]
    {
        let wrapper = root.join("run-codebuddy");
        let env_setup = if domestic {
            "export CODEBUDDY_INTERNET_ENVIRONMENT=internal\nexport CODEBUDDY_COPILOT_INTERNET_ENVIRONMENT=internal"
        } else {
            "unset CODEBUDDY_INTERNET_ENVIRONMENT CODEBUDDY_COPILOT_INTERNET_ENVIRONMENT"
        };
        let exports = format_sh_exports(proxy_pairs);
        let escaped = sh_escape(&cli_bin.to_string_lossy());
        let script = format!(
            "#!/bin/sh\nset -e\nDIR=\"$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\"\nCB_TOKEN=\"$(cat \"$DIR/secret.token\")\"\nexport CODEBUDDY_AUTH_TOKEN=\"$CB_TOKEN\"\nexport CODEBUDDY_CONFIG_DIR=\"$DIR/profile\"\nunset CODEBUDDY_API_KEY CODEBUDDY_BASE_URL\n{env_setup}\n{exports}\nexec '{escaped}' \"$@\"\n"
        );
        extensions::write_executable_script(&wrapper, &script)?;
        return Ok(wrapper);
    }
    #[cfg(windows)]
    {
        let wrapper = root.join("run-codebuddy.cmd");
        let env_setup = if domestic {
            "set \"CODEBUDDY_INTERNET_ENVIRONMENT=internal\"\r\nset \"CODEBUDDY_COPILOT_INTERNET_ENVIRONMENT=internal\""
        } else {
            "set \"CODEBUDDY_INTERNET_ENVIRONMENT=\"\r\nset \"CODEBUDDY_COPILOT_INTERNET_ENVIRONMENT=\""
        };
        let sets = format_cmd_sets(proxy_pairs);
        let script = format!(
            "@echo off\r\nset /p CODEBUDDY_AUTH_TOKEN=<\"%~dp0secret.token\"\r\nset \"CODEBUDDY_CONFIG_DIR=%~dp0profile\"\r\nset \"CODEBUDDY_API_KEY=\"\r\nset \"CODEBUDDY_BASE_URL=\"\r\n{env_setup}\r\n{sets}\r\n\"{}\" %*\r\n",
            cli_bin.display()
        );
        extensions::write_private_file(&wrapper, &script)?;
        return Ok(wrapper);
    }
    #[allow(unreachable_code)]
    Err("当前系统不支持 CodeBuddy 启动包装器".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_isolated_profile_uses_file_auth() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().join("isolated account");
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("config.toml"), "model = \"gpt-5.4\"\n").unwrap();

        prepare_isolated_codex_file_auth(&home).unwrap();
        let config = fs::read_to_string(home.join("config.toml")).unwrap();
        assert!(config.contains("cli_auth_credentials_store = \"file\""));
        assert!(config.contains("model = \"gpt-5.4\""));
    }

    #[test]
    fn orca_command_quotes_the_managed_codebuddy_launcher_path() {
        #[cfg(unix)]
        let wrapper = PathBuf::from("/Users/test/Library/Application Support/orca/run-codebuddy");
        #[cfg(windows)]
        let wrapper = PathBuf::from(r"C:\Users\Test User\AppData\Roaming\orca\run-codebuddy.cmd");
        let mut profile = PreparedOrcaProfile {
            email: String::new(),
            home_path: None,
            wrapper_path: Some(wrapper.clone()),
            managed_env: Vec::new(),
            managed_remove_env: Vec::new(),
            reset_codex_to_system: false,
            reset_claude_to_system: false,
        };
        #[cfg(unix)]
        let expected = format!("'{}'", wrapper.display());
        #[cfg(windows)]
        let expected = format!("\"{}\"", wrapper.display());
        assert_eq!(profile.command_for_orca(), Some(expected));
        assert_eq!(profile.wrapper_path.take(), Some(wrapper));
        assert_eq!(profile.command_for_orca(), None);
    }

    #[cfg(unix)]
    #[test]
    fn antigravity_wrapper_injects_isolated_profile_only_on_acp_subcommand() {
        let temp = tempfile::tempdir().expect("tempdir");
        let fake_agy = temp.path().join("fake-agy");
        extensions::write_executable_script(
            &fake_agy,
            "#!/bin/sh\nprintf 'STORAGE=%s|ARGS=%s\\n' \"${AGY_CLI_FORCE_FILE_TOKEN_STORAGE:-}\" \"$*\"\n",
        )
        .unwrap();

        let wrapper = write_antigravity_orca_wrapper(temp.path(), &fake_agy, &[]).unwrap();

        let acp_out = std::process::Command::new(&wrapper)
            .args(["acp", "--stdio"])
            .output()
            .expect("exec acp");
        let acp_stdout = String::from_utf8_lossy(&acp_out.stdout);
        assert!(acp_stdout.contains("STORAGE=1|"));
        assert!(acp_stdout.contains("ARGS=acp --gemini-dir "));
        assert!(acp_stdout.contains("/profile --app-data-dir antigravity-acp --stdio"));

        let ver_out = std::process::Command::new(&wrapper)
            .arg("--version")
            .output()
            .expect("exec version");
        let ver_stdout = String::from_utf8_lossy(&ver_out.stdout);
        assert_eq!(ver_stdout.trim(), "STORAGE=1|ARGS=--version");
    }

    #[cfg(unix)]
    #[test]
    fn codebuddy_wrapper_switches_domestic_env_and_forwards_args_without_duplicate_acp() {
        let temp = tempfile::tempdir().expect("tempdir");
        let fake_cb = temp.path().join("fake-cb");
        extensions::write_executable_script(
            &fake_cb,
            "#!/bin/sh\nprintf 'ENV=%s|TOKEN=%s|ARGS=%s\\n' \"${CODEBUDDY_INTERNET_ENVIRONMENT:-none}\" \"${CODEBUDDY_AUTH_TOKEN:-}\" \"$*\"\n",
        )
        .unwrap();

        let cn_root = temp.path().join("cn");
        fs::create_dir_all(&cn_root).unwrap();
        extensions::write_private_file(&cn_root.join("secret.token"), "tok-cn").unwrap();
        let cn_wrapper = write_codebuddy_orca_wrapper(&cn_root, &fake_cb, true, &[]).unwrap();
        let cn_out = std::process::Command::new(&cn_wrapper)
            .arg("--acp")
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&cn_out.stdout).trim(),
            "ENV=internal|TOKEN=tok-cn|ARGS=--acp"
        );

        let intl_root = temp.path().join("intl");
        fs::create_dir_all(&intl_root).unwrap();
        extensions::write_private_file(&intl_root.join("secret.token"), "tok-intl").unwrap();
        let intl_wrapper = write_codebuddy_orca_wrapper(&intl_root, &fake_cb, false, &[]).unwrap();
        let intl_out = std::process::Command::new(&intl_wrapper)
            .env("CODEBUDDY_INTERNET_ENVIRONMENT", "internal")
            .arg("--acp")
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&intl_out.stdout).trim(),
            "ENV=none|TOKEN=tok-intl|ARGS=--acp"
        );
    }
}
