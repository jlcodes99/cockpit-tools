# Cockpit Tools v1.6.5 enhanced build

## Baseline

- Upstream repository: https://github.com/jlcodes99/cockpit-tools
- Upstream release: v1.6.5
- Upstream commit: 9b732afbf5656bda0f83c40113b393d16033667f
- Local branch: codex/429-recoverable-cooling-165

This change is based directly on v1.6.5. All v1.6.5 features remain included. The official 1.6.5 changes relevant to Codex include quota-aware wakeup skipping, remote context compaction V2 for compatible OAuth-only keys, image account-pool isolation, explicit oversized audio/input errors, quota countdown fixes, and Windows startup/update stability fixes.

## Added fix

The upstream 1.6.5 routing path still treated a long account cooldown as an immediate terminal 429/503 once the configured retry interval was exceeded. That stopped long-running chats even when the account had a known future reset and another account could become available.

This branch adds a bounded recoverable cooldown window of up to five minutes for account-cooling, no-available-account, and usage-limit-reached states. Text and image routes use the same bound. The scheduler continues to keep accounts in temporary cooldown, does not delete them or remove the API service, waits within the explicit bound, then reselects an account and resumes from the safe retry point. Unknown-result requests are not replayed. Ordinary 502/503/504 recovery keeps its existing policy.

## Modified files

- `src-tauri/src/modules/codex_native_api/contract.rs`
- `src-tauri/src/modules/codex_native_api/retry.rs`
- `src-tauri/src/modules/codex_native_api/cooldown_retry_tests.rs`
- `src-tauri/src/modules/codex_local_access_native_routes.rs`
- `src-tauri/src/modules/codex_local_access_native_images.rs`

## Verification

- `npm ci --no-audit --no-fund` passed.
- `npm run build` passed. Vite generated the frontend bundle.
- `npm run tauri build` produced the Windows x64 MSI and NSIS packages.
- Built executable size: 192.47 MiB.
- Embedded frontend checks passed for `assets/index-`, `CodexAccountsPage`, and `i18n-core`.
- Installed executable reports version 1.6.5 and the local API process listens on 127.0.0.1:55175 and 127.0.0.1:19528.

The Tauri command returned non-zero only because this checkout has a public updater key but no private signing key (`TAURI_SIGNING_PRIVATE_KEY`). The MSI and NSIS artifacts were produced successfully. The unit-test command was run separately. If the Windows test runner reports `STATUS_ENTRYPOINT_NOT_FOUND`, that is a local Windows runtime/test-executor issue after compilation, not a Rust compile error.

No cross-platform build, author-side CI, or release acceptance was performed. Those remain the maintainer's responsibility.
