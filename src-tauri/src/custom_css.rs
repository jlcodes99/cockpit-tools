use std::{fs, io::Read, path::Path};
use tauri::webview::{PageLoadEvent, PageLoadPayload};

const MAX_BYTES: u64 = 256 * 1024;

fn read_css(path: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let mut css = String::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_string(&mut css)
        .ok()?;
    if css.len() > MAX_BYTES as usize || css.trim().is_empty() {
        return None;
    }
    // Reject common external resource syntax, including escaped identifiers.
    // This is a guardrail for user-authored styles, not a sandbox for third-party CSS.
    let lower = css.to_ascii_lowercase();
    if ["\\", "@import", "url(", "image-set(", "image(", "src("]
        .iter()
        .any(|token| lower.contains(token))
    {
        return None;
    }
    Some(css)
}

fn is_main_page(label: &str, url: &tauri::Url) -> bool {
    label == "main"
        && url.port().is_none()
        && matches!(
            (url.scheme(), url.host_str()),
            ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
        )
}

pub(super) fn apply(view: &tauri::Webview, page: &PageLoadPayload<'_>) {
    if !matches!(page.event(), PageLoadEvent::Finished) || !is_main_page(view.label(), page.url()) {
        return;
    }
    let Ok(dir) = crate::modules::account::resolve_data_dir() else {
        return;
    };
    let Some(css) = read_css(&dir.join("custom.css")) else {
        return;
    };
    // Encode the complete stylesheet as one JS string and never parse it as HTML.
    let css = serde_json::Value::String(css);
    if let Err(err) = view.eval(format!(
        r#"(() => {{
        const id = 'cockpit-custom-css';
        const style = document.getElementById(id) || document.createElement('style');
        style.id = id;
        style.textContent = {css};
        document.head.appendChild(style);
    }})()"#
    )) {
        tracing::warn!("Could not apply custom.css: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_main_window_loads_styles() {
        for url in [
            "tauri://localhost/",
            "http://tauri.localhost/",
            "https://tauri.localhost/index.html",
        ] {
            let url = tauri::Url::parse(url).unwrap();
            assert!(is_main_page("main", &url));
            assert!(!is_main_page("floating-card", &url));
        }
        for url in [
            "https://example.org/",
            "http://localhost:1420/",
            "https://tauri.localhost:8443/",
        ] {
            assert!(!is_main_page("main", &tauri::Url::parse(url).unwrap()));
        }
    }

    #[test]
    fn reads_current_file_without_creating_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("custom.css");
        assert!(read_css(&path).is_none());
        assert!(!path.exists());
        for css in ["body { margin: 0 }", "/* 间距 */\n:root { --gap: 8px }"] {
            fs::write(&path, css).unwrap();
            assert_eq!(read_css(&path).as_deref(), Some(css));
        }
        fs::remove_file(&path).unwrap();
        assert!(read_css(&path).is_none());
    }

    #[test]
    fn ignores_unsupported_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("custom.css");
        assert!(read_css(dir.path()).is_none());
        for css in [
            "  ",
            "@IMPORT 'x';",
            "a{background:Url(x)}",
            "a{background:image-set('x' 1x)}",
            r"a{background:u\72l(x)}",
        ] {
            fs::write(&path, css).unwrap();
            assert!(read_css(&path).is_none());
        }
        fs::write(&path, [0xff]).unwrap();
        assert!(read_css(&path).is_none());
        fs::write(&path, "a".repeat(MAX_BYTES as usize + 1)).unwrap();
        assert!(read_css(&path).is_none());
        #[cfg(unix)]
        {
            let link = dir.path().join("link.css");
            fs::write(&path, "body {}").unwrap();
            std::os::unix::fs::symlink(&path, &link).unwrap();
            assert!(read_css(&link).is_none());
        }
    }
}
