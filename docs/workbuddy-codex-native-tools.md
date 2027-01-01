# WorkBuddy and Antigravity in Codex

## Optional Windows preview: official standalone CodeBuddy Code CLI

The optional Windows build can keep multiple **personal** WorkBuddy logins
available at once. Each member signs in separately using Tencent's CLI. The
regular build does not read this configuration. Desktop sign-in, check-in and
desktop billing details still use the desktop login. The independent CLI
balance is shown separately on WorkBuddy cards and in Codex API Service.
The configured count describes local setup, not a remote sign-in guarantee.

1. Keep the app, Node.js, `@tencent-ai/codebuddy-code@2.192.0` and profile
   directories private. Use a different absolute home for each account. Do not
   duplicate an existing profile or copy a desktop access token. The CLI
   package is shared; login storage is not.
2. Build the frontend, then build the desktop app with Cargo features
   `tauri/custom-protocol,workbuddy-cli-preview`. Put a private
   `workbuddy-cli.json` beside the executable. This file selects executable
   code; do not accept a configuration or launcher supplied by another user.
   The original one-member format (top-level `memberId`, `profileHome`)
   still works. To add accounts move those two fields into the first slot
   without changing either value, then add new slots. Use one format only.

   ```json
   {
     "nodePath": "X:/private/node/node.exe",
     "packageDir": "X:/private/cli/node_modules/@tencent-ai/codebuddy-code",
     "profiles": [
       { "memberId": "workbuddy-oauth:PERSONAL_A", "profileHome": "X:/private/home-a" },
       { "memberId": "workbuddy-oauth:PERSONAL_B", "profileHome": "X:/private/home-b" }
     ]
   }
   ```

3. Create each private home. Copy `scripts/workbuddy_cli_login.cjs` to
   `scripts/` beside the executable. From that application directory run
   `node scripts/workbuddy_cli_login.cjs 2` with the configured Node binary
   to sign in to slot #2. Use [China-site interactive login](https://www.workbuddy.cn/docs/cli/quickstart)
   and close the terminal normally, without signing out. Repeat for each new
   account, not the first profile if it is already signed in.
4. Exit the older build from the tray before starting this one. Under Codex
   API Service, open the independent CLI status. Slot numbers follow file
   order. Add the intended members to the account pool and save. Adding a
   slot alone does **not** grant access: pool membership, key scope, pauses,
   model restrictions and concurrency limits still apply. Adding a member
   to a shared pool lets authorized clients spend its credits.

In Auto mode, new sessions favor a less busy member within the same priority
tier; ties retain the existing rotation. Other strategies, including
earliest-expiry-first, keep their configured order even if another login is
less busy. A saturated member can be skipped before dispatch. A continuation,
compaction or tool reply stays with its original CLI login. Never migrate a CLI conversation or replay a sent
prompt on another account. If its owner is unavailable, restore that account
or open a new conversation. An observed account-specific quota rejection
temporarily sidelines that member for new requests. A missing or mismatched
login cannot use a desktop credential or a peer's profile. After signing in
again, explicitly refresh that member's model catalog or restart the preview.
Changing profile paths or the list of bindings requires a restart.

**Switching between CLI and desktop:** start a new conversation, even if the
same personal account is signed in to both. Builds containing this change
check the selected login against the running session and its saved owner.
If a thread or its latest response belongs to the other login source, the
gateway returns `409 workbuddy_cli_source_changed` before sending a prompt.
To continue the original thread, switch back to its original login and
profile. Do not delete its recovery data or copy another profile over it.

### CLI credits and earliest-expiry routing

Use the refresh control beside **CLI credits** on a bound personal account,
not the desktop sign-in button. The preview shows remaining credits, the
amount expiring within 24 hours, the earliest known expiry and the last
successful check. A missing itemized response does not imply zero expiring
credits. CLI balances are observations, not a running subtraction of model
receipts. Ordinary desktop operations and the independent CLI can have
different login states.

In Codex, the WorkBuddy pool reports CLI and desktop balances separately.
Read the coverage beside each value: it counts members with confirmed data
among the active members. A desktop login failure does not invalidate a
fresh CLI balance. The two amounts may refer to the same accounts; do not
add them. A paused member does not contribute to either total. With no
independent bindings the original desktop view is unchanged.

