<a name="top"></a>

# Cockpit Tools · User guide

[简体中文](guide.md) · **English** · [한국어](guide.ko.md) · [Português](guide.pt-br.md)

[← Project home](../README.en.md) · [Screenshots & demos](screenshots.en.md) · [Download](https://github.com/jlcodes99/cockpit-tools/releases/latest)

[Quick start](#start) · [Installation](#install) · [Accounts and platforms](#platforms) · [Codex API Service](#api) · [Tools](#tools) · [Settings](#settings) · [Data and privacy](#privacy) · [Troubleshooting](#troubleshooting) · [CLI, MCP and skills](#cli) · [Development and build](#development)

<a name="start"></a>

## Quick start

1. Choose a platform in the sidebar. Select **Add Account** to sign in or import an account.
2. Check the current account and its next reset in **Workspace**. Open **Accounts** to compare two accounts.
3. For parallel projects, open **Instances** on a supported platform and choose a working directory and account for each instance.

Switch between Modern and Classic in **Settings → Appearance → Interface layout**. Both layouts share your accounts and settings.

[Workspace ↗](screenshots.en.md#workspace) · [Compare accounts ↗](screenshots.en.md#account-library) · [Classic dashboard ↗](screenshots.en.md#dashboard-overview)

<a name="install"></a>

## Installation

[GitHub Releases](https://github.com/jlcodes99/cockpit-tools/releases)

| Operating system | [Download](https://github.com/jlcodes99/cockpit-tools/releases/latest) |
| --- | --- |
| macOS | `.dmg` · Apple Silicon / Intel |
| Windows x64 | `_x64_en-US.msi` (recommended) · `_x64-setup.exe` · `x64-portable.zip` (portable) |
| Windows ARM64 | `_arm64-setup.exe` |
| Linux | `.deb` · `.rpm` · `.AppImage` |

Extract the Windows portable archive and run the included `Cockpit Tools.exe` (or the bundled main executable). Windows 10/11 with the Microsoft Edge WebView2 Runtime is required. Accounts and settings remain in the current Windows user's data directory and are not moved with the ZIP folder. To update, download the new portable ZIP, quit the old version, extract the entire archive and launch from the new folder.

Ubuntu 20.04 cannot install the current `.deb` because its repositories lack `libwebkit2gtk-4.1-0`. The current x64 AppImage binary requires glibc 2.34, and Ubuntu 20.04 provides glibc 2.31. Use Ubuntu 24.04 LTS. See the [Ubuntu 24.04 build guide](build-wsl2-ubuntu24.md) for building from source.

### Install with Homebrew on macOS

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

<a name="platforms"></a>

## Accounts and platforms

Names follow the development build, with earlier labels in parentheses. Grok Build and Grok CLI are separate entries.

| Category | Platforms and tools |
| --- | --- |
| Coding assistants | [Codex](#codex) · [Antigravity / Antigravity IDE / agy](#antigravity) · [Claude Code / Claude Desktop](#claude) · [GitHub Copilot](#copilot) |
| Editors and terminals | [Devin (Windsurf)](#devin) · [Grok Build (Cursor)](#grok-build) · [Grok CLI](#grok) · [CodeBuddy CLI](#codebuddy-cli) · [Kiro](#kiro) · [Zed](#zed) · [ZCode](#zcode) |
| CodeBuddy / Qoder | [CodeBuddy](#codebuddy) · [WorkBuddy Code CN (CodeBuddy CN)](#workbuddy-code-cn) · [Qoder](#qoder) · [Qoder CN](#qoder-cn) |
| Trae family | [Trae](#trae) · [TraeWork](#trae) · [Trae CN](#trae) · [TraeWork CN](#trae) |
| Desktop apps | [Gemini Desktop](#gemini) (macOS only) · [WorkBuddy](#workbuddy) · [WorkBuddy AI](#workbuddy-ai) (macOS and Windows) · [MiniMax Code](#minimax) |
| Linked accounts | [T3 Code](#t3code) · [Orca](#orca) · [Codex API Service](#api) |

<a name="codex"></a>

### Codex

- **Pins and image sources.** Choose **Pin** in an account’s overflow menu to move it up in the list. API routing stays the same. Filter image sources by tag. Click a tag on an account to select or clear all filtered matches across pages.
- **Quota Display**: Clear display of five-hour and weekly quota status
- **Plan Recognition**: Automatically identifies account Plan types (Basic, Plus, Team, etc.)
- **Native next-step predictions (Tab)**: An optional Codex enhancement for local API connections, disabled by default, using the current conversation’s provider and model with additional API usage. Save and restart the target Codex instance through Cockpit to apply it; see the [feature guide](codex-native-predictions.md).

[Codex accounts ↗](screenshots.en.md#codex-list)

<a name="codex-instances"></a>

#### Codex Multi-Instance

**Windows plugin sign-in**  Windows may open the default instance for a browser callback to `codex://`. If the initiating instance stays disconnected and the default instance logs `pending_state_missing`, start and finish the connection with the intended account in the default instance. For GitHub access in a separate instance, configure and authorize GitHub MCP Server (STDIO) there. This leaves the desktop GitHub plugin disconnected. Keep callback URLs private.

**Codex loses connectivity when Cockpit exits**  For direct sign-in with an official account, select **Use client settings** in the account proxy settings and restart the Codex instance. **Force direct** also works on networks that allow direct access. Instances bound to the local API service still need Cockpit running to handle requests.

Codex also supports parallel multi-instance usage. For example, open two Codex instances, bind different accounts, and handle different projects independently.

- **Isolated Accounts**: Each instance binds a different account and runs independently
- **Parallel Projects**: Run multiple tasks/projects at the same time
- **Argument Isolation**: Custom instance directory and launch arguments
- **Batch resume** lets you choose **All sessions running before shutdown** in Multi-Instance → Session resume. Enable it for a desktop instance and enter a prompt. When Cockpit switches accounts, restarts the instance, or stops and later starts it, it checks foreground and background sessions individually. Only turns interrupted by that stop and still pending receive a prompt. Finished, superseded, active and waiting tasks are skipped.
- **Automatic switching during tasks** is off by default. With auto-switch enabled for the default desktop, turn it on in Quick Settings. Quota auto-switch restarts the default desktop only if it is already running and leaves it closed otherwise. When a quota threshold is reached and an eligible account is available, the countdown lets you cancel or wait for idle. This switch targets interrupted sessions using the enabled resume prompt or a default prompt. The original four targets keep their behavior for other operations.

Launch progress shows each result. Cancel pending prompts or retry an individual session after a confirmed failure. Check the original session if delivery is uncertain. Cockpit never resends an unconfirmed submission. These options require a desktop started by Cockpit. Incomplete activity checks defer automatic switching.

[Codex instances ↗](screenshots.en.md#codex-instances)

<a name="api"></a>

### Codex API Service

Open API Service in the sidebar and add accounts to the Account Pool. Check the Base URL and access scope in Overview, manage credentials in Client Keys and inspect requests in Stats & Logs.

[Codex API Service ↗](screenshots.en.md#codex-api-service)

<details>
<summary>Engine and supported protocols</summary>

Runs exclusively in Rust inside the host, with Responses HTTP/SSE/WebSocket, context compaction, Chat Completions, Claude, Gemini and Ollama compatibility. Existing Go/legacy selections migrate automatically while retaining account pools, proxies, settings, ports, API keys and saved history. Instance gateways remain isolated by profile. The Go engine and engine switch are removed; no Go toolchain or sidecar is needed.

</details>

<details>
<summary>ChatGPT official authorization</summary>

Link independent OpenAI Sign in with ChatGPT access to an existing Codex account in a dedicated dialog by choosing official access under API Service → Manage members (Add accounts). The authorization URL and manual callback field appear automatically on opening. Copy the link, use an incognito window or submit the callback manually.

The authorization dialog can be cancelled; authorizing an unjoined account only saves access and does not add it to the service. Compact badges on cards and account rows highlight valid linked authorization regardless of API Service membership; service membership is shown separately. Selecting Official first in API Service prefers the linked official grant.

Recoverable authorization, route or connection failures first try the same account’s original local OAuth route, then follow the existing pool rules within the current key’s scope. Local only preserves an explicit choice. Fallback retains the grant and still checks account, model, quota, concurrency and proxy limits. Requests with output or uncertain execution are not replayed.

Eligibility rejection pauses the official route until a successful check or new authorization; transient failures use bounded backoff before trying official access again. Official access sends at the default speed, omitting Fast/Ultrafast overrides. This adaptation is not an authorization rejection and does not trigger fallback or pause the model.

If an actual error later causes local fallback, the original speed selection is retained, subject to local upstream support. Logs identify the original speed, the official default-speed adaptation, source account, actual rejections, preflight or paused-route skips, local attempts, upstream request IDs and final results.

Upstream tier feedback is kept separately without assuming acceleration. Pelican tests and manual or scheduled wakeups prefer the original account’s linked official third-party authorization, regardless of service membership or whether API Service is running. Unlinked accounts keep their existing route. Pelican and wakeups still report an unusable linked grant instead of silently using the original credential, switching accounts or generating again.

Service members keep the original account identity. A row dropdown between the name and priority selects Official first or Local only without moving other fields. Choosing Official first reuses access or opens OAuth; success updates the draft and cancellation keeps the prior route. Checkboxes and Save never open a guide; Save commits membership and access together.

This version removes automatic official-authorization prompts on startup, page entry and ordinary account additions, as well as new-feature reminders. Accounts without official access use the local gateway by default; explicit existing access modes are preserved. Names, plans, quotas and groups continue to use the original account data.

Codex client sign-in, account switching and instance binding are unchanged. Both credential sets are encrypted separately and refresh automatically. Initial consent saves and binds access directly; authorization and joining require no model selection, wakeup or test inference. Removing a service member retains its grant and last access mode for reuse with renewal when needed.

Authorization is an additional capability on the original account; rows offer only Authorize or Manage access. Management and reauthorization never automatically join the service. Switching connection methods retains membership, key scopes and priorities. Removing official access explicitly either switches to the local gateway or pauses the retained member.

Pause affects only the current API Service: the Rust engine blocks new requests to the member without changing client sign-in. Only explicit service removal removes the member. Authorization checks do not generate replies. Website revocation is detected during a check, request or renewal; no live revocation notification is provided.

Image generation is blocked on the official route. The Rust native engine uses the official public Responses HTTP/SSE endpoint and supports local function/custom tools, client tool discovery and returned tool results. Clients execute tools; the gateway does not perform local operations for them. Client WebSockets bridge to HTTP/SSE; continuation uses local history checked against the caller and account, while unknown `previous_response_id` values still require complete `input`.

The plan route does not provide compact, audio or unsupported hosted tools. Unknown subscriptions are not labeled Free. Local request and token statistics cover this service only; review remaining plan usage and manage access in ChatGPT settings.

</details>

<details>
<summary>Tool Search in mixed pools</summary>

If a third-party Responses account offers the same model ID without advertising Tool Search, Codex may inline tool definitions in the first request. To reserve that model for local Codex OAuth, open **Block Models** in API Service and add its ID (for example, `gpt-6.3-astra`) to each conflicting provider account. This applies across keys and leaves other models on those accounts available.

To restrict just one client, give it a dedicated key and select compatible accounts under **Account Rotation Scope → Custom Account Pool**.

</details>

<details>
<summary>Automatic capability fallback</summary>

If an account cannot handle a requested capability, API Service selects a compatible account within the current key’s authorized pool without a separate switch or backup list. Model mappings, quota and concurrency limits remain in effect; unknown capabilities first reach the current upstream, without paid probes. Switching sends necessary conversation content and consumes the destination account’s quota, with evidence retained in request details.

Only definite pre-execution rejection with complete, safely portable history permits replacement. Partial or uncertain execution, private files, vector stores, containers and incompatible ciphertext are never discarded for a retry. Files, vector-store and container management endpoints are outside this feature.

</details>

<details>
<summary>Claude model gateways</summary>

Select Anthropic Messages in Codex model providers, enter the gateway URL and key, and choose `x-api-key` or Bearer authentication. Import Claude Code settings or Desktop Gateway JSON from the clipboard, fetch model IDs or enter them manually, then add the corresponding API-key account to API Service. Models appear in the service catalog and managed Codex model picker.

Claude protocol behavior follows CLIProxyAPI `9717e325`: Rust supports streaming replies, client tool discovery, function/custom/namespace and MCP tool results, web-search result/citation replay, `/responses/compact` and inline compaction. Search results are cached within caller, account and session scopes so replay can retain Claude-specific fields omitted by Codex history.

Compaction uses the selected Claude model to summarize the context and retain reusable continuation state. Client tools such as terminal commands, file edits and multiple agents still execute in Codex under its permission controls. Structured outputs use format instructions without a strict JSON Schema guarantee; web search requires upstream tool support, and the Claude adapter does not add server-side capabilities such as image generation that the upstream does not provide.

</details>

<details>
<summary>Request identity comparison</summary>

Rust request details compare the client’s original `Session-Id` and `Thread-Id` with each upstream attempt’s headers, account and transport. This local diagnostic metadata remains when body snapshots are disabled or cleared. Missing client headers and uncollected historical data are shown separately; current settings never backfill old records. Header capture does not establish that the upstream received the request.

</details>

<details>
<summary>Automatic context continuation</summary>

Rust automatically attempt continuation for historical conversations across account switches. Missing local ownership records alone no longer block requests; caller, account-pool permissions and profile isolation remain enforced. Complete Responses history is preserved unchanged, including reasoning, compaction, tool and subagent ciphertext plus `item.id` and `call_id`, without decryption, removal or replacement by summaries.

Self-contained `input` can create a new upstream Session/Thread on an authorized target while retaining the client thread. Incremental requests use valid upstream state, complete checkpoints or WebSocket history; missing context or explicit upstream rejection can still cause failure while preserving original history. Rust registers message ciphertext ownership before forwarding completed official agent communication tool calls.

Historical communication ciphertext without local records also attempts automatic continuation; new continuation ownership is saved only after a valid completed response. Rust retains plaintext/ciphertext history in local `codex_native_api/identity.sqlite`; instance gateways use `native-identity.sqlite` in each profile’s isolated directory, independently of body diagnostics and snapshots.

Limits remain 8 MiB per checkpoint, 64 MiB and 128 checkpoints overall; eviction preserves session and ciphertext ownership records. Replay may increase input tokens. Upstream acceptance of ciphertext across accounts still needs validation with real requests. Failure does not replace successful generations, which survive upgrades and restarts.

A new upstream conversation does not change the target account’s identity.

</details>

<details>
<summary>Voice proxying</summary>

Supports native Codex backend realtime routes and `/transcribe`, plus `/v1/audio/transcriptions`, `/v1/audio/translations`, `/v1/audio/speech` and aliases without `/v1`. OAuth transcription uses the ChatGPT backend: the compatible endpoint supports `file`, `language`, and JSON/text output; `model` is a compatibility field and the backend chooses the actual model.

To generate effects, ambience or music, use [Sound in ChatGPT or Codex](https://help.openai.com/en/articles/20001764-generating-sound-in-chatgpt-and-codex) where available. OpenAI does not currently offer Sound through the API. The `/v1/audio/speech` endpoint handles text-to-speech with compatible providers. Switching API keys does not enable Sound.

Timestamped subtitles, streaming transcription and other audio operations require an API-key provider supporting those APIs. Native `/transcribe` retains its multipart fields; API-key forwarding defaults to `gpt-4o-mini-transcribe` when that request omits a model. Requests are limited to 26 MiB and two minutes; uploaded audio is excluded from request snapshots.

Only requests actually sent to the local gateway are handled. Configuring a model provider does not reroute clients that still use the official transcription service or enable a microphone restricted by the client itself. OAuth transcription may be rejected upstream, including `403 cloudflare challenge`; local adaptation cannot guarantee upstream acceptance.

Codex clients bound to API Service retain native dictation controls and transcription. Their visibility and availability depend on the client’s native capabilities and settings; Cockpit does not take over dictation or force-enable the microphone. The official realtime voice button still requires ChatGPT sign-in. Gateway realtime routing selects OAuth credentials from the account pool independently of the linked account; API-key realtime routing is not enabled.

</details>

<a name="antigravity"></a>

### Antigravity / Antigravity IDE / agy

- **One account list**: Open the launch dialog from an account and choose Antigravity, Antigravity IDE, or the official CLI (`agy`). Switch accounts on its own or launch after switching. The CLI supports a working directory.
- **Shared sign-in**: Starting with IDE 2.6, the default IDE, the App in system credential mode, and `agy` using Google sign-in can share credentials. Older IDE versions use a separate local sign-in.
- **Separate CLI sign-in** — Choose an account → Antigravity CLI → **Use a separate CLI sign-in** → **Launch separately**. Keep account A on desktop while running B and C in separate official `agy` sessions (1.5.22 or newer). Each account has its own home folder, settings, history and local sign-in file. You can still choose the working directory. Moving an account to the recycle bin attempts to remove its sign-in file, leaving history and running processes alone. Shared sign-in remains the default.
- **Import accounts** using OAuth, refresh tokens, or plugin sync. Cockpit detects the sign-in method for each pasted token, text row, or JSON entry. It uses the official `agy` CLI to refresh and verify each account. If the CLI is missing or outdated, Cockpit submits legacy or unmarked tokens to Google OAuth and retrieves the account email from Google after a successful refresh. Unified sign-in still requires `agy`.
- **Wake-up Tasks** Choose accounts, models and schedules, then check task status and recent runs.

Automatic switching follows only selected, connected Linux x64 hosts in Antigravity. When using VS Code Remote-SSH with Windows, sign in to the Antigravity extension in the remote window. Run `agy --app_data_dir=antigravity login --status` in that terminal to check the profile, then verify the account shown by the extension. Keep credential files and login codes private. See [Google’s SSH sign-in instructions](https://antigravity.google/docs/install/?tab=cli).

[Antigravity accounts ↗](screenshots.en.md#antigravity-list) · [Wakeup tasks ↗](screenshots.en.md#wakeup-detail)

Session Usage groups local token records by model, conversation and workspace. Quota forecasts use past usage and known reset times. Days without enough data remain unknown. Scheduled wakeups send model requests that may consume quota or trigger verification.

[Antigravity session usage ↗](screenshots.en.md#antigravity-usage) · [Quota forecast ↗](screenshots.en.md#antigravity-forecast)

#### Antigravity Multi-Instance

Manage App and IDE instances separately from the same page. Use an instance’s launch button to choose a desktop instance for either client or open the CLI in a terminal.

Older IDE versions with separate SQLite sign-ins can run multiple instances under different accounts. Starting with IDE 2.6, instance directories separate projects and local settings while sharing sign-in credentials.

- **Isolated Accounts**: Older IDE versions with separate sign-ins can bind a different account to each instance
- **Parallel Projects**: Run multiple tasks/projects at the same time
- **Argument Isolation**: Custom instance directory and launch arguments

[Antigravity instances ↗](screenshots.en.md#antigravity-instances)

[↑ Contents](#top)

<a name="claude"></a>

### Claude Code / Claude Desktop

Select Claude Code or Claude Desktop on the Claude page to manage accounts and model providers. Desktop accounts also show subscription status.

<a name="gemini"></a>

### Gemini Desktop

**Gemini Desktop** (macOS only) supports sign-in, quota and AI credit tracking, account switching and launch, and JSON import and export for account notes.

<a name="workbuddy"></a>

### WorkBuddy

WorkBuddy and WorkBuddy AI have separate account lists. Pick the client you use. Earlier versions label WorkBuddy Code CN as CodeBuddy CN.

<a name="workbuddy-ai"></a>

### WorkBuddy AI

**WorkBuddy AI** (macOS and Windows) supports browser sign-in, import from the desktop app or JSON, credit balance, and desktop account switching.

<a name="minimax"></a>

### MiniMax Code

Manage accounts, review quota and check in on the MiniMax Code page.

<a name="t3code"></a>

### T3 Code

**T3 Code** offers one overview for linked provider accounts. Add, remove, or set a default account and check its subscription and available quota. When T3 Code is running, the composer can show the current account's quota.

<a name="orca"></a>

### Orca

**Orca** supports default-instance provider account bindings across nine supported platforms (including the local Codex API Service), workspace and per-agent runtime overrides, account proxy synchronization, importing local Orca Codex and Claude Code profiles, local Token Usage analytics, and Dashboard / system tray quota views.

<a name="copilot"></a>

### GitHub Copilot

- **Account Import**: OAuth, Token/JSON import
- **Quota View**: Inline Suggestions / Chat messages usage and reset time
- **Plan Recognition**: Auto-detects Free / Individual / Pro / Business / Enterprise tiers
- **Batch Operations**: Tags and bulk actions

#### GitHub Copilot Multi-Instance

Manage VS Code Copilot instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: Each instance uses its own user data directory
- **Quick Lifecycle**: Start/stop/force stop instances
- **Window Control**: Open instance windows and close all instances

<a name="devin"></a>

### Devin (Windsurf)

- **Account Import**: OAuth, Token/JSON import, and local import
- **Quota View**: Shows Plan, User Prompt credits, Add-on prompt credits, and cycle information
- **Batch Operations**: Tags and bulk actions
- **Switch Injection**: Supports injecting and launching Devin after account switch

#### Devin Multi-Instance

Manage Devin instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: Each instance uses its own user data directory
- **Quick Lifecycle**: Start/stop/force stop instances
- **Window Control**: Open instance windows and close all instances

<a name="kiro"></a>

### Kiro

- **Account Import**: OAuth, Token/JSON import, and local import
- **Quota View**: Shows Plan, User Prompt credits, Add-on prompt credits, and cycle information
- **Batch Operations**: Tags and bulk actions
- **Switch Injection**: Supports injecting and launching Kiro after account switch

#### Kiro Multi-Instance

Manage Kiro instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: Each instance uses its own user data directory
- **Quick Lifecycle**: Start/stop/force stop instances
- **Window Control**: Open instance windows and close all instances

<a name="grok-build"></a>

### Grok Build (Cursor)

- **Account Import**: OAuth, Token/JSON import, and local import
- **Quota View**: Shows Total Usage, Auto + Composer, API Usage, On-Demand, and cycle information
- **Batch Operations**: Tags and bulk actions
- **Switch Injection**: Supports injecting and launching Grok Build after account switch

#### Grok Build Multi-Instance

Manage Grok Build instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: Each instance uses its own user data directory
- **Quick Lifecycle**: Start/stop/force stop instances
- **Window Control**: Open instance windows and close all instances

<a name="grok"></a>

### Grok CLI

- **OAuth Authorization**: Supports xAI's official OIDC device flow and saves the account after browser verification completes
- **Use with the Codex API service**: Authorize the account from **Grok CLI**, then open **Codex → API Service → Add Account**. Filter by **Grok**, select the account, and save. Cockpit creates a provider entry bound to the Grok account and prepares its xAI credentials for the service.
- **API Keys and Third-Party Endpoints**: Supports official xAI API keys plus OpenAI-compatible third-party `Base URL` and model IDs; configuration is written to an account-specific `config.toml`, while the key is injected only into the corresponding CLI process at launch
- **Cursor sign-in.** Sign in through the unified Grok CLI, then choose the local import option. Cockpit keeps the Cursor session distinct from any older xAI login in the same `auth.json`. Use the official CLI for Cursor session renewal and quota checks. The Codex API service requires an xAI sign-in.
- **Import and export.** Import `~/.grok/auth.json` or select a JSON file. A full account export **contains sign-in credentials** and can be imported again. Keep it private and out of issue reports.
- **Real Account Switching**: Writes the selected account to the default `~/.grok/auth.json` in Grok CLI's official registry format while preserving other registry scopes in the file
- **Quota and Plan**: Queries the official billing/user/subscriptions endpoints, displays cycle, usage, product quotas, and the raw plan value, and records Grok Code access
- **Token Maintenance**: Supports automatic access-token refresh, refresh-token rotation, and quota alerts

#### Grok CLI Multi-Instance

The default Grok CLI instance normally uses the official `~/.grok` directory directly and starts without setting `GROK_HOME`; managed instances use separate directories. API-key accounts, including third-party endpoints, always launch with an account-specific `GROK_HOME` so an official OAuth session cannot take credential precedence.

- **Account Binding**: The default instance can follow the current account, while each managed instance can bind a different account
- **Runtime Isolation**: Managed instances keep their `auth.json`, `config.toml`, working directories, and launch arguments separate
- **Terminal Lifecycle**: Generate or execute terminal launch commands, stop instances, and close all instances
- **Directory Protection**: Non-default instances are confined to the default managed root and moved to the trash when deleted; external paths from legacy configuration are only unregistered and are never written to or deleted

<a name="codebuddy"></a>

### CodeBuddy

- **Account Import**: OAuth and Token/JSON import
- **Quota View**: quota query, cycle details, and extra-credit display
- **Batch Operations**: tags and bulk actions
- **Switch Injection**: supports injecting and launching CodeBuddy after account switch

#### CodeBuddy Multi-Instance

Manage CodeBuddy instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: Each instance uses its own user data directory
- **Quick Lifecycle**: Start/stop/force stop instances
- **Window Control**: Open instance windows and close all instances

<a name="workbuddy-code-cn"></a>

### WorkBuddy Code CN (CodeBuddy CN)

- **Account Import**: supports OAuth, Token/JSON import, and local-client import
- **Quota View**: shows plan and usage status, with a shortcut to open detailed quota information on the official web page
- **Batch Operations**: supports tags and bulk actions
- **Switch Injection**: supports writing local auth state back and launching WorkBuddy Code CN after account switch
- **Desktop and CLI launch**: Choose the desktop app or CLI from a saved account. The CLI remembers its working directory and offers installation instructions when needed.

#### WorkBuddy Code CN Multi-Instance

Manage WorkBuddy Code CN instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: each instance uses its own user data directory
- **Quick Lifecycle**: start/stop/force stop instances
- **Window Control**: open instance windows and close all instances

#### CLI

- Start the official `codebuddy` CLI from an account in either CodeBuddy or WorkBuddy Code CN. Install [CodeBuddy Code CLI](https://www.codebuddy.ai/docs/cli/installation) first.
- For independent WeChat sign-in, project-specific terminals and session resumption, open the **CodeBuddy CLI** platform below.

<a name="codebuddy-cli"></a>

### CodeBuddy CLI

1. Open **CodeBuddy CLI** from **More platforms** or quick navigation. Choose **Add account** and sign in to a personal CodeBuddy China account with WeChat. The first sign-in requires Node.js and npm. If needed, Cockpit installs the official CodeBuddy Code 2.192.0 package in its own directory.
2. Choose **Start** from an account card, list or the account library. The dialog defaults to **CodeBuddy CLI**. Pick a working directory and a terminal, then run the CLI. Each login has a separate home and remembers its own working directory. Your default terminal account stays unchanged. Copied launch commands contain no login token.
3. The same dialog offers **T3 Code** for account linking and **Codex** for a launch preview. Both use the selected CLI login without requiring shared API pool membership. Existing independent CLI logins keep working. Desktop-only accounts need a separate CLI sign-in.

**Accounts.** Expand the account guide to see how sign-in, local storage and network requests work. Edit tags and notes in either view, search by name, tag or note, and select accounts to add to groups. Moving an account to the recycle bin suspends automatic refresh, new launches and new links. Restoring it preserves its local login, sessions and instance settings. Reauthorize if the login has expired.

**Sessions.** Pick a CLI account. Search by title or working directory and expand a folder to copy a session ID or resume a chat in a terminal. Cockpit uses the original account and working directory. The default view only includes sessions with an available working directory. If a project moved, open **Unavailable folders**, expand the project and choose **Use another folder**. Select an existing working directory to continue with a copy on the same account. The original transcript stays intact. This action does not restore project files. The list comes from that account’s local CLI transcripts. Refresh to check for recent changes from open terminals.

**Instances.** Name an instance and choose its CLI account and existing working directory. You can copy, edit, launch or remove instances. For example, start separate frontend and backend terminals for one account. They share a login and start separate conversations. Removing an instance only removes its launch settings. Project files and sessions stay on disk.

**Credits.** Cards show Tencent’s total balance, known categories and credits expiring within 24 hours when available. Open credit details for the time, model and credits used on the five most recent charges. The CLI refresh interval is shared between the platform dialog and general settings. It is independent of the desktop app and API pool. Disabling automatic refresh still allows manual checks and one check at sign-in.

<a name="qoder"></a>

### Qoder

- **Account Import**: supports local import and JSON import
- **Quota View**: shows Credits usage, remaining credits, and raw plan values
- **Batch Operations**: supports tags, filters, export, and batch delete/refresh
- **Switch Injection**: supports injecting and launching Qoder after account switch

#### Qoder Multi-Instance

Manage Qoder instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: each instance uses its own user data directory
- **Quick Lifecycle**: start/stop/force stop instances
- **Window Control**: open instance windows and close all instances

<a name="qoder-cn"></a>

### Qoder CN

Qoder and Qoder CN have separate account lists. Add your account from the matching page.

<a name="trae"></a>

### Trae / TraeWork / Trae CN / TraeWork CN

- **Account Import**: supports local import and JSON import
- **Quota View**: shows raw plan values, USD spent/total budget, and reset time
- **Batch Operations**: supports tags, filters, export, and batch delete/refresh
- **Trae Suite**: supports local import and switch injection for the default clients of Trae, TraeWork, Trae CN, and TraeWork CN; they appear independently by default and can be grouped manually in Top Layout
- **Switch Injection**: supports writing back local auth state using each client's real on-disk rules and launching the target client

#### Trae Multi-Instance

Manage original Trae client instances with isolated profiles and lifecycle controls.

- **Isolated Profiles**: each instance uses its own user data directory
- **Quick Lifecycle**: start/stop/force stop instances
- **Window Control**: open instance windows and close all instances

<a name="zed"></a>

### Zed

- **Account Import**: Supports official OAuth sign-in, JSON import, and importing the current local sign-in state
- **Usage View**: Shows subscription status, Edit Predictions, Token Spend, Spend Limit, and billing period end
- **Batch Operations**: Supports tags, filters, export, and batch delete/refresh
- **Switch Injection**: Applies the selected account back to the official Zed client using the client's real local persistence rules and restarts the client when needed

<a name="zcode"></a>

### ZCode

- **Official Sign-in**: With ZCode closed, complete Z.ai or BigModel OAuth in Cockpit's built-in authorization window; it captures the official `zcode://` callback directly and saves the account
- **Import and Export**: Read encrypted local credentials from `~/.zcode/v2/credentials.json`, import or export JSON, and back up accounts
- **Quota View**: Query subscription plans and per-model quotas while preserving raw plan values
- **Batch Operations**: Tags, search, plan filters, export, and batch delete/refresh
- **Real Account Switching**: Encrypt and write the selected account back using ZCode's official credential format

#### ZCode Multi-Instance

Manage ZCode instances with separate Electron user data, session data, and ZCode data directories.

- **Account Binding**: Bind a different account to each instance or follow the current account
- **Isolated Runtime**: Instance credentials and application data remain separate
- **Lifecycle Controls**: Start, stop, focus, and close all managed instances

[↑ Contents](#top)

<a name="tools"></a>

## Tools

Find tools by task or platform. In Proxy management, expand subscriptions, assign nodes or set a default proxy. Check node connectivity separately after installing the proxy engine.

[Tools ↗](screenshots.en.md#toolbox) · [Proxy management ↗](screenshots.en.md#proxy-management)

<a name="settings"></a>

## Settings

- **Personalized Settings**: Theme switching, language settings, auto-refresh interval
- **Platform Controls**: Centralized Grok CLI/WorkBuddy Code CN/Qoder/Trae suite/Zed/ZCode platform and quota-alert settings

[Layout and themes ↗](screenshots.en.md#settings-page)

<details>
<summary>Interface languages</summary>

🇺🇸 English · 🇨🇳 简体中文 · 繁體中文 · 🇯🇵 日本語 · 🇩🇪 Deutsch · 🇪🇸 Español · 🇫🇷 Français · 🇮🇹 Italiano · 🇰🇷 한국어 · 🇧🇷 Português · 🇷🇺 Русский · 🇹🇷 Türkçe · 🇵🇱 Polski · 🇨🇿 Čeština · 🇸🇦 العربية · 🇻🇳 Tiếng Việt · 🇮🇩 Bahasa Indonesia

</details>

### General settings and appearance

- **Language and theme** Choose your preferred language. Follow the system theme or select dark mode for evening use.
- **Closing the window** Choose Minimize to tray for background operation, or ask each time.
- **Data and application paths** Keep the default data directory for accounts and settings. You can find it here for backups or troubleshooting. Leave application paths blank for automatic detection. Specify the executable if detection fails or you have a custom installation.
- **OpenCode integration** Enable automatic restart if you want OpenCode to pick up the new sign-in when you switch Codex accounts.

### Automatic quota refresh

Set separate intervals for Antigravity, Codex, GitHub Copilot, Devin, Kiro, Grok Build, Grok CLI, CodeBuddy, CodeBuddy CLI, WorkBuddy Code CN, Qoder, the Trae family and Zed. Cockpit also refreshes xAI OAuth tokens for Grok CLI accounts.

Start with **5–10 minutes**. For frequent switches, try **2 minutes**. Shorter intervals send more requests. Some quota-reset wakeup tasks require a minimum interval, shown in the app.

### Network services

Local plugins connect over WebSocket at `127.0.0.1`. Turn the service off if you do not use plugins. The preferred port defaults to `19528`. Save and restart after changing it. If that port is busy, check the read-only running port to see which one is in use.

### Suggested configurations

1. **Everyday use** Refresh every 10 minutes, keep default paths and disable WebSocket if you do not use plugins.
2. **Frequent switching** Refresh every 2–5 minutes and enable plugin or OpenCode integration as needed.
3. **Shared computers** Disable unused services, keep the data directory private and periodically remove unused accounts.

<a name="privacy"></a>

## Data and privacy

Web reports are local by default. You can enable LAN access in Network settings. API Service has its own access scope and client keys. In an SSH environment, account operations target the selected host.

- **This is a local desktop tool**: it does not require a separate cloud account for this project, and it does not rely on a project-hosted cloud account storage.
- **Data is mainly stored on your machine**:
  - `~/.cockpit_tools`: accounts across platforms, shared settings, logs, backups, and instance settings; development uses `~/.cockpit_tools_dev`, and `COCKPIT_TOOLS_DATA_DIR` can select a custom directory
  - Existing installations automatically gain the new directory entry in the background through a Unix symbolic link or Windows directory junction to `~/.antigravity_cockpit` / `~/.antigravity_cockpit_dev`. No manual migration is required. The physical legacy directory and existing instance paths remain intact, and both entries access the same data. The current session keeps its original path; subsequent launches use the new entry. If link creation fails, the legacy directory remains in use. If both names identify separate directories, the legacy directory remains in use without automatic merging or overwriting
  - Managed instances default to `instances/<platform>` in the shared directory. On Windows, some platforms use `%APPDATA%\.cockpit_tools\instances\<platform>`, with the same automatic compatibility for legacy directories. Custom directories stay unchanged
  - `~/.codex`: official Codex current login `auth.json`
  - `~/.grok`: the official Grok CLI default instance and current sign-in `auth.json`
  - `~/.zcode/v2`: ZCode encrypted credentials for the current official sign-in and quota cache
  - Saved 2FA entries and query history are encrypted in `mfa_vault.sqlite` under the application data directory. Saved APIKEY.FUN keys are stored in the encrypted `apikey_fun_vault.json` file. The encryption material lives in a private key file in the same application data directory, and old WebView data is retained during migration.
  - system application data under `com.jlcodes.cockpit-tools`: host WebView state and related data; historical `com.antigravity.cockpit-tools` directories are used only for legacy data imports
- **Grok CLI credentials.** Cockpit encrypts its own account details. The official CLI’s `auth.json` and full account JSON exports contain plaintext credentials. Exclude both from diagnostics you share.
- **WebSocket is local-only by default**: binds to `127.0.0.1`, default port `19528`; you can disable it or change the port in Settings.
  Fallback ports also bind only to `127.0.0.1`. WSL plugins cannot connect via the Windows host’s LAN or virtual adapter address. Run the plugin on Windows or use a WSL network configuration that supports Windows loopback access.
- **When network access happens**: OAuth login, token refresh, quota fetching, update checks, and other official API requests.
- **macOS privacy permission prompts**: after you start Codex/agent from Cockpit Tools, if an agent-run shell command accesses protected folders such as Desktop, Documents, Downloads, or Photos, macOS may show the request as "Cockpit Tools would like to access...". This happens because those commands are child processes launched by Cockpit Tools, so macOS attributes the request to the host app; it does not by itself mean the Cockpit Tools main process is actively scanning those folders. Grant access only when you trust the current agent task and the commands it is going to run. If unsure, deny the prompt or run the project from a normal working directory first.
- **Practical safety tips**:
  1. If you do not need plugin integration, disable WebSocket.
  2. Do not share your full user directory directly; redact token files before backup/share.
  3. On shared/public computers, remove accounts and quit the app after use.

<a name="websocket"></a>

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

[↑ Contents](#top)

<a name="troubleshooting"></a>

## Troubleshooting

### Missing local projects after switching Codex accounts?

Check the view selector at the top left of the desktop app. If it shows ChatGPT (Work), switch back to **Codex** and check the project list before adding folders again. The two views can show different projects.

If a conversation title appears but the messages are missing, check which instance and `CODEX_HOME` were in use before and after the switch. Sidebar entries and project sections hold references. Check the original instance and its backups for the messages before replacing any directories.

### Why does Codex lose connectivity when I quit Cockpit?

For a regular subscription account, choose **Use client settings** in its proxy settings and restart Codex to use its own network settings. If the instance connects to API Service or a local protocol gateway, keep that service running. Changing the account proxy leaves the client's API endpoint unchanged.

### Why can't I move an active conversation to a specific account?

Return to automatic selection so the original account can finish pending tool calls. To switch accounts immediately, start a new conversation. When reporting an error, include the error code, time and whether a plugin was active. Omit messages and tokens.

### How can I check unexpected Codex quota usage?

Compare **Quota history → Details**, provider usage and the API Service request log in the same time zone. Filter by account, instance and source. Check internal scheduling, wakeups and account tests. Session Usage and the gateway can record the same request, so adding their totals may double-count usage. The gateway only sees requests routed through it. Redact email addresses, IPs and keys before sharing times, models, statuses and usage.

### How does WSL sync differ from the isolated WSL command?

With WSL sync enabled and a directory configured, starting the default Windows instance with API Service also syncs its connection settings to that directory in the background. WSL must be able to reach the local service. **Isolated WSL command** selects a separate directory for the CLI in that terminal. It requires a separate first login and leaves desktop WSL connections unchanged.

### Windows: Codex setup incomplete

For the specific `helper_sandbox_lock_failed` / `.sandbox-bin` access-denied failure, see the [temporary Codex sandbox recovery guide](codex-windows-sandbox-recovery.md). This is an upstream Codex issue; the recovery tool is read-only by default and offers explicit ownership repair with rollback.

### macOS says "App is damaged and can't be opened"?

The new macOS release pipeline verifies Developer ID signatures, Apple notarization and stapled tickets for the app, updater archive and final DMG. A normal first-launch confirmation that the app was downloaded from the Internet may still appear.

If the warning persists, download a version explicitly marked as signed and notarized from the [official Releases](https://github.com/jlcodes99/cockpit-tools/releases), verify `SHA256SUMS.txt`, and reinstall. Historical unsigned packages, local development builds and modified apps may still be blocked. Do not assume that a security warning is a false alarm; normal installation does not require disabling Gatekeeper or removing quarantine attributes. When reporting a persistent issue, include the version, processor architecture and full message.

<a name="cli"></a>

## CLI, MCP and skills

The macOS and Windows desktop packages include `cockpit-cli`. Go to **Settings → About → Command-line tools**, select **Install command**, and use **Add to PATH** if needed. Open a new terminal and run the verification command shown in settings.

Download `cockpit-cli_<version>_linux_<architecture>.tar.gz` from a [GitHub Release](https://github.com/jlcodes99/cockpit-tools/releases) with CLI assets. Choose `x86_64` or `aarch64`, extract the archive, and run `./cockpit-cli list codex --json`. Release builds use Ubuntu 22.04 (x86_64) and Ubuntu 24.04 (aarch64). The CLI requires the system OpenSSL 3 runtime and runs without a desktop environment.

You can also run it from source. Scripts can read JSON from stdout with `--json` and check the nonzero exit code and stderr on failure.

```bash
cargo run --locked --package cockpit-cli -- list codex --json
cargo run --locked --package cockpit-cli -- switch codex "your-account-id" --json
cargo run --locked --package cockpit-cli -- switch cursor "your-account-id" --json
```

### Headless quota queries

Read saved accounts without starting the desktop app. Set `COCKPIT_TOOLS_DATA_DIR` for a custom data directory. Pass `codex`, `cursor`, `copilot` or `antigravity`, or omit the platform to query all four.

```bash
cockpit-cli quota --json
cockpit-cli quota codex --refresh --json
```

The default reads saved data (`cached`). Add `--refresh` to query providers with existing credentials (`live`). Results stay in this process and the active account is unchanged. Codex API keys have no quota windows. Online queries skip Codex accounts requiring reauthentication, disabled Antigravity accounts and accounts on either platform with a per-account proxy.

Check each account's `status`. A skipped or unsuccessful refresh returns `stale` with cached data or `failed` without it. Missing or unsupported data is `unavailable`. Each window reports `usedPercent`. JSON timestamps (`updatedAt`, `resetAt`) are Unix seconds or `null` when unknown.

### Account automation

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

### Local MCP and Agent Skill

After installing the CLI, use **Copy setup prompt** to configure MCP and the Skill together in an AI client on the same computer. The individual setup prompts are also available. `check_connection` in MCP or `cockpit-cli doctor --json` verifies the connection to the Cockpit desktop app for the configured data profile.

On macOS or Windows, install or update the command under **Settings → About → Command-line tools**, then copy the **Codex MCP** or **MCP JSON** configuration into your client. To configure a local MCP client manually, launch `cockpit-cli mcp` using the absolute path to the CLI. For example, in Codex:

```bash
codex mcp add cockpit-tools -- "/absolute/path/to/cockpit-cli" mcp
```

Account operations use the Cockpit desktop app running on the same machine, under the same OS user and data profile. The tools list platforms and accounts, read stored quota, request live refreshes, switch accounts, start, inspect and stop Codex account tests, and list, add or remove Codex API Service members. `list_platforms` also works against the CLI's own supported target list. Switches can start or restart clients and return the actual effect and warnings.

Select **Export skill** to save `SKILL.md`, or run `cockpit-cli skill` to get the same [cockpit-local skill](../skills/cockpit-local/SKILL.md). Save the file in a `cockpit-local` skill directory used by your client. The skill can use the connected MCP server or invoke the equivalent CLI commands with `--json`.

<a name="development"></a>

## Development and build

### Prerequisites

- Node.js `^20.19.0 || >=22.12.0`
- npm v9+
- Rust (Tauri runtime)

### Install Dependencies

```bash
npm install
```

### Development Mode

```bash
npm run tauri:dev
```

### Build

```bash
npm run tauri build
```

[↑ Contents](#top) · [Project home](../README.en.md) · [Screenshots & demos](screenshots.en.md)
