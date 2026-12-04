# Sanitized validation summary

Evidence reviewed on 2026-12-04. This summary contains selected results and hashes, not raw logs or account/chat data. The full formal-source application Release and same-EXE isolated WebView passed; local installation and scoped production startup acceptance also passed.

**Current status:** the original complete-library binary executed 128 selected regressions, with 127 passing and one WebSocket failure. Official-baseline diagnostic evidence identifies a 2,019 ms total timeout under the test's original 2-second policy. The same baseline test passed in 2.12 s under the corrected 10/12-second test budgets. The fixture correction is now in formal proposed source, and the final 16 affected tests passed. The full application Release and same-EXE isolated WebView passed. Local installation/startup also passed. No final 128-test rerun is claimed.

## Source and build identity

- Official base: [`1b1676bbfd0b7c20c8d0e89c8e5a65eaecaaca6e`](https://github.com/jlcodes99/cockpit-tools/commit/1b1676bbfd0b7c20c8d0e89c8e5a65eaecaaca6e), v1.5.6.
- Product route SHA256: `BE673A7874B675C596B694FAFEEDEE467C1A5118DAF420447CEF4F461E13B1B3`.
- Original verified 13-test file SHA256: `EEB80C1735DEC121DC71F1614D9507290DEFF91EB99468238D727512415DAC37`.
- Original 11-test file used by the baseline: `9A95C7114ED049232F6633CBEC937A1F9BF3BE6816C489B5B6D945D096EAA9BB`.
- Corrected formal WebSocket test file SHA256: `0E3DD57A59AEAA688511E365AF5424358A7A33B0EC8A22EA085217D11EDA83E5`. Routing and owner-test source hashes above remain unchanged.
- Original verified build/run source fingerprint: `65AD058CA0BD3992ECAC0A2469CAD7232E88F3137D76DC78787E6F72E60459C1` over the runner's 1,147 selected source/configuration files; stable before and after the original operations. This is the runner's defined fingerprint, not a Git tree ID.
- Original verified complete-library test executable SHA256: `FE44D0C77D6C3ADDC9E8CDDC84E170145BDAC15C9095F69C38F725C698277146`.
- Baseline library-test executable SHA256: `8C699DC125210EB5C7B2CC519CC17E0586E0BAF45496BBF65A05D0B36371CC16`.

Both targets compiled the complete application library with `--no-run`, locked/offline dependencies, one job, package codegen-units 256 and package opt-level 0. Source pruning was not used. The final run checked source fingerprint and executable hash before executing an isolated copy.

## Application build profile and stopped attempts

The verified original library test build used one Cargo job, package-level `codegen-units=256` and `opt-level=0`. Two full formal-source Tauri application builds with app-only `opt-level=1` were stopped by the system-commit guard, leaving stable source and no accepted application executable. The first used a 1.5 GiB guard; the second used a 1,024 MiB guard and observed 605,118,464 bytes of available commit at the stopping sample. The successful complete Tauri build used app-only `opt-level=0`, one job and `codegen-units=256`; dependencies remain at release defaults. The normal frontend before-build command and custom-protocol embedding remain enabled, and production source is not pruned. This is a local memory tradeoff, not proof of performance equivalence to the default opt-level 3 build; no performance benchmark has been run. The accepted artifact and same-EXE WebView evidence are recorded next. A test executable or frontend-only receipt is not a formal application Release receipt.

## Formal Release and same-EXE WebView

The complete formal-source Tauri Release build passed with source fingerprint `7FAD08207AF3BF5A8057DF2CF02E1660482481EA1350D486A73D5AE333D4AA0D` unchanged. The v1.5.6 executable is 189,097,984 bytes, SHA256 `E46CCCE9F49AB333DEC09C5C251D385B33A7A63DB3733444E52CDF1013B291C2`. All 25 package files (EXE plus 24 configured resources) were independently checked against manifest SHA256 `5C6F8529E5FAA306A54A104E38667CB6C4897186D9143AF80A653ED4697F6D73`. The same executable passed isolated WebView acceptance: 4 consecutive valid DOM snapshots, no observed resource or fatal script errors, verified isolated data directory, event-loop/process exit and zero observed owned children left running. Frontend acceptance SHA256: `B09A32E59DE8084628DBA18761180809C4B0585E7A0A9E8C7830747CAB5738BF`; outer receipt SHA256: `63A24BFBC7B6FC5B2691BBCC14BC99A3E09F66F2609B51C961EECB541426DF77`. The minimal WebView harness does not register production business handlers/plugins or exercise production accounts/API. Local installation and post-install startup acceptance passed on 2026-12-04: all 25 files and required backups verified, the installation worker exited, both listeners belonged to the installed application, and a non-inference OPTIONS request returned 204. Scoped startup telemetry recorded script loading, React mount start and completion, 18 StartupPerf calls, and zero observed frontend/file-not-found/ready-timeout errors. No provider inference, real quota exhaustion or real account failover was triggered by this acceptance. See `post-install-summary.json`.

## Results

| Suite | Compiled | Passed | Failed | Ignored | Filtered out | Meaning |
| --- | --- | --- | --- | --- | --- | --- |
| Official behavior + original 11 fixtures | Yes | 7 | 4 | 0 | 201 | Intended status/code differences below |
| Patched original 11 route tests | Yes | 11 | 0 | 0 | 201 | Initial route verification |
| Patched 11 route + 2 HTTP tests | Full library | 13 | 0 | 0 | 201 | Original verified focused suite; 2.19 s |
| Bootstrap | Same full binary | 47 | 0 | 0 | 167 | Selected upstream regressions |
| Identity | Same full binary | 2 | 0 | 0 | 212 | Selected upstream regressions |
| Retry | Same full binary | 7 | 0 | 0 | 207 | Selected upstream regressions |
| WebSocket | Same full binary | 56 | 1 | 0 | 157 | Historical failure diagnosed below; 37.57 s |
| Pool terminal + cooling-budget controls | Same full binary | 2 | 0 | 0 | 213 per invocation | Two separate single-test runs |
| Total original selected regressions | Full library | **127** | **1** | **0** | Not a whole-library execution | 128 selected tests, not all registered tests |
| Corrected baseline single-test budget control | Targeted diagnostic | 1 | 0 | 0 | 0 | Passed in 2.12 s; original business assertions retained |
| Final native owner + helper selection | Targeted formal-source copy | 15 | 0 | 0 | 1 | 13 owner tests + 2 helpers; 2.14 s |
| Final corrected WS fixture | Same final binary | 1 | 0 | 0 | 15 | 2.14 s; original business assertions retained |
| Final fused affected-test total | Same final binary | **16** | **0** | **0** | Two invocations | 16 unique tests, not a final 128 rerun |

Filtered counts apply to each invocation; some tests filtered in one group ran in a later group. The official owner baseline did not include the later two HTTP tests. Counts are actual runner results, not source-attribute counts or a whole-library pass claim.

The WebSocket failure is `modules::codex_native_api::websocket::retry_tests::quota_gate_tests::websocket_candidate_with_no_upstream_send_has_no_failure_or_attempt_budget`. Original assertion: received `error` instead of `response.completed`. Individual repeat: official baseline failed in 2.09 s and patched original binary failed in 2.06 s, each with stable source. This test uses `RetryHost`, without the changed native route selector. The total-budget failure and corrected baseline pass establish a test timing issue on this host, rather than a regression introduced by the native owner selector change.

## WebSocket diagnostic chain

| Evidence | Observed result | Scope |
| --- | --- | --- |
| Original 2-second test + elapsed/events diagnostic | 2,019 ms; `504 upstream_total_timeout` | Targeted baseline diagnostic binary, not a fabricated terminal event |
| Independent Windows closed-loopback TCP probe | Connection refused after 2,065 ms | Separate timing observation; not the Rust fixture event |
| Longer-budget baseline single-test control | 1 passed in 2.12 s | Server total 10 s and terminal wait 12 s; business assertions retained; no production-policy change |

Two attempted complete-library diagnostic builds were resource-guard stops below 1.5 GiB available system commit. They retained stable source, produced no accepted executable and recorded no Rust compiler error diagnostics. The previously successful original complete-library binaries remain valid historical evidence; the stopped attempts are not described as passing builds. A later wider diagnostic build of the longer-budget candidate also reached the resource guard and produced no accepted executable before the successful single-test control was prepared.

The diagnostic copy retained all 2,591 files and complete product code. Only 144 unrelated test entries in 37 files received reversible `cfg(any())` markers; 113 native API test entries, including all 57 WebSocket tests, were retained. Independent real-file verification confirmed exact inventory and byte restoration to the frozen baseline. Preparation receipt SHA256: `8A4ACAA0597081487CBF84F2AF6D70A0DBDFE8E258D273E7D3828C81979F10C0`.

The original-policy diagnostic build passed with source fingerprint `6D87E79C57E073F60A5E3D13C8F8ECDD1FF889B1BB568B126B8C64759D450836` and executable SHA256 `5BA063055C0E90C9002A966A00C615715E8344D173C809B70AEC3654F968A81C`. Its failure confirms exhaustion of the test's total budget. The verified 10/12-second single-test control passed with source fingerprint `DEFF5C66DB529E118D7095F65DB7CD4B517EDC67B549A4D5502FEC3BD79D39DE` and executable SHA256 `DD9BF82E1FC6E18DD0E89E77C630413B183917A0B064B668DC9F7E2A6983ACB1`. It retained the original assertions for zero attempts on the unsent candidate, one backup attempt, no failure hook, successful report and one recorded attempt.

After that control passed, the formal proposed repository received only the target test change and two explanation comments. Product routing and owner-test logic remained unchanged; production timeout settings were not changed. Final source scope is three files. Its new isolated affected-test copy comes from that formal repository and retains 16 tests with complete product code; compilation passed and all 16 unique tests passed in two invocations. Final test executable SHA256: `F8755EF5E19460F208BBACBC6B94E237635485A1C0B0FFD55B8C593BD02B136F`; build/run source fingerprint: `DCE0F24257E23F0E90E1B3B3C9CC99FA480D23187EBEB7E3AC00B82E27342478` across 1,147 selected source/configuration files, stable before and after all three operations. Its preparation receipt records 2,591 files, 49 changed files, 243 disabled test attributes and 16 retained tests. An independent focused read-only review checked all 49 changed files plus the three final sources (51 unique files): targets contain only planned marker insertions, removing the markers restores the exact formal-source bytes, and source/target/receipt hashes agree. The preparation receipt SHA256 is `F537703C07FF55773DB76B9D8DF007E9814A6B35A5117EDC22A3E0E3F7F6DEB8`; generated schema files outside this focused set were not re-audited during compilation. Diagnostic narrowing is not a full-library test rerun or formal Tauri Release acceptance. The formal application Release and same-EXE isolated WebView subsequently passed as recorded above. Local installation/startup was subsequently verified as described above; PR publication state is reported by GitHub.

The four expected baseline differences reported actual `(503, account_cooling)` versus expected `(429, usage_limit_reached)`:

1. `owner_quota_known_and_unknown_reset_are_terminal_without_rebuild`
2. `owner_quota_confirmed_exhaustion_overrides_stale_snapshot_and_disabled_cooling`
3. `owner_quota_confirmed_backoff_never_invents_an_absolute_reset`
4. `owner_quota_queued_exhaustion_rechecks_evidence_and_releases_permits`

All failed at the common status assertion, so later baseline assertions were not reached. The patched tests passed their full reset/permit assertions. The seven shared passing controls cover pool exhaustion, verified rebuild, bounded cooling without a backup, reserve/static errors, natural short reset, soft cooling and unconfirmed rate-limit semantics.

## Real HTTP scope

The native HTTP service, bridge selector, identity mapping and error serializer execute against synthetic accounts and loopback endpoints. An initial completed response establishes an owner binding through the actual protocol. The terminal scenario then disables rebuild capability and verifies no second upstream request; known/unknown reset variants verify the corresponding header/body contract. The rebuild scenario excludes the exhausted owner and reaches the ready backup with exact ordered input and encrypted bytes preserved, without stale `previous_response_id`.

Both tests check no outstanding waiters and full permit release. Optional quota hooks/telemetry partly use Host defaults; reservation is disabled in the HTTP fixture. Temporary profiles, runner-isolated initialization and `no_proxy` loopback clients avoid production accounts and settings. This is not live-provider, real-quota, every-history-shape or full production WebSocket coverage.

## Independent synthetic CLI observation

| Synthetic response | CLI | Requests | Natural completion |
| --- | --- | --- | --- |
| Official v1.5.6 owner `503 account_cooling` | `0.173.0-alpha.4.1` | 12 | 7.814 s |
| Local terminal owner `429 usage_limit_reached` | `0.173.0-alpha.4.1` | 1 | 399 ms |

These are single real-CLI runs against synthetic loopback responses, not final-product route executions. Both terminated; there is no infinite-hang or timing-guarantee claim. The harness recorded server/proxy closure and observed child exits.

## Upstream relationship

[PR #3361](https://github.com/jlcodes99/cockpit-tools/pull/3361) merged on 2026-12-01 at `06:45:59Z`, merge commit [`57e791e`](https://github.com/jlcodes99/cockpit-tools/commit/57e791e79d3a6f50d24c1f8bbd0ac44e4911ceb5). Official v1.5.6 is four commits ahead, zero behind, with that merge commit as merge base. Earlier connection/stream recovery changes are inherited, not resubmitted.

As of the 2026-12-04 public API refresh, [#3381](https://github.com/jlcodes99/cockpit-tools/pull/3381), [#3430](https://github.com/jlcodes99/cockpit-tools/pull/3430) and [#3415](https://github.com/jlcodes99/cockpit-tools/pull/3415) remain open and unmerged. Related implementations appear in the fixed official release tree. PR status may change after this snapshot; release-code inheritance and GitHub merge metadata are separate evidence.

## Compatibility with v1.5.7 and current main

The PR targets `main`, checked at `e1d2fa2d88956ae6f0c5ce728150267ffb50b5e3` (the v1.5.7 release commit) on 2026-12-04. Official v1.5.6 to v1.5.7 changes 68 files; none of the three source files modified by this patch changed. Related owner selection, scheduler and identity source was also unchanged. The v1.5.7 WorkBuddy delegate Windows path normalization is a Codex-module change, but it does not alter this quota decision path.

A real `git merge-tree --write-tree` check passed. At source-and-CI commit `09f1300dedf9fac5e3951617ef0c7334ccaa0f2b`, before adding the evidence documents, the combined tree changes only the three intended source files plus the CI workflow relative to current main; all three merged source blobs equal the locally verified source commit `510e5df1536999ccb2b94f0815a20f9d109b6d60`. The merged workflow preserves v1.5.7's `commands::logs::tests` filter and adds the 13 owner tests and two helper controls to the existing Linux job. The corrected WebSocket test is already covered by the upstream WebSocket filter.

The branch keeps the original verified source commit and adds CI/evidence commits. A normal PR merge retains all v1.5.7 changes; no version file or unrelated platform implementation is reverted. The local executable and all runtime test/build evidence remain **v1.5.6 plus this patch**. The combined v1.5.7 tree was not rebuilt or installed locally. Details: `upstream-157-compatibility.json`.

## Reproduction and evidence index

See [REPRODUCE.md](REPRODUCE.md) for full-source compilation, exact test filters, process-level profile isolation and Tauri frontend embedding requirements. The instructions are maintainer reproduction guidance, not an additional test run.

- [Structured validation](validation-summary.json): full selected-test outcomes, diagnostic chain and build limits.
- [Official baseline](baseline-test-summary.txt), [initial patched owner tests](initial-fixed-test-summary.txt), [final affected tests](final-affected-test-summary.txt).
- [Independent narrowed-test source review](final-targeted-preparation-review.json): reversible test-only markers; no such markers enter this PR.
- [Release/WebView](release-webview-summary.json) and [post-install acceptance](post-install-summary.json).
- [v1.5.7 compatibility](upstream-157-compatibility.json), [previous merged PR relationship](old-pr-relationship.json), [refreshed related PR metadata](upstream-pr-status.json).

Only selected public-safe evidence is included. No raw application logs, account credentials, chat contents, local installation paths, binaries or backup files are published.