- Manual refreshes share two CLI metadata slots with model discovery. When
  both are occupied, the next profile shows **Queued** and starts as soon
  as a slot is released. Only one check per profile can wait or run; clicks
  during it share the result. Once admitted, a check has its own 80-second
  deadline and a 15-second duplicate guard. A 45-second queue timeout does
  not consume that guard or invalidate an otherwise current balance. Retry
  that account directly; no new sign-in is needed for a queue timeout.
- On startup and on the existing WorkBuddy full refresh cycle, the preview
  checks active shared members serially. It respects disabled auto-refresh.
  The five-minute minimum applies to the batch, not to each member's start
  time, so small differences in CLI startup times cannot skip an entire
  subsequent cycle. No billing request is made on the model dispatch path.
- The independent query starts a bounded private metadata process, verifies
  the configured personal identity and uses only its transient, in-memory
  authorization for the existing Tencent HTTPS billing endpoints. It does not
  read or update login files, start a conversation or send a model prompt.
  Account responses stay out of the conversation RPC cache, frontend and
  logs. Only amounts, times and public status indicators reach the cards.
- In CodeBuddy Code 2.192.0, ACP `quota/status` returned method-not-found
  (`-32601`). The identity extension and billing response are version-specific.
  Recheck both when upgrading. Billing authorization failure stops the sweep
  and holds automatic retries for that profile until a manual recheck or
  restart. A billing failure alone does not revoke inference or trigger login.
- Observations are in memory only. After a failed check, the last successful
  balance is marked stale. A changed identity suppresses the old balance.
  Fresh data is not used past a known expiry or the observation lifetime
  (two refresh periods, at least 30 minutes; one hour in manual-only mode).
  When routing by plan, credits or expiry, the preview looks up the member
  by ID in the account index. Before the first CLI observation it can reuse
  a still-valid desktop snapshot for the same identity from an account list
  or refresh. With no such snapshot, the balance and expiry stay unknown.
  Routing does not open every desktop account file to fill in missing data.
  Refresh CLI credits before sending if the first choice depends on expiry.
- For earliest-expiry-first, each positive, unexpired reward or add-on lot
  contributes its real deadline. The earliest usable lot ranks the member;
  monthly refresh times and exhausted packages do not. Existing key scopes,
  member priorities, model restrictions, limits and conversation ownership
  still apply. The provider decides which credits to debit within an account.

### Operations and verification

Local file and shell actions are delegated to the client. Native web search
is allowed only for eligible client requests. The preview keeps its own
WorkBuddy ACP checkpoints; the official CLI may also store conversations
inside its profile. Treat both locations as private. This build shares
Cockpit settings and ports with the stock application; do not run both.
To revert, exit the preview from the tray, start the stock executable and
open a new conversation. Do not resume CLI test threads on the stock build.
To update, recheck CLI login, identity response, delegated tools, model
selection, usage and continuation against the new versions before rebuilding.
The version check applies only to this build, not to an official installation.
On Windows the preview sets `CODEBUDDY_DISABLE_COMPILE_CACHE=1` only for
its CLI processes. With a long per-session temporary path, Node 24.12.0 can
stall in `enableCompileCache()` before the first ACP handshake. This opt-out
keeps per-thread scratch directories and the original startup deadline.

The offline tests use local Node fixtures and temporary loopback gateways.
With the live-test environment variables unset, run
`npm run test:rust -- login_source -- --test-threads=1` for login switches and
`npm run test:rust -- cli_routing -- --test-threads=1` for routing snapshots.
For a separately approved, read-only check, use a test configuration with
exactly one matching personal member. Set `COCKPIT_WB_CLI_BILLING` to
`check-native-quota-only` for `cli_billing_native_method_one_profile`, or
`verify-one-personal-profile` for `cli_credits_live_one_account_only`.
The latter calls the billing service but sends no model messages. Stop on
an authorization error. Never log or export the private CLI reply.

