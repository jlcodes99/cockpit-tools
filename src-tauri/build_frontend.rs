//! A production desktop build must embed the local UI, not navigate to a URL.
use std::path::{Path, PathBuf};
use tauri_utils::config::{Config, FrontendDist};

pub fn effective_config(
    root: &Path,
    target: tauri_utils::platform::Target,
    override_json: Option<&str>,
) -> Result<Config, String> {
    // Match tauri-build's platform config and TAURI_CONFIG merge exactly.
    let (mut config, paths) = tauri_utils::config::parse::read_from(target, root)
        .map_err(|error| format!("Cannot read Tauri config: {error}"))?;
    for path in paths {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    if let Some(override_json) = override_json {
        let patch = serde_json::from_str(override_json)
            .map_err(|error| format!("Invalid TAURI_CONFIG: {error}"))?;
        json_patch::merge(&mut config, &patch);
    }
    serde_json::from_value(config).map_err(|error| format!("Invalid Tauri config: {error}"))
}

pub fn validate(config: &Config, root: &Path) -> Result<Vec<PathBuf>, String> {
    let relative = match config.build.frontend_dist.as_ref() {
        Some(FrontendDist::Directory(path)) if !path.is_absolute() => path,
        _ => return Err("Production frontendDist must be a relative directory (for example ../dist). A Windows absolute path is parsed as a URL and embeds no UI.".into()),
    };
    let dist = root.join(relative).canonicalize()
        .map_err(|error| format!("Frontend directory is missing: {error}"))?;
    if !dist.is_dir() { return Err("Frontend output is not a directory".into()); }
    let index = dist.join("index.html");
    let html = std::fs::read_to_string(&index)
        .map_err(|error| format!("Frontend index.html is missing or unreadable: {error}"))?;
    if html.contains("/@vite/client") || html.contains("/src/main.") {
        return Err("Frontend index.html is a development entry; run the production frontend build".into());
    }
    // Vite emits quoted local asset URLs in index.html. Validate every such
    // reference, including modulepreload chunks, rather than accepting an empty
    // assets directory or merely finding a build-success log message.
    let mut files = vec![index];
    let mut js = false;
    let mut css = false;
    for reference in html.split(['\"', '\'']).filter_map(|part| {
        part.strip_prefix("./assets/")
            .or_else(|| part.strip_prefix("/assets/"))
            .or_else(|| part.strip_prefix("assets/"))
    }) {
        let path = dist.join("assets").join(reference);
        let canonical = path.canonicalize()
            .map_err(|error| format!("Referenced frontend asset is missing: {}: {error}", path.display()))?;
        if !canonical.starts_with(&dist) || !canonical.is_file() {
            return Err("Frontend asset must be a file inside the frontend directory".into());
        }
        if std::fs::metadata(&canonical).map_err(|error| error.to_string())?.len() == 0 {
            return Err(format!("Frontend asset is empty: {}", canonical.display()));
        }
        js |= canonical.extension().is_some_and(|extension| extension == "js");
        css |= canonical.extension().is_some_and(|extension| extension == "css");
        files.push(canonical);
    }
    if !html.contains("<script") || !js || !css {
        return Err("Frontend index.html must reference nonempty production JavaScript and CSS assets".into());
    }
    Ok(files)
}

pub fn verify_production_frontend(target: &str) {
    println!("cargo:rerun-if-changed=build_frontend.rs");
    println!("cargo:rerun-if-env-changed=TAURI_CONFIG");
    // Unit tests and tauri dev do not embed the frontend. The embedding mode is
    // Tauri's own dependency metadata, not the optimization/profile name.
    if tauri_build::is_dev() { return; }
    let root = std::env::current_dir().expect("build directory is required");
    let config = effective_config(&root, tauri_utils::platform::Target::from_triple(target),
        std::env::var("TAURI_CONFIG").ok().as_deref())
        .unwrap_or_else(|error| panic!("Frontend packaging guard: {error}"));
    let files = validate(&config, &root)
        .unwrap_or_else(|error| panic!("Frontend packaging guard: {error}"));
    for file in &files { println!("cargo:rerun-if-changed={}", file.display()); }
    println!("cargo:warning=Frontend packaging guard verified {} local entry/assets", files.len());
}
