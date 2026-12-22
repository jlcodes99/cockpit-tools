use crate::models::remote_environment::SshConfigHostEntry;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn strip_comment(line: &str) -> &str {
    let mut in_quotes = false;
    for (idx, ch) in line.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn split_key_value(line: &str) -> Option<(String, String)> {
    let trimmed = strip_comment(line).trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut chars = trimmed.char_indices();
    let mut split_at = None;
    while let Some((idx, ch)) = chars.next() {
        if ch.is_whitespace() || ch == '=' {
            split_at = Some(idx);
            break;
        }
    }
    let idx = split_at?;
    let key = trimmed[..idx].trim().to_ascii_lowercase();
    let rest = trimmed[idx..].trim_start_matches(|c: char| c.is_whitespace() || c == '=');
    let value = rest.trim().trim_matches('"').to_string();
    if key.is_empty() || value.is_empty() {
        return None;
    }
    Some((key, value))
}

fn is_concrete_alias(pattern: &str) -> bool {
    !pattern.is_empty()
        && !pattern.starts_with('!')
        && !pattern.starts_with('-')
        && !pattern.contains('*')
        && !pattern.contains('?')
}

#[derive(Default)]
struct PendingHostBlock {
    aliases: Vec<String>,
    hostname: Option<String>,
    user: Option<String>,
    port: Option<u16>,
    identity_file: Option<String>,
    proxy_jump: Option<String>,
}

impl PendingHostBlock {
    fn flush(
        &mut self,
        config_file: &str,
        seen: &mut BTreeSet<String>,
        out: &mut Vec<SshConfigHostEntry>,
    ) {
        for alias in self.aliases.drain(..) {
            if !is_concrete_alias(&alias) || !seen.insert(alias.clone()) {
                continue;
            }
            out.push(SshConfigHostEntry {
                alias,
                hostname: self.hostname.clone(),
                user: self.user.clone(),
                port: self.port,
                identity_file: self.identity_file.clone(),
                proxy_jump: self.proxy_jump.clone(),
                config_file: config_file.to_string(),
            });
        }
        self.hostname = None;
        self.user = None;
        self.port = None;
        self.identity_file = None;
        self.proxy_jump = None;
    }
}

pub(crate) fn parse_ssh_config_str(content: &str, config_file: &str) -> Vec<SshConfigHostEntry> {
    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();
    let mut current = PendingHostBlock::default();
    let mut in_match_block = false;

    for line in content.lines() {
        let Some((key, value)) = split_key_value(line) else {
            continue;
        };
        match key.as_str() {
            "host" => {
                current.flush(config_file, &mut seen, &mut entries);
                in_match_block = false;
                current.aliases = value
                    .split_whitespace()
                    .map(|part| part.trim_matches('"').to_string())
                    .filter(|part| !part.is_empty())
                    .collect();
            }
            "match" => {
                current.flush(config_file, &mut seen, &mut entries);
                in_match_block = true;
            }
            _ if in_match_block || current.aliases.is_empty() => {}
            "hostname" => {
                if current.hostname.is_none() {
                    current.hostname = Some(value);
                }
            }
            "user" => {
                if current.user.is_none() {
                    current.user = Some(value);
                }
            }
            "port" => {
                if current.port.is_none() {
                    current.port = value.parse::<u16>().ok().filter(|p| *p > 0);
                }
            }
            "identityfile" => {
                if current.identity_file.is_none() {
                    current.identity_file = Some(value);
                }
            }
            "proxyjump" => {
                if current.proxy_jump.is_none() {
                    current.proxy_jump = Some(value);
                }
            }
            _ => {}
        }
    }
    current.flush(config_file, &mut seen, &mut entries);
    entries
}

pub(crate) fn default_ssh_config_path() -> Option<PathBuf> {
    dirs::home_dir().map(|home| home.join(".ssh").join("config"))
}

pub(crate) fn list_ssh_config_hosts(
    custom_path: Option<&Path>,
) -> Result<Vec<SshConfigHostEntry>, String> {
    let path = match custom_path {
        Some(p) => p.to_path_buf(),
        None => match default_ssh_config_path() {
            Some(p) => p,
            None => return Ok(Vec::new()),
        },
    };
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content = fs::read_to_string(&path)
        .map_err(|e| format!("Failed to read SSH config {}: {e}", path.display()))?;
    Ok(parse_ssh_config_str(&content, &path.to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_concrete_hosts_and_skips_wildcards_and_match_blocks() {
        let sample = r#"
# Global defaults
Host *
    ServerAliveInterval 60

Host gpu-1 gpu-backup
    HostName 10.0.0.12
    User ubuntu
    Port 2222
    IdentityFile ~/.ssh/id_ed25519
    ProxyJump bastion

Match host *.internal
    User internal-user

Host prod-box
    HostName=prod.example.com
    User=deploy # inline comment
"#;
        let hosts = parse_ssh_config_str(sample, "~/.ssh/config");
        assert_eq!(hosts.len(), 3);
        assert_eq!(hosts[0].alias, "gpu-1");
        assert_eq!(hosts[0].hostname.as_deref(), Some("10.0.0.12"));
        assert_eq!(hosts[0].user.as_deref(), Some("ubuntu"));
        assert_eq!(hosts[0].port, Some(2222));
        assert_eq!(hosts[0].identity_file.as_deref(), Some("~/.ssh/id_ed25519"));
        assert_eq!(hosts[0].proxy_jump.as_deref(), Some("bastion"));

        assert_eq!(hosts[1].alias, "gpu-backup");
        assert_eq!(hosts[2].alias, "prod-box");
        assert_eq!(hosts[2].hostname.as_deref(), Some("prod.example.com"));
        assert_eq!(hosts[2].user.as_deref(), Some("deploy"));
    }
}
