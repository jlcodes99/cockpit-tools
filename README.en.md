# Cockpit Tools

English · [Portuguese (BR)](README.pt-br.md) · [한국어](README.ko.md) · [简体中文](README.md)

[![GitHub stars](https://img.shields.io/github/stars/jlcodes99/cockpit-tools?style=flat&color=gold)](https://github.com/jlcodes99/cockpit-tools)
[![GitHub downloads](https://img.shields.io/github/downloads/jlcodes99/cockpit-tools/total?style=flat&color=blue)](https://github.com/jlcodes99/cockpit-tools/releases)
[![GitHub release](https://img.shields.io/github/v/release/jlcodes99/cockpit-tools?style=flat)](https://github.com/jlcodes99/cockpit-tools/releases)
[![GitHub issues](https://img.shields.io/github/issues/jlcodes99/cockpit-tools)](https://github.com/jlcodes99/cockpit-tools/issues)

A **universal AI IDE account management tool**, currently supporting **Antigravity IDE**, **Codex**, **GitHub Copilot**, **Windsurf**, **Kiro**, **Cursor**, **Grok CLI**, **CodeBuddy**, **CodeBuddy CN**, **Qoder**, **Qoder CN**, **Trae**, **TraeWork**, **Trae CN**, **TraeWork CN**, **Zed**, **ZCode**, **T3 Code**, **Orca**, and **WorkBuddy AI**, with multi-instance parallel workflows.

> Designed to help users efficiently manage multiple AI IDE accounts, this tool supports one-click switching, quota monitoring, wake-up tasks, and multi-instance parallel runs, helping you fully utilize resources from different accounts.

**Features**: One-click Switch · Multi-account Management · Multi-instance · Quota Monitoring · Wake-up Tasks · Plugin Integration · GitHub Copilot Management · Windsurf Management · Kiro Management · Cursor Management · Grok CLI Management · CodeBuddy Management · CodeBuddy CN Management · Qoder / Qoder CN Management · Trae Suite Management · Zed Management · ZCode Management

**WorkBuddy AI** (macOS and Windows) supports browser sign-in, import from the desktop app or JSON, credit balance, and desktop account switching.

**Gemini Desktop** (macOS only) supports sign-in, quota and AI credit tracking, account switching and launch, and JSON import and export for account notes.

**T3 Code** offers one overview for linked provider accounts. Add, remove, or set a default account and check its subscription and available quota. When T3 Code is running, the composer can show the current account's quota.

**Orca** supports default-instance provider account bindings across nine supported platforms (including the local Codex API Service), workspace and per-agent runtime overrides, account proxy synchronization, importing local Orca Codex and Claude Code profiles, local Token Usage analytics, and Dashboard / system tray quota views.

**Languages**: Supports 18 languages

🇺🇸 English · 🇨🇳 简体中文 · 繁體中文 · 🇯🇵 日本語 · 🇩🇪 Deutsch · 🇪🇸 Español · 🇫🇷 Français · 🇮🇹 Italiano · 🇰🇷 한국어 · 🇧🇷 Português · 🇷🇺 Русский · 🇹🇷 Türkçe · 🇵🇱 Polski · 🇨🇿 Čeština · 🇸🇦 العربية · 🇻🇳 Tiếng Việt · 🇮🇩 Bahasa Indonesia

**Officially supported platforms**: macOS, Windows, and Linux.

---

## Sponsors

<table>
  <tr>
    <td width="120" align="center">
      <a href="https://apikey.fan/register?aff=COCKPIT">
        <img src="src/assets/icons/apikey-fun.png" alt="APIKEY.FUN" width="72" />
      </a>
    </td>
    <td>
      <a href="https://apikey.fan/register?aff=COCKPIT"><strong>APIKEY.FUN</strong></a> is a professional enterprise-grade AI relay focused on stable, efficient, and low-cost AI model API access for companies and individual developers. It supports popular models such as Claude, OpenAI, and Gemini, with prices as low as 7% of official pricing. <a href="https://apikey.fan/register?aff=COCKPIT"><strong>Register through the Cockpit link</strong></a>.
    </td>
  </tr>
  <tr>
    <td width="120" align="center">
      <a href="https://roxybrowser.cn?code=0326VTDA">
        <img src="src/assets/icons/roxybrowser.jpg" alt="RoxyBrowser" width="96" />
      </a>
    </td>
    <td>
      <a href="https://roxybrowser.cn?code=0326VTDA"><strong>RoxyBrowser</strong></a> is an anti-detect browser for multi-account operations and AI automation, supporting isolated browser fingerprint environments, Cookie / storage isolation, Roxy native residential IPs, team collaboration, and API / MCP automation. It helps users manage AI account matrices, reduce account association risk, and improve long-term stability. Register or purchase through the Cockpit <a href="https://roxybrowser.cn?code=0326VTDA"><strong>invite link</strong></a> to get a 10% fan discount.
    </td>
  </tr>
</table>

---

## Feature Overview

### 1. Dashboard

A brand new visual dashboard providing a one-stop status overview:

- **Sixteen-Platform Support**: Simultaneously displays Antigravity IDE, Codex, GitHub Copilot, Windsurf, Kiro, Cursor, Grok CLI, CodeBuddy, CodeBuddy CN, Qoder, Trae, TraeWork, Trae CN, TraeWork CN, Zed, and ZCode account status
- **Quota Monitoring**: Real-time view of remaining quotas and reset times for each model
- **Quick Actions**: One-click refresh, one-click wake-up
- **Visual Progress**: Intuitive progress bars showing quota consumption

> ![Dashboard Overview](docs/images/dashboard_overview.png)

> Screenshots updated on November 2, 2026, captured from Cockpit Tools v1.3.78 with account details hidden.

### 2. Antigravity Account Management

- **One account list**: Open the launch dialog from an account and choose Antigravity, Antigravity IDE, or the official CLI (`agy`). Switch accounts on its own or launch after switching. The CLI supports a working directory.
- **Shared sign-in**: Starting with IDE 2.6, the default IDE, the App in system credential mode, and `agy` using Google sign-in can share credentials. Older IDE versions use a separate local sign-in.
- **Separate CLI sign-in** — Choose an account → Antigravity CLI → **Use a separate CLI sign-in** → **Launch separately**. Keep account A on desktop while running B and C in separate official `agy` sessions (1.5.22 or newer). Each account has its own home folder, settings, history and local sign-in file. You can still choose the working directory. Moving an account to the recycle bin attempts to remove its sign-in file, leaving history and running processes alone. Shared sign-in remains the default.
- **Import accounts** using OAuth, refresh tokens, or plugin sync. Cockpit detects the sign-in method for each pasted token, text row, or JSON entry. It uses the official `agy` CLI to refresh and verify each account. If the CLI is missing or outdated, Cockpit submits legacy or unmarked tokens to Google OAuth and retrieves the account email from Google after a successful refresh. Unified sign-in still requires `agy`.
- **Wake-up Tasks**: Schedule AI model wake-ups to trigger quota reset cycles in advance

> ![Antigravity IDE Accounts](docs/images/antigravity_list.png)
>
> *(Wakeup Tasks)*
> ![Wakeup Tasks](docs/images/wakeup_detail.png)

#### 2.1 Antigravity Multi-Instance

Manage App and IDE instances separately from the same page. Use an instance’s launch button to choose a desktop instance for either client or open the CLI in a terminal.

Older IDE versions with separate SQLite sign-ins can run multiple instances under different accounts. Starting with IDE 2.6, instance directories separate projects and local settings while sharing sign-in credentials.

- **Isolated Accounts**: Older IDE versions with separate sign-ins can bind a different account to each instance
- **Parallel Projects**: Run multiple tasks/projects at the same time
- **Argument Isolation**: Custom instance directory and launch arguments

> ![Antigravity IDE Instances](docs/images/antigravity_instances.png)

### 3. Codex Account Management

- **Dedicated Support**: Optimized account management experience for Codex
- **Quota Display**: Clear display of Hourly and Weekly quota status
- **Plan Recognition**: Automatically identifies account Plan types (Basic, Plus, Team, etc.)
- **Native next-step predictions (Tab)**: An optional Codex enhancement for local API connections, disabled by default, using the current conversation’s provider and model with additional API usage. Save and restart the target Codex instance through Cockpit to apply it; see the [feature guide](docs/codex-native-predictions.md).
- **ChatGPT official authorization**: Link independent OpenAI Sign in with ChatGPT access to an existing Codex account in a dedicated dialog by choosing official access under API Service → Manage members (Add accounts). The authorization URL and manual callback field appear automatically on opening. Copy the link, use an incognito window or submit the callback manually. The authorization dialog can be cancelled; authorizing an unjoined account only saves access and does not add it to the service. Compact badges on cards and account rows highlight valid linked authorization regardless of API Service membership; service membership is shown separately. Selecting Official first in API Service prefers the linked official grant. Recoverable authorization, route or connection failures first try the same account’s original local OAuth route, then follow the existing pool rules within the current key’s scope. Local only preserves an explicit choice. Fallback retains the grant and still checks account, model, quota, concurrency and proxy limits. Requests with output or uncertain execution are not replayed. Eligibility rejection pauses the official route until a successful check or new authorization; transient failures use bounded backoff before trying official access again. Official access sends at the default speed, omitting Fast/Ultrafast overrides. This adaptation is not an authorization rejection and does not trigger fallback or pause the model. If an actual error later causes local fallback, the original speed selection is retained, subject to local upstream support. Logs identify the original speed, the official default-speed adaptation, source account, actual rejections, preflight or paused-route skips, local attempts, upstream request IDs and final results. Upstream tier feedback is kept separately without assuming acceleration. Pelican tests and manual or scheduled wakeups prefer the original account’s linked official third-party authorization, regardless of service membership or whether API Service is running. Unlinked accounts keep their existing route. Pelican and wakeups still report an unusable linked grant instead of silently using the original credential, switching accounts or generating again. Service members keep the original account identity. A row dropdown between the name and priority selects Official first or Local only without moving other fields. Choosing Official first reuses access or opens OAuth; success updates the draft and cancellation keeps the prior route. Checkboxes and Save never open a guide; Save commits membership and access together. This version removes automatic official-authorization prompts on startup, page entry and ordinary account additions, as well as new-feature reminders. Accounts without official access use the local gateway by default; explicit existing access modes are preserved. Names, plans, quotas and groups continue to use the original account data. Codex client sign-in, account switching and instance binding are unchanged. Both credential sets are encrypted separately and refresh automatically. Initial consent saves and binds access directly; authorization and joining require no model selection, wakeup or test inference. Removing a service member retains its grant and last access mode for reuse with renewal when needed. Authorization is an additional capability on the original account; rows offer only Authorize or Manage access. Management and reauthorization never automatically join the service. Switching connection methods retains membership, key scopes and priorities. Removing official access explicitly either switches to the local gateway or pauses the retained member. Pause affects only the current API Service: the Rust engine blocks new requests to the member without changing client sign-in. Only explicit service removal removes the member. Authorization checks do not generate replies. Website revocation is detected during a check, request or renewal; no live revocation notification is provided. Image generation is blocked on the official route. The Rust native engine uses the official public Responses HTTP/SSE endpoint and supports local function/custom tools, client tool discovery and returned tool results. Clients execute tools; the gateway does not perform local operations for them. Client WebSockets bridge to HTTP/SSE; continuation uses local history checked against the caller and account, while unknown `previous_response_id` values still require complete `input`. The plan route does not provide compact, audio or unsupported hosted tools. Unknown subscriptions are not labeled Free. Local request and token statistics cover this service only; review remaining plan usage and manage access in ChatGPT settings.
- **Tool Search in mixed pools**: If a third-party Responses account offers the same model ID without advertising Tool Search, Codex may inline tool definitions in the first request. To reserve that model for local Codex OAuth, open **Block Models** in API Service and add its ID (for example, `gpt-6.3-astra`) to each conflicting provider account. This applies across keys and leaves other models on those accounts available. To restrict just one client, give it a dedicated key and select compatible accounts under **Account Rotation Scope → Custom Account Pool**.
- **Automatic capability fallback**: If an account cannot handle a requested capability, API Service selects a compatible account within the current key’s authorized pool without a separate switch or backup list. Model mappings, quota and concurrency limits remain in effect; unknown capabilities first reach the current upstream, without paid probes. Switching sends necessary conversation content and consumes the destination account’s quota, with evidence retained in request details. Only definite pre-execution rejection with complete, safely portable history permits replacement. Partial or uncertain execution, private files, vector stores, containers and incompatible ciphertext are never discarded for a retry. Files, vector-store and container management endpoints are outside this feature.
- **Claude model gateways**: Select Anthropic Messages in Codex model providers, enter the gateway URL and key, and choose `x-api-key` or Bearer authentication. Import Claude Code settings or Desktop Gateway JSON from the clipboard, fetch model IDs or enter them manually, then add the corresponding API-key account to API Service. Models appear in the service catalog and managed Codex model picker. Claude protocol behavior follows CLIProxyAPI `9717e325`: Rust supports streaming replies, client tool discovery, function/custom/namespace and MCP tool results, web-search result/citation replay, `/responses/compact` and inline compaction. Search results are cached within caller, account and session scopes so replay can retain Claude-specific fields omitted by Codex history. Compaction uses the selected Claude model to summarize the context and retain reusable continuation state. Client tools such as terminal commands, file edits and multiple agents still execute in Codex under its permission controls. Structured outputs use format instructions without a strict JSON Schema guarantee; web search requires upstream tool support, and the Claude adapter does not add server-side capabilities such as image generation that the upstream does not provide.
- **API Service**: Runs exclusively in Rust inside the host, with Responses HTTP/SSE/WebSocket, context compaction, Chat Completions, Claude, Gemini and Ollama compatibility. Existing Go/legacy selections migrate automatically while retaining account pools, proxies, settings, ports, API keys and saved history. Instance gateways remain isolated by profile. The Go engine and engine switch are removed; no Go toolchain or sidecar is needed.
- **Request identity comparison**: Rust request details compare the client’s original `Session-Id` and `Thread-Id` with each upstream attempt’s headers, account and transport. This local diagnostic metadata remains when body snapshots are disabled or cleared. Missing client headers and uncollected historical data are shown separately; current settings never backfill old records. Header capture does not establish that the upstream received the request.
- **Automatic context continuation**: Rust automatically attempt continuation for historical conversations across account switches. Missing local ownership records alone no longer block requests; caller, account-pool permissions and profile isolation remain enforced. Complete Responses history is preserved unchanged, including reasoning, compaction, tool and subagent ciphertext plus `item.id` and `call_id`, without decryption, removal or replacement by summaries. Self-contained `input` can create a new upstream Session/Thread on an authorized target while retaining the client thread. Incremental requests use valid upstream state, complete checkpoints or WebSocket history; missing context or explicit upstream rejection can still cause failure while preserving original history. Rust registers message ciphertext ownership before forwarding completed official agent communication tool calls. Historical communication ciphertext without local records also attempts automatic continuation; new continuation ownership is saved only after a valid completed response. Rust retains plaintext/ciphertext history in local `codex_native_api/identity.sqlite`; instance gateways use `native-identity.sqlite` in each profile’s isolated directory, independently of body diagnostics and snapshots. Limits remain 8 MiB per checkpoint, 64 MiB and 128 checkpoints overall; eviction preserves session and ciphertext ownership records. Replay may increase input tokens. Upstream acceptance of ciphertext across accounts still needs validation with real requests. Failure does not replace successful generations, which survive upgrades and restarts. A new upstream conversation does not change the target account’s identity.
- **Voice proxying**: Supports native Codex backend realtime routes and `/transcribe`, plus `/v1/audio/transcriptions`, `/v1/audio/translations`, `/v1/audio/speech` and aliases without `/v1`. OAuth transcription uses the ChatGPT backend: the compatible endpoint supports `file`, `language`, and JSON/text output; `model` is a compatibility field and the backend chooses the actual model. Timestamped subtitles, streaming transcription and other audio operations require an API-key provider supporting those APIs. Native `/transcribe` retains its multipart fields; API-key forwarding defaults to `gpt-4o-mini-transcribe` when that request omits a model. Requests are limited to 26 MiB and two minutes; uploaded audio is excluded from request snapshots. Only requests actually sent to the local gateway are handled. Configuring a model provider does not reroute clients that still use the official transcription service or enable a microphone restricted by the client itself. OAuth transcription may be rejected upstream, including `403 cloudflare challenge`; local adaptation cannot guarantee upstream acceptance. Codex clients bound to API Service retain native dictation controls and transcription. Their visibility and availability depend on the client’s native capabilities and settings; Cockpit does not take over dictation or force-enable the microphone. The official realtime voice button still requires ChatGPT sign-in. Gateway realtime routing selects OAuth credentials from the account pool independently of the linked account; API-key realtime routing is not enabled.

> ![Codex Accounts](docs/images/codex_list.png)

For ACP agents reporting positive context occupancy through the Codex API, read `metadata.cockpit_acp_context_used` and optionally `metadata.cockpit_acp_context_window` on the Responses object (for streams, see `response.metadata` in `response.completed`). Both are decimal strings in tokens. Missing values mean unknown. These gauges can appear without per-inference `usage` and must be excluded from billing.

#### 3.1 Codex Multi-Instance

**Windows plugin sign-in**  Windows may open the default instance for a browser callback to `codex://`. If the initiating instance stays disconnected and the default instance logs `pending_state_missing`, start and finish the connection with the intended account in the default instance. For GitHub access in a separate instance, configure and authorize GitHub MCP Server (STDIO) there. This leaves the desktop GitHub plugin disconnected. Keep callback URLs private.

**Codex loses connectivity when Cockpit exits**  For direct sign-in with an official account, select **Use client settings** in the account proxy settings and restart the Codex instance. **Force direct** also works on networks that allow direct access. Instances bound to the local API service still need Cockpit running to handle requests.

Codex also supports parallel multi-instance usage. For example, open two Codex instances, bind different accounts, and handle different projects independently.

- **Isolated Accounts**: Each instance binds a different account and runs independently
- **Parallel Projects**: Run multiple tasks/projects at the same time
- **Argument Isolation**: Custom instance directory and launch arguments
- **Batch resume** lets you choose **All sessions running before shutdown** in Multi-Instance → Session resume. Enable it for a desktop instance and enter a prompt. When Cockpit switches accounts, restarts the instance, or stops and later starts it, it checks foreground and background sessions individually. Only turns interrupted by that stop and still pending receive a prompt. Finished, superseded, active and waiting tasks are skipped.
- **Automatic switching during tasks** is off by default. With auto-switch and launch on switch enabled for the default desktop, turn it on in Quick Settings. When a quota threshold is reached and an eligible account is available, the countdown lets you cancel or wait for idle. This switch targets interrupted sessions using the enabled resume prompt or a default prompt. The original four targets keep their behavior for other operations.

Launch progress shows each result. Cancel pending prompts or retry an individual session after a confirmed failure. Check the original session if delivery is uncertain. Cockpit never resends an unconfirmed submission. These options require a desktop started by Cockpit. Incomplete activity checks defer automatic switching.

> ![Codex Instances](docs/images/codex_instances.png)

### 4. GitHub Copilot Account Management

- **Account Import**: OAuth, Token/JSON import
- **Quota View**: Inline Suggestions / Chat messages usage and reset time
- **Plan Recognition**: Auto-detects Free / Individual / Pro / Business / Enterprise tiers
- **Batch Operations**: Tags and bulk actions

#### 4.1 GitHub Copilot Multi-Instance

Manage VS Code Copilot instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: Each instance uses its own user data directory
- **Quick Lifecycle**: Start/stop/force stop instances
- **Window Control**: Open instance windows and close all instances

### 5. Windsurf Account Management

- **Account Import**: OAuth, Token/JSON import, and local import
- **Quota View**: Shows Plan, User Prompt credits, Add-on prompt credits, and cycle information
- **Batch Operations**: Tags and bulk actions
- **Switch Injection**: Supports injecting and launching Windsurf after account switch

#### 5.1 Windsurf Multi-Instance

Manage Windsurf instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: Each instance uses its own user data directory
- **Quick Lifecycle**: Start/stop/force stop instances
- **Window Control**: Open instance windows and close all instances

### 6. Kiro Account Management

- **Account Import**: OAuth, Token/JSON import, and local import
- **Quota View**: Shows Plan, User Prompt credits, Add-on prompt credits, and cycle information
- **Batch Operations**: Tags and bulk actions
- **Switch Injection**: Supports injecting and launching Kiro after account switch

#### 6.1 Kiro Multi-Instance

Manage Kiro instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: Each instance uses its own user data directory
- **Quick Lifecycle**: Start/stop/force stop instances
- **Window Control**: Open instance windows and close all instances

### 7. Cursor Account Management

- **Account Import**: OAuth, Token/JSON import, and local import
- **Quota View**: Shows Total Usage, Auto + Composer, API Usage, On-Demand, and cycle information
- **Batch Operations**: Tags and bulk actions
- **Switch Injection**: Supports injecting and launching Cursor after account switch

#### 7.1 Cursor Multi-Instance

Manage Cursor instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: Each instance uses its own user data directory
- **Quick Lifecycle**: Start/stop/force stop instances
- **Window Control**: Open instance windows and close all instances


### 8. Grok CLI Account Management

- **OAuth Authorization**: Supports xAI's official OIDC device flow and saves the account after browser verification completes
- **Use with the Codex API service**: Authorize the account from **Grok CLI**, then open **Codex → API Service → Add Account**. Filter by **Grok**, select the account, and save. Cockpit creates a provider entry bound to the Grok account and prepares its xAI credentials for the service.
- **API Keys and Third-Party Endpoints**: Supports official xAI API keys plus OpenAI-compatible third-party `Base URL` and model IDs; configuration is written to an account-specific `config.toml`, while the key is injected only into the corresponding CLI process at launch
- **Import and Redacted Export**: Imports official credentials from the default `~/.grok/auth.json` or supplied JSON; account-page exports and generic account backups omit access/refresh tokens, cannot restore a sign-in, and require a separate official `auth.json` import when migrating
- **Real Account Switching**: Writes the selected account to the default `~/.grok/auth.json` in Grok CLI's official registry format while preserving other registry scopes in the file
- **Quota and Plan**: Queries the official billing/user/subscriptions endpoints, displays cycle, usage, product quotas, and the raw plan value, and records Grok Code access
- **Token Maintenance**: Supports automatic access-token refresh, refresh-token rotation, and quota alerts

#### 8.1 Grok CLI Multi-Instance

The default Grok CLI instance normally uses the official `~/.grok` directory directly and starts without setting `GROK_HOME`; managed instances use separate directories. API-key accounts, including third-party endpoints, always launch with an account-specific `GROK_HOME` so an official OAuth session cannot take credential precedence.

- **Account Binding**: The default instance can follow the current account, while each managed instance can bind a different account
- **Runtime Isolation**: Managed instances keep their `auth.json`, `config.toml`, working directories, and launch arguments separate
- **Terminal Lifecycle**: Generate or execute terminal launch commands, stop instances, and close all instances
- **Directory Protection**: Non-default instances are confined to the default managed root and moved to the trash when deleted; external paths from legacy configuration are only unregistered and are never written to or deleted

### 9. CodeBuddy Account Management

- **Account Import**: OAuth and Token/JSON import
- **Quota View**: quota query, cycle details, and extra-credit display
- **Batch Operations**: tags and bulk actions
- **Switch Injection**: supports injecting and launching CodeBuddy after account switch

#### 8.1 CodeBuddy Multi-Instance

Manage CodeBuddy instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: Each instance uses its own user data directory
- **Quick Lifecycle**: Start/stop/force stop instances
- **Window Control**: Open instance windows and close all instances

### 10. CodeBuddy CN Account Management

- **Account Import**: supports OAuth, Token/JSON import, and local-client import
- **Quota View**: shows plan and usage status, with a shortcut to open detailed quota information on the official web page
- **Batch Operations**: supports tags and bulk actions
- **Switch Injection**: supports writing local auth state back and launching CodeBuddy CN after account switch
- **Desktop and CLI launch**: Choose the desktop app or CLI from a saved account. The CLI remembers its working directory and offers installation instructions when needed.

#### 9.1 CodeBuddy CN Multi-Instance

Manage CodeBuddy CN instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: each instance uses its own user data directory
- **Quick Lifecycle**: start/stop/force stop instances
- **Window Control**: open instance windows and close all instances

#### CLI

- Start the official `codebuddy` CLI from an account in either CodeBuddy or CodeBuddy CN. Install [CodeBuddy Code CLI](https://www.codebuddy.ai/docs/cli/installation) first.
- Switch to CLI under Multi-Instance in the matching version to manage named instances. Each instance has its own working directory and CLI configuration.

### 11. Qoder Account Management

- **Account Import**: supports local import and JSON import
- **Quota View**: shows Credits usage, remaining credits, and raw plan values
- **Batch Operations**: supports tags, filters, export, and batch delete/refresh
- **Switch Injection**: supports injecting and launching Qoder after account switch

#### 10.1 Qoder Multi-Instance

Manage Qoder instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: each instance uses its own user data directory
- **Quick Lifecycle**: start/stop/force stop instances
- **Window Control**: open instance windows and close all instances

### 12. Trae Account Management

- **Account Import**: supports local import and JSON import
- **Quota View**: shows raw plan values, USD spent/total budget, and reset time
- **Batch Operations**: supports tags, filters, export, and batch delete/refresh
- **Trae Suite**: supports local import and switch injection for the default clients of Trae, TraeWork, Trae CN, and TraeWork CN; they appear independently by default and can be grouped manually in Top Layout
- **Switch Injection**: supports writing back local auth state using each client's real on-disk rules and launching the target client

#### 11.1 Trae Multi-Instance

Manage original Trae client instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: each instance uses its own user data directory
- **Quick Lifecycle**: start/stop/force stop instances
- **Window Control**: open instance windows and close all instances

### 13. Zed Account Management

- **Account Import**: Supports official OAuth sign-in, JSON import, and importing the current local sign-in state
- **Usage View**: Shows subscription status, Edit Predictions, Token Spend, Spend Limit, and billing period end
- **Batch Operations**: Supports tags, filters, export, and batch delete/refresh
- **Switch Injection**: Applies the selected account back to the official Zed client using the client's real local persistence rules and restarts the client when needed

### 14. ZCode Account Management

- **Official Sign-in**: With ZCode closed, complete Z.ai or BigModel OAuth in Cockpit's built-in authorization window; it captures the official `zcode://` callback directly and saves the account
- **Import and Export**: Read encrypted local credentials from `~/.zcode/v2/credentials.json`, import or export JSON, and back up accounts
- **Quota View**: Query subscription plans and per-model quotas while preserving raw plan values
- **Batch Operations**: Tags, search, plan filters, export, and batch delete/refresh
- **Real Account Switching**: Encrypt and write the selected account back using ZCode's official credential format

#### 13.1 ZCode Multi-Instance

Manage ZCode instances with separate Electron user data, session data, and ZCode data directories.

- **Account Binding**: Bind a different account to each instance or follow the current account
- **Isolated Runtime**: Instance credentials and application data remain separate
- **Lifecycle Controls**: Start, stop, focus, and close all managed instances

### 15. General Settings

- **Personalized Settings**: Theme switching, language settings, auto-refresh interval
- **Platform Controls**: Centralized Grok CLI/CodeBuddy CN/Qoder/Trae suite/Zed/ZCode platform and quota-alert settings

> ![Settings](docs/images/settings_page.png)

---

## Security & Privacy (Plain-English)

These are the most common security questions answered directly:

- **This is a local desktop tool**: it does not require a separate cloud account for this project, and it does not rely on a project-hosted cloud account storage.
- **Data is mainly stored on your machine**:
  - `~/.cockpit_tools`: accounts across platforms, shared settings, logs, backups, and instance settings; development uses `~/.cockpit_tools_dev`, and `COCKPIT_TOOLS_DATA_DIR` can select a custom directory
  - Optional main window styles: create a UTF-8 `custom.css` file (up to 256 KiB) in the active data directory and restart. Move it aside and restart to restore the default styles. Only use CSS you trust, as it can hide or alter important prompts. The loader skips symlinks and files containing backslashes, `@import`, or resource references such as `url()`.
  - Existing installations automatically gain the new directory entry in the background through a Unix symbolic link or Windows directory junction to `~/.antigravity_cockpit` / `~/.antigravity_cockpit_dev`. No manual migration is required. The physical legacy directory and existing instance paths remain intact, and both entries access the same data. The current session keeps its original path; subsequent launches use the new entry. If link creation fails, the legacy directory remains in use. If both names identify separate directories, the legacy directory remains in use without automatic merging or overwriting
  - Managed instances default to `instances/<platform>` in the shared directory. On Windows, some platforms use `%APPDATA%\.cockpit_tools\instances\<platform>`, with the same automatic compatibility for legacy directories. Custom directories stay unchanged
  - `~/.codex`: official Codex current login `auth.json`
  - `~/.grok`: the official Grok CLI default instance and current sign-in `auth.json`
  - `~/.zcode/v2`: ZCode encrypted credentials for the current official sign-in and quota cache
  - Saved 2FA entries and query history are encrypted in `mfa_vault.sqlite` under the application data directory. Saved APIKEY.FUN keys are stored in the encrypted `apikey_fun_vault.json` file. The encryption material lives in a private key file in the same application data directory, and old WebView data is retained during migration.
  - system application data under `com.jlcodes.cockpit-tools`: host WebView state and related data; historical `com.antigravity.cockpit-tools` directories are used only for legacy data imports
- **Grok CLI credentials are not encrypted**: access and refresh tokens are stored locally as plaintext JSON and rely primarily on operating-system account isolation and local file permissions. On Unix systems, credential directories are set to `0700` and credential files to `0600`. Redacted exports contain no tokens and cannot serve as sign-in backups.
- **WebSocket is local-only by default**: binds to `127.0.0.1`, default port `19528`; you can disable it or change the port in Settings.
  Fallback ports also bind only to `127.0.0.1`. WSL plugins cannot connect via the Windows host’s LAN or virtual adapter address. Run the plugin on Windows or use a WSL network configuration that supports Windows loopback access.
- **When network access happens**: OAuth login, token refresh, quota fetching, update checks, and other official API requests.
- **macOS privacy permission prompts**: after you start Codex/agent from Cockpit Tools, if an agent-run shell command accesses protected folders such as Desktop, Documents, Downloads, or Photos, macOS may show the request as "Cockpit Tools would like to access...". This happens because those commands are child processes launched by Cockpit Tools, so macOS attributes the request to the host app; it does not by itself mean the Cockpit Tools main process is actively scanning those folders. Grant access only when you trust the current agent task and the commands it is going to run. If unsure, deny the prompt or run the project from a normal working directory first.
- **Practical safety tips**:
  1. If you do not need plugin integration, disable WebSocket.
  2. Do not share your full user directory directly; redact token files before backup/share.
  3. On shared/public computers, remove accounts and quit the app after use.

### WebSocket account-switch API

`request.switch_account` can explicitly select the Antigravity client. Omitting `runtime_target`, or setting it to `"antigravity_ide"`, selects the IDE. IDE 2.6 and later use shared credentials and reload the account by restarting when launch is enabled. Older IDE versions keep the existing launch and seamless-switch settings.

To switch the Antigravity desktop app and the `agy` CLI that shares its system credential, send:

```json
{"type":"request.switch_account","payload":{"account_id":"<account-id>","request_id":"x","runtime_target":"antigravity","launch_on_switch":false}}
```

- `runtime_target: "antigravity"`: reuses desktop authentication rules; version 2.0 and later write the system credential and synchronize the desktop fallback file `~/.gemini/jetski-standalone-oauth-token` and the initialized `agy` session. Credential files preserve `id_token` and use `0600` permissions on Unix. Older desktop App versions write local SQLite login state. The current account, default-instance binding and switch notification are updated only after the credential and fallback writes succeed. A fallback synchronization failure explicitly reports that the system credential was written and asks you to retry.
- `launch_on_switch`: only supported with `"antigravity"`. The default `false` leaves clients running as is, and a running desktop app may pick up the account on its next start. Explicit `true` starts or restarts only the desktop app. IDE requests use the saved implicit launch preference and seamless-switch setting.
- `request_id`: optional; when supplied, receives the corresponding `response.success` or `response.error`. Unsupported targets, credential-write failures and concurrent desktop switches return errors instead of success. A launch failure after a successful credential switch is explicitly reported as a launch error. Invalid targets return `WS_SWITCH_TARGET_INVALID`; supplying a launch policy for an IDE request returns `WS_SWITCH_LAUNCH_POLICY_INVALID`. Concurrent desktop switches return `ANTIGRAVITY_SWITCH_BUSY`, and account-preparation timeouts return `ANTIGRAVITY_SWITCH_PREPARATION_TIMEOUT`.
- `ANTIGRAVITY_SWITCH_STATE_SAVE_FAILED` means the client credential changed but saving Tools' current-account state failed; retry the switch. A shared sign-in updates the default bindings for both clients.

## Settings Guide (Beginner Friendly)

If you want a stable setup with minimal tuning, follow the "Recommended" values.

### General Settings

| Setting | What it does (simple) | Recommended | When to change |
| --- | --- | --- | --- |
| Display Language | Changes UI language | Your native/comfortable language | Only if current language is hard to read |
| Theme | Light/dark appearance | System | Use dark mode for long night sessions |
| Window Close Behavior | What happens when clicking close | Ask every time | Choose "Minimize to tray" if you want background running |
| Antigravity IDE Auto Refresh | Periodically updates Antigravity IDE quota | 5-10 minutes | Use 2 minutes if you need near real-time updates |
| Codex Auto Refresh | Periodically updates Codex quota | 5-10 minutes | Same as above |
| GitHub Copilot Auto Refresh | Periodically updates GitHub Copilot quota | 5-10 minutes | Same as above |
| Windsurf Auto Refresh | Periodically updates Windsurf quota | 5-10 minutes | Same as above |
| Kiro Auto Refresh | Periodically updates Kiro quota | 5-10 minutes | Same as above |
| Cursor Auto Refresh | Periodically updates Cursor quota | 5-10 minutes | Same as above |
| Grok CLI Auto Refresh | Periodically refreshes tokens and updates quota | 5-10 minutes | Same as above |
| CodeBuddy Auto Refresh | Periodically updates CodeBuddy quota | 5-10 minutes | Same as above |
| CodeBuddy CN Auto Refresh | Periodically updates CodeBuddy CN quota | 5-10 minutes | Same as above |
| Qoder Auto Refresh | Periodically updates Qoder quota | 5-10 minutes | Same as above |
| Trae Auto Refresh | Periodically updates Trae suite account quota | 5-10 minutes | Same as above |
| Zed Auto Refresh | Periodically updates Zed quota | 5-10 minutes | Same as above |
| Data Directory | Where account/config files are stored | Keep default | Only for troubleshooting or backups |
| Antigravity IDE/Codex/VS Code/Windsurf/Kiro/Cursor/Grok CLI/CodeBuddy/CodeBuddy CN/Qoder/Trae/Zed/OpenCode App Path | Manually set executable path | Leave empty (auto-detect) | Change only if auto-detect fails or you use custom install paths |
| Auto-restart OpenCode on Codex switch | Sync OpenCode auth after Codex switch | ON if you use OpenCode; otherwise OFF | Enable for frequent Codex switching with OpenCode |

Notes:
- Smaller refresh intervals mean more frequent requests.
- If quota-reset wake-up tasks are enabled, some minimum refresh limits may apply (UI will show hints).

### Network Settings

| Setting | What it does (simple) | Recommended | Risk / Notes |
| --- | --- | --- | --- |
| WebSocket Service | Real-time local integration for plugins/clients | OFF if not needed | Still local-only (`127.0.0.1`) when enabled |
| Preferred Port | Listening port for WebSocket | Default `19528` | Change only on conflict; restart required after save |
| Current Running Port | The actual active port | Read-only info | May differ if preferred port is occupied |

### 3 Ready-to-Use Presets

1. **Stable default**: 10-min refresh, WebSocket OFF (if no plugin), keep default paths.  
2. **Frequent switching**: 2-5 min refresh, WebSocket ON if needed, OpenCode sync ON.  
3. **Security-first**: WebSocket OFF, do not share user directory, remove unused accounts regularly.  

---



---

## Installation Guide

### Option A: Manual Download (Recommended)

Go to [GitHub Releases](https://github.com/jlcodes99/cockpit-tools/releases) to download the package for your system:

*   **macOS**: `.dmg` (Apple Silicon & Intel)
*   **Windows x64**: `_x64_en-US.msi` (recommended), `_x64-setup.exe`, or `x64-portable.zip` (extract and run)
*   **Windows ARM64**: `_arm64-setup.exe`

Extract the Windows portable archive and run the included `Cockpit Tools.exe` (or the bundled main executable). Windows 10/11 with the Microsoft Edge WebView2 Runtime is required. Accounts and settings remain in the current Windows user's data directory and are not moved with the ZIP folder. To update, download the new portable ZIP, quit the old version, extract the entire archive and launch from the new folder.
*   **Linux**: `.deb` (Debian/Ubuntu), `.rpm`, or `.AppImage`

Ubuntu 20.04 cannot install the current `.deb` because its repositories lack `libwebkit2gtk-4.1-0`. The current x64 AppImage binary requires glibc 2.34, and Ubuntu 20.04 provides glibc 2.31. Use Ubuntu 24.04 LTS. See the [Ubuntu 24.04 build guide](docs/build-wsl2-ubuntu24.md) for building from source.

### Option B: Install with Homebrew (macOS)

> Homebrew is required.

```bash
brew tap jlcodes99/cockpit-tools https://github.com/jlcodes99/cockpit-tools
brew install --cask cockpit-tools
```

The macOS release pipeline requires Apple Developer ID signing and notarization; normal installation does not need `--no-quarantine`. Previously published unsigned versions do not become signed retroactively.

If Homebrew says the app already exists (e.g. `already an App at '/Applications/Cockpit Tools.app'`), remove the old app and install again:

```bash
rm -rf "/Applications/Cockpit Tools.app"
brew install --cask cockpit-tools
```

Or force overwrite the existing app:

```bash
brew install --cask --force cockpit-tools
```

### 🛠️ Troubleshooting

#### Missing local projects after switching Codex accounts?

Check the view selector at the top left of the desktop app. If it shows ChatGPT (Work), switch back to **Codex** and check the project list before adding folders again. The two views can show different projects.

If a conversation title appears but the messages are missing, check which instance and `CODEX_HOME` were in use before and after the switch. Sidebar entries and project sections hold references. Check the original instance and its backups for the messages before replacing any directories.

#### Why does Codex lose connectivity when I quit Cockpit?

For a regular subscription account, choose **Use client settings** in its proxy settings and restart Codex to use its own network settings. If the instance connects to API Service or a local protocol gateway, keep that service running. Changing the account proxy leaves the client's API endpoint unchanged.

#### Why can't I move an active conversation to a specific account?

Return to automatic selection so the original account can finish pending tool calls. To switch accounts immediately, start a new conversation. When reporting an error, include the error code, time and whether a plugin was active. Omit messages and tokens.

#### How can I check unexpected Codex quota usage?

Compare **Quota history → Details**, provider usage and the API Service request log in the same time zone. Filter by account, instance and source. Check internal scheduling, wakeups and account tests. Session Usage and the gateway can record the same request, so adding their totals may double-count usage. The gateway only sees requests routed through it. Redact email addresses, IPs and keys before sharing times, models, statuses and usage.

#### How does WSL sync differ from the isolated WSL command?

With WSL sync enabled and a directory configured, starting the default Windows instance with API Service also syncs its connection settings to that directory in the background. WSL must be able to reach the local service. **Isolated WSL command** selects a separate directory for the CLI in that terminal. It requires a separate first login and leaves desktop WSL connections unchanged.

#### Windows: Codex setup incomplete

For the specific `helper_sandbox_lock_failed` / `.sandbox-bin` access-denied failure, see the [temporary Codex sandbox recovery guide](docs/codex-windows-sandbox-recovery.md). This is an upstream Codex issue; the recovery tool is read-only by default and offers explicit ownership repair with rollback.

#### macOS says "App is damaged and can't be opened"?

The new macOS release pipeline verifies Developer ID signatures, Apple notarization and stapled tickets for the app, updater archive and final DMG. A normal first-launch confirmation that the app was downloaded from the Internet may still appear.

If the warning persists, download a version explicitly marked as signed and notarized from the [official Releases](https://github.com/jlcodes99/cockpit-tools/releases), verify `SHA256SUMS.txt`, and reinstall. Historical unsigned packages, local development builds and modified apps may still be blocked. Do not assume that a security warning is a false alarm; normal installation does not require disabling Gatekeeper or removing quarantine attributes. When reporting a persistent issue, include the version, processor architecture and full message.

---

## Development & Build

### Prerequisites

- Node.js v18+
- npm v9+
- Rust (Tauri runtime)

### Install Dependencies

```bash
npm install
```

### Development Mode

```bash
npm run tauri dev
```

### Build

```bash
npm run tauri build
```

### Command line

The macOS and Windows desktop packages include `cockpit-cli`. Go to **Settings → About → Command-line tools**, select **Install command**, and use **Add to PATH** if needed. Open a new terminal and run the verification command shown in settings.

Download `cockpit-cli_<version>_linux_<architecture>.tar.gz` from a [GitHub Release](https://github.com/jlcodes99/cockpit-tools/releases) with CLI assets. Choose `x86_64` or `aarch64`, extract the archive, and run `./cockpit-cli list codex --json`. Release builds use Ubuntu 22.04 (x86_64) and Ubuntu 24.04 (aarch64). The CLI requires the system OpenSSL 3 runtime and runs without a desktop environment.

You can also run it from source. Scripts can read JSON from stdout with `--json` and check the nonzero exit code and stderr on failure.

```bash
cargo run --locked --package cockpit-cli -- list codex --json
cargo run --locked --package cockpit-cli -- switch codex "your-account-id" --json
cargo run --locked --package cockpit-cli -- switch cursor "your-account-id" --json
```

#### Headless quota queries

Read saved accounts without starting the desktop app. Set `COCKPIT_TOOLS_DATA_DIR` for a custom data directory. Pass `codex`, `cursor`, `copilot` or `antigravity`, or omit the platform to query all four.

```bash
cockpit-cli quota --json
cockpit-cli quota codex --refresh --json
```

The default reads saved data (`cached`). Add `--refresh` to query providers with existing credentials (`live`). Results stay in this process and the active account is unchanged. Codex API keys have no quota windows. Online queries skip Codex accounts requiring reauthentication, disabled Antigravity accounts and accounts on either platform with a per-account proxy.

Check each account's `status`. A skipped or unsuccessful refresh returns `stale` with cached data or `failed` without it. Missing or unsupported data is `unavailable`. Each window reports `usedPercent`. JSON timestamps (`updatedAt`, `resetAt`) are Unix seconds or `null` when unknown.

#### Account automation

Run these commands as the same user on the machine running a Cockpit Tools desktop app with a matching automation protocol version. If you use a development profile or custom data directory, point the CLI at that same configuration. The Codex API Service can stay off.

```bash
cockpit-cli account platforms --json
cockpit-cli account list codex --json
cockpit-cli account quota codex "account-id" --json
cockpit-cli account quota codex "account-id" --refresh --json
cockpit-cli account switch cursor "account-id" --json
cockpit-cli account list codebuddy_cn --json
cockpit-cli account list codebuddy_cn_cli --json
cockpit-cli account quota codebuddy_cn_cli "account-id" --refresh --json
cockpit-cli account switch codebuddy_cn_cli "account-id" --json
cockpit-cli api-service members --json
cockpit-cli api-service add "codex-account-id" --json
cockpit-cli api-service remove "service-member-account-id" --json
cockpit-cli pelican start "codex-account-id-1" "codex-account-id-2" --prompt "shared test prompt" --model "gpt-6.3-astra" --effort low --json
cockpit-cli pelican providers --json
cockpit-cli pelican start "codex-account-id" --mode fingerprint --model "gpt-6.3-astra" --fingerprint-tokenizer --json
cockpit-cli pelican start --mode fingerprint --provider-target "provider-id:api-key-id:model-id" --fingerprint-image --json
cockpit-cli pelican active --json
cockpit-cli pelican get "batch-id" --json
cockpit-cli pelican history --json
cockpit-cli pelican cancel "batch-id" --json
cockpit-cli account tags "codex-account-id" --add "正常" --remove "降智" --json
cockpit-cli account groups --json
cockpit-cli account group add "正常" "codex-account-id" --json
cockpit-cli account group remove "正常" "codex-account-id" --json
cockpit-cli account group move --from "降智" --to "正常" "codex-account-id" --json
```

- `account platforms` lists the supported target IDs. `account list` returns account IDs, display details, original plan names, and tags. Use an exact account ID from the selected target for quota and switching.
- `account quota` reads saved quota data. Use `--refresh` for accounts that support live refresh. The response has a `quota.status` of `available`, `stale`, `failed`, or `unavailable`. The fields in `quota.data` depend on the platform.
- `account switch <target> <account ID> --json` runs the target client's normal account switch. Add `--launch` to explicitly start or restart it, for example `cockpit-cli account switch codex <account ID> --launch --json`. Run `cockpit-cli account codex-status --json` to verify the default Codex instance's binding and running state. Check the returned `effect`, `warnings`, or error code.
- `cockpit-cli t3code instances --json` lists T3 Code instances. `cockpit-cli t3code providers --json` shows the default instance's provider bindings, eligible accounts, and cached quota. `cockpit-cli t3code switch antigravity <account ID> --json` changes the default Antigravity provider account. Use `--instance` for a named T3 Code instance or `--provider` for a provider instance. An account already bound to a parallel provider can be queued for promotion.
- `account list` for either `codebuddy_cn` or `codebuddy_cn_cli` lists all saved Chinese-site accounts with cached credit summaries. Both targets return the same `account quota` response with `platform` set to `codebuddy_cn`. Use `--refresh` to fetch fresh data. `quota.data` includes the remaining credits, the credits expiring within 24 hours, and the next known expiry in epoch milliseconds. `unlimited: true` means the account has unlimited quota. `expiryComplete: false` means expiry data is incomplete.
- Both queries include `rateLimit` from existing model probe results and associated local WorkBuddy logs. Entries include the model when known, the expected reset time `resetAtMs`, and the confirmed recovery time `recoveredAtMs`. `reset_elapsed` means the expected reset time passed and recovery is pending confirmation. `not_observed` means there are no recent records. `unavailable` means the records could not be read. Queries do not trigger a model probe.
- `account switch codebuddy_cn_cli` requires CodeBuddy Code CLI to be installed and a running Cockpit desktop version that supports this target. Use an account ID from the list to launch the Chinese-site CLI in Cockpit's configured terminal. The selection applies to that launch only. `cli_launch_dispatched` means the launch command was handed to the terminal.
- `api-service members` returns the global member list with member and source IDs, routing mode, and paused status. `add` adds saved Codex accounts under the existing local access rules and reports added IDs and skip reasons. `remove` takes the member's `accountId`, reports the IDs it removed, and keeps the saved accounts.
- `pelican start <account ID>... --prompt <prompt> --model <model> --effort <effort> [--concurrency N] --json` starts a Codex account test (Pelican test) in the desktop app and returns the batch ID immediately; the test consumes quota on the selected accounts. Add `--mode fingerprint` to run the model fingerprint detector instead: `--fingerprint-image` uses rendered prompt images, `--fingerprint-tokenizer` enables differential tokenizer probes, and repeatable `--provider-target "provider-id:api-key-id:model-id"` selects saved model-provider targets (provider-only tests do not need account IDs and may omit `--model`). Fingerprint tests ignore `--prompt` and may omit `--effort`. `pelican providers --json` lists saved provider, API-key and model targets without returning secrets. `pelican active`, `pelican get <batch ID>`, and `pelican history` inspect progress and results. `pelican cancel <batch ID>` stops a test. Benchmark tests require a desktop app that advertises `pelican_tests_v1`; fingerprint tests and the provider list require `pelican_fingerprint_v1`.
- `account tags <account ID>... --add <tag> --remove <tag> --json` updates one or more Codex accounts' tags. Supply at least one `--add` or `--remove`. Tags are trimmed, lowercased, limited to 20 characters, and deduplicated; other existing tags are preserved. `account groups --json` lists Codex groups and member account IDs. `account group add/remove/move` changes membership by group ID or unique group name. Add and remove preserve other group memberships. Move uses `--from` and `--to`, transfers only selected accounts currently in the source group, and preserves unrelated groups. These operations require a desktop app that advertises `codex_account_organization_v1`.
- The new commands write JSON to stdout. Use `--json` for compact, single-line output. Failures use a nonzero exit code and stderr. The original top-level `list` and `switch` retain their existing standalone platform support.

#### Local MCP and Agent Skill

After installing the CLI, use **Copy setup prompt** to configure MCP and the Skill together in an AI client on the same computer. The individual setup prompts are also available. `check_connection` in MCP or `cockpit-cli doctor --json` verifies the connection to the Cockpit desktop app for the configured data profile.

On macOS or Windows, install or update the command under **Settings → About → Command-line tools**, then copy the **Codex MCP** or **MCP JSON** configuration into your client. To configure a local MCP client manually, launch `cockpit-cli mcp` using the absolute path to the CLI. For example, in Codex:

```bash
codex mcp add cockpit-tools -- "/absolute/path/to/cockpit-cli" mcp
```

Account operations use the Cockpit desktop app running on the same machine, under the same OS user and data profile. The tools list platforms and accounts, read stored quota, request live refreshes, switch accounts, start, inspect and stop Codex account tests, and list, add or remove Codex API Service members. `list_platforms` also works against the CLI's own supported target list. Switches can start or restart clients and return the actual effect and warnings.

Select **Export skill** to save `SKILL.md`, or run `cockpit-cli skill` to get the same [cockpit-local skill](skills/cockpit-local/SKILL.md). Save the file in a `cockpit-local` skill directory used by your client. The skill can use the connected MCP server or invoke the equivalent CLI commands with `--json`.

---

## Star History

[![Star History Chart](https://api.star-history.com/svg?repos=jlcodes99/cockpit-tools&type=Date)](https://star-history.com/#jlcodes99/cockpit-tools&Date)

---

## Sponsor

If you find this project useful, consider supporting it here: [☕ Donate](docs/DONATE.en.md)

Every bit of support helps sustain open-source development. Thank you!

---

## 👥 Core Contributors

Thank you to the developers who have helped shape Cockpit Tools.

<table>
  <tr>
    <td align="center" width="16%"><a href="https://github.com/puzi12138"><img src="https://github.com/puzi12138.png?size=120" width="60" alt="" /><br /><sub>puzi12138</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/fx-an"><img src="https://github.com/fx-an.png?size=120" width="60" alt="" /><br /><sub>fx-an</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/Jonesxq"><img src="https://github.com/Jonesxq.png?size=120" width="60" alt="" /><br /><sub>Jonesxq</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/lcpdeb"><img src="https://github.com/lcpdeb.png?size=120" width="60" alt="" /><br /><sub>lcpdeb</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/xhrxgr"><img src="https://github.com/xhrxgr.png?size=120" width="60" alt="" /><br /><sub>xhrxgr</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/kin001"><img src="https://github.com/kin001.png?size=120" width="60" alt="" /><br /><sub>kin001</sub></a></td>
  </tr>
  <tr>
    <td align="center" width="16%"><a href="https://github.com/xdd666t"><img src="https://github.com/xdd666t.png?size=120" width="60" alt="" /><br /><sub>xdd666t</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/CLBF5201314"><img src="https://github.com/CLBF5201314.png?size=120" width="60" alt="" /><br /><sub>CLBF5201314</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/Ac-spider"><img src="https://github.com/Ac-spider.png?size=120" width="60" alt="" /><br /><sub>Ac-spider</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/mikessslx"><img src="https://github.com/mikessslx.png?size=120" width="60" alt="" /><br /><sub>mikessslx</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/whisperLiang"><img src="https://github.com/whisperLiang.png?size=120" width="60" alt="" /><br /><sub>whisperLiang</sub></a></td>
    <td align="center" width="16%"><a href="https://github.com/SkyblueeeLabs"><img src="https://github.com/SkyblueeeLabs.png?size=120" width="60" alt="" /><br /><sub>SkyblueeeLabs</sub></a></td>
  </tr>
</table>

[View all contributors →](https://github.com/jlcodes99/cockpit-tools/graphs/contributors)

---

## Acknowledgments

- Antigravity account switching logic references: [Antigravity-Manager](https://github.com/lbjlaq/Antigravity-Manager)
- The Codex API service integrates CLIProxyAPI. Codex Live WebRTC/sideband support, Responses WebSocket state safety, canonical token accounting v2, Multi-Agent V2 compatibility, Grok CLI accounts and OAuth, Grok `apply_patch` protocol compatibility, and account-pool error classification and recovery boundaries reference its open-source implementation: [router-for-me/CLIProxyAPI](https://github.com/router-for-me/CLIProxyAPI) (MIT)
- Third-party provider presets and model mapping for Codex, Claude CLI, and Claude Desktop Gateway, along with the approach to aggregating actual usage from session JSONL files, reference: [CC Switch](https://github.com/farion1231/cc-switch)
- The optional Claude sign-in helper runtime is based on: [Electron](https://github.com/electron/electron)
- Codex account proxies use [Mihomo](https://github.com/MetaCubeX/mihomo) as a separate process for supported Clash nodes and groups. Configuration semantics for node options, nested groups, and built-in blocking policies, local connection-log APIs, health checks, and failover design reference its official source and documentation. Users explicitly download or import the engine; the host installer does not bundle it. This does not imply an official partnership.

Thanks to the authors of these projects for their open-source contributions! If these projects have helped you, please give them a ⭐ Star to show your support!
---

## License

This project is licensed under [CC BY-NC-SA 4.0](https://creativecommons.org/licenses/by-nc-sa/4.0/).

- Allowed: personal learning, research, and non-commercial use/modification (with attribution and share-alike obligations).
- Not allowed: any commercial use without authorization (including internal commercial operations, external paid services, paid product integration, or resale/redistribution for profit).
- Commercial license: contact the author for a separate written commercial license and pricing.

---

## Disclaimer

This project is for personal learning and research purposes only. By using this project, you agree to:

- Not use this project for any commercial purposes without prior written authorization from the author
- Bear all risks and responsibilities of using this project
- Comply with relevant terms of service and laws and regulations

The project author is not responsible for any direct or indirect losses arising from the use of this project.
