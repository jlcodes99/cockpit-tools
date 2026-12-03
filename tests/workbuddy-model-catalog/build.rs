use std::{env, fs, path::PathBuf};

fn extract<'a>(content: &'a str, start_anchor: &str, end_anchor: &str) -> &'a str {
    assert_eq!(
        content.matches(start_anchor).count(),
        1,
        "unique start anchor: {start_anchor}"
    );
    let rest = &content[content.find(start_anchor).expect("start anchor")..];
    let end = rest
        .find(end_anchor)
        .unwrap_or_else(|| panic!("end anchor: {end_anchor}"));
    let region = rest[..end].trim_end();
    assert!(
        region.ends_with('}') || region.ends_with(';'),
        "complete extracted region"
    );
    region
}

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
    let source = manifest.join("../../src-tauri/src/modules/workbuddy_oauth.rs");
    println!("cargo:rerun-if-changed={}", source.display());
    let content = fs::read_to_string(&source).expect("read production WorkBuddy OAuth source");
    let start_anchor = "pub(super) fn billing_headers(";
    let end_anchor = "\nasync fn post_user_resource(";
    assert_eq!(
        content.matches(start_anchor).count(),
        1,
        "unique billing_headers start anchor"
    );
    let start = content
        .find(start_anchor)
        .expect("billing_headers start anchor");
    let rest = &content[start..];
    let end = rest.find(end_anchor).expect("billing_headers end anchor");
    let function = rest[..end].trim_end();
    assert!(
        function.ends_with('}'),
        "billing_headers must be a complete function"
    );
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    fs::write(
        output.join("billing_headers.rs"),
        format!("// Extracted verbatim from production workbuddy_oauth.rs.\n{function}\n"),
    )
    .expect("write extracted production header function");

    let provider = manifest.join("../../src-tauri/src/modules/codex_account_workbuddy_provider.rs");
    println!("cargo:rerun-if-changed={}", provider.display());
    let source = fs::read_to_string(provider).expect("read production WorkBuddy provider");
    let constants = extract(
        &source,
        "pub(crate) const WORKBUDDY_ACP_PROVIDER_KIND:",
        "\npub(crate) const WORKBUDDY_CLIENT_UNSUPPORTED:",
    );
    let references = extract(
        &source,
        "pub(crate) fn is_workbuddy_upstream_provider(",
        "\npub(crate) fn build_workbuddy_provider_account_id(",
    );
    let defaults = extract(
        &source,
        "pub(crate) fn workbuddy_provider_model_catalog(",
        "\npub(crate) fn upsert_workbuddy_provider_account(",
    );
    let commits = extract(
        &source,
        "pub(crate) fn workbuddy_model_catalog_scope(",
        "\n#[cfg(test)]\nmod workbuddy_provider_tests",
    );
    fs::write(output.join("provider_catalog.rs"), format!(
        "// Extracted verbatim from production codex_account_workbuddy_provider.rs.\n{constants}\n{references}\n{defaults}\n{commits}\n"
    )).expect("write extracted provider catalog functions");
    let native =
        manifest.join("../../src-tauri/src/modules/codex_local_access_native_workbuddy.rs");
    println!("cargo:rerun-if-changed={}", native.display());
    let native_source = fs::read_to_string(native).expect("read WorkBuddy native projection");
    let validate = extract(
        &native_source,
        "pub(super) fn validate_reference(",
        "\npub(super) fn route(",
    );
    let projection = extract(
        &native_source,
        "pub(super) fn managed_catalog_account_ids(",
        "\npub(super) fn credential_headers(",
    );
    fs::write(
        output.join("native_projection.rs"),
        format!("{validate}\n{projection}\n"),
    )
    .expect("write extracted native projection");
    let gateway =
        manifest.join("../../src-tauri/src/modules/codex_local_access_provider_gateway.rs");
    println!("cargo:rerun-if-changed={}", gateway.display());
    let gateway_source = fs::read_to_string(gateway).expect("read gateway key identity");
    let key_id = extract(
        &gateway_source,
        "fn provider_gateway_api_key_id(",
        "\nfn provider_gateway_allows_unlisted_model(",
    );
    fs::write(output.join("gateway_key_id.rs"), key_id).expect("write gateway key identity");
}
