//! JetBrains IDE（IntelliJ IDEA / PyCharm）内 CodeBuddy 插件账号切换。
//!
//! 插件把登录态存在应用级配置目录 options/secret-storage.xml：
//! <application><component name="SecretStorage"><Scores><Entry key=.. value=../></Scores></component></application>
//! （无 MapStorage 顶层——平台读回会整体丢弃）。
//! 会话密钥与 VS Code 扩展同名：Tencent-Cloud.coding-copilot.new.accessToken，
//! 载荷复用 codebuddy_ext_session::build_ext_session_json。

use std::path::{Path, PathBuf};

use crate::modules::codebuddy_ext_session::{build_ext_session_json, EXT_SECRET_KEY};

/// 插件安装目录名前缀（marketplace zip 顶层目录）。
const PLUGIN_DIR_PREFIX: &str = "coding-copilot";
/// secret 存储文件相对配置目录的路径。
const SECRET_RELATIVE: &str = "options/secret-storage.xml";
/// 支持的产品：配置目录前缀。
const PRODUCT_PREFIXES: [&str; 4] = ["IntelliJIdea", "IdeaIC", "PyCharm", "PyCharmCE"];

pub fn jetbrains_config_root() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        dirs::home_dir().map(|h| {
            h.join("Library")
                .join("Application Support")
                .join("JetBrains")
        })
    }
    #[cfg(target_os = "windows")]
    {
        dirs::data_dir().map(|d| d.join("JetBrains"))
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        dirs::config_dir().map(|d| d.join("JetBrains"))
    }
}

/// 配置目录名是否属于受支持产品：前缀 + 纯版本号后缀（2026.2 形态）。
fn is_supported_config_dir_name(name: &str) -> bool {
    PRODUCT_PREFIXES.iter().any(|prefix| {
        name.strip_prefix(prefix).is_some_and(|suffix| {
            !suffix.is_empty()
                && suffix.starts_with(|c: char| c.is_ascii_digit() || c == '.')
                && suffix.chars().all(|c| c.is_ascii_digit() || c == '.')
        })
    })
}

/// 插件目录必须位于已知的 JetBrains 插件目录中。
fn plugin_dir(plugins: &Path) -> Option<PathBuf> {
    let plugins_canon = std::fs::canonicalize(plugins).ok()?;
    let entries = std::fs::read_dir(&plugins_canon).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with(PLUGIN_DIR_PREFIX) {
            continue;
        }
        let path = entry.path();
        let Ok(canon) = std::fs::canonicalize(&path) else {
            continue;
        };
        // 校验解析后的真实路径仍在 plugins/ 之下（插件目录自身不得是符号链接逃逸点）。
        if canon.starts_with(&plugins_canon) && canon.is_dir() {
            return Some(canon);
        }
    }
    None
}

fn secret_path_for(config_dir: &Path) -> PathBuf {
    config_dir.join(SECRET_RELATIVE)
}

/// XML 属性值转义：覆盖 JDOM 输出全部敏感字符（含换行类控制字符）。
fn xml_escape_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 16);
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            '\t' => out.push_str("&#9;"),
            c => out.push(c),
        }
    }
    out
}