For a separately authorized three-account queue check, supply exactly three
distinct personal profiles in the desired order. Set
`COCKPIT_WB_CLI_BILLING=three-personal-balances-once` and run only
`cli_credit_queue_live_three_personal_profiles`. It calls the manual refresh
path once per member, verifies that the third waited, and compares the
resulting summary with the individual balances. It does not send model
messages or change the live service. An authorization error stops outstanding
work; do not retry the batch without permission.

The ignored tests require explicit authorization, `COCKPIT_WB_CLI_LIVE=1`,
an absolute `COCKPIT_WB_CLI_TEST_CONFIG` and an isolated Cockpit data directory
with matching account identity summaries. Run individual tests only.
`standalone_pool_verify_catalogs` checks the selected profiles without model
prompts. `standalone_pool_live_startup_only` runs both first profiles through
the gateway with a write barrier that blocks every ACP prompt before stdin.
`standalone_pool_live_pair` additionally requires
`COCKPIT_WB_MULTI_LIVE=two-profiles-three-prompts`. It sends one low-effort
DeepSeek request each to the first two profiles and allows one continuation
only after two distinct overlapping successes costing less than five credits
in total. This is a stop-before-continuation threshold, not a hard billing cap.

## Launch

1. Sign in to the source platform in Cockpit. WorkBuddy requires a personal account and its installed CLI. Antigravity uses the saved Google authorization and its CLI.
2. Open the Codex preview from the source account. Choose the default instance, an existing instance or a new one. The preview uses the last available catalog while checking for updates. The first launch needs a model directory from the source.
3. Select the model and a reasoning level if the model offers one. Optionally select a Codex OAuth login, image sources and a project folder for CLI sessions.
4. Switch the account, switch and launch the desktop client, or choose CLI launch. Subsequent launches are available from Codex accounts and instances.

Codex handles local tools and approval settings. An instance gateway on the loopback interface translates Responses requests to WorkBuddy delegated calls or Antigravity ACP and MCP. The connection stores a reference to its source account. Cockpit keeps the model list, reasoning settings and optional account references separately from the upstream credentials. The local provider key belongs to the selected instance. The source account stays in its platform store.

An optional Codex OAuth login supplies the client identity. The selected WorkBuddy or Antigravity account still handles the conversation. The image tool sends generation prompts to the chosen image service, which has its own usage limits and charges. A failed image request is reported to the caller or agent. Switching the model does not create a new login.

## Native tools in a Codex conversation

In both full-access and approval modes, Antigravity starts in an isolated directory and uses the tools that Codex exposes through the cockpit MCP server for project work. Codex executes each requested operation under the current conversation’s permissions and displays its own activity records. Native notifications alone never trigger a second execution. Earlier operations performed outside Codex cannot be added to the chat retroactively.

Both dedicated instances and the API Service use the tool list from the current request. WorkBuddy can send its native Read, Write, Edit, MultiEdit and Bash operations through the ACP file and terminal callbacks when the matching client tools are available. Antigravity can request native file, directory, search and command operations through its approval interface. For a supported request, Cockpit cancels execution inside the isolated Antigravity process, sends the operation to the client once and supplies the client's result to the same native session. Client approval and workspace rules still apply.

The gateway accepts Codex tool declarations at the top level and in multiple `additional_tools` groups. It preserves boolean `encrypted` annotations on function properties. When a declaration marks an argument as encrypted, the gateway omits the call’s arguments from history excerpts and redacts them in request diagnostics. For the Codex `functions.exec` grammar, the client receives the original source including any `// @exec:` line. Cockpit does not evaluate the source.

For Antigravity, the gateway identifies device and workspace tools by their Codex names, including the namespace. When Codex returns screenshots and text for the only outstanding MCP call, the gateway ends the waiting CLI prompt and passes the result blocks in order to the same session. This avoids asking the model to respond to an image placeholder first. Parallel calls keep their individual receipts and the images follow after the pending calls finish. No tool is executed again to retrieve its screenshot.

With the standard Codex tools, a file read can appear as a shell command and an edit as an `apply_patch` call. A nonzero exit code is passed back to the agent. Use the client tools for background work, interactive sessions, subagents and plugins. Native web search follows the client's search setting. The gateway does not give external API callers a shell on the host.

