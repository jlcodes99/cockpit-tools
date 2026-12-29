# Native composer predictions for API connections

In the Codex enhancement settings, enable **Native next-step predictions
(Tab completion)** and restart the target Codex instance through Cockpit.
The main switch is on by default. Codex’s own **Show predictions** preference
still controls whether suggestions appear. Press Tab to put a suggestion in
the editor as an editable draft. Sending it is a separate action.

Each prediction makes an additional request using the conversation’s context,
model and provider. It can consume quota.

## Compatibility boundary

The existing document-start loader connects Codex’s native composer to the
app-server’s `thread/sample` method. The editor owns the gray suggestion and
Tab behavior. Cockpit leaves the installation files intact and uses the
existing renderer transport. If the loader missed the initial page load,
Cockpit can attach to a recognized editor after it mounts. Unsupported
module layouts leave ordinary chat and other supported enhancements available.

Local conversations can use a verified API key or the API Service with its
bound OAuth login. A direct custom API connection can also return a null
login method. Both editor attachment and sampling require a verified local
API configuration and an explicit `account/read` snapshot with
`account: null` and `requiresOpenaiAuth: false` in this case. An unavailable
snapshot leaves prediction access unconfirmed.

### SSH projects

**SSH projects** is off by default. Enable it in either Codex settings
entry while the main switch and **API providers** channel allow predictions.
Restart the instance through Cockpit. The setting covers Codex SSH projects
using an API provider. Local account exceptions and local credentials do
not identify a remote account. Other remote transports, cloud projects and
direct ChatGPT sign-ins retain their original behavior.

The adapter checks the target SSH manager’s host ID and authentication
state. It uses that manager to resume and sample the active thread. A remote
API login can report an API key, or a null method with the same explicit
no-OpenAI-login snapshot described above. There is no retry on the local
host. A hidden or detached editor, a host or turn change, or a provider
mismatch invalidates the result. The remote app-server must support
`thread/sample` on the current connection.

Look up the attachment status in `window.__cockpitEnhancements.nativePredictionPatchReason`.
After attachment, check the most recent request result in
`window.__cockpitNativePredictions.runtime.status().reason`.

| Reason | Meaning |
| --- | --- |
| `prediction-editor-pending` | The editor or its services have not mounted yet. |
| `prediction-auth-unknown`, `ssh-auth-unknown` | The manager could not confirm the login state. |
| `prediction-auth-mismatch`, `ssh-auth-mismatch` | The reported login or host does not match the eligible connection. |
| `ssh-manager-unavailable` | The remote manager is unavailable, for example during a reconnect. |
| `ssh-editor-inactive`, `ssh-provider-changed` | The visible editor or current provider no longer matches the target. |
| `ssh-resume-unsupported`, `ssh-sampling-unsupported` | The remote connection lacks the required resume or sampling RPC. |

## Checking usage and billing

For API Service conversations, the local request log shows requests that
passed through the gateway. A bound OAuth account identifies the upstream
account. It does not establish whether a provider granted a subscription
benefit for a particular request. The local price estimate for
`codex-auto-review` likewise cannot establish what the provider billed.

To check one interaction, note the model, account, timestamp and time zone.
Match the prediction or review request to the provider's usage report for
that same account and period. If the provider does not break out these
requests, leave the charge unconfirmed. Predictions and approval reviews
are separate operations. Enabling predictions does not grant tool approval.

## Request lifecycle

The adapter resumes the source thread and checks its latest turn before
calling `thread/sample` with `threadId` and `expectedTurnId`. The sampler
inherits the source model, provider and history. The instruction asks for
one JSON field named `suggestion` containing a short string or `null` and
explicitly forbids acting on the conversation or calling tools.

Each host and thread has at most one prediction in flight. Requests share a
45-second deadline and have no automatic retry. New turns, account updates,
disabling predictions and disposal cancel pending work. Late results are
discarded. Each result must match the source turn and include a response ID.
Remote refocus does not replay a previous suggestion.

On unified desktop builds the manager owns request IDs. The adapter releases
the individual request handle when done. On the older IPC transport it
abandons queued work and sends `thread/sample/cancel` for the matching
request ID. Neither path interrupts the user’s turn or waits for network
cleanup before releasing the local request.

The native `disableMcp` flag applies only to supported tool windows. Other
tool declarations may still be present. A tool attempt or empty response
does not produce a visible suggestion.

## Normal task notifications

