# WorkBuddy model catalog isolated Rust harness

## Run from the repository root

```bash
CARGO_TARGET_DIR=target/workbuddy-model-catalog \
  cargo test --manifest-path tests/workbuddy-model-catalog/Cargo.toml --offline --locked
```

Validated on 2026-12-03: **31 passed, 0 failed, 0 ignored**, plus successful library compilation and doc-tests. These comprise fourteen real probe/ACP/cloud-fetch tests, ten production catalog/save/scope tests, five async refresh tests with mocked fetch, and two production snapshot projection tests.

This is an independent Cargo workspace, not a dependency on the GUI/Tauri crate. `--offline` prevents dependency downloads; dependencies must already be cached. The separate target directory avoids competing with the application's build. No GUI or installed application is started.

## Real production coverage

- `lib.rs` uses `#[path]` to compile the real `src-tauri/src/modules/workbuddy_model_probe.rs`, whose own paths include the real ACP implementation, ACP unit tests, and model-probe/catalog tests.
- `build.rs` extracts the complete production `billing_headers` function verbatim from `workbuddy_oauth.rs` using unique explicit start/end anchors. It writes only Cargo's `OUT_DIR`, never production source. Missing/changed anchors fail the build instead of silently falling back to handwritten behavior.
- WorkBuddy and CodeBuddy model DTOs are the real production model files, included by path; the synthetic Codex/collection host DTOs are described below.
- Tests use real reqwest clients and Axum loopback fixture servers on disposable ephemeral ports. They check personal/enterprise scope and encoding, real billing auth/context headers, response validation and business errors, ID normalization, stable first-default ordering, ACP model selection, prompt handling, and cleanup behavior.

- `catalog_host.rs` includes production provider-kind/reference helpers, catalog defaults, scope/default/stale-projection functions, CAS predicate and `save_workbuddy_provider_model_catalog` from a build-time anchored verbatim extraction. Business upsert code and the application's full provider test module are deliberately excluded.
- `refresh_host.rs` compiles the real `codex_workbuddy_models.rs` by path, including both `refresh_account` and `refresh_all`. Its sibling cloud-fetch function is the only substituted refresh-transport boundary; queued synthetic outcomes and a during-fetch mutation hook make failure/concurrent-change cases deterministic without a live upstream.
- Provider tests exercise the real save function, verifying model/scope/default-only commits, preservation of newer unrelated account fields, repeat refresh compatibility, expected-catalog CAS rejection, deletion/relink/credential/enterprise checks, read-only stale-cache hiding, source-scope hashing and request-scope pinning.

- `projection_host.rs` executes extracted production managed-key detection, key identity, reference validation and catalog projection against minimal synthetic collection DTOs. It checks repeated additions/removals, empty-cache projection, grant/key/port preservation, and no widening of mixed, dedicated, unmanaged or mismatched provider scopes.

## Boundary and safety

The original 14 probe/ACP tests retain real network fetch/parser/header behavior through loopback fixtures. For the additional save/refresh tests, `catalog_host.rs` supplies an in-memory account/source store with explicit save-failure injection; it does not call production disk storage, encryption, deferred rewrites or index maintenance. The WorkBuddy and CodeBuddy account DTOs remain real. The Codex DTO is a deliberately minimal synthetic shape containing the fields referenced by the extracted functions plus unrelated metadata used to detect accidental overwrite; its `is_api_key_auth` classification is a fixture boolean. An inert `provider_account_index::Revision` satisfies serde-skipped index bookkeeping fields. Async refresh tests mock `fetch_cloud_models`, while the original probe tests independently execute the real cloud fetch/parser and real extracted billing headers.

No account store, keychain, configuration, user token, OAuth login/refresh, real upstream model endpoint, browser, GUI runtime, or R2 process is read or started. All credentials are synthetic. Actual test traffic targets loopback, with proxy-disabled test clients. Do not invoke public live cloud/model-probe entry points.

Passing this harness does not establish full application compilation, GUI refresh integration, real disk/tombstone transaction behavior or cross-process atomicity, account-load integration of stale-cache hiding, end-to-end gateway `/models`/request integration, real WorkBuddy entitlement, or live upstream acceptance.

## Formatting

Do not run ordinary `cargo fmt`: rustfmt follows `#[path]` into production children. Format only harness-owned sources:

```bash
rustfmt --edition 2021 --config skip_children=true \
  tests/workbuddy-model-catalog/lib.rs tests/workbuddy-model-catalog/build.rs
```