When the agent reports a normal end of turn without a final answer, Cockpit asks once for an answer based on the work already done. A second empty answer is reported as an error. This does not resend the original instruction or restart a cancelled turn.

## Sharing models

Add source accounts separately to API Service to share them with other clients. Use the model names returned by the service, including the `workbuddy/` or `antigravity/` prefix. Removing a Codex connection does not delete the source account or its separate API Service membership.

### Routing and continuity

The rules below describe the standard desktop integration. The optional independent CLI preview above has stricter account pinning and does not transfer WorkBuddy sessions between logins.

The shared API Service selects eligible accounts for the same platform, model and reasoning level within the caller’s API key scope. Automatic routing rotates new conversations among equally ranked accounts. An existing conversation prefers its original member. A dedicated instance continues to use only its configured account.

If a new WorkBuddy conversation cannot fetch its model catalog, Cockpit waits for the CLI's remaining cooldown (up to 15 seconds) and retries initialization once with the same account, model and reasoning level. This requires a recent configuration failure, a closed first process and no prompt sent. A second fetch failure returns `503 workbuddy_catalog_fetch_failed` with a new retry interval. A model missing from a healthy catalog still fails immediately. This retry does not replay tool results or switch accounts.

Before a second launch, the gateway verifies the caller’s key and the original member’s grant again. A rotated access token can be used for the same source. A changed tenant, revoked key, removed member or incompatible grant stops the retry. A catalog failure marker alone gives no evidence that the server rejected a login.

WorkBuddy diagnostics separate desktop session sync, renewal, profile and quota requests, catalog selection and ACP authentication. When the running desktop owns the same session, Cockpit leaves renewal to it. A newer login for the same user and tenant can be adopted. A 401 from a profile request alone does not establish why a session ended.

If the original account is unavailable or rejects a request for quota, rate or authorization reasons before output begins, the service can select another eligible member. A partial response, an unresolved tool result or unverifiable history can prevent automatic recovery.

For a completed turn on the same platform, the gateway closes the old CLI and copies the current native conversation and its related files into the selected account’s isolated profile. It keeps the session ID and working directory. The new account can receive prior messages, attachments and tool activity. Login credentials, settings and live tool calls stay separate.

When you switch between WorkBuddy and Antigravity, the selected provider receives historical context with the current request. Cockpit selects the latest user message, latest assistant reply and initial request first, then fits additional messages and tool excerpts in chronological order. The text budget is at most 64,000 bytes and shrinks with available context. When returning to a native session, Cockpit skips the prefix only after validating the session position against the history.

If details are missing, a verified local client with the appropriate tools can supply them through the Codex app’s `mcp__codex_app__read_thread` tool. The model can discover it with `tool_search`. Codex handles tool permissions. The selected provider receives the requested results. Cockpit does not register a separate history tool or launch a second App Server to query history.

The handoff works even if the reader is unavailable. During automatic compaction, a summary request sent to `/responses` is handled separately from a pending tool call. Only text can become the summary. If the summary is empty, Cockpit uses available conversation excerpts. Missing results remain unknown. A new user turn can rebuild the upstream session without resubmitting historical tool requests.

With Codex desktop enhancements enabled, the existing quota button temporarily displays startup, connection, session recovery, rebuilding, history reads and waiting time. Both dedicated instances and verified local API Service clients use the same footer. A warm request appears only after 1.2 seconds. The button still opens quota details, and normal metrics return on output, cancellation or failure. Platform and account changes stay out of these clients’ responses and chat history.

The local API Service shows credits or quota windows for the account that last served this conversation successfully. Before the selected platform has served a request, multiple accounts are shown as pooled WorkBuddy credits or average Antigravity quotas. The overview retains the pool breakdown. Dedicated instances use their bound account. Speed and cache hits use the current conversation’s eligible completed requests, so they can include other models used in that chat. The footer omits unavailable measurements.

If a managed desktop request cannot start the required CLI, click the quota button to open the relevant setup in Cockpit Tools. WorkBuddy requires its desktop executable and bundled CLI. Antigravity uses the configured or detected `agy` executable. Setup and rechecking never resend a model request. After fixing the installation, retry in the same conversation. A missing runtime affects every account using it on this machine. The gateway keeps other providers available.

