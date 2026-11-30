# Restore the compact cooldown parity-test name

Approved scope (2026-11-30): submit a separate PR for the Codex protocol-parity verification failure observed after the frontend harness fixes. Base this branch directly on official main; do not include PR #3391 or #3392 changes.

## Diagnosis

The frozen parity coverage manifest maps audit item 18 to `parity22_runtime_compact_cooldown_matches_default_go_conductor`, but its Rust test is currently named `compact_transient_retries_preserve_go_account_cooldown_policy`. The verifier requires both a matching declaration and execution through the `parity22_` Cargo filter. The mismatch is independently reproducible on unmodified main. A complete manifest inventory found exactly this one missing name among 22 audit items and 23 unique tests.

## Approved minimal fix

Rename only the existing Rust test to the manifest's expected name. Keep the function body, fixture data, assertions, production code, coverage manifest, verifier, and CI workflow unchanged. Changing the manifest to the old name would also conflict with its enforced `parity22_` naming convention and would not make the existing filtered execution cover it.

## Plan and validation

1. Reproduce the missing-test error before the rename and audit all manifest entries afterward.
2. Precompile the existing native test target separately if necessary so the verifier's 15-minute subprocess timeout is not consumed by a cold monolithic Tauri build.
3. Run the real `scripts/check_codex_protocol_parity.cjs` entry against actual Rust tests, with frozen fixtures and a single test thread; do not stub Cargo or report static checks as runtime validation.
4. Independently review the complete diff and publish a dedicated PR with exact results. The separate frontend baseline failures still require PR #3392; do not merge those fixes into this branch merely to bypass them.
