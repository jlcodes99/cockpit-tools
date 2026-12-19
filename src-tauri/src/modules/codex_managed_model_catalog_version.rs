//! 受管模型目录（`cockpit-model-catalog.json`）的生成版本戳。
//!
//! 目录内容由代码生成，却会长期留在用户 profile 里：升级应用后如果只改了生成
//! 逻辑而不重建文件，客户端会继续读旧内容（例如 Grok 模型缺少多智能体能力声明）。
//! 这里在同目录写一个 meta 文件，记录生成器版本与目录内容哈希；启动时比对即可
//! 判断是否需要重建，既不依赖切号，也不必每次启动都重新生成。

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

/// 受管模型目录生成逻辑的版本号。改动目录结构或模型能力字段时递增。
///
/// 3：上下文与压缩统一为 90% 口径（压缩阈值不再留空），GPT-6 系列上下文修正为 256K。
/// 4：加入 GPT-6.1 Sol 客户端目录。
/// 5：删除退役型号的内置模板与兼容槽位。
/// 6：Grok 4.7 真实上下文、推理档位与默认推理强度。
/// 7：GPT-6.1 Sol 与 GPT-6 Astra 声明官方 Ultrafast 速度档位。
/// 8：Ultrafast 说明回退到官方客户端的内置翻译。
/// 9：GPT-6.1 Terra 补齐 Ultra 推理档位。
/// 10：第三方 DeepSeek 模型使用三档推理能力。
/// 11：自动识别 DeepSeek 新模型的推理档位。
/// 12：受管目录保留当前网关路由的图片输入能力。
/// 13：默认清单与能力目录补齐 GPT-6.1 Terra。
/// 14：Responses Lite 按实际供应商路由生成。
/// 15：第三方路由的 GPT 壳位使用标准客户端工具。
/// 16：刷新 GPT-6.1 Sol 的旧默认上下文和压缩阈值。
/// 17：在自动默认目录中加入 GPT-6.2 Sol 与 Astra。
/// 18：按官方 Codex 选择器顺序排列默认 GPT 模型。
/// 19：WorkBuddy 和 Antigravity 增加多步骤任务的进度提示。
/// 20：清除无推理档位的 ACP 模型继承的通用档位。
/// 21：供应商目录保留 GPT-6.3 Astra，直连不使用网关别名。
pub(crate) const MANAGED_MODEL_CATALOG_GENERATOR_VERSION: u32 = 21;

pub(crate) fn needs_provider_route_check(path: &Path) -> bool {
    fs::read_to_string(managed_catalog_meta_path(path)).ok()
        .and_then(|text| serde_json::from_str::<ManagedModelCatalogMeta>(&text).ok())
        .is_none_or(|meta| meta.generator < 21)
}

const V18_ACP_INSTRUCTIONS: &str = "You are a coding assistant in Codex. Follow the user and project instructions. Use Codex tools for local workspace actions. Codex handles permissions and approvals.";

const META_FILE_NAME: &str = "cockpit-model-catalog.meta.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ManagedModelCatalogMeta {
    generator: u32,
    #[serde(rename = "appVersion")]
    app_version: String,
    #[serde(rename = "catalogHash")]
    catalog_hash: String,
    #[serde(rename = "writtenAt")]
    written_at_ms: i64,
}

pub(crate) fn managed_catalog_meta_path(catalog_path: &Path) -> PathBuf {
    catalog_path.with_file_name(META_FILE_NAME)
}

