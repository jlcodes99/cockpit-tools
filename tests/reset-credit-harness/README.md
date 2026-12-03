# Reset-credit isolated Rust harness

## Run (repository root)

```bash
cargo test --manifest-path tests/reset-credit-harness/Cargo.toml --offline --locked
```

The harness is a separate Cargo workspace with its own lockfile and target directory. It does **not** compile the GUI application or depend on Tauri/reqwest. Dependencies must already exist in the local Cargo cache; `--offline` forbids downloads.

Latest validation: **58 passed, 0 failed, 0 ignored** (2026-12-03). Normal library compilation and doc-tests also complete successfully. Counts comprise:

| Test group | Count |
| --- | ---: |
| Existing real automation/journal/usage-history unit tests | 15 |
| New real production selection/transaction tests | 5 |
| Real strict policy tests | 9 |
| Harness async automation integration cases | 18 |
| Extracted real quota transport orchestration cases | 11 |

## What is production code?

The [module host](src/modules.rs) includes [the real automation module](../../src-tauri/src/modules/codex_reset_automation.rs) using `#[path]`, without copying or editing it. The automation module's own path declarations include the real journal store, legacy migration reader, usage-history store, and their internal tests. The host also includes [the real streaming JSON input parser](../../crates/cockpit-core/src/modules/legacy_json_input.rs).

The [quota host](src/quota.rs) directly includes [the real strict policy module](../../src-tauri/src/modules/codex_reset_credit_policy.rs), including all nine internal tests.

The [build script](build.rs) reads [the real quota source](../../src-tauri/src/modules/codex_quota.rs) and extracts complete function bodies by explicit name/body anchors into Cargo's `OUT_DIR`; no production source is rewritten. It extracts:

- `parse_reset_credit_timestamp_value`, `parse_subscription_timestamp`;
- `fetch_account_reset_credits_for_identity`, `fetch_account_reset_credits_checked`, `check_reset_identity`;
- `consume_reset_credit_with_request_id`, `post_reset_credit_once`, `parse_reset_credit_consume_response`, `is_unauthorized_error`.

These functions compile against the small harness type/API boundary, not the rest of the quota/application crate. The [transport test module](src/transport.rs) runs the extracted real token-refresh/retry/identity/request-body and receipt-parser logic.

## Important coverage

[Async automation tests](src/orchestration_tests.rs) exercise the real public `consume_manual` entry point and real SQLite journal transactions:

- Preview orders available cards by expiry without a POST. Confirming the default or a later card revalidates the exact selection and commits `(request_id, identity, credit_id)` before POST. The mock transport reads SQLite at entry to verify this ordering.
- Lost response and 60-second timeout keep the original pair; retry uses the same body without querying cards again.
- Legacy pending with absent `credit_id` cannot start a confirmed redemption. A saved targeted request can be previewed and retried for the same card when card details cannot be fetched.
- Existing pending owned by another identity is rejected without GET/POST; identity changes during GET fail before pending creation/POST.
- Empty, expired, missing, or malformed candidate metadata and GET errors never fall back to an untargeted POST.
- Concurrent same-account clicks are lease-protected. A pending row for a different card written during GET cannot replace the confirmed card.
- An unavailable confirmed card prevents POST while a later available card remains. A receipt for a different card is stored and reported without retrying.
- Failed pre-POST SQLite insertion prevents POST; successful POST followed by failed settlement retains the pair for an idempotent retry.
- An explicit `no_credit` result settles the old attempt; the next manual click fetches a new snapshot and creates a new request.

[Transport tests](src/transport.rs) cover:

- POST 401 refresh/retry sends the exact same request body and identity and parses the server's actual receipt ID.
- Legacy unspecified body remains unspecified across retry.
- Identity changes during preflight token refresh or 401 refresh block the next GET/POST.
- Initial identity mismatch and malformed target prevent transport.
- Non-401 rejection does not retry or drop the selected target; malformed HTTP-200 outcome does not become success.
- Token-refresh failure does not trigger a second POST.

## Mock and validation boundaries

**Real:** automation, lease, pending serialization/deserialization, transaction ordering, SQLite schema/migration/rollback/history/paging, legacy streaming JSON, strict candidate parser/selection/body helper, extracted quota identity checks/token-refresh control flow/401 retry/response parser. SQLite uses the actual `rusqlite` bundled library; persistence failures are real SQLite triggers inside disposable fixtures.

**Mocked:** Tauri emitter/app handle; Tauri runtime API surface delegates to real Tokio; configuration/i18n/logging; account loading/preparation and saving; account/auth DTOs; token expiry detection and refresh results; HTTP sender/status/headers; lower-level card-list transport and displayed snapshot DTO; subscription synchronization; background maintenance scheduling. Card-list results and POST responses are synthetic in-memory values. A second transport test host executes real quota wrapper functions, but its lower-level GET function and HTTP sender are still mocked.

**Safety:** configuration rejects reads unless an explicit fixture TempDir is installed. Fixtures use synthetic identities/cards/tokens only. No real user data or credentials are read. Background scheduling is a no-op (legacy migration is driven explicitly by production unit tests); no app, browser, request, socket listener, or network call is started. All repository edits and build artifacts are confined to this harness directory; runtime fixture files are in OS-managed disposable TempDirs, as are the existing production unit tests.

**Not proven:** full production crate compilation, GUI behavior, actual server acceptance of `credit_id`, real HTTP header/proxy/routing/auth integration, real token storage/encryption, or true multi-process atomicity. The concurrent-pending test simulates another process with an independent SQLite connection; it does not launch a second application process. Passing this harness is not deployment or a live redemption test.

## Formatting without touching included production files

Do **not** run ordinary `cargo fmt` here: rustfmt follows `#[path]` children into production files. To format only harness-owned Rust sources:

```bash
rustfmt --edition 2021 --config skip_children=true \
  tests/reset-credit-harness/build.rs \
  tests/reset-credit-harness/src/lib.rs \
  tests/reset-credit-harness/src/modules.rs \
  tests/reset-credit-harness/src/quota.rs \
  tests/reset-credit-harness/src/orchestration_tests.rs \
  tests/reset-credit-harness/src/transport.rs
```
