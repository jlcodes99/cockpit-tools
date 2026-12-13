//! Explicit online discovery. No startup request, auth injection, or execution of
//! repository code. The same checked ZIP extraction is used by both import paths.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    path::{Component, Path},
    time::Duration,
};
use tokio::io::AsyncWriteExt;

use super::skills_manager::{self, SkillsSnapshot};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSkill {
    name: String,
    source: String,
    #[serde(default)]
    folder: Option<String>,
}

fn valid_repo(name: &str) -> bool {
    let mut parts = name.split('/');
    let mut part = || {
        parts.next().is_some_and(|s| {
            !matches!(s, "" | "." | "..")
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
    };
    part() && part() && parts.next().is_none()
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("Cockpit-Tools/Skills")
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(35))
        .build()
        .map_err(|e| e.to_string())
}

async fn read_json(req: reqwest::RequestBuilder) -> Result<Value, String> {
    let mut res = req
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.without_url().to_string())?;
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|e| e.without_url().to_string())? {
        if bytes.len() + chunk.len() > 12 * 1024 * 1024 {
            return Err("GitHub / skills.sh: JSON > 12 MiB".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    tauri::async_runtime::spawn_blocking(move || {
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

fn catalog_entries(repo: &str, doc: &Value) -> Result<Vec<RemoteSkill>, String> {
    if doc["truncated"] == true {
        return Err(format!("{repo}: GitHub tree truncated"));
    }
    let tree = doc["tree"].as_array().ok_or("GitHub: tree")?;
    let mut out = Vec::new();
    for entry in tree {
        if entry["type"] != "blob" {
            continue;
        }
        let Some(path) = entry["path"].as_str() else {
            continue;
        };
        let path = Path::new(path);
        if !path.file_name().is_some_and(|v| v == "SKILL.md") {
            continue;
        }
        let folder = path.parent().ok_or("SKILL.md")?;
        if folder
            .components()
            .any(|p| !matches!(p, Component::Normal(_)))
        {
            continue;
        }
        let name = folder
            .file_name()
            .and_then(|s| s.to_str())
            .or_else(|| repo.split('/').next_back())
            .ok_or("SKILL.md")?;
        out.push(RemoteSkill {
            name: name.to_owned(),
            source: repo.to_owned(),
            folder: Some(folder.to_string_lossy().to_string()),
        });
    }
    Ok(out)
}

pub async fn search(query: String, repo: bool) -> Result<Vec<RemoteSkill>, String> {
    let q = query.trim();
    let http = client()?;
    if repo {
        if !valid_repo(q) {
            return Err("GitHub: owner/repository".into());
        }
        let doc = read_json(http.get(format!(
            "https://api.github.com/repos/{q}/git/trees/HEAD?recursive=1"
        )))
        .await?;
        let repo = q.to_owned();
        return tauri::async_runtime::spawn_blocking(move || catalog_entries(&repo, &doc))
            .await
            .map_err(|e| e.to_string())?;
    }
    let doc = read_json(
        http.get("https://skills.sh/api/search")
            .query(&[("q", q), ("limit", "40")]),
    )
    .await?;
    let skills = doc["skills"].as_array().ok_or("skills.sh: skills")?;
    Ok(skills
        .iter()
        .filter_map(|s| {
            let source = s["source"].as_str()?;
            let name = s["skillId"].as_str().or_else(|| s["name"].as_str())?;
            valid_repo(source).then(|| RemoteSkill {
                name: name.to_owned(),
                source: source.to_owned(),
                folder: None,
            })
        })
        .collect())
}

pub async fn install(skill: RemoteSkill) -> Result<SkillsSnapshot, String> {
    let repo = &skill.source;
    if !valid_repo(repo) {
        return Err("GitHub: owner/repository".into());
    }
    let folder = match skill.folder {
        Some(path) => path,
        None => {
            let matches: Vec<_> = search(repo.clone(), true)
                .await?
                .into_iter()
                .filter(|s| s.name == skill.name)
                .collect();
            let [item] = matches.as_slice() else {
                return Err(format!(
                    "{repo} / {}: {} × SKILL.md",
                    skill.name,
                    matches.len()
                ));
            };
            item.folder.clone().ok_or("SKILL.md")?
        }
    };
    let dir = Path::new(&folder);
    if dir.components().any(|p| !matches!(p, Component::Normal(_)))
        || folder.contains('\\')
        || folder.contains(':')
    {
        return Err("SKILL.md: invalid path".into());
    }
    let mut response = client()?
        .get(format!("https://codeload.github.com/{repo}/zip/HEAD"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let temp = tauri::async_runtime::spawn_blocking(tempfile::tempdir)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    let zip = temp.path().join("repo.zip");
    let mut file = tokio::fs::File::create(&zip)
        .await
        .map_err(|e| e.to_string())?;
    let mut total = 0;
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        total += chunk.len();
        if total > 128 * 1024 * 1024 {
            return Err("GitHub: ZIP > 128 MiB".into());
        }
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);
    tauri::async_runtime::spawn_blocking(move || {
        let stage = temp.path().join("skill");
        let (_, root) =
            skills_manager::extract_selected_zip(&zip, &stage, Some((&folder, &skill.name)))?;
        skills_manager::import_skill_directory(&root)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repo_and_entry_paths_are_not_urls() {
        for name in [
            "/owner/repo",
            "owner/..",
            "https://example.org",
            "owner/a?b",
            "a/b/c",
        ] {
            assert!(!valid_repo(name));
        }
        assert!(valid_repo("sample-user/skills.repo"));
        let doc = serde_json::json!({"tree":[
            {"type":"blob","path":"skills/a/SKILL.md"},
            {"type":"blob","path":"../x/SKILL.md"},
            {"type":"tree","path":"b/SKILL.md"},
            {"type":"blob","path":"skills/a/other.txt"}
        ]});
        let items = catalog_entries("sample-user/skills.repo", &doc).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "a");
        assert!(catalog_entries("a/b", &serde_json::json!({"truncated":true,"tree":[]})).is_err());
    }
}