fn managed_catalog_hash(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// catalog 写入成功后刷新版本戳；失败只影响版本判断，不影响目录本身。
pub(crate) fn write_managed_catalog_meta(catalog_path: &Path) -> Result<(), String> {
    let content = fs::read_to_string(catalog_path).map_err(|e| {
        format!(
            "读取模型目录以写入版本戳失败: path={}, error={}",
            catalog_path.display(),
            e
        )
    })?;
    let meta = ManagedModelCatalogMeta {
        generator: MANAGED_MODEL_CATALOG_GENERATOR_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        catalog_hash: managed_catalog_hash(&content),
        written_at_ms: chrono::Utc::now().timestamp_millis(),
    };
    let serialized = serde_json::to_string_pretty(&meta)
        .map_err(|e| format!("序列化模型目录版本戳失败: {}", e))?;
    crate::modules::atomic_write::write_string_atomic(
        &managed_catalog_meta_path(catalog_path),
        &serialized,
    )
}

/// catalog 被删除时同步清理版本戳，避免留下孤儿 meta。
pub(crate) fn remove_managed_catalog_meta(catalog_path: &Path) {
    let path = managed_catalog_meta_path(catalog_path);
    if path.exists() {
        let _ = fs::remove_file(path);
    }
}

pub(crate) enum CatalogRefresh {
    Current,
    AcpInstructions(String),
    Rebuild,
}

pub(crate) fn managed_catalog_needs_rebuild(catalog_path: &Path) -> bool {
    !matches!(catalog_refresh(catalog_path), CatalogRefresh::Current)
}

pub(crate) fn catalog_refresh(catalog_path: &Path) -> CatalogRefresh {
    let Ok(content) = fs::read_to_string(catalog_path) else {
        return CatalogRefresh::Current;
    };
    let Ok(serialized) = fs::read_to_string(managed_catalog_meta_path(catalog_path)) else {
        return CatalogRefresh::Rebuild;
    };
    let Ok(meta) = serde_json::from_str::<ManagedModelCatalogMeta>(&serialized) else {
        return CatalogRefresh::Rebuild;
    };
    if meta.catalog_hash != managed_catalog_hash(&content) {
        return CatalogRefresh::Rebuild;
    }
    match meta.generator {
        20 | MANAGED_MODEL_CATALOG_GENERATOR_VERSION => CatalogRefresh::Current,
        // Keep instance-specific ranks and limits when upgrading ACP metadata.
        18 | 19 => {
            if content.contains(V18_ACP_INSTRUCTIONS) {
                CatalogRefresh::AcpInstructions(content)
            } else {
                CatalogRefresh::Current
            }
        }
        _ => CatalogRefresh::Rebuild,
    }
}

pub(crate) fn refresh_acp_instructions(catalog: &mut serde_json::Value) -> bool {
    let Some(models) = catalog.get_mut("models").and_then(serde_json::Value::as_array_mut) else {
        return false;
    };
    let mut changed = false;
    for model in models {
        if model["base_instructions"] == V18_ACP_INSTRUCTIONS
            && model["model_messages"]["instructions_template"] == V18_ACP_INSTRUCTIONS
        {
            let instructions = crate::modules::codex_local_access::ACP_CODEX_INSTRUCTIONS;
            model["base_instructions"] = instructions.into();
            model["model_messages"]["instructions_template"] = instructions.into();
            changed = true;
        }
        // The old pool builder always supplied a default for nonempty levels.
        // Only correct managed ACP entries carrying an explicit null default.
        if model["base_instructions"] == crate::modules::codex_local_access::ACP_CODEX_INSTRUCTIONS
            && model["model_messages"]["instructions_template"] == model["base_instructions"]
            && model.get("default_reasoning_level").is_some_and(serde_json::Value::is_null)
            && model["supported_reasoning_levels"].as_array().is_some_and(|levels| !levels.is_empty())
        {
            model["supported_reasoning_levels"] = serde_json::json!([]);
            changed = true;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::{codex_account, codex_local_access::ACP_CODEX_INSTRUCTIONS};
    use serde_json::{json, Value};

    fn write_legacy(path: &Path, generation: u32, catalog: &Value) {
        let content = catalog.to_string();
        fs::write(path, &content).unwrap();
        let meta = json!({
            "generator": generation, "appVersion": "1.6.0", "writtenAt": 0,
            "catalogHash": managed_catalog_hash(&content)
        });
        fs::write(managed_catalog_meta_path(path), meta.to_string()).unwrap();
    }

    #[test]
    fn upgrades_only_default_acp_prompts_once_without_reordering_or_resetting_models() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("cockpit-model-catalog.json");
        let catalog = |instructions: &str| json!({"models":[
            {"slug":"team/workbuddy/alpha", "priority":17, "default_reasoning_level":"max",
             "base_instructions":instructions, "model_messages":{"instructions_template":instructions}},
            {"slug":"gpt-6", "base_instructions":"official"},
            {"slug":"antigravity/beta", "context_window":128000,
             "base_instructions":instructions, "model_messages":{"instructions_template":instructions}},
            {"slug":"workbuddy/custom", "base_instructions":V18_ACP_INSTRUCTIONS,
             "model_messages":{"instructions_template":"custom"}}
        ]});
        write_legacy(&path, 18, &catalog(V18_ACP_INSTRUCTIONS));
        assert!(codex_account::rebuild_stale_managed_model_catalog(home.path()).unwrap());
        let actual: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(actual, catalog(ACP_CODEX_INSTRUCTIONS));
        assert!(!codex_account::rebuild_stale_managed_model_catalog(home.path()).unwrap());
    }

    #[test]
    fn acp_upgrade_removes_inherited_levels_once_and_preserves_real_choices() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("cockpit-model-catalog.json");
        let mut expected = json!({"models":[
            {"slug":"team/antigravity/plain", "priority":3, "default_reasoning_level":null,
             "supported_reasoning_levels":[{"effort":"xhigh"}], "base_instructions":ACP_CODEX_INSTRUCTIONS,
             "model_messages":{"instructions_template":ACP_CODEX_INSTRUCTIONS}},
            {"slug":"workbuddy/levels", "default_reasoning_level":"high",
             "supported_reasoning_levels":[{"effort":"high"}], "base_instructions":ACP_CODEX_INSTRUCTIONS,
             "model_messages":{"instructions_template":ACP_CODEX_INSTRUCTIONS}},
            {"slug":"custom", "default_reasoning_level":null, "supported_reasoning_levels":[{"effort":"low"}]}
        ]});
        write_legacy(&path, 19, &expected);
        expected["models"][0]["supported_reasoning_levels"] = json!([]);
        assert!(codex_account::rebuild_stale_managed_model_catalog(home.path()).unwrap());
        assert_eq!(serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap(), expected);
        assert!(!managed_catalog_needs_rebuild(&path));
    }

    #[test]
    fn v18_catalog_without_acp_needs_no_rewrite() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("cockpit-model-catalog.json");
        write_legacy(&path, 18, &json!({"models":[{"slug":"gpt-6"}]}));
        assert!(!managed_catalog_needs_rebuild(&path));
    }
}