Normal completion notifications and their user preferences are unchanged.
There is no notification filter, global mute, or replacement toast. Earlier
renderer prediction forks could enter the ordinary completion path and expose
their JSON as a notification; the sampling path avoids creating that ordinary
renderer conversation rather than suppressing its notification afterward.

## Verification and reports

Regression coverage belongs with the enhancement configuration tests, the
synthetic module-transform fixtures, the native module loader, and prediction
RPC lifecycle tests. Live acceptance must use a synthetic conversation and
actual Tab key input: a native gray suggestion must become an editable draft
without increasing the submitted message count. Draft protection, composition
input, navigation, cancellation, and disabled/unsupported configurations must
also be checked.

Compatibility reports should contain the Cockpit and Codex versions, the
adapter status/reason, and sanitized test results. Do not include credentials,
provider endpoints, real conversations, or copied official application modules.

### Sampling preflight

The installed app-server `0.164.0-alpha.11.1` was tested with the current API
model/provider in an isolated synthetic source. Sampling returned a valid
suggestion and matching source ID in about 5.4 seconds. The original request of
a second sample returned `sample canceled` after cancellation; an empty cancel
acknowledgement alone was not counted as proof. Source turns remained unchanged,
and sampling emitted no ordinary turn-start, turn-complete, or message-delta events.

In the unmodified official desktop app, a transparent test observer forwarded
the ordinary completion notification and received its real native `onShown`
callback. A successful renderer sampling request then produced no additional
notification calls or native callbacks during a dedicated 5.4-second window.
The observer did not discard calls, and its original host reference and the
isolated notification preference were restored after the test. These are
preflight results; corrected-adapter acceptance is recorded separately below.

### Corrected sampling adapter acceptance

The sampling acceptance used the unmodified official Windows package
`26.1021.3705.0` and app-server `0.164.0-alpha.11.1`. The older desktop version
below belongs to the initial implementation's historical acceptance.

The v2 adapter generated both catch-up and automatic live predictions through
the official sampler. Real `responseId` and matching source-turn metadata were
observed, and the native `cumberbatch` plugin displayed the suggestion. Actual
Tab acceptance inserted the exact editable draft without changing message
counts. Existing-draft, Chinese IME, and running-turn stale-suggestion checks
also passed.

With this adapter enabled, the ordinary synthetic task produced one forwarded
completion notification and one real native `onShown` callback. Its automatic
live prediction then succeeded without any additional notification calls or
native callbacks during a dedicated 5577.8 ms post-success window. The observer
forwarded every call and restored the original host reference afterward; no
notification filter or global mute was used.

An actual in-flight adapter request was also cancelled through the renderer
IPC path. The same request ID was observed at sample dispatch, enqueue ACK,
abandon, and `thread/sample/cancel`; the original sample returned
`-32603: sample canceled`, not merely a queued-request error or cancel ACK.
Source turns remained unchanged, and no source turn was interrupted.

The updated adapter/module graph suite passed 33 tests. The complete enhancement
CJS suite passed 136 tests, with 15 optional artifact checks skipped and no
failures. The standard Windows release build, including its required TypeScript
checks, also passed. Unrelated initial tests below were not additionally rerun.

The accepted Windows build was installed after a new complete backup of the
preceding build; the original pre-feature backup was retained. All 19 deployed
files matched the validated bundle. The complete Cockpit configuration was
semantically unchanged, predictions remained enabled, and the original Codex
process continued running. The installed official ASAR hash was unchanged.
Existing Codex documents load the sampling adapter after an idle instance
restart through Cockpit; installation did not restart those documents.

### Initial fork implementation acceptance (historical)

The adapter was exercised on Windows with Codex desktop `26.1021.31345`
(build `21828`) and an API-backed local synthetic conversation. The installed
official app files were not changed. That version produced a suggestion
through a native ephemeral prediction fork and the existing `cumberbatch`
editor plugin. Actual Tab key input changed the empty editor document into the
suggested editable draft; the submitted user/assistant message counts stayed
at three each. Separate checks preserved an unsent draft and Chinese IME
composition without accepting a prediction or sending a message.

| Native suggestion before Tab | Editable draft after Tab |
| --- | --- |
| ![Native gray suggestion in the synthetic test](images/native-predictions/before-tab.png) | ![The same suggestion accepted as a draft](images/native-predictions/after-tab.png) |