/// 反转义 XML 属性值（数字实体 + 五个命名实体）。
fn xml_unescape_attr(value: &str) -> String {
    if !value.contains('&') {
        return value.to_string();
    }
    let mut out = String::with_capacity(value.len());
    let chars: Vec<char> = value.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '&' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let limit = (i + 12).min(chars.len());
        let Some(semi) = chars[i + 1..limit].iter().position(|&c| c == ';') else {
            out.push('&');
            i += 1;
            continue;
        };
        let entity: String = chars[i + 1..i + 1 + semi].iter().collect();
        let decoded = match entity.as_str() {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('\"'),
            "apos" => Some('\''),
            hex if hex.starts_with("#x") || hex.starts_with("#X") => {
                u32::from_str_radix(&hex[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            dec if dec.starts_with('#') => dec[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(c) => {
                out.push(c);
                i += semi + 2;
            }
            None => {
                out.push('&');
                i += 1;
            }
        }
    }
    out
}

/// 在 Entry 片段中提取单个属性值。
fn entry_attr(fragment: &str, attr: &str) -> Option<String> {
    // 属性名前面必须是空白：否则 somekey="decoy" 会被当成 key="decoy"。
    let needle = format!(" {attr}=\"");
    let start = fragment.find(&needle)? + needle.len();
    let rest = &fragment[start..];
    let end = rest.find('\"')?;
    Some(xml_unescape_attr(&rest[..end]))
}

/// 解析 secret-storage.xml 的全部 Entry（key → value），保持文件顺序。
fn parse_secret_entries(content: &str) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    let mut rest = content;
    while let Some(pos) = rest.find("<Entry ") {
        rest = &rest[pos..];
        let end = match rest.find("/>") {
            Some(end) => end + 2,
            None => break,
        };
        let fragment = &rest[..end];
        if let (Some(key), Some(value)) =
            (entry_attr(fragment, "key"), entry_attr(fragment, "value"))
        {
            entries.push((key, value));
        }
        rest = &rest[end..];
    }
    entries
}

/// 序列化 Entry 列表为 JetBrains 平台持久化格式（JDOM 兼容）。
fn serialize_secret_entries(entries: &[(String, String)]) -> String {
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<application>\n  <component name=\"SecretStorage\">\n    <Scores>\n",
    );
    for (key, value) in entries {
        out.push_str(&format!(
            "      <Entry key=\"{}\" value=\"{}\" />\n",
            xml_escape_attr(key),
            xml_escape_attr(value)
        ));
    }
    out.push_str("    </Scores>\n  </component>\n</application>\n");
    out
}

/// 读取指定配置目录的会话 secret；无文件 / 无该 key 返回 None。
pub fn read_secret_for(config_dir: &Path) -> Result<Option<String>, String> {
    let path = secret_path_for(config_dir);
    if !path.exists() {
        return Ok(None);
    }
    let content =
        std::fs::read_to_string(&path).map_err(|e| format!("读取 {} 失败: {e}", path.display()))?;
    Ok(parse_secret_entries(&content)
        .into_iter()
        .find(|(key, _)| key == EXT_SECRET_KEY)
        .map(|(_, value)| value))
}

/// upsert 会话 secret：目标 key 已存在则原位替换，不存在则追加；其余 Entry 原样保留。
///
/// 安全约束：
/// - 解析产物不可信时 **fail-closed**（文件非空却解析出 0 条 → 拒绝写入），
///   否则一次解析失败会把该 IDE 里**其他插件的全部凭据**覆盖掉。
/// - 用原子写（临时文件 + rename），避免截断写损坏整份 SecretStorage。
/// - 写入文件使用受保护权限，并避免生成额外凭据副本。
pub fn write_secret_for(config_dir: &Path, value: &str) -> Result<PathBuf, String> {
    let path = secret_path_for(config_dir);

    // 写入目标必须位于配置目录内（防止 options/ 被替换为指向外部的目录联接）。
    if let Some(parent) = path.parent() {
        let config_canon = std::fs::canonicalize(config_dir)
            .map_err(|e| format!("无法解析配置目录 {}: {e}", config_dir.display()))?;
        if parent.exists() {
            let parent_canon = std::fs::canonicalize(parent)
                .map_err(|e| format!("无法解析 secret 目录 {}: {e}", parent.display()))?;
            if !parent_canon.starts_with(&config_canon) {
                return Err(format!(
                    "secret 目录不在配置目录内，已拒绝写入: {}",
                    parent_canon.display()
                ));
            }
        }
    }

    let mut entries: Vec<(String, String)> = if path.exists() {
        let content = std::fs::read_to_string(&path)
            .map_err(|e| format!("读取 {} 失败: {e}", path.display()))?;
        let parsed = parse_secret_entries(&content);
        // fail-closed：必须把文件里的每一条 Entry 都解析出来。
        //
        // 只判「解析出 0 条」不够：文件里混入一条非自闭合的 `<Entry ...></Entry>`，
        // 解析片段就会吞掉后面若干条，结果非空但少了条目，重写后那些条目
        // （其他插件的凭据）就从 SecretStorage 里消失。所以按出现次数比对。
        let declared = content.matches("<Entry ").count();
        if parsed.len() != declared {
            return Err(format!(
                "{} 有 {declared} 条 Entry 但只解析出 {} 条，已拒绝写入以免覆盖其他插件凭据",
                path.display(),
                parsed.len()
            ));
        }
        parsed
    } else {
        Vec::new()
    };

    match entries.iter_mut().find(|(key, _)| key == EXT_SECRET_KEY) {
        Some(entry) => entry.1 = value.to_string(),
        None => entries.push((EXT_SECRET_KEY.to_string(), value.to_string())),
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
    }

    // 用受保护写：不落盘备份、Unix 下 0600。
    //
    // 这份文件里是**全部插件的明文凭据**，通用 write_string_atomic 会先 copy 出
    // `secret-storage.xml.bak`（永不删除）并以 umask 默认权限（通常 0644）建新文件，
    // 等于把其他插件的 token 复制一份常驻磁盘并放开读权限。
    let write_result = crate::modules::atomic_write::write_secret_string_atomic(
        &path,
        &serialize_secret_entries(&entries),
    );

    match write_result {
        Ok(()) => Ok(path),
        Err(error) => Err(format!("写入 {} 失败: {error}", path.display())),
    }
}

/// 扫描配置根，列出受支持产品的配置目录（存在即列出）。
/// 配置目录必须 canonicalize 后仍位于配置根之下（拒绝符号链接/junction 逃逸）。
pub fn list_targets() -> Vec<(PathBuf, String, bool)> {
    let Some(root) = jetbrains_config_root() else {
        return Vec::new();
    };
    #[cfg(target_os = "linux")]
    let plugin_root = dirs::data_dir().map(|d| d.join("JetBrains"));
    #[cfg(not(target_os = "linux"))]
    let plugin_root: Option<PathBuf> = None;

    list_targets_in(&root, plugin_root.as_deref())
}

fn list_targets_in(root: &Path, plugin_root: Option<&Path>) -> Vec<(PathBuf, String, bool)> {
    let Ok(root_canon) = std::fs::canonicalize(root) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&root_canon) else {
        return Vec::new();
    };
    let mut targets: Vec<(PathBuf, String, bool)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_dir() {
                return None;
            }
            let canon = std::fs::canonicalize(&path).ok()?;
            if !canon.starts_with(&root_canon) {
                // 符号链接/junction 指向配置根之外：跳过，不注入。
                return None;
            }
            let name = canon.file_name()?.to_string_lossy().into_owned();
            Some((canon, name))
        })
        .filter(|(_, name)| is_supported_config_dir_name(name))
        .map(|(path, name)| {
            let plugin_installed = plugin_dir(&path.join("plugins")).is_some()
                || plugin_root.is_some_and(|root| plugin_dir(&root.join(&name)).is_some());
            (path, name, plugin_installed)
        })
        .collect();
    targets.sort_by(|a, b| a.1.cmp(&b.1));
    targets
}

