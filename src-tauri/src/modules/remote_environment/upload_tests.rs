use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn run(dir: &Path, inject: &str) -> Output {
    let files = ["existing auth", "new", "config"].map(|name| RemoteFileUpload {
        path: dir.join(name).to_string_lossy().into_owned(),
        content: format!("updated {name}"),
        mode: 0o600,
    });
    let (script, _) = build_upload_script(&files);
    std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(format!("{inject}\n{script}"))
        .output()
        .unwrap()
}

fn profile() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("existing auth"), "initial").unwrap();
    dir
}

fn assert_restored(dir: &Path) {
    assert_eq!(
        fs::read_to_string(dir.join("existing auth")).unwrap(),
        "initial"
    );
    assert!(!dir.join("new").exists());
    assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
}

#[test]
fn failed_preparation_leaves_credentials_untouched() {
    let dir = profile();
    fs::create_dir(dir.path().join("config")).unwrap();
    assert!(!run(dir.path(), "").status.success());
    assert_restored(dir.path());
}

#[test]
fn failed_commit_restores_original_and_removes_new_file() {
    let dir = profile();
    fs::write(dir.path().join("config"), "unchanged").unwrap();
    let failure = r#"mv() {
      case "$3" in */new) [ "$4" != "$blocked" ] || return 42 ;; esac
      command mv "$@"
    }"#;
    let script = format!("blocked='{}/config'\n{failure}", dir.path().display());
    let output = run(dir.path(), &script);
    assert_eq!(output.status.code(), Some(42));
    assert!(String::from_utf8_lossy(&output.stdout).contains("VERIFIED\t1\t"));
    assert_restored(dir.path());
    assert_eq!(
        fs::read_to_string(dir.path().join("config")).unwrap(),
        "unchanged"
    );
}

#[test]
fn successful_batch_verifies_every_file_and_cleans_staging() {
    let dir = profile();
    let output = run(dir.path(), "");
    assert!(output.status.success(), "{:?}", output.stderr);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 3);
    for (index, name) in ["existing auth", "new", "config"].iter().enumerate() {
        let path = dir.path().join(name);
        let data = fs::read_to_string(&path).unwrap();
        assert_eq!(data, format!("updated {name}"));
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let hash = sha256_hex(data.as_bytes());
        assert!(
            String::from_utf8_lossy(&output.stdout).contains(&format!("VERIFIED\t{index}\t{hash}"))
        );
    }
}