With the native **Show predictions** preference disabled, a subsequent
synthetic turn completed without starting a prediction. With it enabled, the
previous suggestion disappeared throughout the next active user turn.

The synthetic module/RPC tests cover unsupported and ambiguous contracts,
independent prediction-only activation, shared Fast/quota module graphs,
transport reattachment, native setting disablement, early/late notifications,
timeout, cancellation, approval requests, invalid fork identities, and cleanup.
The initial adapter and graph checks passed 26 tests. The full enhancement CJS
suite passed 129 tests with 15 optional installed-artifact checks skipped.
The shared settings UI passed both variants; all 18 locale files passed key
validation. Rust enhancement/lifecycle checks passed 67 tests, with the two
additional default/partial-update configuration checks also passing.

On this Windows machine the generated Rust library-test executable needed a
Common Controls v6 manifest to load `TaskDialogIndirect`. The manifest was
added only to that local build artifact before running the tests. The normal
Tauri application already contains the required manifest; no system DLL or
product dependency changes were made for the test harness.

The full TypeScript suite on a Chinese Windows locale had two pre-existing
compact-number formatting assertion failures (`4567` versus English `4.6K`,
and `4500` versus `4.5K`). Both were reproduced from the unmodified upstream
revision `2cfe5e51314bfc0bf70bdda1ba08aed82c7dc8bf`; prediction settings tests and
the TypeScript typecheck passed. This feature does not change number formatting.

The separate Electron native-module-loader smoke test also has a pre-existing
assertion mismatch on both this branch and that upstream revision: it expects
an unsupported quota module to fail, while the existing loader successfully
selects its Fast-only fallback. The test reaches that assertion in about four
seconds; an earlier 30-second startup timeout was not reproduced. This smoke
test is not counted as passing.

The Windows release build completed successfully. The local installation was
fully backed up before replacement; all 19 deployed files were verified, the
new option appeared enabled in the installed settings UI, and the only
configuration difference was the new prediction setting. The original Codex
process remained open and its installed ASAR hash was unchanged. Activating the
feature in an already open Codex document still requires restarting that
instance through Cockpit when idle.

### Cleanup timing follow-up (historical fork implementation)

A read-only comparison with the installed native prediction helper confirmed
that local listeners are released synchronously and server interrupt/unsubscribe
acknowledgements are not awaited before completing the request. The compatibility
adapter at that stage followed that order for successful, cancelled, and failed requests.
It also avoids interrupting an already terminal turn and compares existing job
promise identities so an old disposed task cannot remove a reacquired task for
the same source turn. No model, prompt, generation trigger, editor, or retry
policy changed.

Six additional deterministic regression tests cover deferred cleanup, rejected
cleanup, terminal failures, job reacquisition, and a synchronous manager error.
The updated adapter/module graph checks passed 32 tests; the complete enhancement
CJS suite passed 135 tests with the same 15 optional artifact checks skipped.
The unrelated initial configuration, locale, and Rust results above remain the
original acceptance results.

One paired synthetic measurement used the same official Codex version and
conversation, with temporary test-harness instrumentation only:

Gray timing records the native plugin's DOM insertion with `MutationObserver`;
it is not a physical screen-paint measurement.

| Interval | Before | After |
| --- | ---: | ---: |
| Prediction request to prediction turn completed | 6921.1 ms | 5199.0 ms |
| Turn completed to service result delivered | 38.4 ms | 21.4 ms |
| Turn completed to native gray rendered | 68.2 ms | 44.5 ms |
| Turn completed to unsubscribe acknowledged | 38.0 ms | 54.0 ms |
| Prediction request to native gray rendered | 6989.3 ms | 5243.5 ms |

After the fix, the native gray appeared 9.5 ms before unsubscribe completed.
This demonstrates that server cleanup no longer blocks result delivery. The
roughly 1.7-second difference in total duration mostly reflects prediction
generation variability; this single pair is not evidence of a stable
seconds-level speedup. Model/provider inference still takes additional time.

The corrected source was rechecked in the native UI: actual Tab acceptance kept
message counts unchanged, and draft, Chinese IME, and running-turn checks passed.
Only synthetic conversations and sanitized timing results were retained.

The corrected Windows release was rebuilt and installed after a separate full
backup of the preceding feature build. All 19 installed files matched the new
bundle; settings were unchanged and predictions remained enabled. The original
Codex process and installed ASAR were preserved. The first pre-feature backup
was also retained. An existing Codex document loads the correction after an
idle restart through Cockpit.