/// 扫描配置根，返回装了 CodeBuddy 插件的配置目录（供注入）。
pub fn list_plugin_installed_config_dirs() -> Vec<PathBuf> {
    list_targets()
        .into_iter()
        .filter(|(_, _, installed)| *installed)
        .map(|(path, _, _)| path)
        .collect()
}

/// 向所有装了插件的 JetBrains 配置目录注入账号登录态，返回写入的目录数。
pub fn inject_to_all_installed(account_id: &str) -> Result<(usize, Vec<String>), String> {
    let account = crate::modules::codebuddy_cn_account::load_account(account_id)
        .ok_or_else(|| format!("CodeBuddy CN account not found: {}", account_id))?;
    let dirs = list_plugin_installed_config_dirs();
    if dirs.is_empty() {
        return Err("未找到已安装 CodeBuddy 插件的 JetBrains IDE。请先在 IDEA / PyCharm 中安装 Tencent Cloud CodeBuddy 插件后重试。".to_string());
    }
    let mut written = Vec::new();
    for dir in &dirs {
        let existing = read_secret_for(dir)?;
        let payload = build_ext_session_json(&account, existing.as_deref());
        write_secret_for(dir, &payload)?;
        written.push(dir.to_string_lossy().to_string());
    }
    Ok((written.len(), written))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_plugins_in_the_separate_linux_data_root() {
        let root = temp_config_dir("split-roots");
        let config_root = root.join("config");
        let plugin_root = root.join("data");
        let product = "IntelliJIdea2026.2";
        let config = config_root.join(product);
        std::fs::create_dir_all(&config).unwrap();
        std::fs::create_dir_all(plugin_root.join(product).join("coding-copilot")).unwrap();

        let target = (config.canonicalize().unwrap(), product.to_string(), true);
        assert_eq!(
            list_targets_in(&config_root, Some(&plugin_root)),
            vec![target]
        );
        assert!(!list_targets_in(&config_root, None)[0].2);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn xml_round_trip_preserves_entities() {
        let raw = "a&b<c>d\"e'f\ng";
        let escaped = xml_escape_attr(raw);
        assert_eq!(escaped, "a&amp;b&lt;c&gt;d&quot;e&apos;f&#10;g");
        assert_eq!(xml_unescape_attr(&escaped), raw);
    }

    #[test]
    fn parse_and_serialize_round_trip() {
        let entries = vec![
            (
                "CodeBuddy-Product-Cache".to_string(),
                "1796135500346".to_string(),
            ),
            (
                EXT_SECRET_KEY.to_string(),
                "{\"token\":\"abc\"}".to_string(),
            ),
        ];
        let xml = serialize_secret_entries(&entries);
        assert!(xml.contains("<component name=\"SecretStorage\">"));
        assert!(xml.contains("<Scores>"));
        let parsed = parse_secret_entries(&xml);
        assert_eq!(parsed, entries);
    }

    #[test]
    fn is_supported_config_dir_name_matches_products() {
        assert!(is_supported_config_dir_name("IntelliJIdea2026.2"));
        assert!(is_supported_config_dir_name("PyCharm2026.1"));
        assert!(is_supported_config_dir_name("IdeaIC2026.3"));
        assert!(!is_supported_config_dir_name("IntelliJIdea2026.2-backup"));
        assert!(!is_supported_config_dir_name("OtherIDE2026.1"));
    }
    fn temp_config_dir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("cockpit-jetbrains-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("options")).expect("create options dir");
        dir
    }

    #[test]
    fn upsert_preserves_other_entries_and_removes_backup() {
        let config = temp_config_dir("upsert");
        let path = secret_path_for(&config);
        std::fs::write(
            &path,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<application>\n  <component name=\"SecretStorage\">\n    <Scores>\n      <Entry key=\"Other.Icon\" value=\"keep-me\" />\n      <Entry key=\"Tencent-Cloud.coding-copilot.new.accessToken\" value=\"old-session\" />\n      <Entry key=\"Another.Key\" value=\"also-keep\" />\n    </Scores>\n  </component>\n</application>\n",
        )
        .unwrap();

        write_secret_for(&config, "new-session").expect("写入应成功");

        // 其他条目必须保留
        let entries = parse_secret_entries(&std::fs::read_to_string(&path).unwrap());
        let keys: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys[0], "Other.Icon", "其他条目与顺序应保留");
        assert_eq!(keys[2], "Another.Key");
        assert_eq!(
            entries
                .iter()
                .find(|(k, _)| k == EXT_SECRET_KEY)
                .map(|(_, v)| v.as_str()),
            Some("new-session"),
            "目标 key 应原位替换"
        );
        assert_eq!(
            read_secret_for(&config).unwrap().as_deref(),
            Some("new-session")
        );

        // 成功后备份不应残留（避免明文 token 常驻磁盘）
        assert!(
            !path.with_extension("xml.cockpit-bak").exists(),
            "写入成功后不应留下明文备份"
        );

        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn refuses_to_overwrite_unparsable_non_empty_file() {
        let config = temp_config_dir("fail-closed");
        let path = secret_path_for(&config);
        // 非自闭合形态：手写解析器无法识别 → 必须 fail-closed，绝不能把整个文件覆盖掉
        let unparsable = "<application><component name=\"SecretStorage\"><Scores><Entry key=\"X.Y\" value=\"secret\"></Entry></Scores></component></application>";
        std::fs::write(&path, unparsable).unwrap();

        let result = write_secret_for(&config, "new-session");
        assert!(result.is_err(), "解析不可信时必须拒绝写入");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            unparsable,
            "原文件内容不得被清空"
        );

        let _ = std::fs::remove_dir_all(&config);
    }

    #[test]
    fn writes_new_file_when_absent() {
        let config = temp_config_dir("newfile");
        let path = secret_path_for(&config);
        assert!(!path.exists());
        write_secret_for(&config, "session").expect("应创建新文件");
        assert_eq!(
            read_secret_for(&config).unwrap().as_deref(),
            Some("session")
        );
        let _ = std::fs::remove_dir_all(&config);
    }
    #[test]
    fn refuses_write_when_an_entry_is_not_self_closing() {
        // 回归锁：文件里混入一条非自闭合 <Entry>，解析片段会吞掉后面若干条，
        // 结果非空但缺条目。只判 is_empty 的 fail-closed 拦不住，会把被吞掉的
        // 条目（其他插件的凭据）从 SecretStorage 里删掉。
        let config = temp_config_dir("partial-parse");
        let path = secret_path_for(&config);
        std::fs::write(
            &path,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<application>\n  <component name=\"SecretStorage\">\n    <Scores>\n      <Entry key=\"First.Key\" value=\"a\"></Entry>\n      <Entry key=\"Other.Plugin\" value=\"must-survive\" />\n    </Scores>\n  </component>\n</application>\n",
        )
        .unwrap();

        let result = write_secret_for(&config, "new-session");
        assert!(result.is_err(), "解析不完整时必须拒绝写入");
        let message = result.unwrap_err();
        assert!(
            message.contains("Entry"),
            "错误信息应指出 Entry 数量不符: {message}"
        );

        // 原文件一个字节都不该动。
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(after.contains("must-survive"), "原文件被改动了");
    }

    #[test]
    fn attribute_lookup_requires_a_word_boundary() {
        // 属性名前必须是空白，否则 somekey="decoy" 会被当成 key="decoy"。
        let fragment = "<Entry somekey=\"decoy\" key=\"Real.Key\" value=\"v\" />";
        assert_eq!(entry_attr(fragment, "key").as_deref(), Some("Real.Key"));
    }
}