External API Service clients can still receive account change notices. Each API key can inherit the service setting, opt out or choose a level. Detailed notices show masked addresses and last recorded quota data. Full notices expose both email addresses, plans, quotas and reset times when available to anyone using that key. For compatible streaming clients, these messages may be saved in chat history. Non-streaming and structured responses use `metadata.cockpit_switch`.

Cockpit first uses the conversation supplied by the client. A managed loopback connection also has an encrypted profile grant tied to the current local provider key. Only a verified instance can read its own indexed Codex history for recovery. The gateway reads the relevant session, including the saved branch boundary, without modifying the Codex database. A thread ID or API key alone does not grant access to these files. The original session and thread identifiers are used without Codex account ID remapping.

For other API Service clients, keep the same API key scope and original thread ID or send the latest response ID. The gateway keeps a bounded, locally encrypted transcript per conversation for these clients. It can include prompts, replies, attachments and tool results. The encryption key is local. Native CLI working files can also contain conversation content. If both the available history and the previous session are missing, an ID alone cannot reconstruct the conversation.

### Controlling local ACP capacity

In **API Service → Routing options → ACP sessions**, the local listener shares a
pool of CLI sessions between WorkBuddy and Antigravity. Ordinary GPT requests
are not counted here. A resident session can be idle, executing, or waiting for
a tool result. Keeping a CLI warm uses memory but does not consume an execution
slot between requests.

- Set **resident** and **executing** limits independently (1–64, both initially
  8). Execution cannot exceed residency. Reducing a limit lets active work finish.
- A platform limit of 0 uses the shared execution ceiling. For example, with
  12 execution slots and a WorkBuddy cap of 10, WorkBuddy alone cannot occupy
  the last two. A pending tool can still require a resident slot.
- Per-account concurrency comes from the existing routing setting, with member
  overrides taking precedence. A blank override inherits; 0 removes only the
  account cap. Independent requests can use another eligible member when one
  is busy. An explicit member, an existing conversation or Single Account mode
  does not move to a different member just to bypass a busy slot.
- The capacity queue uses the routing wait time (0: no wait) and holds at most
  100 waiters. This is separate from serialization of turns on the same thread.
  Local capacity errors do not mean that the provider quota is exhausted.
- WorkBuddy and Antigravity retain idle sessions for 15 and 60 minutes by
  default. Zero retires an acknowledged idle session at the next idle check.
  **Release idle** retires only safe, idle sessions, not pending tool requests
  or undelivered replies. Process teardown is asynchronous. The next turn may
  need to reload a checkpoint.

### Context and storage

When rebuilding a long conversation, Cockpit reserves space for your latest request and sends recent messages with excerpts of tool activity. A missing older attachment does not block a new text question. A single message or tool result too large for the 8 MiB recovery cache keeps a text excerpt when possible. The cache can still lose older records as a conversation grows.

Cockpit forwards the official tool result without a separate 4 KiB check. The model can follow the returned turn and item cursors. If the receiving platform truncates a result, the instructions ask the model to request a smaller page and omit tool outputs. How much history the model actually reads depends on the client and model.

The service tracks total usage for a multi-step request separately from the latest model step sent to Codex. Catalogs use observed context windows when available and preserve explicit settings. A smaller target model or an already full session can still require compaction.

Data Management shows the space used by WorkBuddy and Antigravity session files and lets you preview cleanup. Clearing only the runtime cache keeps recovery records. Clearing those records too can prevent clients that send only a response ID from continuing. Automatic maintenance skips active sessions, removes inactive data after 30 days and reclaims older runtime files under pressure above 1 GiB. The size target is a soft limit. This cleanup leaves original Codex history in place.

The service card totals remaining credits separately per platform. Antigravity quota percentages are averages within each reported model window. Partial counts show the number of reports out of the active pool membership. Open the platform row for details.

## Existing connections

Cockpit imports eligible managed CLI and desktop directories into the instance registry in the background. Each existing home keeps its session files. Multiple homes for the same source can use different models or reasoning levels. User-created unrelated directories are left alone. When an upstream session is missing, recovery uses available client history or the locally encrypted compaction record. Credentials and an identifier alone cannot reconstruct missing history.
