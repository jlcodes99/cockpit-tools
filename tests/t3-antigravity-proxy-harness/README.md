# Isolated T3 Antigravity proxy integration harness

## Run

```bash
cargo test --offline --locked --lib --target-dir target
```

This standalone Cargo workspace uses cached `serde`, `serde_json` (with `arbitrary_precision`, matching the app), and `tokio` only. Its target directory and lockfile are independent of the application/native build and the earlier diagnostics harness. Production source references are repository-relative: the dedicated `src/parent.rs` avoids inline-module virtual-path ambiguity. The lockfile is retained for offline reproduction.

## Production code exercised

- Direct `#[path]` inclusion of `t3code_antigravity_proxy.rs` (the real orchestration module).
- Direct `#[path]` inclusion of `t3code_antigravity_proxy_env.rs` (the real projection/snapshot implementation, including its unit tests).
- The build script extracts `with_generation`, `has_generation`, `acknowledges_generation`, and their key constant from the actual static `t3code_provider_live.rs` source into the harness OUT_DIR. Changes to that source trigger a rebuild. It does not rewrite any production source.
- The process-pairs stub reproduces the actual common bypass list: `127.0.0.1,127.0.0.0/8,localhost,::1,::1/128`, not an artificial literal-only list.

Fixtures exclusively use uniquely created temporary directories and synthetic accounts, entries, endpoints, and secret references. No real account/config/token files, environment secrets, network sockets, client processes, or running settings are used.

## Cases

- The real `sync_binding_or_rollback` future/closure helper is fault-injected: success never calls rollback; busy/error calls it once and returns only a static safe message; rollback failure produces the distinct critical rollback code without either raw error.
- Default inheritance; first projection; canonical real NO_PROXY values; switching accounts; clearing back to an absent environment field (not JSON null).
- Opaque sealed snapshot persistence and unchanged preparation without another seal operation.
- Resolver/listener/sealing errors remain errors, never an unproxied `None` success.
- `sync_account` filters linked Antigravity bindings by account and handles default/custom T3 instances.
- Running T3 updates use live reconciliation even when a project enables a globally disabled provider. The real ACK helper checks generation and the requested effective enabled flag; waiting failures leave settings/metadata unchanged without offline writes.
- Stable ingress leaves the ACP provider unreloaded; clear awaits the mocked active-run barrier before reload.
- Live reload uses the actual generation-transform functions: clear removes managed proxy rows but can legitimately retain the unrelated `COCKPIT_T3_PROVIDER_GENERATION` row. It is incorrect to assert the final live settings field is always absent.
- Write-ahead metadata must succeed before publish. Final metadata failure and lost RPC acknowledgement attempt rollback.
- A→staged B interruption is tested with the settings still at A and already at B; the real effective-state selector and clear operation recover the first original baseline in each case.
- Staged clear keeps old encrypted recovery candidates until explicit finish; clear/unlink/rebind/clear preserves the baseline.
- Bad recovery state fails without mutation. Corrupt ownership metadata aborts launch rather than guessing which providers may be edited.
- Offline failure disables only failed bound Antigravity accounts; healthy AG, Codex, Claude and unrelated fields are retained. Running synchronization failure returns an error without offline quarantine writes.
- Project-level `enabled=true` overrides for quarantined owned IDs are removed across projects, including when the global entry was already disabled. False flags, other project/provider fields, healthy/unbound/unlinked AG, Codex and Claude are compared against the complete expected settings document. Running failures preserve project overrides byte-for-value unchanged.
- Missing built-in `antigravity` entries are covered: a managed binding or lookup failure plus project enable removes only that true override without recreating the global entry. Missing custom IDs, unbound/unlinked defaults, and owned defaults without a managed proxy preserve legal inheritance and settings unchanged.

## Explicit mock boundaries — not an end-to-end claim

`secure_account_storage` is an in-memory opaque-handle simulation. It checks that the production orchestration uses the sealing interface and persists opaque strings; **it does not test AES or OS key storage**.

The resolver/listener, account-store lookups, live RPC transport/active-run implementation, provider-write reservation and parent persistence helpers are stubs. The actual orchestration calls and ordering are exercised, but this is not validation of their external implementations, the parent's full atomic offline file transaction, command-level account-proxy rollback, TCP egress, Google geolocation/account eligibility or an actual T3 conversation.

Do not run `cargo fmt` on this harness in a way that follows its path modules. Format only harness files with `rustfmt --config skip_children=true` so the concurrently edited production files remain untouched.
