use std::{env, fs, path::PathBuf};
fn extract(source: &str, name: &str) -> String {
    let start = source
        .find(&format!("pub(super) fn {name}("))
        .expect("real live function exists");
    let end = start
        + source[start..]
            .find("\n}")
            .expect("top-level function ending")
        + 2;
    source[start..end].to_owned()
}
fn main() {
    let path_buf = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .join("../../src-tauri/src/modules/t3code_provider_live.rs")
        .canonicalize()
        .expect("production live source");
    let path = path_buf.to_str().unwrap();
    println!("cargo:rerun-if-changed={path}");
    let source = fs::read_to_string(path).expect("read static production source only");
    let start = source
        .find("const GENERATION_ENV: &str =")
        .expect("generation key");
    let end = start + source[start..].find(';').unwrap() + 1;
    let code = format!(
        "{}\n{}\n{}\n{}\n",
        &source[start..end],
        extract(&source, "with_generation"),
        extract(&source, "has_generation"),
        extract(&source, "acknowledges_generation")
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("real_live_generation.rs"), code)
        .expect("write generated harness-only source");
}
