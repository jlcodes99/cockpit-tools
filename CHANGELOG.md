# Changelog

English · [简体中文](CHANGELOG.zh-CN.md)

All notable changes to Cockpit Tools will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/).

---

## [1.7.3] - 2027-01-03

### Added

- Choose a separate model for automatic compaction and `/compact` in the native Codex API service. Launch Preview and Model Rules share this setting across all service keys. It defaults to the conversation model and leaves normal turns unchanged. [#4301](https://github.com/jlcodes99/cockpit-tools/pull/4301)
- Codex API pool member details now show ChatGPT Skydive quota and reset times when available. [#4276](https://github.com/jlcodes99/cockpit-tools/pull/4276)
- Schedule Codex model fingerprint checks per account. Three consecutive valid anomalies trigger a notification by default. Optional auto-switch exclusion and API dispatch suspension preserve bindings and quota floors. You can lift either restriction manually. [#4193](https://github.com/jlcodes99/cockpit-tools/issues/4193) [#4208](https://github.com/jlcodes99/cockpit-tools/pull/4208)
- Codex API cards show Kimi Code’s five-hour, weekly, membership monthly and Code monthly limits separately. Pool members also see local gateway usage and full-window estimates based on the quota sample. [#4222](https://github.com/jlcodes99/cockpit-tools/pull/4222) [#4221](https://github.com/jlcodes99/cockpit-tools/issues/4221)
- WorkBuddy and CodeBuddy CN keep separate histories of the latest model probe. Completed statuses and structured diagnostics are saved in batches. Incomplete or stale results are labeled, and model replies are excluded. [#4032](https://github.com/jlcodes99/cockpit-tools/pull/4032)
- Added a standalone **CodeBuddy CLI** platform for personal WeChat sign-in in China, credit details and isolated terminal launches. The launch dialog defaults to the CLI and also offers T3 Code and Codex. Both now use the independent CLI login. T3 Code shows CodeBuddy CLI at startup and keeps custom provider names. Existing CLI logins and conversations are preserved. Desktop-only users can add an account here and start a new chat without joining the shared API pool. [#4190](https://github.com/jlcodes99/cockpit-tools/pull/4190)
- CodeBuddy CLI can launch multiple terminals by project and resume local sessions by account. If the original working directory is missing, choose a new one to resume a copy. The overview adds a sign-in guide, groups, tags, notes and a recycle bin. Set a separate credit refresh interval and open credit details to see the five most recent charges.
- Queue pending or expired Codex authorizations through the official temporary client or browser OAuth. Each sign-in is interactive and checked against its target. Pause, resume, skip, cancel or retry only failed entries. [#3783](https://github.com/jlcodes99/cockpit-tools/issues/3783)
- Codex device authorization can reuse the account route or a chosen proxy. Pasted tokens, JSON and local credentials can bind an OAuth proxy before token exchange or the first quota check. With this option enabled, web sessions skip the immediate quota check because they cannot use OAuth bindings. [#4145](https://github.com/jlcodes99/cockpit-tools/issues/4145)
- The native Codex API Service can omit encrypted reasoning from earlier turns when adapting to Chat Completions. This is off by default. Public messages, matched tools and original history remain intact. Compressed state still requires the original provider. [#4195](https://github.com/jlcodes99/cockpit-tools/issues/4195)
- Antigravity cards, lists and compact rows show local token usage beside AI credits. Hover or click for tokens and turns by model and window. The total uses weekly data only, or a labeled 5h total when only 5h data is available. [#4207](https://github.com/jlcodes99/cockpit-tools/issues/4207)
- The workspace account library puts current accounts first by default. Sort by platform, creation time, last use or name, or move local accounts across platforms and save their order. Filtering and paging preserve the positions of other accounts. [#4189](https://github.com/jlcodes99/cockpit-tools/issues/4189) [#4252](https://github.com/jlcodes99/cockpit-tools/pull/4252)
- Filter Codex tests by group, tag, alias or note. Select all affects visible entries only. Privacy mode masks sensitive labels. Search model presets by name or ID. Manual tests flag accounts with automatic refresh off. Benchmarks and fingerprint tests remember separate model and reasoning choices and support pinned defaults. [#4198](https://github.com/jlcodes99/cockpit-tools/issues/4198) [#4246](https://github.com/jlcodes99/cockpit-tools/pull/4246)
- Change Codex groups from an account card or a selection. Keep other memberships or move accounts exclusively to the destination. The member picker preserves concurrent CLI changes. [#4199](https://github.com/jlcodes99/cockpit-tools/issues/4199)
- The CLI can import local Codex files offline. Per-record results include accounts already saved when a later metadata update fails, so you can retry just the failed items. [#4201](https://github.com/jlcodes99/cockpit-tools/pull/4201) [#4148](https://github.com/jlcodes99/cockpit-tools/issues/4148)
- WorkBuddy Code CN accounts can be reauthorized in place. Cockpit checks the account and organization and preserves check-in history. [#4217](https://github.com/jlcodes99/cockpit-tools/pull/4217)
- Workspace account switching and collapsed rows in the account library now show a countdown next to quotas with a known reset time. [#4155](https://github.com/jlcodes99/cockpit-tools/pull/4155)
- Codex now has an Ungrouped tab. The group picker shows quota windows, pool membership, tags and notes, and can search by display name, email, group, tag or note. [#4187](https://github.com/jlcodes99/cockpit-tools/issues/4187)
- General settings and Codex quick settings now let you turn off hourly subscription checks. Disabling Codex pauses these checks. Manual refresh and quota refresh remain independent. [#4254](https://github.com/jlcodes99/cockpit-tools/issues/4254) [#4255](https://github.com/jlcodes99/cockpit-tools/pull/4255)

### Changed

- Codex fingerprint results now highlight model match and confidence. Speed, reasoning tokens and output counts appear separately, with sample replies available for inspection. [#4270](https://github.com/jlcodes99/cockpit-tools/issues/4270) [#4304](https://github.com/jlcodes99/cockpit-tools/pull/4304)
- Codex API logs now explain local rejections, account reselection and candidate rebuilds after quota reservations. Account identifiers are masked. [#4272](https://github.com/jlcodes99/cockpit-tools/pull/4272)
- Codex reauthorization keeps the selected account when switching sign-in methods and prioritizes its matching verification code. Once you open or copy the browser link, you can dismiss the dialog and continue in the background. [#4275](https://github.com/jlcodes99/cockpit-tools/pull/4275)
- The Codex browser sign-in callback page now uses the app language. [#4278](https://github.com/jlcodes99/cockpit-tools/pull/4278)
- Large Codex uploads can recover concurrency after congestion. Queueing and internal retries share a wait budget, and local timeouts are distinguished from upstream rate limits. Clients can reuse a request’s Idempotency-Key to detect recent duplicate submissions on the same running gateway. [#4218](https://github.com/jlcodes99/cockpit-tools/pull/4218)
- With higher-quota-first routing, Codex API assigns new sessions, including WebSocket sessions, to the account with fewer bound sessions when other priorities tie. Existing sessions, pinned accounts and parent tasks keep their routing rules. [#4179](https://github.com/jlcodes99/cockpit-tools/pull/4179) [#4271](https://github.com/jlcodes99/cockpit-tools/pull/4271)
- K3.1 Pro on the official Kimi Code endpoint, K3.2 Flash and compatible Responses routes can carry client tool search through function calls over HTTP and WebSocket. Explicit search opt-outs are respected. [#4224](https://github.com/jlcodes99/cockpit-tools/pull/4224) [#4223](https://github.com/jlcodes99/cockpit-tools/issues/4223) [#4285](https://github.com/jlcodes99/cockpit-tools/pull/4285)
- Mail previews read up to 512 KiB of the response and omit private request URLs from errors. [#4236](https://github.com/jlcodes99/cockpit-tools/pull/4236)
- The local WebSocket rejects connections from untrusted web pages. Account-switch clients that supply a token must provide a valid one. Existing clients that omit it remain compatible. [#4239](https://github.com/jlcodes99/cockpit-tools/pull/4239)
- Account imports, deletions and WebDAV restores check file names and paths. An invalid account path no longer causes a batch deletion to remove other valid accounts first. [#4240](https://github.com/jlcodes99/cockpit-tools/pull/4240)
- Interrupted writes preserve the previous file when saving Kiro instance settings, importing Codex accounts or syncing conversations. [#4238](https://github.com/jlcodes99/cockpit-tools/pull/4238)
- Trae sign-in checks that the callback belongs to the expected site and pending login. On macOS, closing a client checks the target process to avoid closing a different instance. [#4242](https://github.com/jlcodes99/cockpit-tools/pull/4242)
- The desktop content security policy restricts scripts and connections in the main window. Test canvases run in isolated sandboxes at single-use loopback URLs. [#4087](https://github.com/jlcodes99/cockpit-tools/issues/4087)
- Codex display aliases are saved with accounts, included in exports and imports, and available to the CLI and MCP. Existing aliases migrate in the background without overwriting newer edits or clears. [#4186](https://github.com/jlcodes99/cockpit-tools/issues/4186)
- Automatic Codex switches can restart the desktop client only if it was already running. Retrying after a path fix rechecks the current account, target and running state. Manual switches keep their existing setting. [#4214](https://github.com/jlcodes99/cockpit-tools/pull/4214)
- Codex API subscription ranking now places Business Pro Lite above Business, Team and Plus, and below Pro Lite. Expired subscriptions keep their existing downgrade rules. [#4215](https://github.com/jlcodes99/cockpit-tools/pull/4215)
- Find Codex proxy targets by login email, workspace or note, then check the account, plan and exit before saving. A manual source with one eligible standalone node preselects it for confirmation. Single and batch binding now label proxy source searches clearly. When restoring shared proxy settings, select a failed account to find and highlight it in the list. [#4247](https://github.com/jlcodes99/cockpit-tools/issues/4247) [#4264](https://github.com/jlcodes99/cockpit-tools/pull/4264)
- Proxy engine startup and preflight timeout logs now identify the affected step and its time limit. [#4142](https://github.com/jlcodes99/cockpit-tools/issues/4142) [#4263](https://github.com/jlcodes99/cockpit-tools/pull/4263)

### Fixed

- Fixed vertical scrolling in the Skills and MCP tables so the page controls remain reachable in short windows. [#4266](https://github.com/jlcodes99/cockpit-tools/issues/4266) [#4305](https://github.com/jlcodes99/cockpit-tools/pull/4305)
- WorkBuddy probes recognize the same model’s -free alias and distinguish a successful probe from an exhausted free allowance. Only actual rate limits trigger the rate-limit status. [#4265](https://github.com/jlcodes99/cockpit-tools/pull/4265)
- Codex prepares the destination account’s local project groups before launching the desktop client after an account switch. Session maintenance runs once. [#4273](https://github.com/jlcodes99/cockpit-tools/pull/4273)
- Fixed Codex Code Review countdowns when the reset time is in milliseconds or only a relative reset interval is available. [#4277](https://github.com/jlcodes99/cockpit-tools/pull/4277)
- Windows updates verify the running application’s install folder to avoid installing a second copy elsewhere. If verification fails, the app prompts you to download the installer and choose the original folder. [#4280](https://github.com/jlcodes99/cockpit-tools/pull/4280) [#4279](https://github.com/jlcodes99/cockpit-tools/issues/4279)
- Codex background refresh, keep-alive and scheduled wakeups skip accounts with confirmed authorization failures and continue with eligible accounts. Reauthorization restores access without losing pool membership. [#4282](https://github.com/jlcodes99/cockpit-tools/pull/4282)
- Fixed low contrast when hovering over the quota indicator in the Codex desktop client in dark mode. [#4297](https://github.com/jlcodes99/cockpit-tools/pull/4297)
- Native Responses model tests no longer add metadata that some providers reject with HTTP 400. Client-supplied metadata in regular requests is unchanged. [#4298](https://github.com/jlcodes99/cockpit-tools/issues/4298)
- Fixed excess space above the session list in CodeBuddy, WorkBuddy Code CN, WorkBuddy and the classic Codex layout.
- Codex session summaries and request details now use saved API Service model rates. Query again after a price change to update reference costs without rebuilding history. [#4220](https://github.com/jlcodes99/cockpit-tools/pull/4220) [#4219](https://github.com/jlcodes99/cockpit-tools/issues/4219)
- Orca conversation replay keeps standalone worker notifications even when they have no matching tool call. [#4227](https://github.com/jlcodes99/cockpit-tools/pull/4227) [#4226](https://github.com/jlcodes99/cockpit-tools/issues/4226)
- Codex API Service treats a global proxy entered as an IP address and port as HTTP. An explicit service proxy still takes precedence. [#4225](https://github.com/jlcodes99/cockpit-tools/pull/4225)
- Account transfers merge duplicate legacy records and recognize Zed and WorkBuddy exports. Deleting the last account no longer brings back a stale list. [#4230](https://github.com/jlcodes99/cockpit-tools/pull/4230)
- Restoring Claude groups distinguishes desktop and CLI identities, avoiding unrelated accounts that share a provider or organization. [#4231](https://github.com/jlcodes99/cockpit-tools/pull/4231)
- Codex uses the reset-credit count reported by the service without deducting expired credits twice. Reset times and combined WorkBuddy and CodeBuddy package totals are more accurate. [#4232](https://github.com/jlcodes99/cockpit-tools/pull/4232)
- The CLI reports a missing Codex directory without losing the current account state. MCP clients receive readable text for null and other non-object results. [#4234](https://github.com/jlcodes99/cockpit-tools/pull/4234)
- Windows detects client paths containing non-ASCII text and preserves quotes and special characters in terminal launch commands. [#4235](https://github.com/jlcodes99/cockpit-tools/pull/4235)
- Terminal launches preserve carriage returns on macOS and pass compound commands correctly to different Linux terminals. [#4237](https://github.com/jlcodes99/cockpit-tools/pull/4237)
- When trimming an older Codex gateway database, Cockpit keeps the original if another connection is writing or has changed the data. [#4241](https://github.com/jlcodes99/cockpit-tools/pull/4241)
- A delayed interrupt rejection from a completed Codex WebSocket turn no longer terminates the next request or obscures its quota error. [#4174](https://github.com/jlcodes99/cockpit-tools/issues/4174)
- Codex cards and lists estimate full-window costs using separate 5-hour and weekly quota samples. Batch imports keep the preview sample time. Live usage continues to update. Hover for the sample time and calculation. API key and ChatGPT Plan accounts no longer reuse quota samples from another source. [#4194](https://github.com/jlcodes99/cockpit-tools/issues/4194) [#4286](https://github.com/jlcodes99/cockpit-tools/pull/4286)
- Codex WebSocket connection attempts and backoff share a configurable time limit of 60 seconds by default. Connection failures favor other routes and skip accounts on the same proxy. Account rate limits still allow switching. The status bar shows reconnects, account changes and total wait separately, starting the switch timer at the first account change. The limit ends when the connection succeeds. [#4213](https://github.com/jlcodes99/cockpit-tools/issues/4213) [#4164](https://github.com/jlcodes99/cockpit-tools/issues/4164) [#4262](https://github.com/jlcodes99/cockpit-tools/pull/4262) [#4306](https://github.com/jlcodes99/cockpit-tools/pull/4306)
- Grok Build (Cursor) stops repeated background requests after its refresh grant is explicitly rejected. An unchanged session is no longer logged as a successful renewal. [#4200](https://github.com/jlcodes99/cockpit-tools/issues/4200)
- Scheduled WorkBuddy checks stop querying profile and quota data after a confirmed revocation. Manual checks remain available and automatic refresh resumes after a new desktop login. [#4196](https://github.com/jlcodes99/cockpit-tools/issues/4196)
- Codex pools now update account cards and the CLI cache from gateway quota reports, prioritizing floor crossings. Late responses cannot raise the remaining balance confirmed by a manual refresh for the same window. [#4206](https://github.com/jlcodes99/cockpit-tools/pull/4206) [#4192](https://github.com/jlcodes99/cockpit-tools/issues/4192) [#4205](https://github.com/jlcodes99/cockpit-tools/issues/4205)
- For Codex accounts in multiple groups, disabled refresh takes precedence, followed by the longest custom interval. CLI and MCP membership changes update scheduled jobs. API key balance queries follow the same group settings. [#4209](https://github.com/jlcodes99/cockpit-tools/pull/4209) [#4199](https://github.com/jlcodes99/cockpit-tools/issues/4199)
- The Codex 0% quota filter now checks only reported windows. When the weekly limit is reached, the five-hour estimate still uses that window’s own consumption. [#4216](https://github.com/jlcodes99/cockpit-tools/pull/4216)
- In the Antigravity client picker, the T3 Code sync checkbox and related options now match the dialog’s text size. Hints line up with their labels.
- Refreshing Codex session usage now includes appended tokens even if the log’s modification time has not changed. Further refreshes do not count them again. [#4188](https://github.com/jlcodes99/cockpit-tools/pull/4188) [#4185](https://github.com/jlcodes99/cockpit-tools/issues/4185)
- When launching a Codex desktop account with Fast or Extra Fast selected, a remembered Standard setting for that account and model no longer overrides it. Existing conversations keep their settings. [#4168](https://github.com/jlcodes99/cockpit-tools/pull/4168) [#4166](https://github.com/jlcodes99/cockpit-tools/issues/4166)
- Opening the built-in Codex authorization window through a proxy no longer blocks the Windows UI thread. Closing an older login leaves the new login window open. [#4175](https://github.com/jlcodes99/cockpit-tools/issues/4175)
- Codex model settings use the selected profile’s supported reasoning levels when saving and refreshing the catalog. Unsupported defaults now identify the model and list its available levels. [#4181](https://github.com/jlcodes99/cockpit-tools/issues/4181)
- The permanent GPT Reserve entry now explains why it cannot be deleted, instead of reappearing after a save. [#4176](https://github.com/jlcodes99/cockpit-tools/issues/4176)
- The Codex API service now recognizes WebSocket quota errors without a status code. Request details show whether another account was selected or why the request could not be retried. [#4174](https://github.com/jlcodes99/cockpit-tools/issues/4174)
- A Codex session ownership conflict now suggests how to resume. Local diagnostics distinguish account and owner mismatches without logging identifiers or conversation content in this message. [#4183](https://github.com/jlcodes99/cockpit-tools/issues/4183)
- Antigravity recognizes the CLI’s sign-in prompt when checking quotas and renewing logins. Accounts that need authorization no longer qualify for automatic switching based on old quotas. Manual refresh remains available. [#4184](https://github.com/jlcodes99/cockpit-tools/issues/4184)
- Antigravity uses the selected authorization method when multiple saved logins exist. Messages distinguish an expired token, an unconfirmed account, a different login method and a location restriction. [#3888](https://github.com/jlcodes99/cockpit-tools/issues/3888) [#4163](https://github.com/jlcodes99/cockpit-tools/issues/4163)
- Codex API account ranking now uses recent quota reports from the gateway. A window past its known reset time is treated as replenished for ranking only. This leaves saved usage and quota floors unchanged. [#4178](https://github.com/jlcodes99/cockpit-tools/pull/4178)
- Switching languages while announcements load now opens the announcement in the selected language. [#4154](https://github.com/jlcodes99/cockpit-tools/pull/4154)
- Conversations moved to Antigravity or WorkBuddy can continue past superseded encrypted agent messages. Active messages still require readable content. [#4157](https://github.com/jlcodes99/cockpit-tools/pull/4157)
- A late refresh no longer restores old Codex wake-up settings or provider data after a change. If a save fails, the last successful settings remain visible. [#4180](https://github.com/jlcodes99/cockpit-tools/pull/4180)
- In Classic, Codex provider cards keep the instance picker and launch button on one row and move overflow actions into More. Usage and update times align again, and compact view adapts to the available width.
- Codex wakeups now read compressed replies and error details, including task expiration responses needed for recovery. [#4259](https://github.com/jlcodes99/cockpit-tools/issues/4259) [#4261](https://github.com/jlcodes99/cockpit-tools/pull/4261)
- Continuing a Codex API thread, following a parent session or pinning an account no longer disrupts rotation for new sessions. [#4258](https://github.com/jlcodes99/cockpit-tools/pull/4258)
- The Codex usage dialog distinguishes tool handoffs accounted for at the end of a turn from unknown usage and measured zeroes. [#4253](https://github.com/jlcodes99/cockpit-tools/issues/4253) [#4256](https://github.com/jlcodes99/cockpit-tools/pull/4256)
- Codex preserves the instance model order and default when switching to an API key without its own catalog. Accounts with separate catalogs keep them. Launch previews show the source, and older drafts no longer replace saved settings. [#4250](https://github.com/jlcodes99/cockpit-tools/pull/4250)
- On Windows, external programs opened by a Store installation of Codex launched through Cockpit no longer inherit its package identity. [#4229](https://github.com/jlcodes99/cockpit-tools/issues/4229) [#4260](https://github.com/jlcodes99/cockpit-tools/pull/4260)

## [1.7.2] - 2026-12-29

### Added

- Codex API Service now lets you set separate limits for resident ACP instances and active requests, adjust per-platform concurrency and idle time, inspect the queue, and release idle instances. [#4137](https://github.com/jlcodes99/cockpit-tools/pull/4137) [#4135](https://github.com/jlcodes99/cockpit-tools/issues/4135)
- Pin Codex accounts from More. Search, filter and select image sources by tag, including pinned accounts that match the filters. The CLI and MCP also support pins and filters. Pinning does not change API routing priority. [#4131](https://github.com/jlcodes99/cockpit-tools/pull/4131)
- Native Tab predictions for Codex SSH projects are available as an opt-in. Suggestions use the remote conversation’s model and context. Switching projects or threads discards pending suggestions. [#4140](https://github.com/jlcodes99/cockpit-tools/issues/4140)

### Changed

- WorkBuddy diagnostics distinguish desktop session sync, token renewal, quota checks, catalog fetches and model authorization failures while logging fewer account details. [#4150](https://github.com/jlcodes99/cockpit-tools/issues/4150)
- Classic and modern Codex API service cards now align platform icons, names, and quotas. Antigravity’s remaining 5-hour quotas are summed per model and can exceed 100%.
- The AIGROW preset for Claude Code offers Claude Sonnet 5.6 and Opus 5.6 while keeping existing model defaults. [#4129](https://github.com/jlcodes99/cockpit-tools/pull/4129)
- Codex accounts and API Service load independently. Background tabs pause statistics and log queries. Browsing Antigravity and T3 Code usage history retains fewer results in memory. [#4130](https://github.com/jlcodes99/cockpit-tools/issues/4130)
- SSH connection tests recognize Windows hosts without sh and explain how Antigravity sign-in works in VS Code Remote-SSH. [#4125](https://github.com/jlcodes99/cockpit-tools/issues/4125)
- Codex now saves WebSocket changes directly. Open the configuration folder, back up and delete config.toml, or undo deletion without restarting. On the first launch after deletion, Codex initializes its own configuration.
- A selected thread on the default Codex desktop can resume after quota recovers and the account switches automatically. This option is off by default. Enabling it can send thread context to another account or workspace. Resumed turns use the model and reasoning effort reported by the client when available. [#4066](https://github.com/jlcodes99/cockpit-tools/pull/4066) [#4048](https://github.com/jlcodes99/cockpit-tools/issues/4048) [#4095](https://github.com/jlcodes99/cockpit-tools/issues/4095)
- After an account switch, Cockpit warns if the default Codex desktop reports a different account or workspace in two consecutive checks. [#4112](https://github.com/jlcodes99/cockpit-tools/pull/4112) [#4028](https://github.com/jlcodes99/cockpit-tools/issues/4028)
- CodeBuddy CN now appears as WorkBuddy Code CN with existing accounts and settings preserved. WorkBuddy quota alerts use the localized platform label. [#4119](https://github.com/jlcodes99/cockpit-tools/pull/4119) [#4113](https://github.com/jlcodes99/cockpit-tools/pull/4113) [#4096](https://github.com/jlcodes99/cockpit-tools/issues/4096)
- Codex API exposes reported ACP context occupancy and window size in Responses metadata. Clients can read these values without per-inference usage or changes to billing. [#4117](https://github.com/jlcodes99/cockpit-tools/pull/4117) [#4105](https://github.com/jlcodes99/cockpit-tools/issues/4105)
- When reasoning ends without a visible answer or tool call, Codex API errors include the upstream completion status and available token counts. Cockpit does not replay the request. [#4118](https://github.com/jlcodes99/cockpit-tools/pull/4118) [#4108](https://github.com/jlcodes99/cockpit-tools/issues/4108)
- In the Modern Codex account grid, the API Service card shows its status beside the service name and keeps the OAuth account, plan, and Link button on one line. Long addresses keep the port and path visible. Click the proxy summary or details row to manage the proxy.
- The expanded API Service pool now has a single set of filters and one Add account action. Quota readings distinguish totals from averages. Warnings stay visible while runtime details expand on demand.
- Cursor now appears as Grok Build. Existing accounts and settings are preserved. macOS recognizes both new Grok Build installations and upgrades from Cursor.
- Run `cockpit-cli quota` to check saved Codex, Grok Build, GitHub Copilot and Antigravity quotas without launching the desktop app. Add `--refresh` for a live query.
- Web reports now accept local connections by default. Enable LAN access in Network settings if needed. The old default token is replaced automatically. Update scripts using that token. Custom tokens are unchanged.
- Exports and backup downloads check the system file picker’s allowed paths. Opening a file location now reveals it in the file manager.

### Fixed

- Codex API pools apply account quota floors using fresh response headers and streaming updates. When all eligible accounts reach their floors, clients receive a usage limit and the earliest known reset time. [#4143](https://github.com/jlcodes99/cockpit-tools/issues/4143) [#4147](https://github.com/jlcodes99/cockpit-tools/issues/4147)
- If a new WorkBuddy conversation temporarily fails to load its model catalog, Cockpit waits up to 15 seconds and rechecks authorization before retrying initialization once. Sent messages are never replayed by this retry. [#4149](https://github.com/jlcodes99/cockpit-tools/pull/4149) [#4146](https://github.com/jlcodes99/cockpit-tools/issues/4146)
- Proxy timeouts now appear on the affected operation without prompting for engine installation or attributing the delay to system security checks. [#4142](https://github.com/jlcodes99/cockpit-tools/issues/4142)
- WorkBuddy and Antigravity ACP requests now respect per-account concurrency limits. When an account is busy, eligible new requests can use another account that supports the selected model and reasoning effort. Requests that exceed the queue wait return HTTP 429. [#4137](https://github.com/jlcodes99/cockpit-tools/pull/4137) [#4134](https://github.com/jlcodes99/cockpit-tools/issues/4134)
- Codex automatic switching ignores prediction placeholders in an empty editor and rechecks the account and quota after 10 seconds if the profile is busy. [#4136](https://github.com/jlcodes99/cockpit-tools/pull/4136) [#4037](https://github.com/jlcodes99/cockpit-tools/issues/4037)
- Native Tab predictions can recover after a missed preload for direct custom API connections and API Service without linked OAuth. Verified custom providers that return no login method no longer leave predictions pending. [#4133](https://github.com/jlcodes99/cockpit-tools/issues/4133) [#4139](https://github.com/jlcodes99/cockpit-tools/issues/4139)
- Codex skips quota checks for accounts awaiting authorization and refreshes quota automatically after sign-in or reauthorization.
- When only one account is visible, its card keeps the standard vertical layout and width across all platforms.
- On Windows, WorkBuddy skips bundled helpers when finding the desktop client, reducing incorrect launches and competing session refreshes during account switches. [#4126](https://github.com/jlcodes99/cockpit-tools/pull/4126)
- Antigravity checks and wake-ups recognize account disablement messages prefixed with a warning symbol and preserve the appeal link. [#4141](https://github.com/jlcodes99/cockpit-tools/pull/4141) [#4128](https://github.com/jlcodes99/cockpit-tools/issues/4128)
- Local imports, current-account detection and switching in the unified Grok CLI distinguish Cursor sessions from older xAI sign-ins. The official CLI manages Cursor sessions. [#4069](https://github.com/jlcodes99/cockpit-tools/issues/4069)
- Antigravity usage now reads generation metadata to distinguish Carbon, Neon and orchestrator models, correcting attribution and estimated cost. Background scans refresh older cached records. [#4120](https://github.com/jlcodes99/cockpit-tools/issues/4120)
- ACP errors for Antigravity and WorkBuddy now identify the exceeded limit, measured value and threshold. Gemini errors no longer name WorkBuddy. [#4123](https://github.com/jlcodes99/cockpit-tools/issues/4123)
- On Windows, the Codex desktop’s Node service now uses local HTTP CONNECT for workspace connections when launched with a managed proxy. [#4103](https://github.com/jlcodes99/cockpit-tools/pull/4103) [#4102](https://github.com/jlcodes99/cockpit-tools/issues/4102)
- Codex WebSocket context preloading recognizes the echoed `reasoning.effort=disabled` setting in Persistent mode, avoiding false 502 errors before output starts. [#4104](https://github.com/jlcodes99/cockpit-tools/pull/4104) [#4040](https://github.com/jlcodes99/cockpit-tools/issues/4040)
- The Volcengine Agent Plan and Coding Plan presets now use separate endpoints in Codex, Claude Code and Claude Desktop. New Codex Agent Plan entries default to Responses. Saved URLs and explicit protocols stay unchanged. [#4115](https://github.com/jlcodes99/cockpit-tools/pull/4115) [#4101](https://github.com/jlcodes99/cockpit-tools/issues/4101)
- Antigravity imports retain CPA login hints and project IDs. Isolated terminals, quota checks and wake-ups use the account’s sign-in mode. [#4116](https://github.com/jlcodes99/cockpit-tools/pull/4116) [#4107](https://github.com/jlcodes99/cockpit-tools/issues/4107)
- Improved Linux detection of Antigravity desktop versions and main processes for installed directories, symlinks and AppImages. [#4075](https://github.com/jlcodes99/cockpit-tools/pull/4075)
- Fixed truncation of WorkBuddy Code CN tokens containing plus signs when importing a local session. [#4111](https://github.com/jlcodes99/cockpit-tools/pull/4111)
- Trae CN and WorkBuddy retry failed check-ins per account so other accounts can check in on time. Open WorkBuddy, WorkBuddy AI and MiniMax Code dialogs reflect background check-in confirmations. [#4114](https://github.com/jlcodes99/cockpit-tools/pull/4114) [#4106](https://github.com/jlcodes99/cockpit-tools/pull/4106) [#4030](https://github.com/jlcodes99/cockpit-tools/issues/4030)
- Fixed overlapping times and values on the API Service usage chart when data points are unevenly spaced or the window is narrow.
- Codex weekly totals exclude multi-week windows. Fixed Business plans reverting to Team for the same workspace, balances crossing providers and older queries replacing newer results.
- Codex API shows inherited concurrency limits and local queue timeouts. Gemini subagents can continue after receiving a follow-up message following a saved tool result.
- WorkBuddy Code CN retains the same user and workspace’s scope and domain when omitted from the refreshed login.
- Fixed wheel scrolling in Skills and MCP, floating card account selection, quota comparison labels, WorkBuddy and Qoder quota readings, and stale selections during group changes and batch actions.
- Fixed privacy masking in account and check-in views, automatic refresh for disabled platforms, wake-up cancellation and broken translation placeholders.

## [1.7.1] - 2026-12-27

### Added

- Choose Classic or Modern in a one-time dialog after upgrading. Classic brings back the dashboard, the original sidebar and individual buttons on account cards. Upgrades from versions before 1.7 default to Classic. Existing 1.7.0 users and new installations start in Modern. Both layouts share accounts, settings and Antigravity session usage. Switch anytime in Settings → Appearance → Interface layout. The app remembers your choice.
- Pin, hide or reorder shortcuts in More. Each platform and view remembers its own layout. Customize launch previews, account cards and lists, model providers, API Service, instances, sessions, wake-up tasks, proxy resources and custom skins. Turn off automatic filling to show only primary actions and pinned shortcuts.

### Changed

- Modern light mode uses softer colors in the sidebar, on cards and on progress bars. Codex cards emphasize remaining quota and use lighter text for reset times and secondary actions.
- API Service is back as the first card in the Codex account grid. In Modern, add accounts and view pool members directly on the card. Open Manage from More. You can also clear filters directly when a search has no matches.
- Eligible Codex API key accounts now have a Switch provider shortcut in launch previews, account cards and lists. Shortcuts that do not fit move into More and return in the same order when space becomes available.

### Fixed

- Fixed missed Codex wake-ups when the five-hour quota resets early. Regular and staggered tasks honor the configured delay and run once per reset. Only the first account starts a staggered round.

## [1.7.0] - 2026-12-27

### Added

- The Workspace shows the current account, available alternatives and upcoming quota resets for each platform. In Accounts, search and filter across platforms and compare two accounts’ quotas and reset times side by side.
- Press ⌘K or Ctrl+K to open Quick jump and go straight to a platform, tool or setting. Frequent and recent destinations appear first. Navigation history stays on this device and excludes search terms, accounts and keys.
- Codex wakeup tasks can send custom prompts to one or more existing sessions on a schedule or at a known quota reset. Keep the default desktop instance running and signed in to the selected account. Busy sessions and those awaiting approval are skipped. [#3995](https://github.com/jlcodes99/cockpit-tools/issues/3995)
- Test relay models individually or in batches from the Codex account overview. Each account shows the last model tested, the result, response time and timestamp. Tests send real requests and may use quota. [#4044](https://github.com/jlcodes99/cockpit-tools/issues/4044)
- Schedule reasoning checks per Codex account and review results locally. Two consecutive incorrect graded answers trigger an alert with the estimated time window of a possible decline. A second alert marks recovery. Checks use quota. [#4038](https://github.com/jlcodes99/cockpit-tools/issues/4038)
- Third-party Responses providers can declare audio input support per model and API key, independently of image input. The setting applies to Codex Desktop, instance gateways and the API Service model catalog. [#4056](https://github.com/jlcodes99/cockpit-tools/issues/4056)
- In the shared Codex API pool, set separate defaults for composer predictions on ChatGPT subscriptions and API channels, with overrides per provider or account. Turning off the main switch disables predictions on all channels. [#4022](https://github.com/jlcodes99/cockpit-tools/issues/4022)
- Sort Antigravity accounts by weekly quota reset time. For accounts with multiple weekly limits, the earliest reset determines the order. [#4024](https://github.com/jlcodes99/cockpit-tools/issues/4024)
- WorkBuddy AI now has its own automatic quota refresh settings, refresh intervals for the current account and individual accounts, and alerts based on the percentage of credits remaining.
- Filter the skill library by installation status, show installed skills first or sort by the number of platforms with the skill installed. Multiple instances of a platform count once. [#4034](https://github.com/jlcodes99/cockpit-tools/issues/4034) [#4050](https://github.com/jlcodes99/cockpit-tools/pull/4050)

### Changed

- The Workspace replaces the dashboard. The sidebar follows your theme and background, with pinned platforms first. Use More Platforms in narrow windows. Replay the introductory tour in Settings.
- Upgrades carry over the sidebar’s collapsed state, the Codex tab layout and account view preferences. The sidebar and About now use the desktop app icon.
- All platforms now use one account layout. The classic account layout switch has been removed. Names, plans, tags and actions appear in consistent positions. Bulk selection distinguishes the current page from all matching accounts.
- When an update is available, the sidebar shows a dot and the new version number. The dot remains visible when the sidebar is collapsed. The same spot shows download progress and then a restart prompt.
- Settings groups related options and uses the selected theme and built-in background throughout the page and previews. The Data tab includes the backup folder and storage usage by category. In About, browse release notes by version and expand the CLI, AI client, MCP and skill sections as needed.
- Switch between frequently used platforms in Settings or search More Platforms. Search the selected platform’s options in both Settings and Quick settings, then use Enter and Shift+Enter to move between matches.
- Jump between sections in Codex and Antigravity quick settings and wakeup tasks. In narrow windows, the Codex model list puts reasoning levels and context below the model name and ID. Use the keyboard to sort accounts, switch environments and select routing models.
- Move, resize or minimize the live log viewer while working on other pages. Scrolling up holds your reading position. Select Jump to latest to follow new entries again.
- Add an MCP server or skill directly from an empty list. Clear an instance search in one click when it returns no matches.
- Enter a 2FA secret, scan a QR code and get a code in one place. Click a code beside a saved or recent account to copy it. Migration QR exports show the number of accounts selected.
- Pin and reorder Relay alongside other platforms. Unpinning it preserves the platform order. The Workspace shows the balance, usage and today’s requests. If a balance check times out, the last known balance remains visible and you can retry separately.
- On Codex cards, add or remove an account from the API pool, set a proxy, edit notes and manage reset credits. Click usage for request counts, tokens and estimated costs. Five-hour and weekly reset times show local time to the second. Available credits appear below all quota bars.
- The Codex launch preview groups the account, quota and token expiry together. Launch actions stay at the bottom, with tags and export under More actions.
- The Codex overview puts API Service in a single row. Add accounts, start the service or switch to it directly. Select a count to inspect the pool or expand the row for connection details, quotas and proxies. Choose Manage from the three-dot menu to open the service page. The Workspace marks API Service as current when the default instance uses it.
- For a single Codex model provider, connection details and usage appear side by side. Multiple providers use aligned columns. Search presets and expand the model catalog or advanced settings as needed. The optional website field is gone, but saved website addresses are preserved.
- Codex external imports can continue in the background. Separate results for account saves, group refreshes and API Service sync show which accounts were saved when an import only partly succeeds.
- Codex imports save API keys to the corresponding model provider regardless of pool membership. Supported providers refresh balances in the background. Switch keys to view usage for each one.
- Codex model imports separate preview from confirmation. Going back preserves the JSON and conflict options. Session exports show the source and file size, and imports show project path mappings.
- API pool cards show request counts, tokens and estimated cost side by side, with separate sections for details and member settings. Sort usage by account, model or client key and expand each row to inspect request outcomes.
- API Service groups image generation models, the main model and source accounts together. Search pricing by model name, edit long-context, Fast and Ultrafast rates, and jump to invalid fields on save.
- Codex diagnostics show whether the desktop login matches the account after a switch and why accounts were excluded from automatic switching based on scope, quota or thresholds. [#4028](https://github.com/jlcodes99/cockpit-tools/issues/4028) [#4037](https://github.com/jlcodes99/cockpit-tools/issues/4037)
- API Service logs distinguish WebSocket preloading from signs of output and identify the phase of an audio request failure. The new fields exclude message and audio content. [#4040](https://github.com/jlcodes99/cockpit-tools/issues/4040) [#4041](https://github.com/jlcodes99/cockpit-tools/issues/4041)
- For local context compaction, the Codex API can reuse tool definitions from the same account, model and thread with tool calls disabled. This can reduce prompt cache misses, depending on the upstream provider. [#4018](https://github.com/jlcodes99/cockpit-tools/issues/4018) [#4029](https://github.com/jlcodes99/cockpit-tools/pull/4029)
- Antigravity quota forecasts move from the dashboard to a dedicated tab. Select a day in the next 14 days to see demand, projected shortfalls and each account’s share. Known resets remain visible with limited history. Session Usage shows trends by token type and uses consistent model colors in charts, legends and tables.
- Proxy Management accepts Clash Verge one-click subscription links, local configuration files and subscriptions up to 4 MiB. Click anywhere on Advanced settings to configure a download proxy and User-Agent. Imports handle large groups, relative provider paths and more AnyTLS, Hysteria2 and VLESS links.
- SSH server management separates the host list from the editor. Save in smaller windows, review the target and impact before deletion, and retry failed connection checks.

### Fixed

- Adding a provider to Codex from Relay opens the prefilled dialog on any tab. Cancel returns to that tab. Search saved providers and presets together. Refreshing the list preserves the entered key, and an earlier submission no longer closes a newly opened dialog.
- Client configuration previews mask keys by default while copying still includes the full configuration. Failed copies of keys, sign-in links or service addresses show an error in the current window. External import logs omit full links and imported content.
- When several Codex workspaces share an email address, choosing the wrong workspace during reauthorization prompts you to select again and preserves the original accounts and bindings. [#4045](https://github.com/jlcodes99/cockpit-tools/issues/4045)
- Codex defers automatic account switches that require a desktop restart while any window has unsent text, attachments or an active input method composition. [#4036](https://github.com/jlcodes99/cockpit-tools/issues/4036)
- With automatic switching enabled, the default Codex desktop instance can resume a task that stopped just before the switch because its quota ran out. Completed, canceled and approval-pending tasks are skipped. Each turn resumes at most once. [#4054](https://github.com/jlcodes99/cockpit-tools/issues/4054)
- The first message in a new Codex conversation in a Git project now waits for the preselected account. Composer predictions and derived requests can follow the account explicitly selected in the source thread. A child thread’s own selection takes priority. [#4020](https://github.com/jlcodes99/cockpit-tools/issues/4020) [#4021](https://github.com/jlcodes99/cockpit-tools/issues/4021) [#4033](https://github.com/jlcodes99/cockpit-tools/pull/4033)
- The Codex desktop quota indicator distinguishes the selected account from the pool total. When that account runs out of quota, choose another account or restore automatic selection from the details view. [#4057](https://github.com/jlcodes99/cockpit-tools/issues/4057)
- Removing and re-adding a Codex API pool member preserves its speed and concurrency limit. Resetting an override or permanently deleting the account clears the corresponding setting. [#4043](https://github.com/jlcodes99/cockpit-tools/issues/4043)
- Antigravity and WorkBuddy now accept multi-turn Chat and Messages requests through the local API, including histories with cross-thread delegation from the Codex terminal. Clients can supply an output token limit, but neither native CLI enforces it. [#4012](https://github.com/jlcodes99/cockpit-tools/issues/4012) [#4013](https://github.com/jlcodes99/cockpit-tools/pull/4013) [#3990](https://github.com/jlcodes99/cockpit-tools/pull/3990)
- Fixed ACP code reviews and follow-up tasks failing when Codex treated plain-text subagent instructions as encrypted. Antigravity can reuse its process when follow-up messages omit previously sent tool declarations. Its normal idle timeout increases from 15 to 60 minutes.
- After an explicit interrupt, WebSocket heartbeats alone can no longer keep a Codex API turn open past the configured idle timeout. [#4039](https://github.com/jlcodes99/cockpit-tools/issues/4039)
- Codex SSH tunnels try the last verified port when reconnecting. Manually synced hosts can reconnect during the same app session. If a busy remote service needs a new port, the old forward stays available until the remote service refreshes successfully. [#4015](https://github.com/jlcodes99/cockpit-tools/issues/4015) [#4058](https://github.com/jlcodes99/cockpit-tools/pull/4058)
- In SSH environments, the Codex overview hides local API Service start and stop controls. Antigravity tabs and Quick jump omit features unavailable on the remote host.
- Antigravity imports from extensions, WebSocket and remote hosts respect the credential’s authorization type. For unmarked tokens, a sign-in prompt from unified authorization triggers a legacy sign-in attempt and an account check. Quota checks also identify the account when agy splits its logs across files. [#4002](https://github.com/jlcodes99/cockpit-tools/pull/4002) [#4025](https://github.com/jlcodes99/cockpit-tools/issues/4025) [#4016](https://github.com/jlcodes99/cockpit-tools/pull/4016)
- Fixed WorkBuddy AI opening the previous account after a login directory migration. Local imports, current account detection and session transfers now use the migrated login. [#4053](https://github.com/jlcodes99/cockpit-tools/issues/4053)
- WorkBuddy and CodeBuddy CN model checks recognize rate limits and the free Hunyuan Flash route. When available, results include free quota and reset time. [#4032](https://github.com/jlcodes99/cockpit-tools/pull/4032)
- When refreshing the current account’s quota, CodeBuddy CN can use newer desktop credentials for the same user and tenant, reducing unnecessary sign-ins. [#4035](https://github.com/jlcodes99/cockpit-tools/issues/4035)
- Open Trae CN and TraeWork CN check-in dialogs update their status and credits after background check-in. Older queries can no longer overwrite a confirmed result. [#4030](https://github.com/jlcodes99/cockpit-tools/issues/4030)
- Proxy groups with a blank test URL use the default address. A single latency timeout is reported for that test without marking the proxy engine unavailable. [#4008](https://github.com/jlcodes99/cockpit-tools/issues/4008) [#4010](https://github.com/jlcodes99/cockpit-tools/pull/4010)
- Account and instance lists keep existing entries and offer a retry on read errors. Late responses no longer overwrite newer bindings, bring back deleted accounts or select stale targets for bulk launches and local imports.
- Quota and credit values stay readable in narrow lists. Qoder and Windsurf distinguish missing values from zero. Kiro reports successful and failed refreshes separately. The Workspace explains why an account switch or refresh failed.
- Session sync works on the first visit to session management. If an instance history sync, import or export fails, review the error and retry in the same dialog.
- Using Quick jump in Client Keys now keeps the selected key in view when the menu closes.
- Sorting and filter preferences now load correctly from files with a UTF-8 byte order mark. [#4047](https://github.com/jlcodes99/cockpit-tools/issues/4047)
- Network settings distinguish the active port from unsaved edits. Fixed false port conflicts and unresolved placeholders in errors. Retry failed configuration reads on the same page.
- Pressing Enter on Cancel in a deletion dialog no longer deletes the item. Escape closes only the active dialog layer, and hidden update notices no longer intercept shortcuts. Canceling a tag edit keeps the original tag. A failed save preserves the draft.
- Tabs, color pickers and floating card controls stay accessible in small windows. Floating cards resize to fit their content and allow you to retry a failed close. Grok CLI and Orca path fields and buttons adapt to the available width.
- Notifications open without waiting for read status to save. Previously loaded notices and WebDAV backups from the same destination remain visible offline. The recycle bin reports read failures instead of showing an empty list.
- Fixed false startup timeouts when the macOS window had already loaded in the background or while the screen was locked.
- The post-update notice uses the saved interface language even when system settings load slowly. [#3964](https://github.com/jlcodes99/cockpit-tools/issues/3964)

## [1.6.9] - 2026-12-25

### Added

- A selected session in the default Codex desktop instance can resume when the original account’s quota returns. This is off by default and only resumes an observed turn interrupted by quota exhaustion when the account and workspace still match. The settings scroll inside the dialog, keeping Save and Cancel in reach. [#3989](https://github.com/jlcodes99/cockpit-tools/pull/3989)
- Create, copy or revoke a dedicated key from the Antigravity overview. The key uses the existing local native gateway and only grants access to Antigravity ACP models in its pool. [#3987](https://github.com/jlcodes99/cockpit-tools/pull/3987)
- Responses providers can declare support for tool search or code mode when the upstream catalog omits those details. Automatic detection remains the default, with per-model settings in the API pool. [#4007](https://github.com/jlcodes99/cockpit-tools/issues/4007)
- Before signing in to Claude Desktop or Claude Code, you can check the outgoing IP, region and time of a test request. Sign-in remains available if the check fails. [#3978](https://github.com/jlcodes99/cockpit-tools/issues/3978)
- Set a local nickname in Codex account notes. Cards, lists and compact views show the nickname alongside the email address, and search matches both. [#3968](https://github.com/jlcodes99/cockpit-tools/issues/3968)
- Click an account in Codex Pelican results to open its details and add it to or remove it from the API service. A single result uses the full card for the reply and score. Multiple results line up side by side as space allows. [#3946](https://github.com/jlcodes99/cockpit-tools/issues/3946)
- When the default Windows Codex instance uses the local API service, existing WSL sync settings also apply to its sign-in and connection files. Turning off the service restores settings still managed by Cockpit. [#3741](https://github.com/jlcodes99/cockpit-tools/issues/3741)
- Paste Antigravity refresh tokens or import text and JSON files as before. Cockpit automatically detects legacy and unified authorization for each account. [#3966](https://github.com/jlcodes99/cockpit-tools/issues/3966)
- Codex auto-switch rules can prioritize accounts with or without an available reset credit. Sorting excludes used credits and those known to have expired, without changing account eligibility. [#3980](https://github.com/jlcodes99/cockpit-tools/pull/3980)
- Sort WorkBuddy accounts by total or per-category credit balance, name, or creation, switch and refresh times. Choose a custom order to drag cards or rows directly, or reorder accounts across pages in the sorting dialog.

### Changed

- On macOS, background polling pauses when the main window is minimized, hidden or sent to the menu bar. Polling resumes on return, and web views are released earlier on quit. [#3944](https://github.com/jlcodes99/cockpit-tools/pull/3944)
- WorkBuddy now shows when to retry after a temporary configuration fetch failure and distinguishes a missing model from one that failed to activate. [#4005](https://github.com/jlcodes99/cockpit-tools/issues/4005)
- Local logs redact common credential fields and OAuth callback values. Development diagnostics omit raw sign-in response strings and retain only timing fields from token claims. [#3948](https://github.com/jlcodes99/cockpit-tools/issues/3948)
- Codex quota trends separate individual history from pool estimates and show how many Codex accounts contribute. Key numbers stand out, and week labels and timestamps follow the app language.
- On narrow screens, Codex moves secondary account actions into More and keeps instance launch and editing within reach. WorkBuddy aligns card balances and offers details from the list. T3 Code and Orca show short and weekly quotas side by side for each model.
- Claude sign-in keeps the account name near the sign-in button and groups removal options under the cache summary. MCP and Skills keep both ends of long names visible. Release notes and the TraeWork empty state are easier to read in small windows.
- Zoom and pan the Codex pool charts to compare 24 hours of quota history with the suggested weekly reserve, upcoming short-window resets and estimated daily capacity over the next 1–8 weeks. The charts give accounts equal weight, exclude paused members and show gaps for missing samples. Individual history remains available while paused. [#3919](https://github.com/jlcodes99/cockpit-tools/issues/3919)
- Proxy engine logs now show each tunnel’s runtime, stop requests and exit status to help distinguish requested stops from failures such as a busy port or denied access. [#3961](https://github.com/jlcodes99/cockpit-tools/issues/3961)
- On Windows, if the main window’s renderer exits due to low memory or another failure, the app records diagnostics and attempts to reload the page at most once per minute per window. Page changes now release late event listeners, and batch quota refreshes limit concurrency to reduce memory spikes. [#3977](https://github.com/jlcodes99/cockpit-tools/issues/3977)
- Switches now look and behave more consistently in Settings, MCP and Skills. [#3942](https://github.com/jlcodes99/cockpit-tools/pull/3942)
- Token counts for Codex API key accounts and model providers now use units appropriate for the interface language. [#3970](https://github.com/jlcodes99/cockpit-tools/pull/3970)
- Update history and the dialogs shown before and after an update now render Markdown. Click a PR or issue link to open it in your default browser.

### Fixed

- Codex API pools now show a separate pending count when account or quota data is out of date. In the issue list, Antigravity accounts without a custom name show their email address with the current privacy settings applied. Long addresses no longer push actions off the screen.
- An unconfigured Responses relay in a mixed Codex pool no longer disables tool search and code mode for official models, avoiding oversized tool lists on the first turn. Editing a key’s tool settings preserves its model list and leaves the other keys’ models and tools unchanged. [#3996](https://github.com/jlcodes99/cockpit-tools/issues/3996)
- Codex can carry completed MCP calls and their inline results across an account switch without running them again. Pending calls and approvals stay with their original session. [#3973](https://github.com/jlcodes99/cockpit-tools/issues/3973)
- When restoring a missing Codex session to an instance, Cockpit picks the longer history if it contains the shorter copy in full as a prefix. [#3956](https://github.com/jlcodes99/cockpit-tools/issues/3956)
- Imported Codex accounts missing a workspace ID can use a matching official usage response to look up Skydive quota. [#3945](https://github.com/jlcodes99/cockpit-tools/issues/3945)
- An older WorkBuddy desktop login no longer suppresses renewal of a newer, separate sign-in for the same account in Cockpit. [#4001](https://github.com/jlcodes99/cockpit-tools/issues/4001)
- Fixed missing Antigravity desktop usage on macOS. When Desktop and the IDE run together, Cockpit checks each account binding. Quota calibration and session usage use the same rules and leave unresolved ties unassigned. [#4000](https://github.com/jlcodes99/cockpit-tools/pull/4000)
- Fixed blank content when switching between Antigravity session usage, quota estimates, and the account overview after scrolling tables were displayed.
- Antigravity quota estimates now show the selected date range. Refreshing a 7-, 14-, or 30-day view includes the latest activity and keeps custom dates fixed. The app no longer reports a 90% cache hit rate when there are no samples.
- Antigravity SSH account switching checks the active sign-in store before writing credentials. Leftover markers from an inactive mode no longer interrupt a normal switch. [#4004](https://github.com/jlcodes99/cockpit-tools/pull/4004)
- Fixed an issue on macOS where two scrollbars could appear side by side on the account page.
- Fixed Codex losing the account list and current selection when detail files were temporarily unavailable. Profiles no longer move legacy files between directories. Balance refreshes preserve recent name and tag edits.
- Fixed standalone CLI switches that could select the wrong workspace by email or leave a partially updated login. Desktop settings are preserved. Pelican previews identify and use the selected SSH host.
- Account exports show successes, exclusions and unreadable accounts. You can keep the successful entries and retry just the failed ones. Batch deletions on multiple platforms recover after interruption, and tag edits preserve refreshed credentials.
- Fixed WorkBuddy choosing the wrong session owner after sign-out. Failed switches restore the transferred history while preserving subsequent edits. Failed custom sort changes can be retried separately.
- Fixed WSL API service restoration after the same account refreshes its tokens. Service setup aligns existing login restrictions and recovers from interrupted writes while keeping independent edits.
- The dashboard distinguishes loading, failed and empty account lists. Slow platforms no longer hold up other platforms’ reads or preference saves. Codex display and search reuse the same nickname data.
- Fixed used and pending reset credits being counted as available. Pool history loads independently for each window and lets you retry missing accounts.
- With Hide emails enabled, quick 2FA selectors in account dialogs mask account names and codes. You can reveal the selected entry or copy the current code without showing it.
- Invalid Antigravity JSON imports report the line and column in the app language.
- The Codex API service dashboard tile shows its live status and member count, including paused members, without adding them to the account total again. Codex overview groups count visible accounts.
- Fixed excess space below the Codex API service controls in grid view. The controls now align with those on adjacent account cards. [#3999](https://github.com/jlcodes99/cockpit-tools/issues/3999)
- Fixed the account list action column covering quota details. The add-account guide now floats above the toolbar when space allows and keeps the list in place.
- Fixed HTTP 400 errors when Codex multi-agent tool declarations, history and tool choices used different namespaces. Standalone tools with matching names keep their original names. [#3988](https://github.com/jlcodes99/cockpit-tools/issues/3988) [#3993](https://github.com/jlcodes99/cockpit-tools/pull/3993)
- Fixed stale sync records and late language loads overwriting the selected language on startup. Some Codex account repair and process detection logs now use English event names. [#3964](https://github.com/jlcodes99/cockpit-tools/issues/3964)
- Fixed missing authorization fields when switching CodeBuddy China accounts. Enterprise account refreshes and account lookups now include the selected tenant. [#3930](https://github.com/jlcodes99/cockpit-tools/issues/3930)
- Fixed Codex and Antigravity account overviews jumping back to cards after switching to list or compact view. If saving fails, the selected view stays active and you can retry. [#3984](https://github.com/jlcodes99/cockpit-tools/issues/3984)
- Fixed interruptions during multi-turn tool calls with Chat Completions providers in Codex. An active connection can continue the same account’s conversation when it still has the full history. [#3958](https://github.com/jlcodes99/cockpit-tools/pull/3958) [#3952](https://github.com/jlcodes99/cockpit-tools/issues/3952)
- Fixed HTTP 400 errors when Codex conversations with cross-thread delegation history use Antigravity Gemini or WorkBuddy models. [#3986](https://github.com/jlcodes99/cockpit-tools/issues/3986)
- When Cockpit starts Codex on Windows, it reapplies the instance proxy if Computer Use rewrites its configuration during startup. After you change or disable the proxy, the next launch clears previous Cockpit overrides. [#3972](https://github.com/jlcodes99/cockpit-tools/pull/3972) [#3963](https://github.com/jlcodes99/cockpit-tools/issues/3963)
- With session sharing enabled, WorkBuddy can recover the previous account’s local sessions from the same instance’s sign-in backup when a sign-out leaves the main login file missing. [#3817](https://github.com/jlcodes99/cockpit-tools/pull/3817)
- Fixed missing proxy settings when launching WorkBuddy AI on macOS. HTTP, HTTPS and other proxy settings retain their separate addresses. [#3975](https://github.com/jlcodes99/cockpit-tools/pull/3975)
- Switching Codex accounts directly within an instance now restores missing local projects to matching sections while preserving existing placements, order and pins. [#3982](https://github.com/jlcodes99/cockpit-tools/pull/3982)
- Fixed invalid previous response IDs when returning tool results after a routing hint change reconnects a Codex API WebSocket. [#3983](https://github.com/jlcodes99/cockpit-tools/pull/3983)
- Fixed missing call ID errors in WorkBuddy for scheduled Codex tasks and manual retries, and added support for the newer automation record format. [#3974](https://github.com/jlcodes99/cockpit-tools/pull/3974) [#3981](https://github.com/jlcodes99/cockpit-tools/pull/3981)
- Fixed Codex API search compatibility. ChatGPT routes now recognize standalone `web.run` tools. If the upstream explicitly rejects `indexed_web_access`, the gateway retries without that field. [#3959](https://github.com/jlcodes99/cockpit-tools/pull/3959) [#3976](https://github.com/jlcodes99/cockpit-tools/pull/3976)
- Fixed line endings in Windows builds that could prevent account switching on SSH hosts. [#3965](https://github.com/jlcodes99/cockpit-tools/pull/3965)

## [1.6.8] - 2026-12-23

### Fixed

- Fixed a crash (React error #185) at certain window sizes. The classic sidebar’s auto-scaling algorithm overlooked the height of the local/SSH environment switcher added in [#3928](https://github.com/jlcodes99/cockpit-tools/pull/3928), causing an infinite resize loop. If automatic scaling fails, the sidebar now stops resizing and lets you scroll to reach all menu items.

## [1.6.7] - 2026-12-23

### Added

- Switch to an SSH host from the sidebar to manage remote Codex, Claude Code and Antigravity accounts. Remote switches validate all files before applying changes and attempt to restore originals if a write fails. [#3928](https://github.com/jlcodes99/cockpit-tools/pull/3928)
- Added GPT-6.3 Astra to the AIGROW preset for Codex. The default model stays the same. [#3917](https://github.com/jlcodes99/cockpit-tools/pull/3917)
- Antigravity usage tracking can keep previously collected statistics for deleted conversations. This option is off by default. [#3904](https://github.com/jlcodes99/cockpit-tools/issues/3904)
- Preview local Codex pins from a backup and restore selected conversations after closing the instance. [#3763](https://github.com/jlcodes99/cockpit-tools/issues/3763)
- Codex desktop instances can send one continuation prompt after a local subscription pool recovers from quota exhaustion. This opt-in feature requires the instance to stay open. [#3857](https://github.com/jlcodes99/cockpit-tools/issues/3857)
- Codex quota history now shows 24-hour pool totals for short and weekly windows, a suggested weekly reserve, upcoming resets and projected cycles and expirations for up to eight weeks. [#3919](https://github.com/jlcodes99/cockpit-tools/issues/3919)
- The Codex desktop status bar shows first-response time when recorded by the local gateway for the latest successful request. [#3632](https://github.com/jlcodes99/cockpit-tools/issues/3632)
- Claude Desktop account cards and lists show subscription status, including renewal dates, expiration dates and payment failures when available. [#3925](https://github.com/jlcodes99/cockpit-tools/pull/3925)
- Proxy, two-factor authentication, MCP and skill management pages now use the same entrance animation as Settings. [#3926](https://github.com/jlcodes99/cockpit-tools/pull/3926)
- Codex account tags and group membership can be managed from `cockpit-cli` and its MCP server. The new `account tags` and `account group add|remove|move` commands expose tag updates, group listing, and membership changes through the existing automation protocol under `codex_account_organization_v1`. [#3927](https://github.com/jlcodes99/cockpit-tools/pull/3927)
- Codex model fingerprint tests can be started from `cockpit-cli` and its MCP server. `pelican start --mode fingerprint` supports rendered prompt images, differential tokenizer probes, and saved model-provider targets; `pelican providers` lists provider targets and model catalogs without secrets. Fingerprint operations require the new `pelican_fingerprint_v1` desktop capability. [#3939](https://github.com/jlcodes99/cockpit-tools/pull/3939)
- When adding or reauthorizing an Antigravity account, you can choose “Legacy (compatibility mode)” or keep the default “Unified (recommended)”. Legacy sign-in saves the account before checking quota in the background and flags any required verification on the account. [#3870](https://github.com/jlcodes99/cockpit-tools/issues/3870)
- If unified sign-in fails, you can try legacy sign-in. Account cards and lists omit the legacy badge. When agy cannot retrieve quota, you can review the risks and enable direct token lookup for that account, then switch back to the CLI at any time. Direct lookup violates Section 6 of the Antigravity terms and may lead to suspension of Antigravity access.
- Antigravity moves email and notes to a separate **Pending account** tab, leaving only the authorization code field on the Google sign-in tab. When signing in to a saved account, you can copy its read-only email address.
- Antigravity now lets you copy the sign-in link for both unified and legacy sign-in, so you can use your preferred browser and paste the code back into Cockpit.
- Antigravity keeps the last quota and its timestamp after temporary failures. Manual refresh shows a brief notice and background refresh stays quiet. Quota details retain diagnostics. Account restrictions, verification requests, and CLI setup issues remain visible.
- Sign-in dialogs now show the original CLI error without an extra click. Copy and verification actions remain available. Direct quota checks are labeled “Direct token lookup (risk)”.

### Fixed

- Removed the duplicate reasoning effort selector in Codex benchmarks. Starting a new test from an account or provider no longer carries over targets from the other entry point. [#3936](https://github.com/jlcodes99/cockpit-tools/pull/3936)
- Unified button styles and typography on the proxy, MCP and skills pages and made keyboard focus easier to see. [#3941](https://github.com/jlcodes99/cockpit-tools/pull/3941)
- Fixed an issue where some WorkBuddy AI requests could bypass the proxy bound to the account at launch. [#3934](https://github.com/jlcodes99/cockpit-tools/issues/3934)
- Antigravity wakeups can recover from a browser-unavailable sign-in error by refreshing quota and retrying once before sending the prompt. Submitted prompts are never replayed. [#3937](https://github.com/jlcodes99/cockpit-tools/issues/3937)
- The local API service now accepts Realtime V3 WebSocket connections from newer Codex voice clients alongside existing voice transports. [#3933](https://github.com/jlcodes99/cockpit-tools/issues/3933)
- Fixed a rounding issue that could show 100% remaining after a small amount of Skydive usage. [#3940](https://github.com/jlcodes99/cockpit-tools/issues/3940)
- On Windows, background account checks no longer launch PowerShell every few seconds to look for an uninstalled Antigravity desktop app. Version checks and window activation also use hidden PowerShell windows. [#3938](https://github.com/jlcodes99/cockpit-tools/issues/3938)
- Codex now shows a warning and continues launching if automatic session repair fails. When a previous local project recovery is unfinished, automatic repair skips writes and preserves the recovery record and backups.
- Fixed missing GPT-6.3 Astra audio input in the Codex API model catalog for mixed account pools. [#3914](https://github.com/jlcodes99/cockpit-tools/issues/3914)
- Manual provider selection now identifies models missing from the saved account catalog. [#3916](https://github.com/jlcodes99/cockpit-tools/issues/3916)
- Fixed a WorkBuddy timeout when a child process kept the output pipe open after the key had been returned. [#3813](https://github.com/jlcodes99/cockpit-tools/issues/3813)
- Fixed missing native Tab predictions when the Codex editor loads late or a desktop update changes module identifiers while using an OAuth-linked API service. [#3915](https://github.com/jlcodes99/cockpit-tools/pull/3915) [#3943](https://github.com/jlcodes99/cockpit-tools/pull/3943)
- Codex retries quota requests once after refreshing credentials for a recoverable 401 error. Account cards clear stale errors after recovery. [#3913](https://github.com/jlcodes99/cockpit-tools/pull/3913)
- Claude Desktop accounts with a rejected login are marked as expired and excluded from switch recommendations. [#3924](https://github.com/jlcodes99/cockpit-tools/pull/3924)
- Restored the white rocket on a blue-green gradient in the sidebar. The About page now shows the app icon. [#3923](https://github.com/jlcodes99/cockpit-tools/pull/3923)
- Antigravity now recognizes more Google verification link formats during sign-in and quota checks, so you can open or copy the link directly.

## [1.6.6] - 2026-12-22

### Added

- Rank eligible Codex accounts by plan, earliest expiry, and remaining quota in any order. The existing strategy remains the default. [#3887](https://github.com/jlcodes99/cockpit-tools/issues/3887)
- Set separate short-term and weekly switching thresholds per Codex account. Use 0% to exhaust a quota or switch back to the global settings. [#3826](https://github.com/jlcodes99/cockpit-tools/issues/3826)
- Codex account cards, lists, and the launch preview show remaining Skydive quota, a countdown, and the exact reset time when available. Trial quotas are labeled. [#3900](https://github.com/jlcodes99/cockpit-tools/pull/3900)
- Set a local display name for each account on the Codex Instances page. The account picker also shows each account’s plan. [#3787](https://github.com/jlcodes99/cockpit-tools/pull/3787)
- Codex account tests now offer Dubias fingerprinting to compare model response patterns. [#3856](https://github.com/jlcodes99/cockpit-tools/pull/3856)
- Antigravity can estimate Pro and Ultra capacity, break down shared quota pools, and show usage by account and custom date range. [#3884](https://github.com/jlcodes99/cockpit-tools/pull/3884)
- On macOS, Antigravity account switches can also update connected Linux hosts over SSH. [#3875](https://github.com/jlcodes99/cockpit-tools/pull/3875)
- Sync Antigravity accounts with agy-powertools in both directions, either manually or by enabling automatic sync in Settings. [#3715](https://github.com/jlcodes99/cockpit-tools/pull/3715)
- Antigravity account switches can also update T3 Code. Team and Enterprise accounts show a notice when quota queries are unsupported. [#3844](https://github.com/jlcodes99/cockpit-tools/pull/3844)
- Appearance and platform settings now have their own tabs in Settings. Platform settings follow the sidebar order, with the remaining platforms listed afterward. [#3848](https://github.com/jlcodes99/cockpit-tools/pull/3848)
- The Windows title bar and window controls now follow the app theme. [#3766](https://github.com/jlcodes99/cockpit-tools/pull/3766)
- WorkBuddy AI account cards and lists show the daily reset time when billing provides a daily allowance period. Subscription renewals and bonus credit expiry stay separate. [#3832](https://github.com/jlcodes99/cockpit-tools/issues/3832)
- On macOS 14 and later, the built-in Codex sign-in window supports proxies. Reauthorization defaults to the account’s effective route. [#3860](https://github.com/jlcodes99/cockpit-tools/issues/3860)
- The Codex API service can use client-side tool search with compatible Chat providers to reduce the tool definitions sent on the first turn. It is off by default. [#3869](https://github.com/jlcodes99/cockpit-tools/issues/3869)
- Reset or undo a Codex instance’s config.toml and switch WebSocket transport from Maintenance & Diagnostics, settings or the instance editor.
- Codex quick settings can now open the folder containing the active `config.toml`.
- **Codex account tests** can be started, inspected and stopped from `cockpit-cli` and its MCP server. The new `pelican` commands reuse the desktop app's existing tests and consume quota on the selected accounts. [#3841](https://github.com/jlcodes99/cockpit-tools/pull/3841)
- Codex quota-reset wakeups can stagger manually selected accounts in a chosen order. The first account’s reset starts the round. You can track progress or cancel the remaining queue. A finished check releases its task lock immediately so a manual run can start. [#3853](https://github.com/jlcodes99/cockpit-tools/pull/3853)
- On Windows, set `COCKPIT_CODEX_DESKTOP_CLI_PATH` to select a local CLI for the default Codex desktop instance. Additional instances and wakeup tasks keep their existing CLI settings. [#3854](https://github.com/jlcodes99/cockpit-tools/pull/3854)

### Changed

- Switching Codex accounts now carries over local project order and expanded or collapsed projects in the sidebar.
- Codex API can wait and reselect an account when a text or image request hits a rate limit with a known reset time. With the maximum retry interval set to at least 10 seconds, a cooldown can wait up to five minutes, subject to the request timeout. [#3879](https://github.com/jlcodes99/cockpit-tools/pull/3879)
- The Codex API service now recognizes inline audio in tool results. With capability fallback enabled, an explicit rejection of audio input by GPT-6.3 Astra before execution can trigger a retry on a compatible account while preserving the audio and tool results. [#3911](https://github.com/jlcodes99/cockpit-tools/pull/3911)
- The Codex API service can now switch accounts when a long WebSocket conversation hits a rate limit (429) before output starts and the full history is available only on the current connection. Completed tool results are preserved. Manually selected accounts stay pinned.
- Release builds now optimize the main executable for size to reduce the amount of data Windows scans at startup. [#3747](https://github.com/jlcodes99/cockpit-tools/pull/3747)
- The FAQ explains how to find local projects after an account switch by returning to the Codex view from ChatGPT (Work). [#3671](https://github.com/jlcodes99/cockpit-tools/issues/3671)
- The sidebar now displays the Cockpit Tools icon and keeps the existing click interaction. [#3795](https://github.com/jlcodes99/cockpit-tools/issues/3795)

### Fixed

- Fixed an issue where switching Codex accounts or repairing session visibility could move conversations back to an old project or incorrectly mark them as ungrouped. Conversations you removed from a project stay ungrouped.
- Codex skips low-quota switch alerts when no other account is above the alert thresholds. [#3906](https://github.com/jlcodes99/cockpit-tools/issues/3906)
- Gemini Teams Standard and Gemini Enterprise Standard now show their correct plan and retain the five-hour quota when available. [#3907](https://github.com/jlcodes99/cockpit-tools/issues/3907)
- Codex now connects directly to local quota and debugging endpoints even when a proxy is enabled. The quota panel keeps the last available figures and distinguishes refresh failures from errors loading the latest totals.
- Fixed missing tools and instructions when editing or resending messages in long Codex conversations after compaction. Only exact duplicates of a complete compaction window are removed. [#3896](https://github.com/jlcodes99/cockpit-tools/pull/3896) [#3911](https://github.com/jlcodes99/cockpit-tools/pull/3911)
- WorkBuddy China now uses the desktop authentication service when adding or reauthorizing accounts and saves only the profile for the current login. CodeBuddy CN waits for the account profile before saving sign-in details. Switching picks up renewed desktop sessions, and quota checks avoid writing stale credentials back. [#3902](https://github.com/jlcodes99/cockpit-tools/issues/3902) [#3895](https://github.com/jlcodes99/cockpit-tools/issues/3895) [#3894](https://github.com/jlcodes99/cockpit-tools/issues/3894) [#3864](https://github.com/jlcodes99/cockpit-tools/issues/3864) [#3852](https://github.com/jlcodes99/cockpit-tools/issues/3852)
- Switching WorkBuddy AI accounts reuses matching local projects on the same device. Cloud sessions and projects with the same name in other folders stay separate. [#3831](https://github.com/jlcodes99/cockpit-tools/issues/3831)
- Adding and reauthorizing Antigravity accounts now use separate sign-in links. Reauthorization follows the account’s proxy, and network failures and empty codes have distinct messages. [#3888](https://github.com/jlcodes99/cockpit-tools/issues/3888) [#3880](https://github.com/jlcodes99/cockpit-tools/issues/3880) [#3871](https://github.com/jlcodes99/cockpit-tools/issues/3871) [#3862](https://github.com/jlcodes99/cockpit-tools/issues/3862)
- Codex on macOS recognizes stale configuration locks left by exited processes or reused process IDs. Busy messages identify the process and operation when known. [#3903](https://github.com/jlcodes99/cockpit-tools/issues/3903)
- Codex instance copies can locate archived or compressed session files. History index repair now supports official database migrations 10 and 11. [#3893](https://github.com/jlcodes99/cockpit-tools/issues/3893) [#3905](https://github.com/jlcodes99/cockpit-tools/issues/3905)
- When a parent session file is missing, Codex usage reports can count new usage after a verified fork without charging for inherited history. [#3803](https://github.com/jlcodes99/cockpit-tools/issues/3803)
- Codex batch resume distinguishes parent sessions from subagents and checks pending results again without resending the prompt. [#3825](https://github.com/jlcodes99/cockpit-tools/issues/3825)
- If the Codex desktop app removes the quota button during a refresh, it reappears when the toolbar has room. [#3719](https://github.com/jlcodes99/cockpit-tools/issues/3719)
- Provider-prefixed GPT models use instructions for their routed model so Astra no longer inherits Sol instructions. [#3851](https://github.com/jlcodes99/cockpit-tools/issues/3851)
- The Codex API service can carry verified WebSocket history into Gemini when switching from GPT. Explicit upstream model-not-found errors are recorded as failures. [#3836](https://github.com/jlcodes99/cockpit-tools/issues/3836) [#3762](https://github.com/jlcodes99/cockpit-tools/issues/3762)
- Codex uses the full context window reported by ACP without applying an extra 5% reduction. Newly discovered capacities update the matching instance catalog. [#3816](https://github.com/jlcodes99/cockpit-tools/issues/3816)
- Antigravity and WorkBuddy tool calls record measured steps as they arrive and retain those counts after interruption. Logs distinguish turn-level accounting, missing usage and a measured zero. [#3755](https://github.com/jlcodes99/cockpit-tools/issues/3755)
- On Windows, Codex desktop launches with a managed proxy no longer let Node parse the SOCKS address as an HTTP proxy. This applies to default and additional instances without changing system settings. [#3897](https://github.com/jlcodes99/cockpit-tools/issues/3897)
- Updated the Codex 26.1215 API key model picker to show Ultra and persistent reasoning options declared by compatible custom providers. [#3883](https://github.com/jlcodes99/cockpit-tools/issues/3883)
- An expired Codex billing record no longer replaces a valid entitlement date for the same workspace after renewal. [#3891](https://github.com/jlcodes99/cockpit-tools/issues/3891)
- When switching from HTTP back to WebSocket, the Codex API service reconnects tool results using verified conversation history. If recovery is unsafe, it requests the full input. [#3892](https://github.com/jlcodes99/cockpit-tools/issues/3892)
- Antigravity account checks and wakeups now recognize explicit account suspension notices returned as regular agy messages instead of reporting success. [#3819](https://github.com/jlcodes99/cockpit-tools/issues/3819)

## [1.6.5] - 2026-12-21

### Added

- **Codex wake-ups** now refresh each account’s quota before scheduled, startup, and manual runs. Accounts with exhausted quota and no usable credits are marked as skipped in both the results and wake-up history, without counting as failures. [#3782](https://github.com/jlcodes99/cockpit-tools/pull/3782) [#3721](https://github.com/jlcodes99/cockpit-tools/issues/3721)
- **Antigravity usage** includes isolated Orca sessions and cross-volume storage, counting migrated copies only once. [#3829](https://github.com/jlcodes99/cockpit-tools/pull/3829) [#3805](https://github.com/jlcodes99/cockpit-tools/issues/3805)
- **Antigravity** model groups, usage tracking and quota estimates now recognize Gemini Helium. [#3797](https://github.com/jlcodes99/cockpit-tools/pull/3797) [#3798](https://github.com/jlcodes99/cockpit-tools/pull/3798) [#3799](https://github.com/jlcodes99/cockpit-tools/pull/3799)
- **Codex API Service** supports remote context compaction V2 when the active key routes exclusively to compatible native ChatGPT OAuth accounts. [#3859](https://github.com/jlcodes99/cockpit-tools/pull/3859)
- **Antigravity error details and links.** View and copy the original agy error when sign-in, account switching, quota checks or wake-up tasks fail. If agy provides a verification or appeal link, copy it separately or open it in your preferred browser. [#3870](https://github.com/jlcodes99/cockpit-tools/issues/3870) [#3871](https://github.com/jlcodes99/cockpit-tools/issues/3871)
- **Antigravity reauthorization.** If switching accounts, launching a client, refreshing quota or running a manual wake-up requires you to sign in again, use the original Google account to resume the action automatically.

### Changed

- The Antigravity usage chart supports keyboard navigation. Switching usage directories keeps valid filters and resets both details and conversations to the first page. [#3830](https://github.com/jlcodes99/cockpit-tools/pull/3830)
- Release notes can expand to 640 pixels and scroll in smaller windows. [#3835](https://github.com/jlcodes99/cockpit-tools/issues/3835)
- Settings paths and logs follow the app’s typography. [#3850](https://github.com/jlcodes99/cockpit-tools/pull/3850)
- Windows portable builds link directly to the new portable ZIP so updating no longer installs a separate copy in the local apps directory. [#3868](https://github.com/jlcodes99/cockpit-tools/issues/3868)
- **WorkBuddy in Codex and T3 Code.** Credit polling no longer triggers scheduled token rotation. Cockpit defers renewal to the running default WorkBuddy client for its signed-in account and syncs updated access tokens to existing T3 Code bindings. Busy ACP sessions finish their turn before reloading.
- **WorkBuddy session renewal.** Fixed a timestamp mismatch that could skip renewal. Credit checks reuse valid sessions, concurrent requests share one refresh, and Cockpit checks for newer credentials from the same account in the default desktop client before renewing.
- WorkBuddy now shows “Sign-in expired” alongside a Reauthorize button that lets you copy the link or open it in a browser. Cached credits are labeled separately.
- You can now add more than 10 tags to an account. Each tag still allows up to 20 characters.
- macOS releases can now build Apple Silicon and Intel versions in parallel on a local Mac. Each version becomes available once it passes signing, notarization and verification.

### Fixed

- **Antigravity sign-in and switching** distinguish slow agy startup and failed version checks from an outdated CLI. Cancelling or timing out cleans up the login process, and code submission uses the same agy installation. JSON imports with just an email and refresh token now go through agy account verification. [#3865](https://github.com/jlcodes99/cockpit-tools/issues/3865) [#3862](https://github.com/jlcodes99/cockpit-tools/issues/3862) [#3870](https://github.com/jlcodes99/cockpit-tools/issues/3870)
- **Antigravity** no longer shows a premature 100% reset of the five-hour window when weekly quota is exhausted. [#3828](https://github.com/jlcodes99/cockpit-tools/pull/3828)
- Refreshing **Antigravity** usage picks up usage recorded later in conversation logs. [#3829](https://github.com/jlcodes99/cockpit-tools/pull/3829)
- **Codex and Antigravity** quota countdowns keep updating offline or with automatic refresh disabled. [#3818](https://github.com/jlcodes99/cockpit-tools/pull/3818)
- Codex quota-reset wake-ups wait for other exhausted windows on the account to recover. [#3838](https://github.com/jlcodes99/cockpit-tools/pull/3838)
- **Codex API Service** preserves the pool’s model list, default model and per-model settings across mixed routing changes. [#3820](https://github.com/jlcodes99/cockpit-tools/pull/3820) [#3796](https://github.com/jlcodes99/cockpit-tools/issues/3796)
- **Codex API Service** restores Tool Search on eligible official routes after overlapping third-party models are excluded. [#3807](https://github.com/jlcodes99/cockpit-tools/pull/3807) [#3806](https://github.com/jlcodes99/cockpit-tools/issues/3806)
- ACP tool description errors identify the field and its length or type. [#3790](https://github.com/jlcodes99/cockpit-tools/pull/3790) [#3784](https://github.com/jlcodes99/cockpit-tools/issues/3784)
- **Codex Desktop** restores native Tab suggestions on affected recent builds when predictions are enabled in API key mode. [#3843](https://github.com/jlcodes99/cockpit-tools/pull/3843)
- **CodeBuddy CN** recognizes the renamed WorkBuddy Code CN app on macOS. Background renewal now respects desktop expiration times. Quota checks reuse valid sessions and concurrent refreshes share a single renewal per account. [#3852](https://github.com/jlcodes99/cockpit-tools/issues/3852) [#3864](https://github.com/jlcodes99/cockpit-tools/issues/3864)
- **Windows** can now start Cockpit Tools without the VC++ runtime installed. [#3788](https://github.com/jlcodes99/cockpit-tools/pull/3788)
- **Windows** no longer opens duplicate instances during simultaneous launches. [#3812](https://github.com/jlcodes99/cockpit-tools/pull/3812) [#3810](https://github.com/jlcodes99/cockpit-tools/issues/3810)
- **Windows** no longer replays the sidebar animation when restoring the window. [#3849](https://github.com/jlcodes99/cockpit-tools/pull/3849)
- Fixed occasional crashes during **Windows** shutdown. [#3811](https://github.com/jlcodes99/cockpit-tools/pull/3811) [#3809](https://github.com/jlcodes99/cockpit-tools/issues/3809)
- **Windows** in-app updates wait for the previous process to release its files. [#3847](https://github.com/jlcodes99/cockpit-tools/pull/3847)
- **Linux** unmanaged installations use manual downloads to avoid an AppImage overwrite. Failed update installations allow a fresh download and clear the stale ready status. [#3867](https://github.com/jlcodes99/cockpit-tools/pull/3867) [#3866](https://github.com/jlcodes99/cockpit-tools/issues/3866)
- Turning off the WebSocket service in Settings now keeps the local listener disabled after a restart and clears stale server status files. [#3861](https://github.com/jlcodes99/cockpit-tools/issues/3861)
- **Codex API Service** preserves Codex's built-in image generation tool under the default managed provider configuration when image generation is enabled. [#3840](https://github.com/jlcodes99/cockpit-tools/issues/3840)
- **Codex API Service** keeps image generation and image edit requests within the account pool bound to each non-inheriting API key instead of routing to accounts in other pools. [#3791](https://github.com/jlcodes99/cockpit-tools/issues/3791)
- **Codex API Service** returns explicit upstream input rejections such as oversized audio directly during WebSocket preloading instead of reporting a generic 502 that triggers client reconnects. [#3855](https://github.com/jlcodes99/cockpit-tools/issues/3855)
- **Codex** restores pre-selecting an account from the status bar quota capsule before sending the first message in a new conversation on recent desktop builds. [#3824](https://github.com/jlcodes99/cockpit-tools/issues/3824)

## [1.6.4] - 2026-12-21

### Added

- **Antigravity now uses the official agy CLI** for sign-in, credential renewal, quota and plan lookups, account checks and wake-up tasks. Cockpit no longer calls these services directly with account tokens. Existing wake-up tasks continue to work without reconfiguration.
- **Existing Antigravity accounts can stay signed in.** Both standard and unified credentials continue to work if they remain valid and have the required permissions. To add a personal or team account, sign in with Google and paste the authorization code from your browser into Cockpit.
- **Antigravity sign-in and renewal fixes.** Unified credentials now renew correctly near or after expiry. On macOS and Windows, account switching follows the official client's credential storage rules to reduce sign-in prompts after a restart.
- **Antigravity error dialogs** now explain why sign-in, import or account switching failed and how to resolve the issue.
- **Antigravity now supports agy version checks and one-click installation or upgrades.** Unified sign-in and renewal require agy v1.5.28+ and quota checks require agy v1.5.22+. Switching and launching require Antigravity Desktop 2.42.0+ or Antigravity IDE 2.7.0+.
- Codex API Service adds an optional local queue for large native HTTP Responses uploads, including compact requests. The queue is off by default. In Accounts → Routing Options, you can enable the queue, monitor its status and adjust the size threshold, upload concurrency, wait time and recovery window. Small requests can continue while large uploads wait.

### Changed

- Desktop updates roll out by platform. You can check for updates as soon as your package is verified, even if other platforms are still building.
- Large Codex conversations use less memory when saving continuation history. An oversized partial turn no longer displaces other conversations from the recovery cache.
- When Astra explicitly rejects Ultra, Codex can retry with Max on that account. If an account rejects audio input before execution, Codex can try a compatible Astra account when the conversation can be safely replayed. The original media is preserved.

## [1.6.3] - 2026-12-19

### Added

- **Antigravity** can keep the default desktop or IDE window open during a shared account switch. With “Keep windows open” enabled, Cockpit tries to reload only the selected client’s background service and prompts for a manual restart if it cannot confirm the reload.
- **Codex API Service** accepts reference images and masks at `/v1/images/generations`, plus `markup` on native image providers that support it.
- **Antigravity** adds redacted account switch logs on macOS and Windows. Each switch has a reference number for tracing token refreshes, credential writes and client launches. Permission preset warnings distinguish policy restrictions from sandbox availability.
- **Antigravity** can use agy alone for quota checks. This opt-in switch in General and Quick Settings disables legacy fallback, keeps the previous quota on failure, and retains the last known plan when agy omits it.
- **Codex** lets each instance wait up to 25 seconds (default), 60 seconds, or 120 seconds for each session to become ready after an account switch.
- **Codex API Service** now favors earlier expirations when paid accounts tie on priority, plan, and remaining quota in automatic routing.
- **WorkBuddy AI** now supports manual and scheduled daily check-ins with a history view. Overlapping manual and scheduled check-ins for the same account share one request.

### Fixed

- **Codex on Windows** can start the default profile and additional instances when the Microsoft Store package registers ChatGPT and Skydive with the same executable.
- **Antigravity** updates the active unified login when switching the default CLI or signing in through Orca’s native CLI integration. Isolated CLI sessions keep their own accounts.
- **Codex API Service** separates Chat progress from final answers and preserves spacing between messages. Tool results containing JSON text no longer trigger false image detection, and image attachments work with Chat providers that require text-only tool messages.
- **Codex API Service** reports reasoning-only completions as empty answers while preserving usage. Conditional requests for the model list reduce unnecessary downloads when accounts rotate.
- **Codex API Service** preserves image input when an eligible subscription supports the same model as a text-only relay. Disabling image generation removes reserved image functions from text requests while preserving other tools and attachments.
- **Gemini and WorkBuddy** accept longer tool descriptions when continuing Codex conversations.
- **Codex** recovers stale Windows profile locks when a process ID has been reused. Busy messages no longer show local paths or assume a second installation.
- **Antigravity on macOS and Windows** now follows the client’s active login file when switching or importing accounts after a credential store timeout or in forced file mode. Windows instances read and update their own unified login files without changing the main account.
- **Antigravity** uses the detected desktop version for personal OAuth token requests and refreshes. Account switches verify system credentials, roll back desktop and CLI files on write failures, and preserve recognized Google Cloud and unified login credentials.
- The classic sidebar and main content now move together when expanding or collapsing, with support for reduced motion.
- **Codex** respects SSH auto-connect preferences when switching accounts after sign-out. Matching SSH project groups and missing local pin order can be restored while explicitly cleared pin lists stay empty.
- **Codex API Service** can switch to a backup account after quota exhaustion even when the conversation includes scheduled runs.
- **WorkBuddy and CodeBuddy China** restore batch model testing from the toolbar for selected accounts, the current account, or all accounts.
- The plugin WebSocket now listens on loopback for both preferred and fallback ports. WSL plugins need access to Windows loopback.
- Google authorization reports success only after the account is saved. Failed manual callbacks can be retried.
- Opening the app again during Windows startup no longer creates a second main window. Account switching finds the correct key reader in recent WorkBuddy AI installations.
- On Linux, closing another Tauri app no longer removes the tray icon. AppImage builds exclude bundled library paths when launching system terminals.
- WorkBuddy hides internal compaction summaries. Interrupted Gemini subagents can resume on a same-turn message when the conversation history matches. Interrupted ACP requests retain measured usage.
- Fixed MiniMax Code check-in signatures and avoided resubmitting claims after an uncertain result.
- Stale Codex refreshes no longer overwrite reset credits. Antigravity quick and general settings agree on refresh intervals when quota reset wakeups are active.
- **Codex** keeps the original GPT-6.3 Astra ID and repairs stale provider aliases so direct requests use the selected model after account edits, provider syncs or OAuth changes.
- **Antigravity** handles unified sign-in credentials more reliably during account switches. The account list and floating window reflect external changes to the shared account. Orca follows the latest selection when switching in quick succession.
- **Codex** restores the Fast menu on affected desktop versions, preserves login metadata when rewriting unchanged credentials, and prevents repeated reads from restoring rejected credentials.
- **Codex API Service** handles null function calls in streaming responses and reduces memory copying for long conversations and image edit retries. Overload logs distinguish upstream status codes from retry hints.
- Hiding the main window pauses periodic Codex API status and account usage display updates while the background service continues running.
- **Codex API Service** now returns a conversation to automatic selection when its chosen account leaves the API key’s pool. The next message or scheduled task can use another authorized account that supports the model.

## [1.6.2] - 2026-12-15

### Added

- **Account tours** start on your first visit to each platform, even if you already have accounts. They highlight where to add an account, choose a sign-in method and switch or launch. Replay from the question mark beside Add, or use the manual to resume a tour or turn off automatic tours.
- On Windows, edit a **Codex instance** to copy a WSL command that gives the CLI its own sign-in and session directory. Desktop WSL connections are unchanged. [#3705](https://github.com/jlcodes99/cockpit-tools/issues/3705)
- **Antigravity CLI** can launch with a separate sign-in for each account. Run accounts in parallel with their own settings and history while keeping the desktop and default CLI sign-ins unchanged. [#3686](https://github.com/jlcodes99/cockpit-tools/pull/3686)
- **Codex API Service** includes an upgrade check script that detects likely database rebuilds and checks when the local models endpoint is ready. [#3696](https://github.com/jlcodes99/cockpit-tools/pull/3696)

### Changed

- With **background updates** enabled, the sidebar shows download progress. Automatic pop-ups now wait until the update is ready to install on restart. [#3700](https://github.com/jlcodes99/cockpit-tools/issues/3700)
- The **Antigravity desktop** switch dialog explains when the running client picks up a new sign-in and what to check if the project list appears empty. [#3698](https://github.com/jlcodes99/cockpit-tools/issues/3698) [#3704](https://github.com/jlcodes99/cockpit-tools/issues/3704)
- In **Codex**, choose an account in Quota & Usage before sending the first message in a new chat.
- Documented how **Codex API Service** clients can handle a replacement Responses stream ID when the upstream changes before output begins. [#3684](https://github.com/jlcodes99/cockpit-tools/issues/3684)

### Fixed

- **Codex automatic quick repair** now keeps the latest three identifiable automatic repair backups per instance after a successful repair. Backup management shows session repair storage and reclaimable space. The dedicated cleanup action preserves manual backups and older backups of unknown origin. [#3711](https://github.com/jlcodes99/cockpit-tools/issues/3711)
- Fixed update download retries when URLs contain signature, checksum or network keywords. [#3712](https://github.com/jlcodes99/cockpit-tools/pull/3712)
- Codex now shows only the reasoning levels reported by Antigravity and WorkBuddy. Switching to a model without a reasoning selector, such as Orchestrator, no longer fails because of a previous model’s effort setting.
- Proxy setup now prompts you to add a proxy once Mihomo is ready. The onboarding toggle label wraps more evenly in narrow windows.
- **Codex with Antigravity or WorkBuddy** remembers measured context windows across restarts in API Service and individual instances. Switching models no longer triggers early compaction just because an older measurement fell out of recent history.
- **Codex** can recover a summary from messages when WorkBuddy or Antigravity encounters a shortened history with completed tool calls. Switching back to GPT no longer blocks a new question over those calls or forwards their arguments and results. [#3699](https://github.com/jlcodes99/cockpit-tools/issues/3699)
- **Antigravity** marks explicit service suspensions for terms violations in the account list even when quota data is available. [#3701](https://github.com/jlcodes99/cockpit-tools/issues/3701)
- Fixed **2FA** backup JSON and migration QR SVG exports failing after a save location was selected in the desktop app. [#3707](https://github.com/jlcodes99/cockpit-tools/issues/3707)
- Fixed copying reopened **Codex** sessions to another instance on Windows when the same file was recorded with a different path prefix. [#3706](https://github.com/jlcodes99/cockpit-tools/issues/3706) [#3708](https://github.com/jlcodes99/cockpit-tools/pull/3708)
- **Codex** instance sync skips identical conversations and repairs only the index when needed, avoiding repeated backups and copies. [#3709](https://github.com/jlcodes99/cockpit-tools/pull/3709)
- Hidden or minimized windows now release queued scrollbar scans and refresh the current page when restored. [#3702](https://github.com/jlcodes99/cockpit-tools/issues/3702) [#3703](https://github.com/jlcodes99/cockpit-tools/pull/3703)
- Fixed scheduled messages failing immediately in **Codex with Antigravity** and blocking subsequent replies in the same conversation. Manual follow-ups no longer resubmit unanswered scheduled messages, even when tool declarations appear between turns. New questions with tool declarations can continue after an earlier response expires.
- **WorkBuddy and Antigravity in Codex** now accept collaboration tools with encrypted fields and the Codex `functions.exec` grammar after a model switch. Incompatible schemas now identify the affected tool and field. [#3697](https://github.com/jlcodes99/cockpit-tools/issues/3697)
- Fixed **Codex** showing “Custom” when a wrapped desktop resume request kept a model that was removed after a provider switch. [#3666](https://github.com/jlcodes99/cockpit-tools/issues/3666)
- **Codex API Service** now identifies unsupported capabilities when no compatible backup account is available. If the upstream rejects a tool, the original error and parameter are preserved. [#3627](https://github.com/jlcodes99/cockpit-tools/issues/3627)
- **Antigravity in Codex** now receives text and screenshots from a single tool result together, reducing the wait between screen actions. Device operations use the tools exposed by Codex when available.
- **Antigravity in Codex** now sends workspace operations to Codex even in full-access mode. File reads, searches, edits and commands appear in the conversation’s expandable activity history. Dedicated instances and the local API Service both follow the current chat’s permissions.
- **Codex output speed** now pairs WorkBuddy and Antigravity token totals with generation time across tool calls. Older records without matching timing no longer inflate the displayed speed.
- **Codex with Antigravity or WorkBuddy** now honors the stream idle timeout during generation. Plan changes count as progress, long pauses show a waiting indicator, and unexpected CLI disconnects are reported separately from timeouts. [#3691](https://github.com/jlcodes99/cockpit-tools/issues/3691)
- On **Windows**, reopening the main window after a WebView2 browser process exit now restores its content. [#3695](https://github.com/jlcodes99/cockpit-tools/pull/3695) [#3694](https://github.com/jlcodes99/cockpit-tools/issues/3694)
- **Proxy Manager** now checks both TCP and UDP before selecting a local port, avoiding startup timeouts during latency tests. [#3689](https://github.com/jlcodes99/cockpit-tools/pull/3689) [#3688](https://github.com/jlcodes99/cockpit-tools/issues/3688)
- Reduced HTTP 403 errors during background **Claude Desktop** usage refreshes. [#3692](https://github.com/jlcodes99/cockpit-tools/pull/3692)
- Fixed **Codex API Service** returning an empty success for non-streaming requests when the upstream ended incomplete with no output, usage or reason. [#3685](https://github.com/jlcodes99/cockpit-tools/issues/3685)
- **Codex request details** now show the final gateway error alongside the last upstream attempt when their status or error code differs. [#3693](https://github.com/jlcodes99/cockpit-tools/issues/3693)
- **Codex SSH sync** no longer waits indefinitely on a finished thread in an error state. Active threads still defer the restart. [#3687](https://github.com/jlcodes99/cockpit-tools/pull/3687)

## [1.6.1] - 2026-12-14

### Added

- **Codex** can optionally switch accounts during active tasks. Cancel the countdown or wait for idle, resume interrupted tasks together, and see the outcome for each conversation. Switching during tasks is off by default. [#3664](https://github.com/jlcodes99/cockpit-tools/pull/3664) [#3662](https://github.com/jlcodes99/cockpit-tools/issues/3662)
- **Antigravity automatic switching and Codex API Service** can prioritize the earliest weekly quota reset. [#3648](https://github.com/jlcodes99/cockpit-tools/issues/3648)
- GPT-6.3 Astra is now available in **Codex** benchmark and wake-up presets. [#3673](https://github.com/jlcodes99/cockpit-tools/issues/3673)

### Changed

- **Antigravity** sorts large account lists faster. [#3678](https://github.com/jlcodes99/cockpit-tools/pull/3678)
- The **Antigravity** activity heatmap now has month labels and keyboard navigation. [#3679](https://github.com/jlcodes99/cockpit-tools/pull/3679)
- **WorkBuddy** quota and current-account refresh intervals can be set up to seven days. [#3669](https://github.com/jlcodes99/cockpit-tools/issues/3669)
- **WorkBuddy and Antigravity in Codex** now receive guidance to share a brief plan and progress updates during multi-step tasks in both the API Service and dedicated instances. Simple questions and requests for only the final result get a direct answer.

### Fixed

- Fixed excessive context growth when **WorkBuddy** viewed images returned by tools. [#3682](https://github.com/jlcodes99/cockpit-tools/issues/3682)
- Fixed missing tool screenshots in **Antigravity**.
- Improved context usage reporting for multi-step **Antigravity** tasks to reduce stale readings when resuming a conversation. [#3680](https://github.com/jlcodes99/cockpit-tools/issues/3680)
- Fixed interrupted conversations when WorkBuddy or Antigravity passed integer tool arguments as quoted numbers.
- Fixed HTTP 400 errors when **Codex** dispatched tasks to WorkBuddy and Antigravity subagents using a different model. [#3681](https://github.com/jlcodes99/cockpit-tools/issues/3681)
- Fixed **WorkBuddy and Antigravity** rejecting tool definitions with regular expressions or URI constraints. [#3667](https://github.com/jlcodes99/cockpit-tools/issues/3667)
- Fixed **T3 Code** sending compatibility aliases to direct third-party Responses providers. [#3674](https://github.com/jlcodes99/cockpit-tools/issues/3674)
- Improved model selection when resuming **Codex** conversations after a provider change. [#3666](https://github.com/jlcodes99/cockpit-tools/issues/3666)
- Improved local project recovery after **Codex** account switches. [#3671](https://github.com/jlcodes99/cockpit-tools/issues/3671)
- Fixed detection of the main process in recent versions of **Codex** on macOS. [#3663](https://github.com/jlcodes99/cockpit-tools/pull/3663) [#3659](https://github.com/jlcodes99/cockpit-tools/issues/3659) [#3658](https://github.com/jlcodes99/cockpit-tools/issues/3658)
- Fixed stale group counts and filter results after **Codex** account group changes. [#3670](https://github.com/jlcodes99/cockpit-tools/pull/3670)
- Fixed **Antigravity** mixing five-hour and weekly quotas in older records. [#3676](https://github.com/jlcodes99/cockpit-tools/pull/3676)
- Fixed missed **Antigravity** wake-ups after Gemini 4 Neon weekly quota resets. [#3660](https://github.com/jlcodes99/cockpit-tools/pull/3660)
- Fixed older queries overwriting newly synchronized **Antigravity** session usage. [#3677](https://github.com/jlcodes99/cockpit-tools/pull/3677)
- Improved startup responsiveness when macOS restores the app at login. [#3626](https://github.com/jlcodes99/cockpit-tools/pull/3626)
- Fixed general settings autosave in development mode. [#3665](https://github.com/jlcodes99/cockpit-tools/pull/3665)
- Fixed **2FA** codes being generated with default settings when supplied parameters were invalid. [#3612](https://github.com/jlcodes99/cockpit-tools/pull/3612)
- Fixed stale version information during quota refreshes after upgrading **Antigravity CLI** on Windows when launched through a `.cmd` or `.bat` script. [#3643](https://github.com/jlcodes99/cockpit-tools/pull/3643)
- Fixed premature context compaction in **Codex** when the provider gateway reduced the context window of GPT-6.3 Astra and other supported models to 128,000 tokens.
- **Codex** now uses the tool search support reported by third-party Chat and Responses providers when fetching models. Tool search is restored when all eligible routes for a model support it.
- Fixed an issue where **WorkBuddy and Antigravity** could interrupt a Codex conversation by rejecting tools found through search as unknown.
- Fixed an issue where selecting a model for one **WorkBuddy** subagent in Codex could interrupt the entire parallel batch and cause a 409 error on the next request.
- Fixed an issue where restarting the **API Service** could reset tool settings and select an unsupported reasoning level for WorkBuddy or Antigravity models in Codex.

## [1.6.0] - 2026-12-14

### Added

- **Use Antigravity and WorkBuddy in Codex.** Launch the Codex desktop app or CLI with an Antigravity account or a personal WorkBuddy account. Both the default instance and additional instances work independently of the global API Service.
- **Continue the same Codex chat across platforms.** When you switch between WorkBuddy and Antigravity, the new model receives the task, recent replies and a summary of tool activity. It can look up more history as needed. Switching accounts on the same platform first tries to resume the original session.
- **Codex API Service pools now support Antigravity.** In Native Rust mode, add Antigravity and WorkBuddy accounts directly from their Codex account cards. Eligible Free accounts can also be added manually.
- **Manage MCP servers and skills in one place.** Compare configurations across clients and instances, enable servers and install skills in bulk. Before syncing, review conflicting settings and see which instances share a skills folder.
- **Import skills** from local folders, ZIP files, the marketplace or public GitHub repositories. After MCP or skill changes, Cockpit requests a refresh from connected Codex desktop and CLI sessions and identifies clients that need a manual refresh or a new chat.
- **GPT-6.3 Astra and MiniMax-M4 are available.** Codex includes Astra and its API pricing. Both the Chinese and international MiniMax presets in Claude Code and Codex support M4, including image input in Codex. [#3573](https://github.com/jlcodes99/cockpit-tools/pull/3573)
- **Choose an account per chat.** In the desktop usage panel, see the last account used, select an account from the local Native Rust pool or return to automatic selection. An unavailable selection triggers a notice for that chat only.
- **WorkBuddy and Antigravity respect the permissions of the current Codex chat** in both dedicated instances and the API Service. Codex handles file and terminal operations in approval mode. With confirmed full access, Antigravity can run tools directly in the project.
- **With Codex desktop enhancements enabled**, the status bar shows elapsed time and progress during launch, account or platform switches and session recovery without adding messages to the chat. Once output starts, it shows the active account’s quota or credits, plus output speed and cache hit rate when available. Antigravity shows five-hour and weekly balances for the selected model.
- **Launch preview** lets you choose which models each instance shows. WorkBuddy and Antigravity instances also have separate settings for reasoning effort, OAuth sign-in, image generation and the CLI project folder.
- **Account switch notices** can be turned off or customized per API key for supported external clients. Show just the reason or include a masked email address and recent quota. Full mode also reveals the full email address, plan and reset time to the key holder.
- **Account groups** can be reordered by dragging custom tabs. Tag filters and group controls are now consistent across CodeBuddy, WorkBuddy, Gemini and other platforms. [#3607](https://github.com/jlcodes99/cockpit-tools/pull/3607)
- **ZCode 4.x** supports importing and switching Z.ai accounts signed in through the China region. Missing balances no longer appear as zero. [#3614](https://github.com/jlcodes99/cockpit-tools/pull/3614)
- **Setup checks** identify missing or unavailable clients when you add pool members, launch an instance or start a chat. Download WorkBuddy, install the Antigravity CLI in one click or change the path and check again. Other available platforms remain usable.

### Changed

- **The new account layout is on by default.** Tabs, the top-left platform menu, toolbars and account cards now look consistent across platforms. Turn off Modern account layout in Settings → General to restore the classic view. [#3633](https://github.com/jlcodes99/cockpit-tools/pull/3633)
- **Antigravity cards** show five-hour and weekly balances side by side for each model, with the last refresh or switch time beside notes. Quick settings wrap in narrow windows.
- **Automatic selection** prefers the original account. If a WorkBuddy or Antigravity account runs out of quota, hits a rate limit or loses authorization before output begins, the service can switch to another eligible account on the same platform. Dedicated instances use only their bound account.
- **Startup and background activity** use fewer resources during initial loading, scrolling and multi-instance use. Hidden windows pause updates to logs, instance lists and Codex usage. Scanning large sessions uses less memory and retains previous totals if a scan cannot finish. [#3570](https://github.com/jlcodes99/cockpit-tools/pull/3570) [#3586](https://github.com/jlcodes99/cockpit-tools/pull/3586) [#3609](https://github.com/jlcodes99/cockpit-tools/pull/3609) [#3616](https://github.com/jlcodes99/cockpit-tools/pull/3616) [#3595](https://github.com/jlcodes99/cockpit-tools/pull/3595)
- **Launch multiple instances** at once and track each one separately. Starting the CLI keeps existing desktop windows open. Quick launch uses the selected account and project folder, and you can cancel session resumption after the client starts.
- **SSH sync** can refresh supported Linux services without the desktop client running. Wait for remote tasks to finish or interrupt them and restart the service. The panel reports configuration writes and remote account confirmation separately. [#3636](https://github.com/jlcodes99/cockpit-tools/pull/3636)
- **Instances connected directly to ChatGPT** automatically add new official models, preserve defaults and custom settings, and leave manually removed models out. API Key and API Service instances can select Fast again after a desktop update. [#3617](https://github.com/jlcodes99/cockpit-tools/issues/3617)
- **Quota and usage** lets you refresh the bound account’s balance. With the local API Service, the panel labels pooled credits or average quota until an account is selected, then shows the actual account after a successful request. Estimated context usage is marked with ≈.
- **Request details** show the account used, token usage, context usage and credits spent. Even with body logging off, you can see the size and reasoning effort of each attempt and distinguish Persistent from `disabled`. Clear the account preference for just the current chat. [#3594](https://github.com/jlcodes99/cockpit-tools/pull/3594) [#3625](https://github.com/jlcodes99/cockpit-tools/issues/3625)
- **Service controls** separate starting the service from switching a Codex instance to it. Canceling a switch preserves account bindings and model routing. Timeout changes apply to new requests only. If the service is busy, you can retry port or access changes without losing the current connection.
- **Keys and privacy.** Disable the last active client key while retaining access to its own status. The page respects email masking from the account overview and hides keys again when you leave. Cloudflare Access credentials are stripped from requests to model providers. [#3635](https://github.com/jlcodes99/cockpit-tools/pull/3635)
- **Pool management** lets you save available members in a batch and review failures separately. Restored accounts retain pool and key assignments. The service can start if individual accounts or historical statistics are temporarily unavailable and flags incomplete statistics.
- **Bulk imports** show saved accounts while quotas refresh in the background. JSON imports show progress for WorkBuddy, CodeBuddy, CodeBuddy CN and MiniMax Code. Antigravity and Claude continue past invalid entries and list the reasons for failures.
- **Antigravity token usage** combines local sessions across T3 Code accounts by default, removes duplicate records and includes previously missed usage. Select a directory to limit totals to that location. [#3602](https://github.com/jlcodes99/cockpit-tools/pull/3602) [#3622](https://github.com/jlcodes99/cockpit-tools/pull/3622)
- **Codex token charts** use a solid line for usage per interval and a dashed line for the running total. Codex and Antigravity session usage and Antigravity and Cursor quota history refresh at local midnight. [#3582](https://github.com/jlcodes99/cockpit-tools/pull/3582) [#3591](https://github.com/jlcodes99/cockpit-tools/pull/3591) [#3615](https://github.com/jlcodes99/cockpit-tools/pull/3615)
- **Subscription labels** now match across account pages, groups, instances, launch previews and the dashboard. Codex API Service, T3 Code, Orca and the macOS menu distinguish Antigravity ULTRA 5X from ULTRA 20X.
- **Storage management** shows disk usage by directory and previews unused instances and leftover files by platform. You can keep recovery records when clearing WorkBuddy and Antigravity caches for Codex. Active sessions are skipped. After 30 days of inactivity, caches and recovery records are cleared automatically while the original Codex chats remain.
- **The log viewer** can collapse to a floating button and keep filters and reading position across pages. Switching files no longer shows or copies the previous log. Truncated previews are marked. [#3585](https://github.com/jlcodes99/cockpit-tools/pull/3585)
- **The expanded classic sidebar** arranges tools in two columns with MCP and Skills first, leaving more room for the platform list.
- **Antigravity sign-in and installation.** Missing desktop permissions prompt you to reauthorize without blocking launch. Proxy settings identify accounts by email. One-click installation supports newer CLI binaries larger than 256 MiB after extraction. [#3587](https://github.com/jlcodes99/cockpit-tools/pull/3587) [#3577](https://github.com/jlcodes99/cockpit-tools/issues/3577) [#3628](https://github.com/jlcodes99/cockpit-tools/issues/3628)
- **WorkBuddy and CodeBuddy CN** now check models for the selected account from its card or list row. After sign-in expires, CodeBuddy and CodeBuddy CN retry automatic refresh hourly. Manual refresh remains available.
- **Linux and WSL updates** distinguish waiting for system authorization from installation and show a manual command if authorization fails. [#3654](https://github.com/jlcodes99/cockpit-tools/pull/3654)

### Fixed

- **Tool use and recovery** are more reliable. WorkBuddy and Antigravity can find tools on demand and accept follow-up instructions during a tool call. After compaction, a rollback or session expiry, Cockpit tries to resume the chat without repeating actions confirmed as complete.
- **Reauthorization** retains your selected account, instance and launch mode. Cancel before the new login is saved to keep the original account and model routing. Cancel launch afterward to keep the new account. Closing an earlier sign-in window no longer interrupts a new sign-in. [#3647](https://github.com/jlcodes99/cockpit-tools/issues/3647)
- **Automatic switching and task resumption** work with the latest Codex desktop session controls. Switches are less likely to stall, and timeout messages distinguish a disconnected client from an unconfirmed last turn. [#3650](https://github.com/jlcodes99/cockpit-tools/issues/3650) [#3651](https://github.com/jlcodes99/cockpit-tools/issues/3651) [#3649](https://github.com/jlcodes99/cockpit-tools/issues/3649)
- **Antigravity 2.40** restores Chinese localization, layout settings and the quota indicator in affected desktop windows. Switching accounts on the primary Windows instance now updates and verifies unified sign-in when enabled. [#3640](https://github.com/jlcodes99/cockpit-tools/pull/3640) [#3656](https://github.com/jlcodes99/cockpit-tools/pull/3656)
- **WorkBuddy for China** no longer shows the old account after a switch on version 5.13.0. Each instance retains its own login. The CLI, MCP and web reports recognize new credit packages and use itemized balances when totals are incomplete. [#3604](https://github.com/jlcodes99/cockpit-tools/issues/3604)
- **Windows.** Fixed an unresponsive main window after minimizing to the tray. Background account refreshes launch PowerShell less often, and Antigravity quota checks cause fewer busy cursor flashes. [#3644](https://github.com/jlcodes99/cockpit-tools/pull/3644) [#3630](https://github.com/jlcodes99/cockpit-tools/issues/3630)
- **Codex wakeups.** Fixed a crash during scheduled or manual wakeups. [#3642](https://github.com/jlcodes99/cockpit-tools/pull/3642)
- **Long chats and image generation.** Fixed oversized DeepSeek chats failing to compact automatically or with `/compact`. WebSocket clients can stop a reply and continue the chat, and streamed image responses now support larger images.
- **Accounts and tags.** Fixed accounts from different organizations or regions being merged incorrectly and reimports overwriting another account’s login. Codex bulk imports can merge tags. After bulk tag removal, retry only the accounts that failed.
- **Quota refreshes** retain the last balance and report individual failures while other accounts continue updating. In WorkBuddy, CodeBuddy, CodeBuddy CN, Cursor, Kiro and Trae, a refresh from an old session can no longer overwrite a switch or sign-out.
- **Proxy checks before account switches** reduce the risk of closing the current window or changing sign-in state when the target proxy is unavailable. This applies to Cursor, Kiro, GitHub Copilot, CodeBuddy, Windsurf, Trae, Zed, ZCode and MiniMax Code.
- **Antigravity automatic switching and wakeups** recognize accounts with grouped quotas only. Switching checks continue during live refreshes. A five-hour quota reset alone can trigger a wakeup with the chosen model. Settings explain supported clients and thresholds. [#3599](https://github.com/jlcodes99/cockpit-tools/issues/3599) [#3597](https://github.com/jlcodes99/cockpit-tools/pull/3597) [#3645](https://github.com/jlcodes99/cockpit-tools/pull/3645)
- **The configured API Service speed** applies when the client leaves it unspecified. Compatible model slots retain Persistent for GPT-6.3 Astra. If the provider explicitly rejects that option before execution, the service can retry once on the same account without it and explain why in request details. [#3621](https://github.com/jlcodes99/cockpit-tools/pull/3621) [#3652](https://github.com/jlcodes99/cockpit-tools/pull/3652) [#3631](https://github.com/jlcodes99/cockpit-tools/pull/3631)
- **Automatic selection for chat and images** can try another eligible account or image source if credentials cannot be refreshed before the first request is sent.
- **2FA codes** retain their algorithm, digit count and period on import and save. Copying recalculates the current code. Google migration QR codes support six or eight digits with SHA1, SHA256 or SHA512 and a 30-second period. Use JSON backups for other periods. [#3600](https://github.com/jlcodes99/cockpit-tools/issues/3600)
- **Claude Desktop** can find the Windows Store app after updates, import previously rejected cookies and report quota check failures sooner. Claude Gateway clears the previous balance when you change the key or service address. [#3578](https://github.com/jlcodes99/cockpit-tools/pull/3578) [#3592](https://github.com/jlcodes99/cockpit-tools/pull/3592) [#3593](https://github.com/jlcodes99/cockpit-tools/pull/3593)
- Fixed **Trae and Trae CN** model requests failing with 4011 or 429 after the first OAuth sign-in because of mismatched device information. The client can start before plan and usage updates finish after a switch. [#3608](https://github.com/jlcodes99/cockpit-tools/pull/3608)
- **T3 Code** can refresh provider models with the chat quota indicator off. Usage filters list providers for the current directory only and remember the previous selection when you return. [#3569](https://github.com/jlcodes99/cockpit-tools/pull/3569)
- **Quick settings** let you control automatic repairs for missing conversations and, on macOS, refresh the CLI after account switches. The default account can refresh its credentials even when only additional instances are running.
- **CodeBuddy and Qoder.** Account filters on the overview page no longer make instances report a missing bound account.
- **macOS and Linux.** Fixed background processes lingering after canceling Antigravity CLI detection or launching Orca directly. On macOS, additional Codex instances can run local tools when the Cockpit data directory is a symbolic link. [#3638](https://github.com/jlcodes99/cockpit-tools/issues/3638)
- **Instance cleanup** can remove unused instances containing read-only files and partially deleted temporary directories. If old backups cannot be removed, a completed backup still records its save time and can upload to WebDAV.
- **Gemini quota bars** show a dash for unknown usage and an empty bar for zero usage on cards, in lists and details, and on the dashboard.
- **Keyboard controls.** Fixed group names being submitted during IME composition, lost focus after dialog and list actions, and Esc hiding installation progress during updates. [#3596](https://github.com/jlcodes99/cockpit-tools/pull/3596) [#3581](https://github.com/jlcodes99/cockpit-tools/pull/3581) [#3590](https://github.com/jlcodes99/cockpit-tools/pull/3590) [#3610](https://github.com/jlcodes99/cockpit-tools/pull/3610) [#3613](https://github.com/jlcodes99/cockpit-tools/pull/3613)
- **Dashboard and proxy settings.** Collapsed dashboard cards no longer leave gaps. Returning from proxy diagnostics or settings keeps the selected platform.

## [1.5.10] - 2026-12-09

### Added

- **New Orca platform.** Link supported accounts to Orca's default instance, manage workspaces and launch settings, and view local token usage and account quotas. Orca follows the proxy settings for supported accounts and flags expired CodeBuddy sign-ins. Import local Orca Codex and Claude Code accounts and check quotas on the Dashboard or in the system tray. With a Codex OAuth account, you can switch Orca's default Codex provider to OpenAI or use a separate profile to show native ChatGPT quotas while keeping your existing login. Cockpit shows the reason if an account or launch setting fails to sync. [#3504](https://github.com/jlcodes99/cockpit-tools/issues/3504) [#3424](https://github.com/jlcodes99/cockpit-tools/issues/3424) [#3368](https://github.com/jlcodes99/cockpit-tools/issues/3368)
- **Account Recycle Bin** can search by name or email and filter by subscription plan in Codex, Antigravity, and Gemini Desktop.
- **Antigravity Token Usage** adds quota capacity estimates for total and remaining 5-hour and weekly tokens by account, tier, or reset cycle. Cost estimates use the official API prices in effect at the time of usage. The Dashboard adds a 14-day Pro quota forecast with daily demand, covered tokens, reset times, and per-account contributions. It updates when a time slot ends or a quota reading expires. [#3550](https://github.com/jlcodes99/cockpit-tools/pull/3550) [#3499](https://github.com/jlcodes99/cockpit-tools/pull/3499) [#3523](https://github.com/jlcodes99/cockpit-tools/pull/3523) [#3496](https://github.com/jlcodes99/cockpit-tools/issues/3496)
- **CodeBuddy and CodeBuddy CN** add an opt-in terminal account-following mode in the CLI launch dialog. With it enabled, running `codebuddy` in Windows PowerShell or macOS and Linux zsh or bash uses the account selected in Cockpit. [#3483](https://github.com/jlcodes99/cockpit-tools/pull/3483)
- **Codex account tests** can pin a custom question and restore it when you select Custom or restart the app. [#3493](https://github.com/jlcodes99/cockpit-tools/issues/3493)
- **Provider presets** add Impact Relay, TopxAI, RuAPI, Infer by Flow7, and Brocoding for Codex, Claude Code, and Claude Desktop. [#3507](https://github.com/jlcodes99/cockpit-tools/pull/3507) [#3543](https://github.com/jlcodes99/cockpit-tools/pull/3543) [#3534](https://github.com/jlcodes99/cockpit-tools/pull/3534) [#3533](https://github.com/jlcodes99/cockpit-tools/pull/3533) [#3526](https://github.com/jlcodes99/cockpit-tools/pull/3526)
- **Antigravity Wakeup Tasks** let you set a minimum cooldown for ordinary quota-reset wakeups, with a default of 10 minutes. [#3525](https://github.com/jlcodes99/cockpit-tools/pull/3525) [#3501](https://github.com/jlcodes99/cockpit-tools/issues/3501)

### Changed

- **Account proxies** are configured from the linked account's platform or Proxy Management. T3 Code follows those settings for supported accounts, including when T3 Code launches the international edition of Qoder. The platform selector under **Proxy Management → Accounts** shows icons to the left of the platform names.
- **Account cards**, including the Codex API Service card, use a consistent order for bottom actions. Buttons wrap in order on narrow cards.
- **Lists, menus, and dialogs** use auto-hiding overlay scrollbars to keep content from shifting. Browser selectors, account filters, and account action menus stay open while their scrollbars are dragged. [#3370](https://github.com/jlcodes99/cockpit-tools/pull/3370)

### Fixed

- **Antigravity** honors the Claude monitoring toggle for Claude quota groups with newly introduced windows. On Windows, if Cockpit cannot verify that the desktop app has stopped during a shared sign-in switch, it saves the new credentials and asks you to close and reopen the app. [#3552](https://github.com/jlcodes99/cockpit-tools/issues/3552)
- **Windows** uses WebView2's low-memory target while the main window is minimized or hidden in the tray and restores the normal target when the window returns. Scheduled quota refreshes continue when users choose to keep Cockpit in the tray from the close dialog. [#3555](https://github.com/jlcodes99/cockpit-tools/issues/3555)
- **CodeBuddy CN** updates the current account badge in the open account overview after the desktop account is switched from Cockpit CLI. [#3554](https://github.com/jlcodes99/cockpit-tools/pull/3554)
- **Antigravity usage** groups records by their historical local time, correcting date shifts around daylight saving changes. [#3541](https://github.com/jlcodes99/cockpit-tools/pull/3541)
- **T3 Code usage** falls back to all providers when the selected provider is absent after changing instances or date ranges. The T3 directory filter respects POSIX path case. [#3549](https://github.com/jlcodes99/cockpit-tools/pull/3549) [#3540](https://github.com/jlcodes99/cockpit-tools/pull/3540)
- **T3 Code Antigravity models** show interrupted or timed-out refreshes and can be retried from the account overview. Antigravity quota diagnostics identify interrupted connections to Google and show the agy version, executable path, and proxy source.
- **Antigravity quota refresh** shows the latest quota and time after a successful refresh and keeps the last result visible when a refresh fails. Region eligibility errors have a separate notice. Accounts set to Follow inherit Cockpit's unified proxy. Each account keeps a stable `agy` installation ID across refreshes to reduce repeated verification prompts. [#3544](https://github.com/jlcodes99/cockpit-tools/issues/3544) [#3545](https://github.com/jlcodes99/cockpit-tools/pull/3545) [#3564](https://github.com/jlcodes99/cockpit-tools/issues/3564)
- **Antigravity account overview** supports one-click installation of official CLI packages larger than 160 MiB. Compact cards show 5-hour and weekly balances for each available quota pool, and the legend reflects the available pools. [#3488](https://github.com/jlcodes99/cockpit-tools/issues/3488) [#3536](https://github.com/jlcodes99/cockpit-tools/pull/3536)
- **Antigravity Token Usage** counts messages inherited by forked conversations once, correcting inflated usage totals and estimated costs. [#3560](https://github.com/jlcodes99/cockpit-tools/pull/3560)
- **Antigravity Wakeup Tasks** wake only eligible accounts and models on quota reset, retain saved targets that are temporarily unavailable, and run correctly across midnight. [#3535](https://github.com/jlcodes99/cockpit-tools/pull/3535) [#3537](https://github.com/jlcodes99/cockpit-tools/pull/3537) [#3538](https://github.com/jlcodes99/cockpit-tools/pull/3538)
- **Antigravity on Windows** keeps the main desktop window grouped with its pinned taskbar shortcut when launched from Cockpit and reduces slow window switching after long periods of background quota refreshes. [#3532](https://github.com/jlcodes99/cockpit-tools/issues/3532) [#3542](https://github.com/jlcodes99/cockpit-tools/pull/3542) [#3567](https://github.com/jlcodes99/cockpit-tools/pull/3567)
- **CodeBuddy** clearly marks expired sign-ins and labels previously fetched credits in the China and international account lists and in T3 Code.
- **WorkBuddy** can carry over local conversations and workspaces when switching accounts after an unexpected sign-out. [#3562](https://github.com/jlcodes99/cockpit-tools/pull/3562)
- **Proxy Resources** fixes composite strategy tests that timed out even when the individual nodes could start successfully. [#3566](https://github.com/jlcodes99/cockpit-tools/pull/3566)
- **Codex API Service** fixes false authorization errors involving linked WorkBuddy accounts and can try another account for the same model when a candidate is rejected before sending. If the original account runs out of quota, WebSocket reconnection can resume the full conversation on an available backup account. [#3510](https://github.com/jlcodes99/cockpit-tools/issues/3510) [#3516](https://github.com/jlcodes99/cockpit-tools/pull/3516) [#3547](https://github.com/jlcodes99/cockpit-tools/pull/3547) [#3513](https://github.com/jlcodes99/cockpit-tools/pull/3513)
- **Codex SSH Sync** offers per-server compatibility for continuing existing remote chats after switching to a compatible third-party provider. It also fixes old remote sign-ins overriding the newly synced login and false account mismatch errors when reconnecting with an OAuth-linked API key. [#3503](https://github.com/jlcodes99/cockpit-tools/pull/3503) [#3522](https://github.com/jlcodes99/cockpit-tools/pull/3522) [#3491](https://github.com/jlcodes99/cockpit-tools/issues/3491) [#3495](https://github.com/jlcodes99/cockpit-tools/issues/3495)
- **Codex startup and switching** can continue when disk space is too low for a session backup and shows that automatic repair was deferred. Switching accounts or detaching the local API service restores the previous connection settings and preserves custom endpoints. On macOS, MCP commands installed through Homebrew or similar paths remain discoverable after restarting Codex from the app. [#3524](https://github.com/jlcodes99/cockpit-tools/pull/3524) [#3512](https://github.com/jlcodes99/cockpit-tools/issues/3512) [#3521](https://github.com/jlcodes99/cockpit-tools/pull/3521)
- **Codex statistics** marks estimated totals as unavailable when pricing is missing and shows which usage is unpriced. Usage curves no longer overshoot quiet periods next to spikes. Quota history advances its date ranges automatically and shows when quota readings disappear or return. [#3508](https://github.com/jlcodes99/cockpit-tools/pull/3508) [#3514](https://github.com/jlcodes99/cockpit-tools/pull/3514) [#3520](https://github.com/jlcodes99/cockpit-tools/pull/3520) [#3517](https://github.com/jlcodes99/cockpit-tools/pull/3517)
- **T3 Code** can fetch workspace information through the configured Codex account proxy while using the local API service, and waits for an active proxy sync before restarting. Its 24-hour usage chart shows idle hours and includes the date and time zone on hover. [#3494](https://github.com/jlcodes99/cockpit-tools/pull/3494) [#3506](https://github.com/jlcodes99/cockpit-tools/pull/3506)
- **Cursor** shows the correct merged Grok Build subscription tier, including `Plus` and `Premium`. [#3489](https://github.com/jlcodes99/cockpit-tools/pull/3489)
- **macOS status bar** opens the native quota panel even while another app is in full screen. [#3530](https://github.com/jlcodes99/cockpit-tools/pull/3530)
- **Settings and account export** keep the latest settings when you make quick edits or leave the page, and preserve the selected accounts and destination when reopening an export dialog. Codex Quick Settings shows the correct auto-switch threshold guidance. [#3515](https://github.com/jlcodes99/cockpit-tools/pull/3515) [#3509](https://github.com/jlcodes99/cockpit-tools/pull/3509) [#3528](https://github.com/jlcodes99/cockpit-tools/pull/3528)
- **Account lists and dialogs** show partial selections correctly, improve keyboard focus in filters, the Recycle Bin, and window-close confirmation, and preserve normal input method controls when composing tags. [#3505](https://github.com/jlcodes99/cockpit-tools/pull/3505) [#3539](https://github.com/jlcodes99/cockpit-tools/pull/3539) [#3527](https://github.com/jlcodes99/cockpit-tools/pull/3527) [#3519](https://github.com/jlcodes99/cockpit-tools/pull/3519) [#3518](https://github.com/jlcodes99/cockpit-tools/pull/3518)

## [1.5.9] - 2026-12-05

### Added

- **Codex on macOS** adds support in the account proxy dialog for using the client's own proxy settings, saving per-account proxy environment variables, and checking the exit country before launching from Cockpit Tools. When using the macOS system proxy, the check follows its bypass and PAC rules for the destination.

### Changed

- **Antigravity** puts the authorization link above the actions in the Add Account dialog. Each Google OAuth action gets its own row, with browser selection beside the open action. A separate confirmation button sits beside the field for pasting callback URLs.
- **Antigravity** confirms account addition once the account and notes are saved. Quota refresh runs in the background and updates the account card when it finishes.
- **Antigravity** lets you hide the Common Settings panel from Account Overview and show it again in Quick Settings or General Settings.
- **Antigravity** shows Google AI Ultra plans as `ULTRA 5X` and `ULTRA 20X` in account badges.
- **Antigravity on Windows** aligns Account Overview with macOS by removing the Active Accounts table, per-instance badges, and quota-window cost estimates. Account lists and instance account pickers follow the same sort rules on both systems.
- **Antigravity** uses the same Switch and Launch dialog in Account Overview and Dashboard for the main desktop instance, IDE, and CLI. Choose an account for a named desktop instance and launch it from the Instances page. [#3486](https://github.com/jlcodes99/cockpit-tools/issues/3486)

### Fixed

- **Antigravity** looks up the subscription through the account's configured route when `agy` returns quota without plan details. It prefers an active paid tier and keeps the quota already returned, so accounts such as Google AI Ultra 5x show the correct badge. [#3487](https://github.com/jlcodes99/cockpit-tools/issues/3487)

## [1.5.8] - 2026-12-05

### Added

- **Settings → Data Management** shows estimated storage use for Cockpit Tools and its managed instances, with a breakdown for worktrees, sessions, runtimes, and caches. Instance cleanup reports the estimated size removed and the change in available disk space.
- **Account authorization** lets you choose a browser for external sign-in links across platforms, including Qoder and Qoder CN. Add a custom browser by selecting its application or entering its path. Remember the choice for the account when known, or for the platform when adding an account. [#3469](https://github.com/jlcodes99/cockpit-tools/issues/3469)
- **Local MCP, CLI, and Agent Skill** let AI clients list accounts, read or refresh quota, switch and launch clients, and manage Codex API Service members. They can check the default Codex instance and use quota to choose a provider account inside T3 Code. Settings → About → Command-line tools provides a combined setup prompt that checks the desktop connection, plus separate prompts, raw MCP configuration, and Skill export.
- **Command-line tools** in Settings → About lets macOS and Windows users install `cockpit-cli`, add it to PATH, and copy a command that checks the connection to the desktop app.
- **Antigravity on Windows** can sync an account switch to selected active SSH hosts after verifying each host’s identity. Configure synchronization in General Settings or Antigravity Quick Settings. [#3417](https://github.com/jlcodes99/cockpit-tools/pull/3417)
- **Antigravity on Windows** supports isolated accounts and quota-based auto-switch for named desktop instances, shows which accounts are running, and includes their local data in Token Usage. [#3414](https://github.com/jlcodes99/cockpit-tools/pull/3414)
- **CodeBuddy CN** can apply the selected account’s sign-in state to the CodeBuddy extension in VS Code and to JetBrains IDEs after confirmation. The change takes effect when the editor restarts. [#3460](https://github.com/jlcodes99/cockpit-tools/pull/3460)
- **CodeBuddy CN** supports applying the selected account's sign-in state to the CodeBuddy CLI. [#3478](https://github.com/jlcodes99/cockpit-tools/pull/3478)
- **CodeBuddy CN** can add accounts by scanning a WeChat DevTools sign-in QR code with WeChat and confirming sign-in. [#3405](https://github.com/jlcodes99/cockpit-tools/pull/3405)
- **Claude Desktop on Windows** can sync the Claude Code session list across local accounts when switching accounts in the default profile. [#3442](https://github.com/jlcodes99/cockpit-tools/pull/3442)
- **Codex API Service** lists live models from configured WorkBuddy accounts and refreshes their catalogs in the background. [#3437](https://github.com/jlcodes99/cockpit-tools/pull/3437)
- **Antigravity** supports authenticated proxy addresses and explicit no-proxy mode per account. Managed exits apply to desktop and CLI launches, OAuth refresh, and quota requests. [#3378](https://github.com/jlcodes99/cockpit-tools/pull/3378)

### Changed

- **Codex API Service** hides the independent ChatGPT authorization option. Existing members use their local Codex credentials, while older entries that only have an independent authorization are paused.
- **Diagnostic details** group account information, status, and error messages in Antigravity, Codex, CodeBuddy, CodeBuddy CN, and WorkBuddy. Codex request details show the outcome before request metrics.
- **Antigravity quota refresh** tries `agy` first, falls back to the legacy API if it fails, and shows a single top-of-page guide to install or configure `agy` when it is missing or outdated instead of repeating missing-CLI warnings on every card. Account cards can still open error details to view and copy account-specific CLI errors such as region eligibility even when the legacy API returns quota.
- **Antigravity** explains which desktop language changes stay local, when automatic quota refresh contacts Google, and the account risks of running wakeup tasks. [#3380](https://github.com/jlcodes99/cockpit-tools/issues/3380)
- **Antigravity** pauses automatic polling for the active account while Quota Capsule is providing live quota updates. Background polling resumes according to the refresh settings when live sync stops. [#3459](https://github.com/jlcodes99/cockpit-tools/pull/3459)
- **Trae CN and SOLO** account cards and tables show the total remaining credits for credit-based plans. [#3441](https://github.com/jlcodes99/cockpit-tools/pull/3441)

### Fixed

- **Claude Desktop** removes retired sign-in probe files and discards the Electron download archive once the login component is ready.
- **WorkBuddy** updates the existing top-level login fields when switching accounts, so WorkBuddy 5.12.1 can load the correct workspaces and recent conversations. [#3482](https://github.com/jlcodes99/cockpit-tools/pull/3482)
- **Claude Desktop on Windows** verifies and saves the outgoing account’s refreshed login in the background during a switch from the accounts page. [#3479](https://github.com/jlcodes99/cockpit-tools/pull/3479)
- **Antigravity auto-switch** picks a replacement account whose quota is above the configured threshold, avoiding an immediate second switch at the threshold.
- **Antigravity scheduled wakeups** show an accurate message and log a warning when the ACP capability check times out. [#3473](https://github.com/jlcodes99/cockpit-tools/issues/3473)
- **The macOS quota menu** opens in other apps’ full-screen spaces. [#3470](https://github.com/jlcodes99/cockpit-tools/pull/3470)
- **Codex Desktop on Windows** stages the required Visual C++ runtime DLLs for the packaged app’s launch helper so it can start on systems missing those DLLs. [#3466](https://github.com/jlcodes99/cockpit-tools/issues/3466)
- **CodeBuddy CN** applies the selected account to VS Code and JetBrains immediately after confirmation and runs the billing probe in the background. [#3475](https://github.com/jlcodes99/cockpit-tools/pull/3475)
- **Antigravity OAuth** prompts for a Google account email in the pending authorization form and its account note dialog. [#3468](https://github.com/jlcodes99/cockpit-tools/pull/3468)
- **Sidebar** keeps the selected Codex icon and other theme-colored icons visible in dark mode. [#3467](https://github.com/jlcodes99/cockpit-tools/issues/3467)
- **Codex API Service** ends the WebSocket turn with a quota error when the account that owns the conversation is out of quota and the conversation cannot be safely rebuilt. The error includes the reset time when known. [#3464](https://github.com/jlcodes99/cockpit-tools/pull/3464)
- **Codex API Service** limits retries for large requests and tells users to compact the conversation or start a new one when the upstream rejects the request for its size. [#3462](https://github.com/jlcodes99/cockpit-tools/issues/3462)
- **Codex Session Usage** matches gateway request performance to the effective session ID, so first-response latency and generation speed can appear for the correct turns. [#3461](https://github.com/jlcodes99/cockpit-tools/pull/3461)
- **Usage charts** show a visible marker when the selected range contains a single data bucket. [#3457](https://github.com/jlcodes99/cockpit-tools/pull/3457)
- **CodeBuddy session search** stays editable while a search is in progress. [#3456](https://github.com/jlcodes99/cockpit-tools/pull/3456)
- **CodeBuddy, CodeBuddy CN, and WorkBuddy** show a copy error and a selectable full session ID when clipboard access fails. [#3476](https://github.com/jlcodes99/cockpit-tools/pull/3476)
- **Antigravity Token Usage** refreshes after the usage folder changes and keeps results aligned with the latest filters when refreshes overlap. [#3453](https://github.com/jlcodes99/cockpit-tools/pull/3453)
- **Confirmation dialogs** use the focused action when Enter is pressed. [#3452](https://github.com/jlcodes99/cockpit-tools/pull/3452)
- **Antigravity Token Usage** shows a full year in the activity heatmap and keeps the date filter accessible when the selected day has no usage. [#3477](https://github.com/jlcodes99/cockpit-tools/pull/3477)
- **Codex Desktop** shows native next-step predictions that you can accept with Tab on affected desktop builds. [#3438](https://github.com/jlcodes99/cockpit-tools/issues/3438)
- **Codex reset cards** release the reserved credit when the service definitively rejects a redemption, show the rejection in reset history, and keep aligned card and detail placeholders while the confirmation dialog loads. [#3431](https://github.com/jlcodes99/cockpit-tools/pull/3431)
- **Antigravity** ignores leading and trailing spaces in account searches and keeps token usage results and refresh status aligned with the selected time range. [#3429](https://github.com/jlcodes99/cockpit-tools/pull/3429)
- **Antigravity** preserves verified loopback debugging options when Cockpit restarts the IDE or desktop client. [#3404](https://github.com/jlcodes99/cockpit-tools/pull/3404)
- **WorkBuddy** explains why the encryption key could not be loaded and prompts users on unsupported 5.11 builds to upgrade to 5.12.0 or later. [#3372](https://github.com/jlcodes99/cockpit-tools/issues/3372)
- **Antigravity IDE** reflects the selected account after switching and no longer shows the previous account as signed in. [#3081](https://github.com/jlcodes99/cockpit-tools/issues/3081)

## [1.5.7] - 2026-12-03

### Fixed

- **Antigravity quota refresh** uses the previous API again. Manual, batch, and automatic refreshes work without installing `agy` and no longer trigger CLI update downloads. [#3449](https://github.com/jlcodes99/cockpit-tools/issues/3449)
- **Antigravity on Windows** keeps wakeups and T3 Code connection checks from flashing console windows. Starting the desktop app after an account switch also uses the corrected Windows launch flags.
- **Claude and Grok on Windows** open the selected CLI terminal without flashing a separate Command Prompt window first.
- **Antigravity wakeups and T3 Code connection checks** no longer trigger Antigravity CLI self-updates.
- **Antigravity** updates displayed quota when the desktop syncs it or a local quota window resets, without needing to reopen the page. [#3448](https://github.com/jlcodes99/cockpit-tools/pull/3448)
- **T3 Code usage** shows totals and model details for the selected instance and date range. Day based filters keep the correct dates across daylight saving changes. [#3444](https://github.com/jlcodes99/cockpit-tools/pull/3444) · [#3446](https://github.com/jlcodes99/cockpit-tools/pull/3446)
- **Log Viewer** keeps cleared lines out of view as new log entries arrive. [#3451](https://github.com/jlcodes99/cockpit-tools/pull/3451)
- **WorkBuddy on Windows** can read directories through the Codex tool bridge with versioned installations. [#3433](https://github.com/jlcodes99/cockpit-tools/pull/3433)
- **Keyboard navigation** returns focus to the filter button after a selection and lets users expand CodeBuddy and Trae credit details. [#3443](https://github.com/jlcodes99/cockpit-tools/pull/3443) · [#3440](https://github.com/jlcodes99/cockpit-tools/pull/3440)

## [1.5.6] - 2026-12-03

### Added

- **Gemini desktop** is a macOS-only account platform using the official app icon, with its own account store, Gemini OAuth sign-in, native Gemini `GetUsageInfo` 5-hour/weekly usage limits and remaining AI credits, real macOS multi-`userAlias` account switching and launch, plus dashboard, floating card, tray, macOS native menu cards, account proxy, groups, auto-refresh, and recycle bin integration.
- **Gemini desktop account notes** use the Antigravity editor with six fields, one-time codes, mail code lookup, and notes-only JSON import and export.
- **Account proxy settings** cover 16 platforms in Proxy Management, plus Gemini desktop on macOS. ZCode and MiniMax Code support international accounts. Account card shortcuts select the corresponding account in Proxy Management, where you can edit its binding.
- **Platform proxy settings** let Codex, Antigravity, Claude, Cursor, Devin, Kiro, and Zed each use their own proxy or inherit the default. The same settings are available in platform settings and Proxy Management.
- **T3 Code** routes linked Antigravity providers through the bound Antigravity account's Cockpit-managed egress proxy without affecting unrelated providers or non-proxy environment entries. [#3410](https://github.com/jlcodes99/cockpit-tools/pull/3410)
- **T3 Code Token Usage** adds an independent **Token Usage** tab on the T3 Code page that reads live multi-provider usage summaries via T3 Code's local `server.getUsageSummary` RPC with offline snapshot caching, range (`24h / 7d / 30d / 90d`), Cost/Tokens, provider, and `T3 Dir Only` source-scope filters, plus guidance when providers still need permission inside T3 Code.
- **CLI automation** adds the `codebuddy_cn_cli` target to `cockpit-cli` (`account list`, `account quota`, and `account switch`) to query CodeBuddy CN credits and observed rate-limit resets or launch CodeBuddy Code CLI with the chosen account. [#3403](https://github.com/jlcodes99/cockpit-tools/pull/3403)
- **Model providers** add Morse presets for Codex, Claude Code, and Claude Desktop. [#3409](https://github.com/jlcodes99/cockpit-tools/pull/3409)

### Changed

- **Antigravity quota refresh** queries the official `agy` CLI using the account credentials already saved in Cockpit. Previous quota stays visible when the CLI is missing or outdated, with a link to the official installation guide.
- **Codex manual resets** show exactly which card will be used. The earliest-expiring available card is preselected, and a different card can be chosen before confirming. If the selected card becomes unavailable, choose a card and confirm again.
- **Codex model providers** can share a Base URL. Each provider keeps its own Key and model settings, and account bindings follow the selected provider.
- **Sign-in links** can be copied from the Devin authorization and Codex device authorization dialogs.

- **Platform sign-in** uses the current MiniMax and Cursor polling protocols. Claude Code opens its official sign-in and reports the CLI status. Kiro offers a separate browser sign-in and import entry for external identity providers.

- **Classic sidebar** shows up to six pinned platform entries. Drag entries in the continuous Platform Layout list to change their order and sidebar visibility.

- **Token Usage visual refresh** updates Antigravity Token Usage and Codex Session Usage with a shared frameless monochrome-editorial visual system across light and dark themes (single-canvas whitespace hierarchy, monotone cubic spline curves without baseline overshoot, grayscale segmented share bars for token types and models, and hairline breakdown tables). Codex session usage is also reachable from the account overview. [#3418](https://github.com/jlcodes99/cockpit-tools/issues/3418)

- **Proxy Management** is a shared sidebar page for proxy resources, Codex and Antigravity account bindings, platform rules, and the default proxy. The default proxy has a compact form and can be limited to selected platforms.
- **Antigravity desktop** launches with managed account proxies configured for both the Electron interface and background requests, using the same SOCKS5 and HTTP CONNECT setup as Codex.
- **Antigravity quota refresh** uses the proxy saved for each account, including for token renewal during refresh. A saved change takes effect on the next refresh.
- **Antigravity** places the account proxy control next to Notes in both card and list views, matching Codex.
- **Narrow windows** keep key account actions, filters, and usage controls visible. Secondary actions move into menus and usage summaries retain the total and a direct path to details.
- **Proxy picker** simplifies the shared Codex and Antigravity account proxy selector to **Group + Node/member** by default while keeping secondary selectors accessible under a keyboard-operable **Advanced policies** disclosure. [#3411](https://github.com/jlcodes99/cockpit-tools/pull/3411)
- **WorkBuddy and CodeBuddy CN** add an in-app confirmation dialog before one-way account sync (showing source → target, defaulting focus to Cancel, and supporting Escape). [#3402](https://github.com/jlcodes99/cockpit-tools/pull/3402)
- **Antigravity quota views** sync observed CDP quota updates back to Cockpit without extra background polling and locally restore expired reset windows across cards, sorting, tray, macOS menu bar, and auto-switch checks while respecting active exhausted weekly caps, disabled/forbidden accounts, and stale snapshots. [#3387](https://github.com/jlcodes99/cockpit-tools/issues/3387) · [#3388](https://github.com/jlcodes99/cockpit-tools/pull/3388)
- **Antigravity token cost estimates** update reference API rates for Claude 5.5, Gemini 4 (Argon, Carbon, Neon, Hydrogen, Orchestrator), Gemini 3.8 Flash, and GPT-OSS 120B, separating Gemini 4 Neon and Hydrogen standard rates. [#3407](https://github.com/jlcodes99/cockpit-tools/issues/3407) · [#3384](https://github.com/jlcodes99/cockpit-tools/pull/3384) · [#3408](https://github.com/jlcodes99/cockpit-tools/pull/3408)
- **Trae accounts** show remaining credits directly in account cards and tables for credit-based plans. [#3389](https://github.com/jlcodes99/cockpit-tools/issues/3389)
- **Antigravity Common Settings** uses compact gray controls below the account toolbar.

### Fixed

- **Codex API Service** continues long WebSocket conversations on an eligible backup account when the current account runs out of quota before generation and the full history can be safely rebuilt. Incremental continuations preserve late `exec` completion notices interleaved with subtask messages and other tool results. If no eligible account remains, Codex ends the turn and shows the known reset time. [#3430](https://github.com/jlcodes99/cockpit-tools/pull/3430) · [#3381](https://github.com/jlcodes99/cockpit-tools/pull/3381)
- **Antigravity bulk actions** apply only to selected accounts that match the current filters and still support selection across pages. [#3429](https://github.com/jlcodes99/cockpit-tools/pull/3429)
- **Antigravity account proxies** can return to the platform proxy while the proxy catalog is loading or unavailable. [#3432](https://github.com/jlcodes99/cockpit-tools/pull/3432)
- **Codex on Windows** removes the managed proxy from cancelled desktop launches for default and additional instances, preserving other `.env` settings. [#3435](https://github.com/jlcodes99/cockpit-tools/pull/3435)
- **WorkBuddy** reports credit refresh failures and keeps the last successful balance visible. When WorkBuddy confirms that an account's credentials are no longer usable, the account offers reauthorization and stops retrying those credentials in the background.
- **Network settings** shows the default WebSocket port without extra braces.
- **Antigravity session usage** keeps actual CLI usage and turn details in combined reports and excludes summaries that belong only to the other client from single-directory reports. [#3419](https://github.com/jlcodes99/cockpit-tools/issues/3419)
- **Windows Codex proxy settings** update the affected profiles’ `.env` when an independent proxy is removed. The change takes effect the next time the user opens Codex. [#3420](https://github.com/jlcodes99/cockpit-tools/issues/3420)
- **Codex manual resets** use the earliest-expiring available credit first and keep the same credit when retrying a redemption. [#3425](https://github.com/jlcodes99/cockpit-tools/issues/3425) · [#3426](https://github.com/jlcodes99/cockpit-tools/pull/3426)
- **Codex API Service** can try another eligible account after an overload follows an empty handshake containing only settings and zero usage. [#3415](https://github.com/jlcodes99/cockpit-tools/pull/3415)
- **Windows startup minimization** hides the main window when it can be restored from the tray. [#3422](https://github.com/jlcodes99/cockpit-tools/issues/3422)

- **Windows Codex Desktop** reapplies the selected proxy after `.env` changes, preserves unrelated entries (including Windows paths), and supports more than 128 accounts per profile. Exit country checks track the selected account and route, and unreadable settings can be backed up and reset from Proxy Management.

- **Account toolbars** move secondary actions into More as space runs out, keep filters and sorting visible, and use consistent gray secondary controls across platforms. T3 Code’s Common Settings sits in the toolbar.
- **Quota and usage controls** use compact gray selectors, keep filters visible as they wrap, and group quota-history dates and controls. Account selectors in Antigravity and Cursor quota history show each account’s plan. Instance, provider, and log tools use the available space more effectively.

- **Devin sign-in** uses the authorization code shown on the official sign-in page to add an account.
- **Antigravity account cards** show details, tags, export, and recycle bin actions directly in a right-aligned row beneath the switch time.
- **Codex account cards** keep the switch time and speed selector on the same row. Failed Antigravity and Codex wakeup tasks open an alert with the task and error details.
- **Codex API Service** tries all eligible accounts for the requested model when upstream reports model capacity and the request can be safely replayed. The retry account limit does not cap this failover.
- **Codex API Service** cools down accounts whose image quota is confirmed exhausted and skips them. Image requests rejected before generation by model capacity or short-term rate limits can try all eligible backup accounts. Once generation starts, the request is never replayed.
- **Codex API Service** syncs the saved speed tier to `~/.codex/config.toml` when the service manages the default Codex configuration. [#3394](https://github.com/jlcodes99/cockpit-tools/issues/3394)
- **Codex Desktop** uses fixed review budgets for any locally configured Guardian budget group that fails validation when switching accounts and starting the client. It checks the repaired configuration before reopening the conversation and keeps Guardian review enabled as configured.
- **Codex startup** no longer scans old `.jsonl` session logs, reducing memory and disk usage for large histories. SQLite history compatibility migration continues from its saved progress. [#3395](https://github.com/jlcodes99/cockpit-tools/issues/3395)
- **Proxy subscription import** serializes `ImportPreview` fields in `camelCase` so imported nodes display properly and the Import button becomes enabled. [#3396](https://github.com/jlcodes99/cockpit-tools/issues/3396) · [#3397](https://github.com/jlcodes99/cockpit-tools/pull/3397)
- **Antigravity auto-switch, account storage, and token usage** eliminates threshold-boundary ping-pong switching, prevents stale fallback quota snapshots from driving auto-switch or local reset restoration, merges async account write-backs under lock so concurrent updates are not overwritten, fixes a UTF-8 slicing panic on non-ASCII workspace paths, and preserves session-level step counts when filtering usage. [#3408](https://github.com/jlcodes99/cockpit-tools/pull/3408)
- **Antigravity standalone wakeup sessions** isolate `GEMINI_HOME` alongside `--gemini_dir` and clear inherited GCP project environment variables (`GOOGLE_CLOUD_PROJECT`, `GOOGLE_CLOUD_QUOTA_PROJECT`, `AGY_ACP_CCPA_PROJECT`) for each standalone Language Server session. [#3351](https://github.com/jlcodes99/cockpit-tools/issues/3351)
- **WorkBuddy switching and multi-instance management** scopes session and workspace remapping to the source account, clears orphan `space_id` references so moved conversations stay visible in WorkBuddy 5.12+, and isolates explicit `--user-data-dir` processes during launch, detection, and closing without affecting unrelated multi-instance windows or single-instance manual launches. [#3386](https://github.com/jlcodes99/cockpit-tools/pull/3386)
- **T3 Code** collects Codex API Service gateway quota when the built-in Codex provider inherits the default `~/.codex` home, resolves Antigravity `Orchestrator` models (`Neon`, `Carbon`, `Argon`, and planner labels) to their quota pools, and reports Antigravity first-response timing and token speeds on short replies and fast streams. [#3391](https://github.com/jlcodes99/cockpit-tools/pull/3391) · [#3406](https://github.com/jlcodes99/cockpit-tools/pull/3406)
- **CodeBuddy 5.0** keeps the conversation list in sync with the local history shared during an account switch. [#3412](https://github.com/jlcodes99/cockpit-tools/pull/3412)
- **Account lists** can reopen an existing SQLite index when its schema version is missing, preserving saved accounts and migration progress.

## [1.5.5] - 2026-11-30

### Added

- **Antigravity wakeup tasks** and manual tests default to ACP, which uses a compatible Antigravity CLI.

- **Antigravity accounts** can be moved to the recycle bin individually or in batches, then restored, exported, or permanently deleted.

- **Antigravity on Windows** can sync the selected account to the standalone ACP server when switching accounts. Reconnect ACP to use the new account. [#3277](https://github.com/jlcodes99/cockpit-tools/issues/3277)

- **Codex authorization** lets you choose a standard or private browser window for OAuth and device-code login. [#3365](https://github.com/jlcodes99/cockpit-tools/pull/3365)
- **WorkBuddy AI** has a separate **Share Local Sessions on Switch** setting in General Settings and quick settings. It is on by default.
- **LLMTR** is available as a model provider preset for Codex, Claude Code, and Claude Desktop. [#3356](https://github.com/jlcodes99/cockpit-tools/pull/3356)
- **Antigravity early auto-switch notifications** send a native desktop notification after threshold-based automatic account switching, showing the previous and target accounts, remaining quota or credits, and a reminder to start a new chat or restart the client (with a 10-minute per-pair cooldown). [#3379](https://github.com/jlcodes99/cockpit-tools/issues/3379)
- **Antigravity desktop settings** can hide the quota capsule and restore the client defaults in one click (English, Software Engineering, Request Review, and capsule off); when all four settings match stock client defaults, Cockpit launches the client without a local remote-debugging port or CDP attachment, and automatically disposes any mounted capsule and localization on Cockpit exit or system shutdown. [#3354](https://github.com/jlcodes99/cockpit-tools/issues/3354)
- **Antigravity per-account proxy nodes** lets each account select a node or policy group from the shared encrypted proxy catalog (reusing Mihomo while keeping bindings and routing policy isolated from Codex) and routes Desktop, IDE, CLI, managed instances, and account verification/wakeup through a stable per-account loopback entry while failing closed on stale or unavailable nodes. [#3360](https://github.com/jlcodes99/cockpit-tools/pull/3360)
- **Codex accounts** linked to a WorkBuddy source (`workbuddy_acp`) now display and manually refresh the linked personal or enterprise WorkBuddy remaining credits directly in card, table, and compact views without exposing source credentials or adding extra background polling. [#3358](https://github.com/jlcodes99/cockpit-tools/issues/3358)
- **Codex API Service pricing** supports separate Fast and Ultrafast long-context rates. Blank rates use the calculated prices. Request details show the client, outbound, reported, and estimate tiers together with the recorded unit rates. [#3279](https://github.com/jlcodes99/cockpit-tools/issues/3279)
- **Codex API account pools** support per-member speed on local OAuth routes and separate five-hour and weekly quota reserves. New requests use the selected member's speed, and existing quota reserves carry over to both windows. [#3279](https://github.com/jlcodes99/cockpit-tools/issues/3279)

### Changed

- **T3 Code** composer quota and usage capsule and dialog automatically reattach to running T3 windows when Cockpit restarts or injection is re-enabled, localize five-hour and weekly window titles, display reset times as a localized countdown plus 24-hour local clock time (with full local timestamp and timezone on hover) alongside quota freshness, automatically refresh bound or uniquely matched same-email account quotas after completed conversation turns, recover cleanly from host disconnects or timed-out refreshes, and sync immediately with Codex API Service start/stop, port changes, and committed usage.
- **Antigravity** composer details show how much time remains until the five-hour and weekly quota windows reset. [#3371](https://github.com/jlcodes99/cockpit-tools/issues/3371)
- **Antigravity** composer status capsule displays streaming speed (`tok/s`) by default while falling back to response speed when total output tokens are unavailable; clicking the capsule still shows all three speed metrics.
- **Codex API Service** removes the continuous overload retry switch. Requests use the standard retry limits, including on installations that previously enabled continuous retries.

### Fixed

- **Instance settings** save changes to the Desktop or CLI launch mode. [#3347](https://github.com/jlcodes99/cockpit-tools/pull/3347)
- **Account group tabs** wrap in narrow windows so all groups and the manage button stay accessible. [#3340](https://github.com/jlcodes99/cockpit-tools/pull/3340)
- **Codex Desktop** can switch accounts automatically after a conversation ends in a system error. [#3343](https://github.com/jlcodes99/cockpit-tools/pull/3343)
- **Configuration and takeover recovery** preserves the original file before deduplicating and retaining up to five recent quarantine copies, falls back per field or entry when persisted enums, SQLite account summaries, or takeover backups contain unknown values or isolated corrupt entries, keeps managed `auth.json` intact if backup recovery fails, and removes only broken `[projects.*]` sections when repairing Codex `config.toml`.
- **Account auth and proactive token renewal** no longer disables Antigravity accounts on generic `403` wakeup responses or marks Codex accounts as requiring sign-in on unstructured `401` gateway responses; Antigravity, Codex, and Grok can continue switching and launching with still-valid credentials when proactive renewal hits transient errors; Antigravity quota checks retain the last confirmed plan and quota windows during temporary outages, and Trae keepalive uses short backoff on timeouts, rate limits, and `5xx` errors.
- **Codex API Service and instance gateways** forward uncataloged models on single-provider instances without an explicit allowlist, keep user images intact when model vision support is unknown, pass explicit reasoning levels through to upstream when no key cap applies, accept `@` and `+` in custom model IDs, allow stopping or restarting the service while test streams or historical cost recalculations are running, and preserve case sensitivity in provider URL paths.
- **Client process matching and instance concurrency** matches T3 Code and ZCode by executable path on macOS, excludes helper subprocesses and argument substring false positives for Codex on Windows, and waits only on the default Claude instance during switching; Qoder token renewal no longer blocks stopping or saving other instances, token imports unlock cleanly if group assignment fails, and General Settings stays interactive during silent reloads.

- **Codex API Service** gives confirmed-unsent Native Rust requests more time to recover from transient upstream connection failures and records why recovery stopped in request diagnostics. [#3361](https://github.com/jlcodes99/cockpit-tools/pull/3361)

- **Codex Desktop** verifies that a new turn starts in the original conversation after automatic account switching. It distinguishes a submitted request from a confirmed turn and lets you retry when the conversation is still loading. [#3212](https://github.com/jlcodes99/cockpit-tools/issues/3212)

- **WorkBuddy 5.12+** recognizes the versioned Windows client when switching accounts and keeps active local workspaces visible when sharing sessions across accounts. [#3373](https://github.com/jlcodes99/cockpit-tools/pull/3373) · [#3374](https://github.com/jlcodes99/cockpit-tools/pull/3374)
- **Codex API Service** shows duplicate Grok bindings with the same saved email and no available source only once.
- **Tray settings** keep Zed and ZCode hidden after you uncheck them. The macOS native menu displays icons for MiniMax Code, ZCode, Qoder CN, and T3 Code. [#3367](https://github.com/jlcodes99/cockpit-tools/pull/3367)
- **Codex API Service** preserves Gemini tool-call signatures when continuing a conversation through a Chat Completions provider, including when Codex replays the full history. [#3362](https://github.com/jlcodes99/cockpit-tools/pull/3362)
- **Codex quota sync** no longer scans or repairs the account store in the background when Codex is disabled in Platform Layout. [#3355](https://github.com/jlcodes99/cockpit-tools/issues/3355)
- **Codex API Service** improves end-to-end availability and transient fault tolerance: raises the per-request transport failure budget to 12 with early account failover behind proxies, extends bounded `502/503/504` backoff and pool switching across standard, compaction, Chat/Anthropic adapter, and mixed routes, shortens non-quota transient cooldowns (`3–30s`, cleared immediately on success) while failing open instead of returning local `503` when all candidates are only soft-cooling, spills over immediately to idle pool members when a soft-affinity account is at concurrency capacity, enables HTTP/2 idle keepalive (`20s`), and upgrades built-in defaults to concurrency `4` and `120s` / `300s` stream open/idle timeouts.
- **Codex API Service** recovers upstream Responses HTTP streams on network or TLS disconnects while only control metadata has arrived (both during private startup buffering and, for Codex clients, up to two reopens after control events are flushed before any text, reasoning, or tool output begins, including turns with declared hosted tools, `x-codex-turn-state`, or `previous_response_id`). Partial business output still stops in-stream concatenation so the client can reconnect cleanly. [#3291](https://github.com/jlcodes99/cockpit-tools/issues/3291)
- **Codex Session Usage and Session Manager** load large histories faster, including full rescans and project-group Token totals (resolving cold-cache session paths via `state_5.sqlite` before persistent checkpoints and bounded parallel reads, including compressed sessions). Usage trends by day now show estimated costs. [#3345](https://github.com/jlcodes99/cockpit-tools/issues/3345) · [#3346](https://github.com/jlcodes99/cockpit-tools/pull/3346)
- **Codex Desktop** keeps text sending available after Cockpit switches to an OAuth-linked API Key, even when the signed-in account has exhausted its quota. API Service continues to use the same available-quota behavior, and upstream limits are reported when a request is sent. [#3111](https://github.com/jlcodes99/cockpit-tools/issues/3111)
- **Codex Desktop** shows the signed-in account's actual five-hour and weekly percentages in native Usage while using API Service. You can still submit requests when that account shows 0% remaining, and API Service determines whether the request can run. [#3366](https://github.com/jlcodes99/cockpit-tools/issues/3366)
- **Codex API Service and instance gateways** save DeepSeek reasoning as full summaries, extend one-time Codex history database sanitization to remove non-GPT reasoning signatures while promoting typed `reasoning_text` into summaries, and match late pre-output `invalid_encrypted_content` rejections against normalized wire item IDs so conversations resumed on ChatGPT accounts recover cleanly. DeepSeek can still recover the reasoning text it needs for tool follow-ups. [#3068](https://github.com/jlcodes99/cockpit-tools/issues/3068)
- **Codex API Service** no longer sends unsolicited `502 upstream_websocket_lost` errors when an idle upstream WebSocket closes and instead transparently expands history and reconnects on the next turn; stale reused upstream WebSockets that drop before any event also perform one bounded reconnect within the shared network-recovery budget. Managed client retry policy now sets `stream_max_retries = 2` and `request_max_retries = 1` across both HTTP and WebSocket profiles, smoothly upgrading earlier Cockpit-managed defaults while preserving explicit user overrides. [#3349](https://github.com/jlcodes99/cockpit-tools/issues/3349)
- **Codex API Service** hardens non-prefix history checkpoint merges to reject non-delta tool-call/reasoning items and duplicate `call_id` tool outputs instead of concatenating duplicated conversation history. [#3141](https://github.com/jlcodes99/cockpit-tools/issues/3141)
- **Antigravity account verification and wakeup** no longer passes `--subclient_type hub` to the standalone official Language Server, preventing it from switching to Hub auth and ignoring `JETSKI_OAUTH_TOKEN` (which caused every verified account to authenticate as the active desktop account and triggered batch false-positive TOS violation flags). Wakeup start contexts now bind by per-request `contextId`, batch verification runs with bounded concurrency, each standalone LS session uses an auto-cleaned isolated `--gemini_dir`, and wakeup/verification requests follow each account's configured egress proxy. [#3351](https://github.com/jlcodes99/cockpit-tools/issues/3351)
- **Qoder and Qoder CN** no longer advance quota freshness timestamps on token-only renewals, detect versioned `.qoder-versions` CN processes accurately before switching, label Qoder/Qoder CN/CodeBuddy CN/ZCode quota alert notifications with the right platform name, set the active account pointer on local CN imports, align `qoder_cn` region detection across user and plan payloads, and count bulk refreshes against the current region list. [#3352](https://github.com/jlcodes99/cockpit-tools/pull/3352)
- **WorkBuddy AI** verifies the local backup before transferring sessions, active spaces, and pinned tasks during account switching. If saving the new sign-in fails, the error includes the backup location. [#3233](https://github.com/jlcodes99/cockpit-tools/issues/3233) · [#3364](https://github.com/jlcodes99/cockpit-tools/pull/3364)
- **MiniMax Code** fixes multi-region auth namespace resolution (preferring the target account's region and fixing the 3-level namespace directory fallback) and refuses to silently skip closing when exact executable matching finds no PIDs while a MiniMax Code process is still detected running, preventing an exiting client from overwriting the switched credentials. [#3199](https://github.com/jlcodes99/cockpit-tools/issues/3199)

## [1.5.3] - 2026-11-27

### Added

- **Antigravity per-account egress proxy** supports binding an independent `http`, `https`, `socks5`, or `socks5h` proxy URL per Antigravity account across Desktop, IDE, CLI, and managed instances, falling back to the global proxy when left unbound. [#3335](https://github.com/jlcodes99/cockpit-tools/pull/3335)
- **Antigravity session details** show per-request context, the largest reported increase split by input and cache, and recorded context compaction steps.
- **Antigravity desktop** can display settings, projects, shortcuts, sign-in, plugins, browser, automations, previews, and status messages in Simplified Chinese when launched from Cockpit Tools. The model picker keeps the official Orchestrator label and model names.
- **Antigravity** shows the selected Orchestrator model’s quota next to the chat composer, including the standalone Neon, Carbon, and Argon options.
- **Antigravity common settings** let you choose the desktop language, layout, and default local permissions. Cockpit launches the desktop with Software Engineering and Auto by default.
- **Qoder CN** adds full support for the `qoder.com.cn` channel with isolated encrypted credential storage, device OAuth sign-in, native desktop/CLI switching, quota alerts, daily check-in, and dashboard/tray integration. [#3323](https://github.com/jlcodes99/cockpit-tools/pull/3323)
- **Qoder CN client picker** lets you switch accounts and launch the selected client. On macOS, it supports Qoder CN Desktop, IDE, and CLI.
- **Qoder Desktop on macOS** lets you import an account from the local client, or switch accounts and launch the international desktop app.
- **T3 Code** can bind and switch Qoder and Qoder CN accounts, display remaining credits, and keep login configurations separate for every provider instance.
- **WorkBuddy → Codex** adds an opt-in native DelegateTool bridge with a fixed-source scoped key, live model and reasoning effort selection, an isolated `CODEX_HOME` profile, and safe key revocation and restore. [#3312](https://github.com/jlcodes99/cockpit-tools/pull/3312)
- **Codex API Service** supports setting a per-account concurrency limit override (`0` for unlimited, `1–64`, or blank to inherit the global limit) for each pool member. [#3268](https://github.com/jlcodes99/cockpit-tools/issues/3268)
- **Codex / Claude** model providers add the **onomeo** preset. [#3311](https://github.com/jlcodes99/cockpit-tools/pull/3311)

### Changed

- **Account switching and instances** can prepare a new client automatically, apply the chosen account, and restart the selected client when needed. Blank instances can save an account binding before the first launch.

- **Qoder and Qoder CN** use the Antigravity-style client picker with separate launch paths, an action to switch accounts and launch the selected client, and distinct desktop and IDE icons. Platform icons for Cursor, Kiro, MiniMax Code, Trae, and GitHub Copilot now match their current app or product icons.

- **Qoder and Qoder CN** move the import source into the Add Account dialog and put client selection for switching on each account. Setup prompts for clients and instances offer an Open action.
- **T3 Code** simplifies the account overview by removing the settings bar heading and icon.

### Fixed

- **WorkBuddy → Codex on Windows** cleans up bridge subprocesses without opening a console window.
- **T3 Code** honors the "Show in menu bar" setting. Its quotas appear in the macOS menu bar and can be refreshed from the tray menu. [#3332](https://github.com/jlcodes99/cockpit-tools/issues/3332)
- **Claude and other supported platforms** save changes to the default instance's Desktop or CLI launch mode. [#3339](https://github.com/jlcodes99/cockpit-tools/issues/3339)
- **Codex and platform account groups** wrap when space is tight, keeping the group tabs and manage button visible. [#3333](https://github.com/jlcodes99/cockpit-tools/issues/3333)
- **Antigravity 2.x desktop version detection** prefers `app.asar/package.json` metadata across all platforms so stale unpacked `product.json` files left behind by in-place upgrades over 1.x no longer override the detected desktop version. [#3334](https://github.com/jlcodes99/cockpit-tools/pull/3334)
- **Antigravity** shows current quota pools in the tray and macOS menu bar, removes duplicate rows, and hides Available AI Credits when the amount is unavailable. [#3336](https://github.com/jlcodes99/cockpit-tools/issues/3336) · [#3337](https://github.com/jlcodes99/cockpit-tools/pull/3337)
- **Antigravity plan badges** map tier IDs such as `g1-ultra-tier`, `g1-pro-tier`, `g1-plus-tier`, `free-tier`, and `standard-tier` to standard plan labels (`ULTRA`, `PRO`, `PLUS`, `FREE`) consistently across account views, dialogs, and the native menu, with the raw tier ID shown on hover.
- **Antigravity account switching** starts or restarts only the client selected in the account dialog. The dialog's two actions replace the launch-on-switch toggle in Settings.

- **Codex API Service** distinguishes compatible-account cooling and local quota reserve from missing model compatibility in route selection errors, aligns the network-recovery budget with larger configured stream-open timeouts, and explains oversized request payloads on pre-response timeouts in gateway errors and request diagnostics.
- **Codex API Service** grants bounded upload-progress extensions to `open_timeout` for large (`>= 8 MiB`) native requests and eliminates the redundant full plaintext buffer copy during zstd request compression while keeping safety and total deadline bounds intact. [#3342](https://github.com/jlcodes99/cockpit-tools/pull/3342)
- **Codex auto-switch** treats terminal `systemError` desktop threads as idle so quota exhaustion no longer permanently blocks automatic switching, and logs the deferral reason when waiting for an active session to become idle. [#3321](https://github.com/jlcodes99/cockpit-tools/issues/3321)
- **Codex API Service** rebinds session affinity to an available account when switching models across providers with complete inline input instead of returning `409 account_binding_unavailable`. [#3319](https://github.com/jlcodes99/cockpit-tools/issues/3319) · [#3331](https://github.com/jlcodes99/cockpit-tools/pull/3331)
- **Codex API Service** omits Codex-only `client_metadata` during Responses-to-Chat conversion and retries strict Chat upstreams once without explicitly rejected optional hint fields. [#3329](https://github.com/jlcodes99/cockpit-tools/issues/3329) · [#3330](https://github.com/jlcodes99/cockpit-tools/pull/3330)
- **Codex API Service** counts accounts in quota-window cooldown as cooling in `GET /v1/cockpit/quota` summaries to match routing and health snapshots. [#3322](https://github.com/jlcodes99/cockpit-tools/pull/3322)
- **Claude Desktop** persists cookies refreshed by the hidden Electron probe back into the managed profile snapshot so subsequent silent quota refreshes succeed without hitting the probe cooldown. [#3318](https://github.com/jlcodes99/cockpit-tools/issues/3318) · [#3327](https://github.com/jlcodes99/cockpit-tools/pull/3327)
- **Claude CLI** quota refreshes sync local credentials only from bound CLI instances, preserving independent sign-ins in the default terminal. [#3338](https://github.com/jlcodes99/cockpit-tools/issues/3338)
- **Antigravity Wakeup** honors the Windows manual system proxy and bypass list for the official Language Server when no explicit proxy environment variable is set. [#3326](https://github.com/jlcodes99/cockpit-tools/pull/3326)
- **T3 Code** detects `T3 Code (Beta).exe` and `T3 Code (Nightly).exe` installed under the `t3code` folder on Windows. [#3324](https://github.com/jlcodes99/cockpit-tools/issues/3324) · [#3328](https://github.com/jlcodes99/cockpit-tools/pull/3328)
- **CodeBuddy CLI** opens Windows console handles with both read and write access so Node-based CLIs enter interactive mode reliably. [#3316](https://github.com/jlcodes99/cockpit-tools/pull/3316)
- **Trae** omits `--reuse-window` and `--new-window` flags on Windows cold starts so Trae's `window.startupWindowType` preference applies. [#3315](https://github.com/jlcodes99/cockpit-tools/pull/3315)
- **Windows Terminals** resolves Microsoft Store and `Program Files` installations of PowerShell 7 (`pwsh.exe`) when not on `PATH` and opens them in an interactive console window. [#3314](https://github.com/jlcodes99/cockpit-tools/pull/3314)

## [1.5.2] - 2026-11-26

### Added

- **T3 Code** adds Common Settings to the account overview for language, privacy and platform order. Drag platform groups into your preferred order and keep that order after restarting Cockpit Tools.
- **T3 Code** privacy settings let you toggle Do Not Track, analytics, connection tracing and Agent activity notifications individually, or turn telemetry on or off together. Phone pairing and live communication remain available when telemetry is off. Do Not Track, analytics and tracing preferences apply to the default instance launched from Cockpit Tools.
- **Codex Session Usage** displays first-response latency and output speed (TPS) when local API service metrics are available. The Today chart groups usage by hour. [#3313](https://github.com/jlcodes99/cockpit-tools/issues/3313)
- **Codex API Service** shows recorded history diagnostics for rejected requests, including before-and-after item counts and compaction or recovery details. [#3141](https://github.com/jlcodes99/cockpit-tools/issues/3141) · [#3295](https://github.com/jlcodes99/cockpit-tools/pull/3295)
- **Antigravity Session Usage** adds API-equivalent cost estimates, cache savings, a 365-day activity heatmap, and a context and tool audit. An optional hook can restore recent context after compaction.
- **WorkBuddy** shows rate limits reported in local client logs alongside probe results, with the affected account, model, and recovery time when available. [#3214](https://github.com/jlcodes99/cockpit-tools/issues/3214)
- **Codex model providers** include a TrustedRouter preset. [#3300](https://github.com/jlcodes99/cockpit-tools/pull/3300)

### Fixed
- **Codex API Service** can compact a conversation after switching to a model on a different provider when complete input or a valid checkpoint is available. [#3319](https://github.com/jlcodes99/cockpit-tools/issues/3319)
- **Codex auto-switch** evaluates fresh, saved quota even when the background service cannot discover a running Codex instance after startup. [#3321](https://github.com/jlcodes99/cockpit-tools/issues/3321)

- **Codex API Service** retries HTTP requests, WebSocket openings, and OAuth image requests with a fresh preparation deadline. Continuous retries now cover more upstream overload responses, including long conversations and compaction requests. [#3304](https://github.com/jlcodes99/cockpit-tools/issues/3304) · [#3320](https://github.com/jlcodes99/cockpit-tools/pull/3320)
- **Codex API Service** returns the full requested image count for ChatGPT OAuth batches and keeps legacy `/v1/responses/compact` clients working with the current upstream compaction protocol.
- **Codex API Service** preserves supported Responses `include` fields and keeps separate output items intact in Chat streams. Claude Code can discover, call, and reuse deferred tools through the gateway. A literature search rejection no longer cools down an otherwise usable account.
- **Codex API Service** preserves IDE and terminal context when continuing a conversation. Switching windows no longer causes host observations without a call ID to break HTTP continuation on affected routes. [#3308](https://github.com/jlcodes99/cockpit-tools/issues/3308)
- **Codex API Service** avoids bursts of 503 and 504 errors when automatic system proxy discovery is slow or busy and records the route decision for diagnosis. [#3310](https://github.com/jlcodes99/cockpit-tools/issues/3310)
- **Codex API Service** estimates the value of Fast and Ultrafast requests using the requested tier when ChatGPT OAuth returns a generic tier. [#3279](https://github.com/jlcodes99/cockpit-tools/issues/3279)
- **Antigravity Wakeup** works with the official 2.35.x Language Server startup, restores Flash wakeups, and reports upstream upgrade notices as failures. [#3303](https://github.com/jlcodes99/cockpit-tools/issues/3303)
- **Antigravity account switching** logs when an imported OAuth credential lacks the permission needed by newer desktop releases. [#3288](https://github.com/jlcodes99/cockpit-tools/issues/3288)
- **Antigravity IDE** keeps the status capsule's context and speed readings available after a model switch and improves how it reports response and streaming speed.
- **Codex account switching and project recovery** preserve workspace partitions and conversation assignments used by Codex Desktop 26.1120 and later. [#3221](https://github.com/jlcodes99/cockpit-tools/issues/3221)
- **Codex instances** honor custom intranet bypass rules in the embedded browser. [#3089](https://github.com/jlcodes99/cockpit-tools/issues/3089)
- **Claude Desktop on Windows** can refresh quota using matching signed-in profiles when an authorization export is missing, including while the desktop app is running. [#3318](https://github.com/jlcodes99/cockpit-tools/issues/3318)
- **Qoder on macOS** waits for Keychain authorization and avoids repeated prompts for the same lookup. After quota refresh, both timestamp displays show the new refresh time. [#3317](https://github.com/jlcodes99/cockpit-tools/issues/3317) · [#3305](https://github.com/jlcodes99/cockpit-tools/pull/3305)
- **WorkBuddy → Codex** refreshes linked account quota without a false missing-key error and accepts text requests through the native API service. Direct Codex launches explain the supported connection path. [#3298](https://github.com/jlcodes99/cockpit-tools/issues/3298) · [#3301](https://github.com/jlcodes99/cockpit-tools/pull/3301)
- **ZCode** selects the correct provider and plan when switching to a BigModel OAuth account. [#3296](https://github.com/jlcodes99/cockpit-tools/pull/3296)

### Changed

- **T3 Code** aligns account, quota, connection and action columns in the account overview and improves the account picker and settings dialogs.
- The **sidebar** keeps platform entries readable and scrolls when space is limited. Platform ordering and pinning remain configurable in **More → Manage Platform Layout**. [#3292](https://github.com/jlcodes99/cockpit-tools/issues/3292)
- **WorkBuddy and ZCode** account cards use a compact icon for **Expose to Codex**, with the full action name in its tooltip.

## [1.5.1] - 2026-11-26

### Added

- **APIKEY.FUN → Gemini CLI** lets you select a saved key and a Gemini model it supports, preview the settings, and apply them locally with API key authentication. Other settings and existing backups are preserved. [#3104](https://github.com/jlcodes99/cockpit-tools/issues/3104)
- **T3 Code** now offers Cockpit’s Codex API Service in Add Account. The account picker and overview show the pool’s combined remaining 5-hour and weekly quotas, including totals above 100%.
- **Model providers** include a TeamoRouter preset for Codex, Claude Code and Claude Desktop. [#3280](https://github.com/jlcodes99/cockpit-tools/pull/3280)
- **ZCode → Codex** connects Z.ai OAuth accounts with an active personal Start Plan to the native gateway. A missing plan record prompts you to refresh quota. BigModel Coding and Team Plan accounts require a project API key. [#3272](https://github.com/jlcodes99/cockpit-tools/pull/3272)
- **WorkBuddy → Codex** supports standalone text requests using a saved account. The gateway returns the completed reply and attempts to delete the temporary conversation after completion or cancellation. [#3282](https://github.com/jlcodes99/cockpit-tools/pull/3282)

### Changed

- The **Antigravity IDE** account switch and instance launch dialogs now explain that all instances share one Google sign-in in IDE 2.6 and later. [#3232](https://github.com/jlcodes99/cockpit-tools/issues/3232)
- **Antigravity** now uses the shared Gemini quota for Gemini 4 Argon models and preserves custom model groups. Automatic account switching and the Antigravity and T3 Code composers ignore retired Argon quota entries, including stale 0% readings. [#3271](https://github.com/jlcodes99/cockpit-tools/pull/3271)

### Fixed

- The **Codex native API service** now recognizes OpenAI’s message-only Subscription Sharing quota rejections across `response.failed`, flat SSE `error` frames, and `reasoning.summary = "none"` handshakes, putting the exhausted official authorization into cooldown and automatically failing over to the next available account in the pool. [#2866](https://github.com/jlcodes99/cockpit-tools/issues/2866)
- The **Codex native API service** now keeps continuation checkpoints in a bounded self-contained hot cache instead of an unbounded chunked SQLite archive, automatically slimming oversized legacy `identity.sqlite` databases on startup while preserving active session mappings and recent turns. Background maintenance yields to active requests and runs within a bounded time budget without full-database compaction while the service is running. [#3044](https://github.com/jlcodes99/cockpit-tools/issues/3044) · [#3289](https://github.com/jlcodes99/cockpit-tools/pull/3289)
- **WorkBuddy** now uses the authentication endpoint’s domain when refreshing an account with no saved domain. Accounts with a saved enterprise domain continue to use it. [#2979](https://github.com/jlcodes99/cockpit-tools/issues/2979)
- On macOS, **Claude Desktop** account quick settings now include the same switch as General Settings for syncing the Code session list across account switches. [#3102](https://github.com/jlcodes99/cockpit-tools/issues/3102)
- **Add to API Service** shows quota badges only for regular ChatGPT accounts. API key, relay and Grok accounts still show their request counts, with misleading 0% quota badges hidden.
- **Codex Desktop 26.1120** on macOS can load native next-step predictions again. [#3278](https://github.com/jlcodes99/cockpit-tools/issues/3278)
- **Codex SSH** now reads the current desktop client's saved connections and auto-connect preferences. On cold startup, it verifies the account on an already reconnected host. [#3286](https://github.com/jlcodes99/cockpit-tools/pull/3286)

## [1.5.0] - 2026-11-25

### Major update · T3 Code account management

- **Add accounts saved in Cockpit to T3 Code in one click.** Open **T3 Code → Account Setup**, select a supported account, and choose **Add Account**. Works with Antigravity, Codex, Claude Code, Grok, WorkBuddy, WorkBuddy AI, CodeBuddy, CodeBuddy CN, and MiniMax Code.
- **Manage connected accounts in one place.** Account Overview groups accounts by platform and shows their subscriptions and remaining quotas, with balances, credits, and percentages in their original units. Add parallel accounts, remove accounts, or set a default. The default appears first and takes effect when the affected providers are idle. You can start or restart T3 Code from the overview.
- **Check quota and context usage while chatting.** The Antigravity desktop app and T3 Code show usage for the selected model in the composer. In T3 Code, Antigravity chats and Codex chats using Cockpit Codex API Service show the context usage percentage and output speed. Other providers show their own quotas. Antigravity chats show response speed at a glance. Open the capsule to see response speed, total speed including thinking, and streaming speed for the same reply.
- **Configure T3 Code in Cockpit.** Set the interface language, model and reasoning effort for new chats, notifications, launch path, and quota capsule. Local T3 Code can use CLI paths configured in Cockpit. Account Overview offers installation or path setup when a runtime is missing.

### Added

- **Account automation** lets scripts list accounts, check quotas, switch accounts, and manage Codex API Service members through the CLI with structured output.
- **Codex session usage** supports filtering by model, instance, and project, and opening matching requests from grouped totals. Local and official lifetime usage appear separately. Existing totals stay available during scans.
- **Codex SSH sync** lets remote environments use the local Codex API Service and model catalog. Account switches preserve auto-connect preferences, and leaving sync restores the remote configuration. [#3211](https://github.com/jlcodes99/cockpit-tools/pull/3211)
- **Model providers** gain AIGROW, Lazu, and WorldRouter presets for Codex, Claude Code, and Claude Desktop. Codex also gains an Atlas Cloud preset and can use saved ZCode API keys. [#3223](https://github.com/jlcodes99/cockpit-tools/pull/3223) · [#3249](https://github.com/jlcodes99/cockpit-tools/pull/3249) · [#3258](https://github.com/jlcodes99/cockpit-tools/pull/3258) · [#3263](https://github.com/jlcodes99/cockpit-tools/pull/3263) · [#3243](https://github.com/jlcodes99/cockpit-tools/pull/3243)
- **Antigravity, CodeBuddy, and CodeBuddy CN** let you detect, select, and save the client path in the launch preview, then continue launching the client.
- **WorkBuddy and WorkBuddy AI** cards highlight credits expiring within 24 hours, with details on hover. CodeBuddy CN cards show credits by category. [#3247](https://github.com/jlcodes99/cockpit-tools/pull/3247) · [#3250](https://github.com/jlcodes99/cockpit-tools/pull/3250)
- **Qoder CN** accounts are managed separately from the international edition, with independently encrypted credentials. [#3193](https://github.com/jlcodes99/cockpit-tools/pull/3193)
- **macOS menu bar** adds a compact two-line quota layout with a preview in Settings. [#3253](https://github.com/jlcodes99/cockpit-tools/pull/3253)

### Changed

- **Account navigation and filtering** let you select all tags, display every selected platform in the sidebar, and wrap toolbar filters and actions in narrow windows. [#3248](https://github.com/jlcodes99/cockpit-tools/issues/3248) · [#3158](https://github.com/jlcodes99/cockpit-tools/pull/3158) · [#3191](https://github.com/jlcodes99/cockpit-tools/pull/3191)
- **Large account exports** use a compact JSON preview while offering the full JSON for copying and downloading. [#3192](https://github.com/jlcodes99/cockpit-tools/pull/3192)
- **Antigravity accounts** show tags and notes in the table and preserve them when importing pending accounts from JSON. Compact cards show available AI credits, and the last confirmed subscription stays visible if a refresh cannot confirm it. [#3202](https://github.com/jlcodes99/cockpit-tools/issues/3202)
- **Antigravity auto-switching** uses the shared quota groups reported by Google when monitoring any group. Group changes take effect on refresh.
- **Codex accounts** can be checked for quota before saving an OAuth import and filtered independently when linking them. Team and Business titles show the login email, and drag-and-drop card order survives a restart. [#3182](https://github.com/jlcodes99/cockpit-tools/pull/3182) · [#3227](https://github.com/jlcodes99/cockpit-tools/issues/3227) · [#3252](https://github.com/jlcodes99/cockpit-tools/pull/3252) · [#3230](https://github.com/jlcodes99/cockpit-tools/pull/3230) · [#3237](https://github.com/jlcodes99/cockpit-tools/pull/3237)
- **Codex plans with two quota windows** show 5-hour and weekly quotas and reset times in account cards and the macOS quota menu. The menu bar status shows the corresponding quotas. [#3203](https://github.com/jlcodes99/cockpit-tools/issues/3203) · [#3204](https://github.com/jlcodes99/cockpit-tools/pull/3204) · [#3219](https://github.com/jlcodes99/cockpit-tools/issues/3219) · [#3220](https://github.com/jlcodes99/cockpit-tools/pull/3220) · [#3225](https://github.com/jlcodes99/cockpit-tools/pull/3225)
- **Codex model management** lets you choose supported reasoning levels for custom and third-party models, including `max` and `ultra` on compatible models. Linking API Service or refreshing the catalog preserves your choices, and Follow Official restores official levels. Compatible Codex CLI instances load the model catalog automatically when linked to API Service. [#3254](https://github.com/jlcodes99/cockpit-tools/issues/3254) · [#3265](https://github.com/jlcodes99/cockpit-tools/issues/3265) · [#3238](https://github.com/jlcodes99/cockpit-tools/pull/3238)
- **Codex request records** distinguish local and remote API services and show the account and failure reason for local requests. Codex Desktop and API Service use the same speed labels. [#3228](https://github.com/jlcodes99/cockpit-tools/issues/3228) · [#3229](https://github.com/jlcodes99/cockpit-tools/pull/3229)
- **Codex API Service** lets eligible Team and Business accounts continue using workspace credits after their included quota runs out. It cleans up expired and redundant chat history, and clearing statistics reclaims space used by the associated logs and history. [#3257](https://github.com/jlcodes99/cockpit-tools/issues/3257) · [#3044](https://github.com/jlcodes99/cockpit-tools/issues/3044) · [#3246](https://github.com/jlcodes99/cockpit-tools/issues/3246)
- **Codex proxy settings on Windows** let you view and edit client proxy environment variables, restore previous settings, and optionally check the proxy’s exit country. [#3171](https://github.com/jlcodes99/cockpit-tools/issues/3171) · [#3172](https://github.com/jlcodes99/cockpit-tools/pull/3172)
- **Building desktop packages from source** stops with an error when the UI entry point or its referenced assets are missing. [#3284](https://github.com/jlcodes99/cockpit-tools/pull/3284)

### Fixed

- Fixed a startup screen hang in newer ChatGPT desktop clients using API keys. On supported models, the native menu can switch between Standard, Fast, and Ultrafast after the client opens.
- Fixed Codex account switching on Windows when ChatGPT and Codex are both running. [#3205](https://github.com/jlcodes99/cockpit-tools/issues/3205)
- Codex shows subscription expiry for the corresponding workspace and flags an unconfirmed expiry when refresh fails. Reauthorization checks existing accounts and protects email addresses already used by another account. [#3217](https://github.com/jlcodes99/cockpit-tools/pull/3217)
- Codex can copy instances with continued session history and repair the session index created by newer clients. Quick repair handles compressed history and skips sessions whose history is missing. [#3179](https://github.com/jlcodes99/cockpit-tools/pull/3179) · [#3260](https://github.com/jlcodes99/cockpit-tools/issues/3260) · [#3262](https://github.com/jlcodes99/cockpit-tools/pull/3262) · [#3259](https://github.com/jlcodes99/cockpit-tools/issues/3259)
- Fixed Codex model management creating an unused Codex profile directory at startup. [#3244](https://github.com/jlcodes99/cockpit-tools/issues/3244) · [#3245](https://github.com/jlcodes99/cockpit-tools/pull/3245)
- Codex API Service applies member priority to request and search routing. Supported models can use native web search through the local API Service. [#3210](https://github.com/jlcodes99/cockpit-tools/issues/3210) · [#3215](https://github.com/jlcodes99/cockpit-tools/pull/3215)
- Fixed context compaction failures with some Codex Chat relays and corrected interruption reporting when certain API Service requests end early. [#3190](https://github.com/jlcodes99/cockpit-tools/issues/3190) · [#3196](https://github.com/jlcodes99/cockpit-tools/pull/3196) · [#3188](https://github.com/jlcodes99/cockpit-tools/issues/3188) · [#3201](https://github.com/jlcodes99/cockpit-tools/pull/3201)
- **Codex API Service** stops recovery for ordinary requests after 120 seconds from the first network failure or four consecutive network failures, whichever comes first, and reports the network error. The service handles retries for Cockpit-managed Codex connections. If a reply is interrupted after output starts, retry it manually. [#3284](https://github.com/jlcodes99/cockpit-tools/pull/3284)
- Antigravity wakeup tasks and manual tests follow the configured default transport. Wakeup through the standalone app uses the selected account, fixing the missing authentication provider error. [#3256](https://github.com/jlcodes99/cockpit-tools/pull/3256) · [#3255](https://github.com/jlcodes99/cockpit-tools/issues/3255)
- Refreshing an account imported from Claude CLI can use credentials updated by the official CLI for the same account and organization. [#3226](https://github.com/jlcodes99/cockpit-tools/issues/3226)
- WorkBuddy and CodeBuddy CN model probes display model choices and test results correctly. Batch probes skip retired models. [#3231](https://github.com/jlcodes99/cockpit-tools/pull/3231) · [#3213](https://github.com/jlcodes99/cockpit-tools/issues/3213) · [#3216](https://github.com/jlcodes99/cockpit-tools/pull/3216)
- WorkBuddy detects the correct Windows client. You can choose `WorkBuddy.exe` again during an account switch and see the executable path if the related process cannot exit. [#3264](https://github.com/jlcodes99/cockpit-tools/pull/3264)
- Managed instances, including Codex, can be removed after saving a CodeBuddy CLI launch configuration.
- On macOS, reopening the app on an external display restores the saved window size. Opening the window from the tray respects the Hide Dock Icon setting, and Dock and tray icons can be configured independently. [#3234](https://github.com/jlcodes99/cockpit-tools/issues/3234) · [#3235](https://github.com/jlcodes99/cockpit-tools/pull/3235) · [#3266](https://github.com/jlcodes99/cockpit-tools/pull/3266)
- If macOS cannot update the app from a temporary mount, the updater prompts you to move it to Applications and retry. [#3183](https://github.com/jlcodes99/cockpit-tools/pull/3183)
- Fixed an AppImage crash on Arch Linux with Mesa 26. [#3187](https://github.com/jlcodes99/cockpit-tools/issues/3187) · [#3218](https://github.com/jlcodes99/cockpit-tools/pull/3218)

## [1.4.2] - 2026-11-18

### Added

- **Codex**: GPT-6.2 Sol and GPT-6.2 Astra are available in the default model catalog. API Service uses official pricing to estimate costs for both models and refreshes models and prices automatically or on demand. After relaunching through Cockpit, compatible Codex desktop instances bound to API Service can refresh the model picker while running.
- **Antigravity**: View local session token usage, trends, breakdowns, and per-turn details, with estimated counts shown separately.
- **Provider presets**: Added Requesty for Codex, Claude Code, and Claude Desktop.
- **macOS menu bar**: Choose whether left-click opens the quota menu or the main window. Right-click still opens the quota menu. [#3129](https://github.com/jlcodes99/cockpit-tools/issues/3129)
- **Codex session resume**: Choose a local session and a resume prompt for desktop and CLI instances. A desktop instance can also reopen the session viewed before it closed. [#897](https://github.com/jlcodes99/cockpit-tools/issues/897)
- **Codex API Service**: Bind client keys to named account pools. Membership changes update the scope of linked keys. [#1195](https://github.com/jlcodes99/cockpit-tools/issues/1195)
- **Codex API Service**: Set monthly token alerts for client keys. Requests can continue once a key reaches its alert threshold. [#1193](https://github.com/jlcodes99/cockpit-tools/issues/1193)
- **Codex API Service**: Usage analytics and request logs show input characters and token usage. Filter logs by account or high usage. [#660](https://github.com/jlcodes99/cockpit-tools/issues/660)
- **Codex model providers**: Added local Ollama and Ollama Cloud presets and configurable quota queries. [#1954](https://github.com/jlcodes99/cockpit-tools/issues/1954) · [#1421](https://github.com/jlcodes99/cockpit-tools/issues/1421)
- **Codex quick settings**: Set the default model and reasoning effort for new subagents or select a local system instructions file. [#1847](https://github.com/jlcodes99/cockpit-tools/issues/1847) · [#2277](https://github.com/jlcodes99/cockpit-tools/issues/2277)
- **WorkBuddy sessions**: Rebind parent and child sessions to a renamed workspace directory, per instance. [#2426](https://github.com/jlcodes99/cockpit-tools/issues/2426)
- **Cockpit CLI**: List and switch saved Codex accounts. Codex and Cursor support switching by unique email and JSON output. Linux x86_64 and aarch64 have standalone CLI archives that run without a desktop environment. [#1897](https://github.com/jlcodes99/cockpit-tools/issues/1897) · [#1998](https://github.com/jlcodes99/cockpit-tools/issues/1998)
- **Windows ARM64**: Native NSIS installer with automatic updates. [#2225](https://github.com/jlcodes99/cockpit-tools/issues/2225)
- **Settings**: Choose a Cockpit Tools data directory and apply the path on restart. [#1333](https://github.com/jlcodes99/cockpit-tools/issues/1333)

### Changed

- **Releases**: Shorter wait between the release tag and the availability of signed downloads.
- **Codex API service**: The Free account filter hides unadded accounts in the member picker. Added Free accounts remain available for routing and model discovery.
- **Codex model settings**: Set Default and Ultra reasoning levels in separate dropdowns.
- **Codex Desktop**: Default GPT models follow the official picker order.
- **Codex accounts**: Single-account refresh results appear beside the account in both the table and card views. [#3154](https://github.com/jlcodes99/cockpit-tools/issues/3154)
- **Sidebar**: The classic layout shows up to six entries and the original layout shows up to three. The list scrolls when it exceeds the available height.
- **Sidebar**: Pin individual platforms in a group, such as Codex API Service, for direct access. [#3090](https://github.com/jlcodes99/cockpit-tools/issues/3090)
- **Codex provider cards**: See weekly remaining quota next to the short-window quota on supported plans.
- **WorkBuddy and CodeBuddy CN**: Automatically recheck models after a known quota reset and show recovery on both platforms for the same account.
- **Codex**: Launching with a model provider can populate the instance’s model picker from the upstream model list. Saved model selections still take precedence.
- **Codex settings**: Native next-step predictions are enabled by default. Upgrading from an older version turns them on once, including when they were previously off. Users can turn them off again in either settings view.

### Fixed

- **Codex Desktop**: Automatically locates the speed picker and request handlers in the installed client so changes to chunk IDs no longer hide the picker for API Service instances. Selecting Ultrafast on GPT-6.2 Sol sends that tier with the request.
- Codex instances backed by Chat Completions can send ordinary turns without advertising unsupported hosted search. Switching away restores the previous search setting. [#3176](https://github.com/jlcodes99/cockpit-tools/issues/3176)
- The Codex API Service keeps the upstream cache session stable for stateless Responses requests with a prompt cache key and no session ID. [#3025](https://github.com/jlcodes99/cockpit-tools/issues/3025)
- Zhipu Coding Plan uses the window type to label the five-hour and weekly quotas, including when the weekly limit resets first. [#3134](https://github.com/jlcodes99/cockpit-tools/issues/3134)
- API Service background usage writes preserve newer routing settings and API key changes. [#2991](https://github.com/jlcodes99/cockpit-tools/issues/2991)
- API Service continuation errors distinguish missing history from encrypted history that needs the original account. [#2976](https://github.com/jlcodes99/cockpit-tools/issues/2976)
- The API Service proxy setting shows examples for local HTTP and SOCKS5 proxies. [#3118](https://github.com/jlcodes99/cockpit-tools/issues/3118)
- Windows Codex process detection skips incomplete CIM records once it confirms that the process has exited. [#3022](https://github.com/jlcodes99/cockpit-tools/issues/3022)
- Codex Native API reuses saved history items without recompressing them and skips formatting payloads when payload diagnostics are disabled. [#3044](https://github.com/jlcodes99/cockpit-tools/issues/3044)
- Codex Native API reuses the mapped upstream identity for requests in the same Claude Code session and agent. [#3056](https://github.com/jlcodes99/cockpit-tools/issues/3056)
- On macOS and Linux, Cockpit Tools reaps exited editor and folder-launch processes in the background. [#3166](https://github.com/jlcodes99/cockpit-tools/issues/3166)
- Cursor displays X Ultra and Super for the corresponding subscription codes. [#3094](https://github.com/jlcodes99/cockpit-tools/issues/3094)
- On macOS, Qoder account switching recognizes the Qoder App Keychain entry, and the CLI checks whether Qoder's Keychain storage is ready before switching. [#2992](https://github.com/jlcodes99/cockpit-tools/issues/2992)
- **Codex Desktop**: Load native predictions on Codex 26.1111 when API Service uses a bound OAuth account, including when Fast is disabled.
- Codex fills in missing Team and Business workspace names from the selected workspace's profile. Refresh reports when workspace details are unavailable. [#3107](https://github.com/jlcodes99/cockpit-tools/issues/3107)
- The Codex API Service WebSocket setting updates the default OAuth profile when its takeover record, endpoint, and key match the current service. [#3130](https://github.com/jlcodes99/cockpit-tools/issues/3130)
- A fresh, complete usage query can recover expired OAuth quota data while requests are still running. [#3122](https://github.com/jlcodes99/cockpit-tools/issues/3122)
- DeepSeek Responses restores reasoning text from saved summaries and strips recognized reasoning placeholders before forwarding. It reports missing reasoning when the upstream rejects the history. [#3116](https://github.com/jlcodes99/cockpit-tools/issues/3116)
- On macOS, switching away from a Claude Desktop OAuth account saves a refreshed session back to that account after verifying who owns it. [#3120](https://github.com/jlcodes99/cockpit-tools/issues/3120)
- Switching BigModel accounts writes a profile that ZCode 3.18 can restore and preserves the client's provider family selection. [#3147](https://github.com/jlcodes99/cockpit-tools/issues/3147)
- Import ZCode 3.18 encrypted credentials from the installed client or a selected JSON file, including custom data directories. [#3142](https://github.com/jlcodes99/cockpit-tools/pull/3142)
- Detect the Antigravity 2 desktop version from the packed Electron metadata on Arch Linux, and label the desktop version badge. [#3180](https://github.com/jlcodes99/cockpit-tools/issues/3180)
- **Codex on Windows**: Fixed existing `.env` entries overriding the account proxy for background requests when launched from Cockpit. Launching with the client's original settings restores its proxy entries and preserves other entries. [#3171](https://github.com/jlcodes99/cockpit-tools/issues/3171)
- **Windows tray**: Background refreshes no longer close the open tray menu before you can select Quit or another action.
- **Windows tray**: Fixed Quit and other menu actions becoming unresponsive after many tray menu rebuilds. [#3139](https://github.com/jlcodes99/cockpit-tools/issues/3139)
- **Antigravity accounts**: Keep the account list visible while quotas refresh automatically. [#3113](https://github.com/jlcodes99/cockpit-tools/issues/3113)
- **Codex API Service**: Preserve wrapped SSE and WebSocket errors and retry delays. Policy refusals no longer trigger account penalties, and model overload and account quota failures retain their separate retry handling.
- **Codex API Service**: Reduced first-output delay in large Rust gateway account pools by reusing model lookups within each request and system TLS roots across connections. [#3165](https://github.com/jlcodes99/cockpit-tools/issues/3165)
- **Codex on Windows**: If the initial process snapshot is incomplete, account-switch startup checks again before restoring local project state. Startup can continue once the check confirms that the target instance has stopped. [#3153](https://github.com/jlcodes99/cockpit-tools/issues/3153)
- **Codex API Service**: Preserve Goal snapshots and writing-block edits when resuming on another account, detect the API quota transport more reliably, and avoid resending non-streaming image requests after a response-header timeout. Third-party Responses providers no longer receive the hosted tool search definition.
- **Codex provider cards**: Match the quota bar to the displayed remaining quota and change its color as the remaining percentage drops. [#3168](https://github.com/jlcodes99/cockpit-tools/issues/3168)
- **Qoder**: Show a saved nickname when the account has no email and display quota percentages consistently.
- **macOS quota menu**: Keep footer icons steady when paging through accounts.
- **WorkBuddy**: Accept model probe responses delivered over the event stream.
- **WorkBuddy account switching**: On Windows, switch between accounts that share a session directory through NTFS junctions. On cold start, load the key before merging sessions and surface any failure to read the source login. [#3159](https://github.com/jlcodes99/cockpit-tools/issues/3159)
- **Antigravity quota**: Group Gemini 4 Hydrogen with Flash and show Gemini 4 Carbon in its own quota group. [#3108](https://github.com/jlcodes99/cockpit-tools/issues/3108)
- **Antigravity account cards**: Put the time picker on its own row in compact view, keep its clicks from selecting the card, and show the recorded quota refresh time when available. [#3109](https://github.com/jlcodes99/cockpit-tools/issues/3109)
- **Codex accounts** can be reauthorized after an OpenAI email change. When the user and workspace match, Cockpit updates the email and keeps the saved account and its notes. [#3167](https://github.com/jlcodes99/cockpit-tools/issues/3167)
- **WorkBuddy** keeps the account import dialog responsive on Windows when importing large pasted JSON. If the import fails, the original text remains editable for retry. [#3177](https://github.com/jlcodes99/cockpit-tools/issues/3177)

### Removed

- **CodeBuddy and CodeBuddy CN**: Multi-Instance now shows desktop instances only. You can still launch the official CLI from either account overview.

- Codex reset cards now require manual confirmation. This upgrade retires automatic rules and background redemptions. Manual retries still guard against spending a card twice. Official history and local usage remain available, including previous automatic redemptions. [#3050](https://github.com/jlcodes99/cockpit-tools/issues/3050)

## [1.4.0] - 2026-11-15

### Fixed

- **Codex API Service**: Resume long WebSocket conversations with smaller history preloads and less repeated history, recover when a compatible account is available after a quota block, and avoid replaying a preload whose outcome is unknown.
- **Dark mode readability**: Improved contrast for account groups, search hints, headings, subscription and quota labels, Codex import errors and API statistics and pricing states, multi-instance and wakeup statuses, and relay key input hints.
- **Modal & dialog interactions**: Replaced browser `alert()`/`confirm()` calls in MFA import error handling and API Key Fun key deletion with inline error banners and in-app confirmation dialogs. Failed key deletions keep the dialog open with an error. Removed unintended overlay click-to-close regressions, fixed spinner icon border artifacts, removed duplicate back/close buttons in account sub-modals, and fixed horizontal overflow in Codex Local Access rows and Multi-Instance table layout.
- Align icons with text in shared account quota empty states and authorization messages.
- **Codex session backups**: Session repair and history cleanup preserve previous backups across runs.
- **Codex session repair**: Startup maintenance and manual history index repair process large histories without fixed time, record count or file size cutoffs. Failed writes still roll back.
- **Codex local projects**: Project recovery processes records and state files without fixed count, file size or time limits, including when started as part of instance launch.
- **Codex API Service**: The Add to API Service dialog scrolls through all account rows and pagination in short windows, while Cancel and Save stay visible.
- **Codex API Service on Windows**: Child processes no longer keep the service port occupied after the native gateway stops. [#2850](https://github.com/jlcodes99/cockpit-tools/pull/2850)
- **Codex API Service**: Apply the selected theme to the active usage range tab. [#2115](https://github.com/jlcodes99/cockpit-tools/pull/2115)
- **Antigravity account authorization**: Recreate a missing account file when adding or authorizing the same account, preserving its account ID. [#2854](https://github.com/jlcodes99/cockpit-tools/pull/2854)
- **Codex API Service**: Rank expired OAuth subscriptions as Free for plan-based routing. [#2174](https://github.com/jlcodes99/cockpit-tools/pull/2174)
- **Codex API keys**: Preserve provider protocol and WebSocket support when saving a key. [#1980](https://github.com/jlcodes99/cockpit-tools/pull/1980)
- **Classic sidebar**: Keep navigation icons centered and prevent them from shrinking next to long labels. [#2384](https://github.com/jlcodes99/cockpit-tools/pull/2384)
- **Codex API Service**: Keep OpenCode requests in the same conversation when OpenCode sends a session label and the request has no explicit identity or continuation. [#3046](https://github.com/jlcodes99/cockpit-tools/pull/3046)
- **Codex API Service**: Detect stalled network connections and reconnect so subsequent requests can continue. [#3106](https://github.com/jlcodes99/cockpit-tools/pull/3106)
- **Codex SSH**: Restore the selected account’s automatic connection preferences and refresh the matched remote session after switching. [#3097](https://github.com/jlcodes99/cockpit-tools/pull/3097)
- **Claude**: Preserve Pro and Max plan classification and display quota from the matching usage scopes. [#3031](https://github.com/jlcodes99/cockpit-tools/pull/3031)
- **CodeBuddy CN**: Show remaining credits and grant expiry information in the account summary. [#3023](https://github.com/jlcodes99/cockpit-tools/pull/3023)
- **Codex provider profiles**: Keep an explicitly configured context window and compaction threshold when a provider template supplies its own defaults. [#3091](https://github.com/jlcodes99/cockpit-tools/pull/3091)
- **Codex API Service**: Send repeated inline images without zstd compression on the affected Codex route, preserving the full request. [#3084](https://github.com/jlcodes99/cockpit-tools/pull/3084)
- **Codex provider switching**: Press Escape to close the quick-switch dialog when it is the topmost dialog and no switch is in progress. [#2111](https://github.com/jlcodes99/cockpit-tools/pull/2111)
- **Zhipu Coding Plan**: Read quota windows from both the new credit limit and legacy token limit responses. [#3126](https://github.com/jlcodes99/cockpit-tools/pull/3126)
- **Codex API Service**: The menu bar and tray pool totals exclude 5-hour quota from accounts whose weekly allowance is exhausted. [#3112](https://github.com/jlcodes99/cockpit-tools/pull/3112)
- **MiniMax Code**: Preserve the desktop client's login by adopting refreshed shared credentials and leaving refresh-token rotation to the client for shared accounts. [#3092](https://github.com/jlcodes99/cockpit-tools/pull/3092)
- **Codex session usage**: Include compressed session logs in usage totals, checkpoints and per-session Token counts. [#3079](https://github.com/jlcodes99/cockpit-tools/pull/3079)

### Added

- **WorkBuddy AI**: Manage international accounts with browser sign-in, account import, automatic credit refresh, and one-click desktop switching.
- **Antigravity**: Choose Antigravity, Antigravity IDE, or Antigravity CLI when launching from an account or instance. Both entry points remember the last selected client, show its launch path, and let you fix a missing desktop path and retry. Quick settings can edit each desktop client’s path separately. On older IDE installations, the launch dialog guides the first startup and explains how to switch, bind, or use an account after initialization. Launch any configured desktop instance for the chosen client, or open the CLI in a selected working directory.
- **Codex proxy**: Set DNS overrides and IPv6 per proxy source. Save custom DNS servers and apply the settings to new connections through bound proxies.
- **CodeBuddy and CodeBuddy CN**: Launch the official CLI from either account overview and manage named CLI instances under the matching version’s Multi-Instance tab. Each instance keeps its account, working directory, and separate CLI configuration. CodeBuddy CN remembers the last choice between desktop and CLI.
- **Codex provider quotas**: Read 5-hour, weekly and monthly quota from OpenCode Go and daily and weekly budgets from compatible codex-proxy-rs servers. [#1938](https://github.com/jlcodes99/cockpit-tools/pull/1938) · [#3019](https://github.com/jlcodes99/cockpit-tools/pull/3019)
- **Provider presets**: Add UberLLM for Codex and Runcrate for Codex, Claude Code and Claude Desktop. [#3075](https://github.com/jlcodes99/cockpit-tools/pull/3075) · [#2952](https://github.com/jlcodes99/cockpit-tools/pull/2952)
- **MiniMax presets**: Offer MiniMax-M3.1-Flash in Codex, Claude Code and Claude Desktop. [#2865](https://github.com/jlcodes99/cockpit-tools/pull/2865)
- **Antigravity automatic account switching**: Set separate 5-hour and weekly quota thresholds in General Settings or the platform quick settings. [#3101](https://github.com/jlcodes99/cockpit-tools/pull/3101)
- **Model probes**: Run an account-by-model probe matrix from WorkBuddy and CodeBuddy CN, view individual results, and open a probe from a specific account card. [#3096](https://github.com/jlcodes99/cockpit-tools/pull/3096) · [#3064](https://github.com/jlcodes99/cockpit-tools/pull/3064)

### Changed

- **Codex reset cards**: An optional setting waits until usage credits are confirmed unavailable before automatically using a card at the weekly quota threshold. Expiry rules still apply independently.
- **Client launch**: Configure a missing desktop or CLI path from the launch flow and retry the same operation. If the account already switched, retry only the client launch. WorkBuddy AI has its own desktop path.
- **Platform layout**: Reorder platforms, groups, and group members with a drag preview or the keyboard. A pointer drop outside the list cancels the move.
- **CLI launch**: Codex, Antigravity and CodeBuddy show the account, working directory, terminal and custom command in a wider dialog with a taller command field. Antigravity remembers the last working directory, and CodeBuddy remembers it for each account or named instance.
- **Codex CLI**: Starting a new CLI profile from an account inherits the default configuration without copying desktop session history.
- **Antigravity**: Antigravity and Antigravity IDE send the close signal immediately when restarting and continue once the old processes exit.
- **Codex settings**: The next-step prediction switch explains additional API usage, when to restart Codex, and the need to keep Cockpit Tools running in both settings views.
- **UI controls & modals**: Replaced remaining native select menus and text sort arrows with custom dropdowns and icons across Codex, Multi-Instance, Wakeup, Floating Card, MFA, and account last-used controls; added focus restoration and Escape layering for dropdowns, and skip disabled choices during keyboard navigation; constrained modal heights with scrollable bodies and sticky footers so actions remain reachable in short windows; unified custom checkboxes and platform layout reset/delete confirmation prompts.
- **Theme & layout polish**: Improved dark/light theme consistency across Codex account cards, Codex API Service dialogs, Aurora account pages, API Key Fun model chips, Wakeup Verification badges, Floating Card window, and Manual headers; refined SideNav and Dashboard filter wrapping, General vs Quick Settings control alignment, Codex API Service log filters and Launch Preview maintenance sections into collapsible panels, and multi-platform card/table views (Antigravity compact tier badges, Qoder/Claude/CodeBuddy suite columns and actions, collapsible Token/JSON import examples).

### Documentation

- Add a Korean README and update the list of supported platforms in the Brazilian Portuguese README. [#2681](https://github.com/jlcodes99/cockpit-tools/pull/2681) · [#2610](https://github.com/jlcodes99/cockpit-tools/pull/2610)

## [1.3.84] - 2026-11-14

### Fixed

- **Codex API Key launch**: Restore direct connections by default for third-party Responses providers. Accounts previously routed through the local instance gateway in automatic mode return to their original provider URL the next time Codex is launched from Cockpit. The gateway remains available when selected manually or required for protocol translation.

## [1.3.83] - 2026-11-13

### Changed

- **DeepSeek in Codex**: Account launch, provider instances, and the API Service use DeepSeek model IDs and the same reasoning options, with `max` as the default. Saved supported efforts are preserved. Instances bound to official DeepSeek can still resolve old model IDs when resuming a conversation.
- **Relay keys**: Add saved keys to Grok CLI with the key, address, and an available model prefilled for review. [#3104](https://github.com/jlcodes99/cockpit-tools/issues/3104)
- **Codex quota history**: Choose a custom date range and see how much 5-hour and weekly quota was consumed across it, including usage before resets. Totals appear as signed percentages. Details show recording times, remaining quota and changes. History storage lets you manage recording and cleanup and pick a default account. Recording only quota changes starts enabled, including after upgrading, and can be turned off. Account selectors use the overview's subscription badges.
- **Antigravity account quotas**: Cards and lists use a more compact quota layout. Hover over a reset time for the full details.
- **Codex quota recovery alerts**: View the enabled status and manage the PushPlus token from both Codex settings and quick settings.
- **Account selectors**: Show subscription badges when choosing accounts for groups, automatic switching, instances, proxy settings, and WorkBuddy model tests. Badge styling follows the account list for each platform.
- **Settings**: Quota thresholds, refresh intervals, and other options use consistent dropdowns in Codex settings and platform quick settings. Codex API and proxy options also use consistent rows in quick settings.

### Fixed

- **DeepSeek in the Codex API Service**: Conversations in thinking mode can continue after parallel tool calls. The gateway keeps the calls together and sends their results after the batch.
- **Grok quota**: An empty billing response keeps the last valid quota and reports a refresh failure. [#2819](https://github.com/jlcodes99/cockpit-tools/issues/2819)
- **Claude CLI**: Quota refresh picks up newer credentials for the same account from a bound instance before renewing. Failed refreshes are counted as failures. [#3105](https://github.com/jlcodes99/cockpit-tools/issues/3105)
- **Claude compatibility**: Signature-only reasoning uses redacted thinking blocks to avoid empty thinking rows while preserving continuation data and subsequent tool calls. [#3086](https://github.com/jlcodes99/cockpit-tools/issues/3086)
- **GitHub Copilot sign-in**: When GitHub refuses to issue a Copilot token, the sign-in dialog shows the status code and GitHub’s explanation. [#3103](https://github.com/jlcodes99/cockpit-tools/issues/3103)
- **Codex API Service**: Conversations containing built-in browser tab records can resume on another account when the original account becomes unavailable and the client sends the full history. [#3099](https://github.com/jlcodes99/cockpit-tools/issues/3099)
- **Codex API Service**: Native gateway connection and stream idle timeout hints link to the matching text or image timeout setting. [#3088](https://github.com/jlcodes99/cockpit-tools/pull/3088)
- **Codex API Service**: Instances launched with API Service receive an available-quota view for local submission checks, including initial reads, refreshes and real-time updates. Submission no longer depends on the signed-in OAuth account’s subscription quota or the mixed-mode compatibility switch. Actual upstream usage and image limits stay unchanged.
- **Dialogs**: Codex SSH sync, account benchmark confirmations, experimental model editing, notification image previews, and automatic switching account selection can scroll in short windows. Clicking outside the Trae and WorkBuddy automatic check-in settings keeps the dialog open.

## [1.3.82] - 2026-11-12

### Added

- **Antigravity wakeup**: Choose clientless wakeup for manual tests and individual tasks. It connects directly to Cloud Code. The language server remains the default.
- In the Codex API Service, preview and apply Claude Code user settings for a selected key. The app merges environment variables using that key’s model catalog and keeps an encrypted backup for restore. [#1721](https://github.com/jlcodes99/cockpit-tools/issues/1721)
- The Codex API Service model rules can prefill Claude Code aliases for models in the service catalog. Review or edit the draft before saving. Multiple aliases for the same upstream model remain visible. [#1721](https://github.com/jlcodes99/cockpit-tools/issues/1721)
- **Codex API Service request details**: Show the model reported by the Responses upstream for each successful attempt and flag differences from the model sent. [#2408](https://github.com/jlcodes99/cockpit-tools/issues/2408) · [#2506](https://github.com/jlcodes99/cockpit-tools/issues/2506)
- **Antigravity accounts**: Sort by the last successful switch and see that time in the account table. [#1419](https://github.com/jlcodes99/cockpit-tools/issues/1419)
- **Antigravity accounts**: Expand an account row to see the remaining quota and reset time for individual models. [#1410](https://github.com/jlcodes99/cockpit-tools/issues/1410)
- **Cursor account import**: Paste a Cursor browser session token into the existing Token / JSON import. [#1574](https://github.com/jlcodes99/cockpit-tools/issues/1574)
- **Codex model provider tests**: Test a single provider or a batch with a selected model, see when the first visible text arrives and when the response completes, and sort tested providers by success and total duration. [#1799](https://github.com/jlcodes99/cockpit-tools/issues/1799) [#988](https://github.com/jlcodes99/cockpit-tools/issues/988)
- **Dashboard**: View accounts and their available quota details across platforms in one paginated view. The entry button matches the other dashboard header buttons. [#1841](https://github.com/jlcodes99/cockpit-tools/issues/1841)
- **Codex tag groups**: Collapse groups individually or all at once, and reorder them by dragging or using the move buttons. Table, card, and compact views share the same order. [#1906](https://github.com/jlcodes99/cockpit-tools/issues/1906)
- **Codex quota-reset wakeup**: Set how many minutes to wait after the selected quota window resets. Existing tasks keep their immediate schedule. [#2654](https://github.com/jlcodes99/cockpit-tools/issues/2654)
- **Antigravity wakeup tasks**: See upcoming enabled tasks in execution order alongside their next and previous run times. [#2515](https://github.com/jlcodes99/cockpit-tools/issues/2515)
- **Codex model management**: Add selected models from the current catalog while keeping saved names, order, and the default model. Fetch available models from a configured provider directly in the add-model menu. [#2558](https://github.com/jlcodes99/cockpit-tools/issues/2558)
- **Codex quota history**: View daily, weekly, or monthly quota history by account, date range, and sampling interval. The chart shows the selected sample’s time and remaining quotas, and the paginated details can show only changes. History storage settings cover recording frequency, accounts, changes-only recording, retention, and automatic cleanup frequency. View record count and disk use, and preview cleanup by account or date. [#2846](https://github.com/jlcodes99/cockpit-tools/issues/2846)
- **Codex CLI supplier switching**: After the target profile is saved, restart its running CLI daemon from the notice to load the updated account and model list. [#2722](https://github.com/jlcodes99/cockpit-tools/issues/2722)
- **Cursor Grok Bot usage**: Show the reported Sand allowance usage and reset time for eligible accounts in the account cards and table. [#2135](https://github.com/jlcodes99/cockpit-tools/issues/2135) [#2256](https://github.com/jlcodes99/cockpit-tools/issues/2256)
- **Codex quota recovery reminders**: Configure PushPlus to receive a message when a quota refresh detects the short-cycle or weekly allowance recovering to at least 90%. [#1610](https://github.com/jlcodes99/cockpit-tools/issues/1610)
- **Codex reset automation**: Desktop notifications show the outcome of automatic redemption attempts. Retries of the same request send at most one unconfirmed notice and can notify again when the outcome is confirmed. [#2965](https://github.com/jlcodes99/cockpit-tools/issues/2965)
- **Tray icon**: Hide the tray or menu bar icon in General settings while background tasks keep running. Restore a minimized window from the Dock or taskbar. [#2173](https://github.com/jlcodes99/cockpit-tools/issues/2173)
- **Codex pool wakeup**: Wake the API Service pool’s active subscription accounts in order at startup, on a schedule, or on demand. Tasks use the current pool membership and refresh quota after the batch. [#2192](https://github.com/jlcodes99/cockpit-tools/issues/2192) [#1777](https://github.com/jlcodes99/cockpit-tools/issues/1777)
- **Codex provider connection modes**: Choose an instance gateway or CDP injection for API-key providers in the launch preview. Responses providers with direct credentials can also connect directly and list their real upstream model IDs. [#2723](https://github.com/jlcodes99/cockpit-tools/issues/2723) [#2651](https://github.com/jlcodes99/cockpit-tools/issues/2651) [#2516](https://github.com/jlcodes99/cockpit-tools/issues/2516)
- **Codex reset history**: Browse the same paginated, past-30-day grant and redemption history as the official client from reset-credit details. A separate local history records future manual and automatic resets through Cockpit Tools, including time, trigger, and actual outcome. Retries update the original request record; older local data is not backfilled.
- **Codex menu bar quota on macOS**: See the weekly remaining percentage alongside any other quota window when weekly data is available for the current account or API Service pool. [#1087](https://github.com/jlcodes99/cockpit-tools/issues/1087)
- **macOS Antigravity menu bar**: Pin a model or quota window from Settings or Antigravity quick settings. The menu also shows the available 5-hour and weekly windows. [#1879](https://github.com/jlcodes99/cockpit-tools/issues/1879) [#2324](https://github.com/jlcodes99/cockpit-tools/issues/2324)
- **Adding Codex API Key accounts**: Search saved providers by name, request URL, or saved key name. [#1797](https://github.com/jlcodes99/cockpit-tools/issues/1797)
- **Claude CLI accounts**: Apply an account to the user configuration shared by Claude Code and the VS Code extension without launching a terminal. Switching accounts this way keeps local project history in the same configuration directory. [#1883](https://github.com/jlcodes99/cockpit-tools/issues/1883) [#2869](https://github.com/jlcodes99/cockpit-tools/issues/2869) [#1864](https://github.com/jlcodes99/cockpit-tools/issues/1864)
- **Codex SSH switching**: Select multiple SSH synchronization targets and update them in the background after switching. Restore saved SSH project groups in the same instance and refresh matching remote Desktop connections after verified credential writes. Report file-sync and connection-refresh results separately. [#3065](https://github.com/jlcodes99/cockpit-tools/pull/3065) [#2350](https://github.com/jlcodes99/cockpit-tools/issues/2350)
- **WorkBuddy model probes**: Test an account and model with a short message, read the actual reply, and show the last observed result on its account card. Choose from the account's model catalog or enter a model ID. Test conversations are deleted by default, with cleanup failures shown in the dialog. [#3064](https://github.com/jlcodes99/cockpit-tools/pull/3064)
- **Codex proxy management**: Configure direct hosts for local MCP servers and other destinations. Hostnames and IP ranges can bypass the managed proxy without changing system proxy settings. [#3029](https://github.com/jlcodes99/cockpit-tools/issues/3029) [#988](https://github.com/jlcodes99/cockpit-tools/issues/988)
- **Codex API Service logs**: Show and filter the direct peer IP and connection source. Locally rejected requests from authenticated clients appear in the log without affecting upstream usage statistics. [#1862](https://github.com/jlcodes99/cockpit-tools/issues/1862)
- **Codex API Service routing**: A new strategy prioritizes available accounts whose 5-hour quota resets soonest. [#2329](https://github.com/jlcodes99/cockpit-tools/issues/2329)
- **Codex API Service model mapping**: Configure the upstream model name per official OAuth account in the account pool. [#2017](https://github.com/jlcodes99/cockpit-tools/issues/2017)
- **Codex batch import**: See confirmed remaining quota before importing. Set a minimum percentage to skip accounts below it. [#1165](https://github.com/jlcodes99/cockpit-tools/issues/1165)
- **Codex API Keys**: Set a maximum reasoning effort per key. The service rejects requests above the limit or with an unverifiable effort before forwarding them. Existing keys remain unrestricted by default. [#3063](https://github.com/jlcodes99/cockpit-tools/issues/3063)
- **Codex relay model discovery**: When adding or enabling an API-key relay with an empty catalog, fetch its models in the background. An instance gateway started after the lookup completes can use those models. [#2128](https://github.com/jlcodes99/cockpit-tools/issues/2128)

### Fixed

- **Codex API Service model pricing**: The GPT-5.6 Luna long-context output rate displays as $1.80 per million tokens, with floating-point artifacts removed from derived prices.
- **Window layout**: Center the top promotion in its own row and size it to its content, up to 70% of the main content width. Hover to read truncated text in full. Dashboard controls and the Antigravity toolbar wrap when space runs out, and account and Settings tabs can scroll horizontally.
- **Codex on macOS and Windows**: Keep default-instance account switches and API Service launches separate from managed instances when Cockpit Tools is opened from a managed Codex terminal.
- **Codex speed controls**: Restore the native speed menu and send its selected tier with API Key requests in the updated ChatGPT desktop client. Switching tiers in an existing Codex WebSocket session refreshes the upstream handshake with the new tier.
- **Codex wakeup tasks**: Task cards show failure reasons and distinguish confirmation timeouts from declined runs. Failures before dispatch are no longer counted as failed accounts.
- **Antigravity account cards**: Show the switch time on its own row above the action buttons.
- Codex provider accounts retain their saved models when edited or enabled with a legacy API key that has no model catalog. [#2128](https://github.com/jlcodes99/cockpit-tools/issues/2128)
- Kiro enterprise device authorization stays active when a previous sign-in is dismissed or its result arrives late. [#2878](https://github.com/jlcodes99/cockpit-tools/issues/2878)
- Codex API Service keeps individual account health when a failed request has no per-account diagnostics. [#2440](https://github.com/jlcodes99/cockpit-tools/issues/2440)
- Antigravity keeps missing quota windows distinct from model-level quota when a current or cached quota summary is available. [#2411](https://github.com/jlcodes99/cockpit-tools/issues/2411)
- The Claude sign-in window updates when navigation or Claude cookies change. It can detect a completed sign-in while account details are still loading. [#1881](https://github.com/jlcodes99/cockpit-tools/issues/1881)
- The Codex Ark Coding Plan preset lists GLM-5.3 on the subscription endpoint. [#1966](https://github.com/jlcodes99/cockpit-tools/issues/1966)
- When browser sign-in returns a different account during Codex reauthorization or the authorization session no longer exists, refresh the link in the same dialog. [#1993](https://github.com/jlcodes99/cockpit-tools/issues/1993)
- **Antigravity dashboard**: Show the Gmail username and apply the existing privacy masking. [#2044](https://github.com/jlcodes99/cockpit-tools/issues/2044)
- **Codex account import**: Refresh quota in the background so saved accounts are returned without waiting for the quota endpoint. [#2334](https://github.com/jlcodes99/cockpit-tools/issues/2334)
- **GitHub Copilot switching and launch**: The default VS Code instance follows the editor's window restoration settings. When no path is configured, check for an installed VS Code first. [#697](https://github.com/jlcodes99/cockpit-tools/issues/697)
- **Log viewer**: Scan the log directory once per refresh to reduce redundant reads when many files are present. [#1715](https://github.com/jlcodes99/cockpit-tools/issues/1715)
- **Codex account switch progress**: When switching without launching, mark the credential write complete as soon as it succeeds and show local project checks under settings sync. [#2063](https://github.com/jlcodes99/cockpit-tools/issues/2063)
- **Codex browser authorization**: Keep the callback port bound before returning the authorization link. When Windows denies access to the port, explain the cause in the authorization dialog and point to device authorization when available. [#2758](https://github.com/jlcodes99/cockpit-tools/issues/2758)
- **Codex API Service**: Record upstream timeouts that older gateways mislabeled as client cancellations under the correct category. Client cancellations no longer restart the shared gateway in this case. [#967](https://github.com/jlcodes99/cockpit-tools/issues/967)
- **Codex subscription status**: When the account check confirms a downgrade to Free, update the plan, clear the old paid expiration, and skip the paid subscription lookup. Authorization failures from the account check still follow the existing flow. [#2776](https://github.com/jlcodes99/cockpit-tools/issues/2776)
- **Codex API Service diagnostics**: Cloudflare HTML 502 and 504 gateway errors show the status and Ray ID and are no longer reported as challenges. [#2472](https://github.com/jlcodes99/cockpit-tools/issues/2472)
- **Antigravity automatic switching in the background**: The host schedules quota refreshes and automatic switches for the saved client and intervals while the window is minimized or closed to the tray. [#2291](https://github.com/jlcodes99/cockpit-tools/issues/2291)
- **Antigravity automatic account switching**: Claude, Gemini, and Argon quota windows can trigger a switch when they reach the configured threshold. Uses successfully refreshed windows, still supports legacy model quotas, and skips exhausted candidates. [#2199](https://github.com/jlcodes99/cockpit-tools/issues/2199)
- **Web Query Service**: Saved changes take effect immediately and enabled settings carry over to the next launch. Open either report format from the actual local address shown in settings. [#2226](https://github.com/jlcodes99/cockpit-tools/issues/2226)
- **Codex instance startup**: Start without waiting for session history to merge across instances. Automatic merging runs after stopping instances, once all are stopped. Sync settings and manual confirmation warn that large session files may be copied. [#1023](https://github.com/jlcodes99/cockpit-tools/issues/1023) [#993](https://github.com/jlcodes99/cockpit-tools/issues/993)
- **Codex provider gateway**: DouBaoSeed, Volcano Ark Coding Plan, and Xiaomi MiMo accounts without a saved model catalog now use defaults for their official endpoints. [#1168](https://github.com/jlcodes99/cockpit-tools/issues/1168)
- **Codex account groups**: Moving selected accounts from a group now transfers them to the destination and preserves memberships in other groups. [#1309](https://github.com/jlcodes99/cockpit-tools/issues/1309)
- **Claude Desktop on Linux**: Account switching launches the configured executable after writing the profile. [#2497](https://github.com/jlcodes99/cockpit-tools/issues/2497)
- **Claude Desktop on Windows**: Launch target detection excludes background helpers and lists registered Microsoft Store launch entries first. [#2518](https://github.com/jlcodes99/cockpit-tools/issues/2518)
- **Antigravity quota**: A model-list 403 without an explicit account restriction checks the quota summary and remains eligible for automatic refresh. [#2835](https://github.com/jlcodes99/cockpit-tools/issues/2835)
- **Cursor usage**: Account cards, tables, and floating cards show weekly usage, reset time, credit balance, monthly additional usage, the monthly cap, and auto top-up for The X Subscription. Legacy plans show their reported allowance and on-demand usage. [#2180](https://github.com/jlcodes99/cockpit-tools/issues/2180)
- **Codex model catalog**: Convert the legacy `show` visibility value to `list` so clients can load the catalog. [#936](https://github.com/jlcodes99/cockpit-tools/issues/936)
- **Codex launch**: Restore a missing Cockpit-managed model catalog from its backup and keep the previous catalog available until the new configuration is saved. [#1693](https://github.com/jlcodes99/cockpit-tools/issues/1693) [#1687](https://github.com/jlcodes99/cockpit-tools/issues/1687)
- **Codex API service startup**: Recover on a free port when the configured port is occupied or reserved by the system. [#1719](https://github.com/jlcodes99/cockpit-tools/issues/1719)
- **Codex provider quota**: Keep known relay balances when the account list reloads, including Chat providers with New API or Sub2API usage. Show when quota is unavailable instead of continuing to wait. [#1749](https://github.com/jlcodes99/cockpit-tools/issues/1749)
- **Codex Responses gateway**: When an upstream rejects a named function because its schema has no root type, retry with an object root if the function declaration is unambiguous. Existing schema constraints are preserved. [#1808](https://github.com/jlcodes99/cockpit-tools/issues/1808)
- **Codex instance copying**: A file or broken link at the default profile's `vendor_imports/skills` path is preserved and no longer prevents a copy from being created. [#1828](https://github.com/jlcodes99/cockpit-tools/issues/1828)
- **Codex instances**: Process checks and directory cleanup run in the background during deletion, with status shown in the confirmation dialog. A directory cleanup failure preserves the instance registration. [#1909](https://github.com/jlcodes99/cockpit-tools/issues/1909)
- **Codex account switching and launch**: A valid access token remains usable when only the refresh grant has failed. The reauthorization prompt stays available. [#2040](https://github.com/jlcodes99/cockpit-tools/issues/2040) [#1728](https://github.com/jlcodes99/cockpit-tools/issues/1728)
- **macOS Qoder instances**: Match the main process to the selected client and profile, including profile paths with spaces or names resembling helper processes. [#2176](https://github.com/jlcodes99/cockpit-tools/issues/2176)
- **Windows WorkBuddy switching**: Recheck the same instance after a shutdown error to handle processes replaced during an update. Continue switching after the target instance has stopped. [#2757](https://github.com/jlcodes99/cockpit-tools/issues/2757)
- **Codex account benchmarking**: Account selection and results show account names and workspace identifiers so credentials with the same email can be distinguished. [#2424](https://github.com/jlcodes99/cockpit-tools/issues/2424)
- **Windows Codex package detection**: Extra PowerShell output no longer prevents startup when the package probe returns one valid registration result. [#2755](https://github.com/jlcodes99/cockpit-tools/issues/2755)
- **Codex startup on Windows**: When Windows blocks replacement of the legacy speed-state file, startup uses the speed saved in `config.toml` and leaves the existing state and backup intact. [#1764](https://github.com/jlcodes99/cockpit-tools/issues/1764)
- **Codex model providers**: Provider cards show the selected key name. Editing a provider with several keys opens the selected key's model settings, and the card can open the selected instance's `config.toml`. [#2208](https://github.com/jlcodes99/cockpit-tools/issues/2208)
- **Codex OAuth startup**: Preserve a loopback `openai_base_url` configured in the built-in OpenAI profile, such as a local Headroom proxy. [#1216](https://github.com/jlcodes99/cockpit-tools/issues/1216)
- **Codex API Service account pool**: Concurrent imports and additions keep distinct API keys for the same provider. Saving the account picker while selected accounts are missing from its current list keeps the draft open instead of saving a reduced pool. [#1704](https://github.com/jlcodes99/cockpit-tools/issues/1704) [#1705](https://github.com/jlcodes99/cockpit-tools/issues/1705)
- **CodeBuddy CN and CodeBuddy account switching**: A zero-byte workspace index no longer blocks switching with session sharing enabled. Healthy sessions still transfer, and workspaces with unrecoverable index metadata keep their original history and account ownership. [#2640](https://github.com/jlcodes99/cockpit-tools/issues/2640)
- **Wakeup backups**: Restoring configuration keeps enabled Codex wakeup tasks that use the API Service account pool. [#1527](https://github.com/jlcodes99/cockpit-tools/issues/1527)
- **Codex Spark routing**: When an API Service route allows Spark, the service selects a subscription account in the calling key's scope with available Spark quota. [#1385](https://github.com/jlcodes99/cockpit-tools/issues/1385)
- **Codex native web search**: The API Service can forward standalone search to a compatible API-key provider when no eligible OAuth account is available. The request still uses the calling key's account and model permissions. [#1973](https://github.com/jlcodes99/cockpit-tools/issues/1973)
- **Codex image request diagnostics**: Request details show the requested image model, the image model sent upstream, and the Responses driver model when used. A completed upstream response without an image has a distinct error and retains the reported usage. [#2343](https://github.com/jlcodes99/cockpit-tools/issues/2343)
- **Codex API Service testing**: Selecting an image model sends the prompt to the Images API and shows the returned image in the test dialog. [#2818](https://github.com/jlcodes99/cockpit-tools/issues/2818)
- **Antigravity scheduled wakeup**: Refresh quota for accounts that replied successfully and update the displayed reset times from the server. [#2847](https://github.com/jlcodes99/cockpit-tools/issues/2847)
- **Codex quota-reset wakeup**: Update the next run after the background quota refresh. Recheck once shortly after a successful wakeup if the primary reset time is still missing or has already passed. [#2223](https://github.com/jlcodes99/cockpit-tools/issues/2223)
- **DeepSeek Responses via the Codex provider gateway**: The gateway places recorded tool results immediately after their calls and marks missing function results as unavailable in the request it sends, so the conversation can continue. [#2433](https://github.com/jlcodes99/cockpit-tools/issues/2433)
- **Cursor quota errors**: Retry quota queries for the affected accounts from the warning dialog. Accounts that recover are removed from the list offered for deletion. [#2491](https://github.com/jlcodes99/cockpit-tools/issues/2491)
- **Codex API Service activation on Windows**: When the service is active and the client has launched but its process is still being confirmed, the launch dialog keeps the pending status and can check it without launching again. [#2409](https://github.com/jlcodes99/cockpit-tools/issues/2409)
- **Codex API Service statistics**: A slow manual refresh for a previous date range no longer replaces the totals for the selected range. [#2429](https://github.com/jlcodes99/cockpit-tools/issues/2429)
- **OpenCode Go sessions**: The native gateway sends a stable session header for the same conversation across Responses, Chat and context compaction. It reuses a generated session header when retrying the same request on another account and preserves client-supplied session headers and prompt cache keys. [#2367](https://github.com/jlcodes99/cockpit-tools/issues/2367)
- **Codex instance model management**: Restore defaults from the instance’s bound provider catalog. Applying or turning off model management saves the change directly in the model dialog. Private instance catalogs stay out of the shared API Service catalog. [#2478](https://github.com/jlcodes99/cockpit-tools/issues/2478)
- **OpenCode Go image input**: The preset includes DeepSeek V4.1 Flash and declares its image support. Existing unmodified catalogs receive the model, while custom catalogs and explicit image settings are preserved. [#2479](https://github.com/jlcodes99/cockpit-tools/issues/2479)
- **Codex API Key model access**: See catalog models outside a fixed allowlist and add them to the draft, or choose to follow the current and future catalog. Changes apply when the policy is saved. [#2568](https://github.com/jlcodes99/cockpit-tools/issues/2568)
- **Codex mixed model routing**: The instance catalog keeps each provider model’s configured context window and derives its compaction threshold. Models with the same ID in different channels keep separate settings, and explicit instance overrides still apply. [#2446](https://github.com/jlcodes99/cockpit-tools/issues/2446)
- **Codex instance Skills**: Keep instance-owned `skills` and `vendor_imports/skills` directories across launches, including empty directories and copies of the default Skills. Existing correct shared Skills links are reused on startup. [#2611](https://github.com/jlcodes99/cockpit-tools/issues/2611) [#1581](https://github.com/jlcodes99/cockpit-tools/issues/1581)
- **Codex desktop quota bar**: Show unavailable quota when the account pool is empty and keep 0% for accounts that have used their allowance. [#2576](https://github.com/jlcodes99/cockpit-tools/issues/2576)
- **Codex switching with OpenCode**: Sync the selected login to OpenCode V2 through its credential commands and activate it there. OpenCode V1 continues using its login file. [#2682](https://github.com/jlcodes99/cockpit-tools/issues/2682)
- **Codex API Service continuation**: Resume on a ChatGPT subscription after a relay assigns generic IDs to complete messages, reasoning summaries or custom tool calls. Saved history, tool results and server references are preserved. [#2792](https://github.com/jlcodes99/cockpit-tools/issues/2792) [#2145](https://github.com/jlcodes99/cockpit-tools/issues/2145) [#2543](https://github.com/jlcodes99/cockpit-tools/issues/2543) [#2090](https://github.com/jlcodes99/cockpit-tools/issues/2090)
- **Codex default instance on macOS**: Recognize the running desktop app when it inherits a `CODEX_HOME` that points to the standard `.codex` directory. [#2140](https://github.com/jlcodes99/cockpit-tools/issues/2140)
- **Codex switching in VS Code on Windows**: Allow a direct account switch when the desktop app is unavailable and the running Codex processes belong to the VS Code extension. [#2813](https://github.com/jlcodes99/cockpit-tools/issues/2813)
- **Tray window restore**: A restore requested while the main window is closing waits for the old window to finish closing without blocking the app. On Windows, pending focus no longer reopens a closed window. [#2793](https://github.com/jlcodes99/cockpit-tools/issues/2793)
- **Antigravity launch paths**: Save and detect the desktop and IDE paths independently. Retrying a missing path starts the client that requested it. [#2967](https://github.com/jlcodes99/cockpit-tools/issues/2967) [#1001](https://github.com/jlcodes99/cockpit-tools/issues/1001)
- **Codex GPT-6.1 Sol context**: The API Service uses a 500K default context window and refreshes managed catalogs that still contain the old default. [#2886](https://github.com/jlcodes99/cockpit-tools/issues/2886)
- **ChatGPT plan sign-in**: Show callback validation errors in the authorization dialog and keep the attempt available for a corrected callback link. [#2872](https://github.com/jlcodes99/cockpit-tools/issues/2872)
- **WorkBuddy check-in**: Show the HTTP status when a check-in request fails and the server returns an HTML error page. [#2908](https://github.com/jlcodes99/cockpit-tools/issues/2908)
- **Claude Code via the Codex API Service**: Restore a stable prompt cache key when Claude Code requests use a ChatGPT subscription, scoped to the selected account, model, session and agent. [#2863](https://github.com/jlcodes99/cockpit-tools/issues/2863)
- **Codex Ultra reasoning**: Choose the request effort Ultra uses for each supported model. The setting survives managed model catalog rebuilds and API Service refreshes. [#2728](https://github.com/jlcodes99/cockpit-tools/issues/2728)
- **Antigravity wakeup**: Initialize the local TLS listener on the first wakeup after Cockpit Tools starts. [#2837](https://github.com/jlcodes99/cockpit-tools/issues/2837)
- **Windows Codex shutdown**: Close matched ChatGPT main processes without traversing the Chromium process tree, and check whether the targets exited when Windows reports a command failure. [#2868](https://github.com/jlcodes99/cockpit-tools/issues/2868)
- **Codex API Service startup**: Turning on the service for external clients keeps the running Codex desktop app open. [#2921](https://github.com/jlcodes99/cockpit-tools/issues/2921)
- **Linux Antigravity switching**: Exited child processes no longer hold up closing or restarting a client while the OS still lists them. [#2642](https://github.com/jlcodes99/cockpit-tools/issues/2642)
- **CodeBuddy CN session sharing**: Account switches use the client's saved recent-message times so the target account can resume the latest copy of a conversation. [#2925](https://github.com/jlcodes99/cockpit-tools/issues/2925)
- **Antigravity local account import**: The Antigravity and Antigravity IDE tabs each read the login used by that client. [#2914](https://github.com/jlcodes99/cockpit-tools/issues/2914)
- **Codex next-message predictions**: The opt-in prediction setting now works for local API Service conversations when the service is bound to an OAuth account. Sampling uses the conversation's existing provider and model. [#2960](https://github.com/jlcodes99/cockpit-tools/issues/2960)
- **Codex API Service continuation**: When a Codex HTTP conversation cannot be safely rebuilt and its original account is unavailable, the client stops retrying the same request and explains how to resume. [#3071](https://github.com/jlcodes99/cockpit-tools/issues/3071)
- **Codex request speed**: Show the requested tier in request logs and details. When the gateway adjusts the tier, show both the original request and the tier sent upstream. [#2935](https://github.com/jlcodes99/cockpit-tools/issues/2935)
- **Codex managed proxy**: Use HTTP CONNECT for HTTPS traffic from the Codex process so model and workspace requests can connect when the desktop client supplies a custom CA file. [#2910](https://github.com/jlcodes99/cockpit-tools/issues/2910)
- **Antigravity on Windows**: Account switching explains how to free space when Credential Manager may be full and reports the 2,560-byte limit when a single credential is too large. [#2924](https://github.com/jlcodes99/cockpit-tools/issues/2924)
- **ZCode with a custom data folder**: Account switching saves the sign-in settings where ZCode reads them. When copying the default instance, keep those settings and use the new instance's data folder. [#3014](https://github.com/jlcodes99/cockpit-tools/issues/3014)
- **Codex TokenKeeper**: Leave refresh to the official client when its default profile still holds the same OAuth refresh token, so a CLI or app-server started later can renew its session. [#2970](https://github.com/jlcodes99/cockpit-tools/issues/2970)
- **Antigravity wakeup**: Manual tests, verification, and scheduled tasks can use the Antigravity desktop app’s bundled language server when the IDE has none. If no language server is found, show the checked folders. [#2977](https://github.com/jlcodes99/cockpit-tools/issues/2977)
- **Codex account switching on Windows**: Wait for the default desktop instance’s bundled server to exit before replacing credentials, so a late refresh from the old process cannot overwrite the new sign-in.
- **Codex API Service images**: List the `gpt-image-2` compatibility name when the configured `gpt-image-2.5` source is available, so clients can discover it and send requests to the configured image model. [#2861](https://github.com/jlcodes99/cockpit-tools/issues/2861) [#1700](https://github.com/jlcodes99/cockpit-tools/issues/1700)
- **Antigravity quotas**: Show the Gemini 4 Argon weekly row only when the quota summary contains a weekly bucket. Model usage and five-hour buckets no longer appear as weekly quota. [#3017](https://github.com/jlcodes99/cockpit-tools/issues/3017)
- **WorkBuddy and CodeBuddy CN floating cards**: Show the account page's credit totals by category, including multiple grants in the same category. [#1068](https://github.com/jlcodes99/cockpit-tools/issues/1068)
- **Windows floating card**: Use the destination display's scale when showing the card. The card can shrink back to its content height after a display or size change. [#3008](https://github.com/jlcodes99/cockpit-tools/issues/3008)
- **WorkBuddy account switching**: Resolve the China desktop edition when WorkBuddy AI is also installed. WorkBuddy AI is excluded from launch-path scans when its installation metadata identifies it. [#3067](https://github.com/jlcodes99/cockpit-tools/issues/3067)
- **Codex reset-card automation**: Back off briefly when the server declines a redemption and the trigger conditions are unchanged. Local usage history shows the effective rule, card counts and quota when observed, and the redeemed card ID and reset-window count when returned by the server. [#3050](https://github.com/jlcodes99/cockpit-tools/issues/3050)
- **Main window size**: When window memory is enabled, quitting from the tray saves the latest geometry. Restarting maximized preserves the saved size and position for when you restore the window. [#2984](https://github.com/jlcodes99/cockpit-tools/issues/2984)
- **Codex history repair**: Preview identifies compressed history with duplicate sequence numbers. Full repair checks before writing, and standalone index repair can process other sessions while preserving the affected history. ([#2986](https://github.com/jlcodes99/cockpit-tools/issues/2986))
- **Codex local projects**: Preview and recover project assignments separately from conversation history. Deferred startup recovery shows the reason, state-file size when available, and where to continue. ([#3034](https://github.com/jlcodes99/cockpit-tools/issues/3034))
- **Codex mixed model routing**: Return the upstream error instead of replaying a third-party Responses request when its execution is uncertain after a timeout or early disconnect. ([#2551](https://github.com/jlcodes99/cockpit-tools/issues/2551))
- **Codex session transfer**: Export complete chat history for sessions with branches or reverted turns, and import it into another instance or computer. Export and import previews flag unavailable sessions individually. [#2465](https://github.com/jlcodes99/cockpit-tools/issues/2465)
- **Codex API Service quota**: Show queried provider allowances with their source units in Cockpit Tools and the Codex desktop quota panel. Flag failed, stale, or missing data and keep provider amounts separate from subscription totals. [#2890](https://github.com/jlcodes99/cockpit-tools/issues/2890)
- **Trae workspaces**: Use TraeWork and TraeWork CN across account pages, settings, and the tray. Existing accounts and client paths remain usable. [#1965](https://github.com/jlcodes99/cockpit-tools/issues/1965)
- **Codex API account pool**: Pause an account for ten minutes after three consecutive upstream server failures, including across models. Compatible accounts can take over. A model alias with no compatible account returns a retryable error. [#3060](https://github.com/jlcodes99/cockpit-tools/issues/3060)
- **Linux main window**: Use square corners and working in-app minimize, maximize, restore, and close controls, including after reopening from the tray. [#1914](https://github.com/jlcodes99/cockpit-tools/issues/1914)
- **Translations**: Fixed missing translations in settings, account sorting and tagging, check-in, session management, model routing, provider usage, and account launch and import prompts. ([#2083](https://github.com/jlcodes99/cockpit-tools/issues/2083))
- **Grok quota refresh**: Keep the last known quota visible when billing returns no usable quota and the task quota request also fails.
- **Grok Heavy**: Use the live subscription tier when the billing tier is stale, and display weekly and GrokBuild usage from legacy billing responses. ([#1805](https://github.com/jlcodes99/cockpit-tools/issues/1805))
- **Grok CLI usage**: Indicate when CLI usage is unavailable and only task quotas were returned. ([#2607](https://github.com/jlcodes99/cockpit-tools/issues/2607))
- **Codex account overview**: Success notices, including switching to API Service, dismiss after five seconds. Error notices stay visible. [#2146](https://github.com/jlcodes99/cockpit-tools/issues/2146)
- **Classic sidebar**: Navigation highlights resize with the sidebar when it is collapsed or expanded. [#2383](https://github.com/jlcodes99/cockpit-tools/issues/2383)
- **macOS menu bar**: Quit exits Cockpit Tools even after the main window has been closed to the tray.
- **macOS menu bar**: Click the status icon to view quotas. Open the main window from the quota menu. [#1638](https://github.com/jlcodes99/cockpit-tools/issues/1638)
- **Claude Desktop sign-in**: Background profile checks use a temporary copy so a failed check cannot overwrite saved sign-in cookies or the previous export. [#3076](https://github.com/jlcodes99/cockpit-tools/issues/3076)
- **Codex conversation replay**: Remove legacy generic message and custom tool IDs when sending history to the official Codex backend, preserving tool-call links and encrypted reasoning. [#1773](https://github.com/jlcodes99/cockpit-tools/issues/1773)
- **Codex provider catalogs**: Advertise standard Responses for third-party and mixed routes. Keep Responses Lite for models routed exclusively to a compatible official Codex backend. [#1868](https://github.com/jlcodes99/cockpit-tools/issues/1868)
- **Codex terminal tools**: Third-party models mapped to GPT‑5.6 Sol and other Code Mode-only slots receive the client's standard shell tool. Official-only routes retain their tool mode. [#1934](https://github.com/jlcodes99/cockpit-tools/issues/1934) [#2104](https://github.com/jlcodes99/cockpit-tools/issues/2104)
- **Codex desktop startup on Windows**: Default and additional instances launched by Cockpit Tools use the desktop client's own engine selection, even when an inherited `CODEX_CLI_PATH` points to an older CLI.
- **Codex provider gateway**: Preserve client-injected page context and task receipts without `call_id` when forwarding to third-party HTTP APIs, including continued conversations and WebSocket-to-HTTP forwarding. Third-party Responses providers use the instance gateway by default when launched from Cockpit. Real tool-call associations and attached images remain available. [#3078](https://github.com/jlcodes99/cockpit-tools/issues/3078) [#3069](https://github.com/jlcodes99/cockpit-tools/issues/3069) [#1787](https://github.com/jlcodes99/cockpit-tools/issues/1787)
- **Codex API Service timeouts**: Set the HTTP request body and WebSocket fragment reception timeouts in Timeout & Retry. The displayed limits match the gateway, and saving the dialog preserves the existing upstream connection timeout. [#3066](https://github.com/jlcodes99/cockpit-tools/issues/3066)
- **Claude CLI menu bar quota**: Select Claude CLI separately from Claude Desktop to show the current CLI account’s quota in the macOS menu bar. [#3041](https://github.com/jlcodes99/cockpit-tools/issues/3041)
- **Codex local API on macOS**: Desktop and CLI launches through Cockpit send loopback API requests directly when macOS system proxies are enabled. Existing proxy exceptions are preserved. [#2825](https://github.com/jlcodes99/cockpit-tools/issues/2825)
- **Codex workspace labels**: Team and Business accounts show their saved workspace name before the login email in the account overview. Accounts without a workspace name show their login email. [#2875](https://github.com/jlcodes99/cockpit-tools/issues/2875)
- **Codex API request log search**: The account filter also matches provider names and account display names. [#2290](https://github.com/jlcodes99/cockpit-tools/issues/2290)
- **Antigravity switching on macOS**: Switching accounts and profiles only manages Antigravity processes owned by the current system user. [#2912](https://github.com/jlcodes99/cockpit-tools/issues/2912)
- **Codex CLI account switching on macOS**: The daemon restart reminder also works for long instance paths when Codex uses a short control socket. [#2621](https://github.com/jlcodes99/cockpit-tools/issues/2621)
- **Codex API Service conversation recovery**: Preserve Companion Page context so conversations can continue on an eligible backup account when the original account is unavailable. [#3074](https://github.com/jlcodes99/cockpit-tools/pull/3074) [#3072](https://github.com/jlcodes99/cockpit-tools/issues/3072)
- **Codex API Service tool notifications**: Continue on an eligible backup account after a custom tool returns several consecutive results for the same call. Keep the original messages, images, and progress notifications in the saved history. [#3085](https://github.com/jlcodes99/cockpit-tools/pull/3085)
- **Qoder IDE compatibility**: Find current and legacy installations and use the selected profile consistently for import, switching, and launch. Initialize fresh Windows profiles before switching and report profile or launch failures separately. Renew device credentials, keep organizations separate, and show organization-managed quota without zero placeholders. If a quota refresh returns HTTP 401, renew the device credential and retry; prompt for reauthorization when the renewed credential is rejected. [#2374](https://github.com/jlcodes99/cockpit-tools/issues/2374)
- **Codex Responses Lite**: Keep deferred MCP tools discoverable by sending tool search to the client when execution is missing or set to server. [#3053](https://github.com/jlcodes99/cockpit-tools/pull/3053) [#3012](https://github.com/jlcodes99/cockpit-tools/issues/3012)
- **Codex API Service request headers**: Keep incoming proxy and CDN routing headers, including client IP headers, out of upstream requests. [#2836](https://github.com/jlcodes99/cockpit-tools/pull/2836)
- **Claude Desktop instance profiles**: Launch with the selected user data directory and detect cookie database locks in both supported profile layouts. [#3032](https://github.com/jlcodes99/cockpit-tools/pull/3032)
- **CodeBuddy CN quota details**: Show usable packages first and prioritize those expiring soonest. [#2691](https://github.com/jlcodes99/cockpit-tools/pull/2691)
- **ChatGPT desktop integration**: Restore native predictions, scoped API Service quota handling when attaching to an open client, and the Ultra reasoning option for eligible custom providers on current macOS and Windows builds. Preserve the native voice session ID, validate voice call targets, and anchor the usage status and DeepSeek balance to the current composer footer. [#3059](https://github.com/jlcodes99/cockpit-tools/issues/3059)
- **Codex API Service speed and quota**: The default and additional instances use the speed selected in API Service when they launch with the service. Native speed switching works with the current macOS and Windows clients. When desktop subscription quota runs out, the service can continue through an available account within the active Key's scope if the request can be retried safely. [#2720](https://github.com/jlcodes99/cockpit-tools/issues/2720)
- **Codex local sidebar after switching**: Keep verified local project pins, colors, icons, conversation order, and legacy conversation pins in the same instance. Preserve each account's cloud and remote sidebar state, and recover older account archives when Desktop recreates its own archive.
- **Codex instance switching**: Switch accounts and model providers for the selected instance without starting the client. Provider gateways start with the target instance, and disabling API Service restores the previous account's local project state. If project preparation is deferred, the switch or service action shows how to retry. [#1871](https://github.com/jlcodes99/cockpit-tools/issues/1871) [#1776](https://github.com/jlcodes99/cockpit-tools/issues/1776) [#2188](https://github.com/jlcodes99/cockpit-tools/issues/2188)
- **Codex API Service session IDs**: Apply session mapping only to official Codex accounts. Third-party providers keep their original session IDs, thread IDs, and prompt cache keys.
- **Codex API service key privacy**: Hiding the key in the account overview also removes its full value from the tooltip and accessibility description.
- **2FA vault recovery**: Move saved keys and query history to encrypted records in a local database. Preserve existing records on upgrade and restore saved keys from the latest available local backup when the old vault is empty or unreadable. Migration resumes after an interruption. Automatic backup rotation and changes to the retention period keep potential recovery sources until migration finishes and the recovery checkpoint is ready. Configuration backups export and restore completed lists in the existing version-1 format. If the active vault file is missing, the 2FA page can verify and restore the encrypted local checkpoint.
- **Saved APIKEY.FUN keys**: Automatically move existing saved keys into encrypted application storage so they remain available if WebView storage changes. Saves update a protected local backup in the background. If the vault file is missing, the page can verify and restore the backup. A separate plaintext JSON export uses the legacy key-list format.
- **Wakeup history**: Keep Antigravity and Codex wakeup history in a local database. History shows available records while older records restore in the background. Codex task views and execution results load independently of history. Saved task rules and available run state remain usable if the legacy task file becomes unreadable during migration.
- **Codex wakeup execution state**: Preserve each task's last run and result on upgrade. If the app exits after claiming a scheduled run, restarting does not send another request for the same scheduled occurrence. Disabling an active quota-reset wakeup stops its outstanding requests, and the same reset event is not sent again after restart. [#2539](https://github.com/jlcodes99/cockpit-tools/issues/2539) [#2347](https://github.com/jlcodes99/cockpit-tools/issues/2347)
- **Antigravity wakeup**: Keep task rules and last-run times on upgrade. The task page, auto-refresh and data export share local configuration, and restarting does not resend a claimed scheduled or quota-reset wakeup.
- **Antigravity wakeup verification**: Move each account's latest verification result and batch history to a local database. Available records appear while older records restore. Deleting a displayed batch takes effect during migration and keeps it deleted.
- **Account groups**: Move each platform's groups, member order and Codex quota refresh policies to a local database. Existing groups migrate on upgrade, and edits, imports and exports share the same data.
- **Antigravity account index**: Share the local account index and current-account reference between the desktop app and CLI. Upgrades preserve account IDs and order, retain the old file and keep deleted accounts deleted.
- **Codex account index**: Desktop and CLI share the local database for account summaries and the current account. Upgrades preserve account order, subscription dates, and the original index file.
- **Platform account indexes**: Claude, CodeBuddy, CodeBuddy CN, Cursor, GitHub Copilot, Grok, MiniMax Code, Qoder, WorkBuddy, ZCode and Zed preserve account summaries in local databases. Old indexes remain readable during background migration and are retained afterward.
- **Account identity recovery**: Kiro, Windsurf and TRAE preserve their account indexes and identity fields in local databases. Background recovery fills missing identities without replacing newer account edits or restoring deleted accounts.
- **Saved interface preferences**: Codex top tabs, quota display and import preferences, and privacy mode survive WebView storage changes. Configuration backups preserve the migrated preferences.
- **Runtime preferences**: Keep the selected Antigravity client, wakeup compatibility mode, account refresh intervals and overrides, proxy display, card time display, and last Claude CLI directory across upgrades.
- **Saved layouts**: Platform layout, sidebar mode, page sizes, remember-filter switches, custom layout icons and compact group appearance survive WebView storage changes. Configuration exports preserve these settings and restoring a platform layout updates the desktop layout immediately after saving.
- **Saved account filters**: Remembered filters, sort order and view options are stored with app data and restored in the background after upgrades. Clearing a saved filter prevents the old value from returning.
- **Saved account page preferences**: Upgrades preserve the selected account group, Codex and Claude layouts, collapsed setup notices, and instance sorting. Antigravity and Codex retain custom account sorting and order, and the Antigravity instance account picker follows the same sorting preference. Codex also remembers API service display preferences, the last wake-up model, the proxy import protocol, model provider order and the last CLI working directory.
- **Local display and game history**: Upgrades retain the floating card’s last platform and Breakout scores. Configuration backups use the app’s saved language.
- **Account startup cache**: Account lists can open from cached display data. Account editors and Codex launch preview show loading and retry controls while reading credentials from the local account store.
- **CLI account storage**: The shared account modules use the desktop app’s encryption format for account details. They can read older plaintext details and encrypt them when saving. The CLI migrates the Cursor and GitHub Copilot legacy indexes, can rebuild a missing Cursor index, and reports incomplete recovery while showing any available accounts.
- **Instance bindings**: Desktop and CLI share a local instance registry. Existing bindings and launch settings migrate in the background, and directory cleanup uses the current registry to protect active profiles.
- **Current accounts by platform**: Store each platform's current-account reference separately in a local database. Upgrades preserve existing references, and concurrent switches or stale-reference cleanup preserve newer selections. TRAE account pages, dashboard and automatic refresh use the same current-account lookup for each edition.
- **Codex reset-card journal**: Keep request IDs, pending redemptions, cooldowns and activity across upgrades and restarts in a local database. Existing rules remain editable during migration. When the journal is full, keep successful redemptions ahead of failed checks. [#3054](https://github.com/jlcodes99/cockpit-tools/pull/3054)
- **Check-in history**: Move WorkBuddy, MiniMax Code and TRAE China daily history to a local database while preserving existing records, daily merging and retention. Available records are shown while older records restore. WorkBuddy also imports readable history from early WebView versions.
- **Automatic check-in progress**: Keep each WorkBuddy, MiniMax Code and TRAE China account's scheduled time and completed check-in dates on upgrade. Editing the time window preserves completed check-ins, and TRAE reuses the existing device ID for manual and automatic check-ins.
- **Antigravity switch history**: Share a local history database between the desktop app and CLI. The desktop history shows available records as the background migration proceeds.
- **Antigravity floating quota card**: Show each available quota window separately, including weekly allowance when the account supplies it. [#2933](https://github.com/jlcodes99/cockpit-tools/issues/2933)
- **Codex session opening**: When multiple files share a session ID, open the current file identified by the selected instance's session index. [#2841](https://github.com/jlcodes99/cockpit-tools/issues/2841)
- **Codex relay switching**: Refresh the instance model picker from the new provider's configured catalog and keep existing active and archived sessions. [#2457](https://github.com/jlcodes99/cockpit-tools/issues/2457)
- **Codex provider image input**: Keep text requests on the selected model and send image requests to the configured vision model when the selected model lacks image support. [#1830](https://github.com/jlcodes99/cockpit-tools/issues/1830)
- **Codex API-mode conversations**: Preserve the API conversation list across client restarts and restore its local sidebar index when needed. [#1754](https://github.com/jlcodes99/cockpit-tools/issues/1754)

### Changed

- **Antigravity wakeup**: Use the current language server startup protocol automatically. Manual tests, scheduled tasks, and account verification no longer ask for an IDE version.
- **Codex API Service upstream failures**: After three consecutive upstream server failures, pause the affected account/model route for ten minutes. Count each failed dispatch once and reset its streak after a successful request. [#3061](https://github.com/jlcodes99/cockpit-tools/pull/3061)
- **Codex balance switch**: Turn off relay balances to hide them and stop automatic and manual balance checks. [#3070](https://github.com/jlcodes99/cockpit-tools/issues/3070)
- **Codex API Service images**: The image model settings show `gpt-image-2.6` as the default.

## [1.3.81] - 2026-11-09

### Fixed

- **Codex project visibility after switching**: Keep verified local projects in the same instance when switching accounts and opening ChatGPT manually. Restore project groups before optional conversation maintenance so large histories no longer prevent the groups from appearing. Match the official macOS and Windows clients when identifying the OAuth user and workspace for project ownership.
- **Codex subscription expiry**: Refresh OAuth subscription expiry hourly while Cockpit Tools is running, including before the previous expiry. Accounts use the expiry minute and second to stagger checks, with a fixed per-account slot when the expiry is unknown.
- **Codex reset-card automation**: Wait 30 minutes after each successful automatic redemption before using another card on the same account, including after restarting Cockpit Tools. [#3050](https://github.com/jlcodes99/cockpit-tools/issues/3050)
- **Codex history index repair**: Missing session files or ancestor history no longer block unrelated repairs across the selected instances. Keep affected data intact and report the affected IDs and missing sources in both preview and repair results.
- **Large Codex session logs**: Preview and repair history indexes without fixed log, record, or total read size limits. Scan session logs in chunks without loading their full contents into memory.
- **Codex credential sync**: Pick up newer credentials from the default official auth store even when process detection reports the desktop UI profile path. [#3052](https://github.com/jlcodes99/cockpit-tools/pull/3052)
- **Codex API Service port recovery**: Keep the current port and try to free it, or switch to a random available port from the error dialog. If cleanup fails, choose another port directly from the same dialog.

## [1.3.80] - 2026-11-07

### Added

- **GPT-6.1 Terra**: Complete support across default and multi-instance model lists, API routing, wakeup presets, model tests, image-input defaults and model names. Preserve custom model lists and expose Ultra reasoning in benchmark tests.
- **Codex API image generation**: Add native OAuth Images routing for GPT Image 2.6 Sunburst and Flare, with independent image credentials. New API services default to GPT Image 2.6. Configure image models and sources directly from Models & Capabilities, including the 2.6 Flare and Sunburst presets. Forward complexity, SVG/GIF output and markup edits through the standalone Images API, translating JSON and multipart edit inputs into native Codex image references. Standalone OAuth image requests remain available when their unrelated text model is excluded. Omit ineffective geometry parameters on standalone Codex OAuth requests; API-key and Responses sizing stays unchanged.
- **Codex Chat providers**: Bridge client tool discovery and support remote context compaction with reusable summaries.
- **Codex reset-card automation**: Show automatic-use status in the reset-count entry and edit account rules directly from credit details or set shared defaults, with an option to save the rule to every account and replace existing custom or disabled settings. Default to one hour before expiry and 5% weekly remaining quota without changing saved rules. Keep disabled settings visible with a live trigger preview; automatically use a card before expiry or when weekly remaining quota reaches the configured threshold, with activity records and duplicate-redemption protection while the app is running.
- **Codex card sorting** Drag account cards to save a custom order while preserving accounts outside the current filter or page. Include the order and its enabled state in backups and restore them by account identity. [#3037](https://github.com/jlcodes99/cockpit-tools/pull/3037) · [@zhbCloud](https://github.com/zhbCloud)
- **2FA management and migration** Separate query and code panels, search by account or type, and select or batch-delete filtered records. Export selected or all saved accounts as locally generated migration QR codes, with paginated previews and SVG downloads; support SHA1, six-digit, 30-second TOTP credentials. JSON backups continue to include all saved records. [#3037](https://github.com/jlcodes99/cockpit-tools/pull/3037) · [@zhbCloud](https://github.com/zhbCloud)
- **Model provider key controls** Show or hide an existing API Key while editing and copy the full current value with one click. Keys remain hidden when reopening the editor or switching keys.

### Fixed

- **Codex API startup**: Preserve completed onboarding and local projects when starting API Service or API Key profiles without OAuth through Cockpit on macOS and Windows, including projectless profiles. Keep local projects and conversation membership across account switches within the same instance, including distinct projects that share directories. Keep genuine first-run onboarding and restore account-specific state when returning to OAuth.
- **Codex history order**: Full history repair preserves recent activity order when rebuilding the local conversation list and corrects entries that earlier repairs sorted by last update time.
- **Codex API quota cooldowns**: Clear stale quota cooldowns after a refresh confirms usable allowance, while keeping newer limits and non-quota cooldowns. [#3030](https://github.com/jlcodes99/cockpit-tools/pull/3030) · [@thinker1008-commits](https://github.com/thinker1008-commits)
- **Codex Windows gateway ports**: Reassign an instance provider gateway port when Windows denies binding the saved port, while keeping the existing gateway key. [#3040](https://github.com/jlcodes99/cockpit-tools/pull/3040) · [@thekfjie](https://github.com/thekfjie)
- **Codex Windows project groups**: Preserve verified local projects and groups after Desktop account switches, keeping the target account’s order and isolating cloud projects and remote threads. Fix flushing the history index backup. [#3039](https://github.com/jlcodes99/cockpit-tools/pull/3039) · [@thekfjie](https://github.com/thekfjie)
- **Codex reset results**: Report the server’s redemption outcome so an unapplied reset no longer appears successful. Retry an unconfirmed outcome with the same request ID. [#3024](https://github.com/jlcodes99/cockpit-tools/issues/3024)
- **Codex model image input**: Preserve the routed image input capability when saving a custom catalog, taking over a profile, or rebuilding a managed catalog, honoring each model’s settings. [#3035](https://github.com/jlcodes99/cockpit-tools/issues/3035)
- **Codex API routing**: Skip accounts that enter cooldown while a request waits for a concurrency slot, release their slots and use eligible backups without restarting the wait budget. Preserve continuation ownership and return a retryable error when no account is available.
- **Codex API capacity recovery**: Keep safely retryable requests waiting through temporary account cooldowns or concurrency limits, and check for available backup accounts again. Keep the client WebSocket alive while waiting so the original conversation can resume without another message.
- **Codex API compatibility**: Preserve output budgets, normalize invalid item-ID characters, clean output-only metadata on WebSocket replay and restore the caller’s original instructions in responses. HTTP continuations stop repeating a previous forced tool choice when the current request omits it. Unsupported forced hosted images on native Lite routes now return an actionable error while retaining the selected model and protocol. Reduce copying of long histories and streamed tool arguments, and keep image-input support separate from Codex-only original-detail metadata.
- **Codex account switching**: Preserve project registrations and recovery backups when global state is empty or malformed. Speed settings still save normally without rebuilding the damaged state.
- **Codex subscription refresh**: Allow manual subscription-term refresh before expiry in account cards, tables, compact views, and launch previews.
- **Platform layout**: Keep bulk toggles on one line and align the relay row with platform columns; the header checkbox continues to enable or disable all platforms. Show the saved selection count when it exceeds the current layout limit.

## [1.3.79] - 2026-11-05

### Added

- **Platform enable controls** Stop automatic refresh, token renewal, wakeups and check-ins for unused platforms while retaining manual actions. [#2402](https://github.com/jlcodes99/cockpit-tools/pull/2402) · [@qxo](https://github.com/qxo)
- **Reduced motion** Reduce decorative animation, shadows and filters while retaining loading feedback and account status. [#2964](https://github.com/jlcodes99/cockpit-tools/pull/2964) · [@lcpdeb](https://github.com/lcpdeb)
- **Codex model catalog** Refresh upstream model metadata with a validated cache and existing local settings so new catalog models become available. [#2669](https://github.com/jlcodes99/cockpit-tools/pull/2669) · [@jiabaoliu101](https://github.com/jiabaoliu101)
- **TRAE China check-in** Add check-in status, manual claims, scheduled check-ins and logs for China and SOLO China accounts. [#2729](https://github.com/jlcodes99/cockpit-tools/pull/2729) · [@eye-gu](https://github.com/eye-gu)
- **Account timestamps** Distinguish successful credential switches from quota refresh, allow a preferred timestamp display on account cards, and leave unknown historical times unset. [#2403](https://github.com/jlcodes99/cockpit-tools/pull/2403) · [@qxo](https://github.com/qxo)
- **Codex native next-step predictions** Support Vite and newer Rspack clients and enable native predictions for local API connections. Accept suggestions into the draft with Tab using the current model and provider, with additional API usage. [#2938](https://github.com/jlcodes99/cockpit-tools/pull/2938) · [@HTExplicit](https://github.com/HTExplicit)
- **MiniMax Code** Add OAuth, local import, first-time account switching and independent instances. Display official names, plans and credit balances, distinguish zero credit from query failures, and keep card controls contained. Support manual and scheduled check-in with execution history and idempotent rewards; retain healthy tokens during quota refresh and isolate instance start/stop operations. [#2919](https://github.com/jlcodes99/cockpit-tools/pull/2919) · [@SkyblueeeLabs](https://github.com/SkyblueeeLabs)
- **Codex local project recovery** Retain built-in recovery and add a standalone Windows audit, repair and rollback script. [#2955](https://github.com/jlcodes99/cockpit-tools/pull/2955) · [@harryzhou0106-svg](https://github.com/harryzhou0106-svg)
- **Codex Windows sandbox recovery** Provide an on-demand diagnostic and permission recovery tool with backup and rollback. [#2982](https://github.com/jlcodes99/cockpit-tools/pull/2982) · [@ws-cczj](https://github.com/ws-cczj)
- **PR builds** Share frontend artifacts and reuse compilation caches with a CI profile that verifies platform executables. [#1771](https://github.com/jlcodes99/cockpit-tools/pull/1771) · [@khanra17](https://github.com/khanra17)
- **Release builds** Share build inputs, reuse native macOS artifacts for Universal packages, and support validation runs that produce artifacts without publishing a release. [#1774](https://github.com/jlcodes99/cockpit-tools/pull/1774) · [@khanra17](https://github.com/khanra17)
- **WorkBuddy credit details**: Open an account’s credit overview and browse valid and expired grants, including remaining credits and expiration times. The compact account summary highlights the balance. The dialog keeps loaded details visible while switching tabs or fetching more records, shows the five latest usage records, and links to the full history.
- **Codex API capacity recovery**: Optionally keep retrying safely replayable requests while an upstream model is at capacity. Account statistics show capacity rejections per upstream attempt, including those recovered by retrying or switching accounts.
- **Antigravity desktop switching**: Switching the desktop client with system credentials also updates an initialized native `agy` CLI session.

### Changed

- **Codex API account failover**: Confirmed quota exhaustion excludes the account even when cooldowns are disabled. Replay-safe requests can switch to an eligible backup beyond the retry-account limit, and session affinity keeps backup accounts available.
- **OpenAI usage settings**: Configure an optional admin key separately from the model API key in accounts and model providers. Usage cards identify organization statistics, offer setup and retry actions, and no longer report missing permissions before a query key is configured. Query failures do not affect model access. Missing cost records are distinguished from reported zero charges, and fractional-cent charges remain visible.
- **Model provider deletion**: Deleting Codex model providers also removes their linked API Key accounts, including accounts with invalid or missing credentials, across individual, batch and test-result deletion actions.
- **Codex quota reset**: Shorten the success message to “Quota reset”, without specifying a quota window.
- **API Key proxies**: API Service requests now use each API Key account's proxy settings, including independent proxies, inherited unified proxies and explicit direct connections. Desktop clients and API requests share the same account proxy entry.

### Fixed

- **Cockpit Gateway**: Shared API services report whether their WebSocket listener is enabled. HTTP/SSE and WebSocket Responses measure first response after the gateway processes the request body and skip keepalives and rate-limit notices.
- **WorkBuddy credit refresh**: Restore credit queries and show the official plan base, plan bonus, platform reward and purchased credit categories. Refresh personal accounts imported with an empty enterprise ID and update display names from the matching profile.
- **Antigravity IDE 2.6+ switching**: Switch the shared App, IDE and initialized `agy` sign-in. With launch enabled, restart the running peer client and refresh the verified macOS App Hub session.
- **Antigravity IDE login**: Import the current login from macOS Keychain in shared mode and refresh stale account status when switching independent IDE profiles.
- **Cursor X Subscription**: Display the official weekly allowance reset separately from the billing cycle.
- **Claude Desktop on Windows**: Locate the Microsoft Store app’s active profile so account switching writes to the data it reads.
- **Codex gateway compatibility**: Keep hosted tools on standard Responses requests and preserve namespaces on Lite. Record reasoning changes in request logs, reselect an eligible account before dispatch on local quota rejection, and keep serving through transient usage-log write interruptions. Show the local and LAN endpoints separately.
- **Antigravity accounts**: Save the selected IDE account after writing client credentials. Keep detected Google Cloud project and terms-of-service metadata even when quota retrieval fails, and save a replacement refresh token when Google returns one.
- **Codex API Service**: Accounts can join through the local gateway when their official ChatGPT authorization is no longer valid.
- **Codex account switching**: Automatically stop lingering app-server processes after a normal shutdown times out, then continue switching and restarting without requiring a manual retry.
- **Proxy status**: Once the engine is ready, subscription cards no longer show outdated missing-engine, version-mismatch or installation-busy warnings. Genuine connection, configuration and subscription errors remain visible.

## [1.3.78] - 2026-11-01

### Changed

- **Official client compatibility**: Align account login, switching and quota displays with current Claude, Kiro, Cursor, Qoder, ZCode, WorkBuddy, Devin and TRAE clients. Support Devin ACU/USD usage and TRAE credit billing, including unlimited credit allowances.
- **Codex proxy subscriptions**: Use Mihomo 1.19.33 to run Clash/Mihomo configurations natively, including local and encrypted providers, transformations, download proxies, DNS and subscription rules. Support local resource folders and authenticated HTTP(S) subscriptions and redirects. Preserve group selections and the last usable configuration when refresh fails; unrelated rule-provider download failures no longer block individual nodes or groups.
- **Codex speed controls**: Automatically enable native speed controls for API Key and API Service access without a separate switch. Preserve supported Ultrafast options and keep the existing model source when model management is disabled.

### Added

- **Codex device restrictions**: Show explicit official device-limit errors by operation, pause affected retries, and provide local records, manual retry controls and official help links. Clearing local records does not release server-side device slots.
- **Kiro enterprise credentials**: Import and refresh existing Microsoft External IdP credentials through their matching authentication service.
- **APIKEY.FUN 11.11 offer**: Show a seasonal promotion header, navigation badge and activity links during November 1–11, then restore the regular content automatically.

### Fixed

- **Kiro JSON imports**: Read nested KiroAccountManager credentials and refresh-token-only exports, preserve authentication types and regions, and refresh login state and quotas in the background. Save new credentials before querying quotas and prevent stale refreshes from overwriting newer credentials or restoring deleted accounts.
- **Claude subscriptions and switching**: Recognize the active organization's actual subscription label, including Free, support newer desktop login cookies, and restore identity and OAuth caches together. Clear stale login state and recover interrupted profile writes on the next switch.
- **Cursor switching**: Replace credentials together, clear old refresh tokens and account caches, and retain the original session if a write fails.
- **Qoder quotas and switching**: Separate personal and enterprise quotas, save credentials and both caches together, and avoid blocking the interface during credential access. A 1% usage rate is no longer interpreted as 100%.
- **WorkBuddy quotas**: Read paid/free resource packages completely and use daily balances for daily allowances. Incomplete refresh results no longer replace cached balances.
- **Kiro quota errors**: Use the current quota service and stop treating unsupported features or rate limits as account suspensions.
- **ZCode login**: Use the official web redirect bridge and shared desktop callback for BigModel and Z.ai, while retaining compatibility with the older Z.ai callback.
- **Quota labels**: Respect Devin's actual billing mode and daily/weekly visibility settings, and stop labeling usage-based Copilot quotas as premium request counts.
- **Codex authorization notices**: Remove the sign-in-needed badge inferred from login-page observations and its manual clearing controls. Historical observations no longer affect account display; actual credential failures still show authorization errors.

## [1.3.77] - 2026-10-31

### Added

- **Cockpit Gateway**: Connect to LAN-shared services by address and API Key, with dedicated account styling and the host's models, reasoning levels and image capabilities. View your key's budget, usage trends and request history without exposing upstream accounts.
- **Key budgets**: Set USD-denominated usage budgets based on server-configured prices, with lifetime, daily, weekly or monthly limits, plus daily spending, image-request and concurrency caps.
- **Request logs**: Filter API Service logs by session, open matching records from the Codex usage dialog, and distinguish image generation from editing requests.

### Changed

- **Local data performance**: Improve account loading, log queries and Codex usage statistics with large histories; process historical data automatically in the background.
- **OpenAI usage cards**: Keep cards and tables compact by moving the statistics scope note to usage details.

### Fixed

- **Codex reasoning levels**: Restore missing Ultra options for supported models in newer clients' API mode while preserving user settings. Requires the native Fast control to be enabled.
- **API Service conversations**: Fix continuation failures with existing history or response references after changing API Keys; permissions and usage remain tied to the current key.
- **Release notes**: Display locally saved and bundled update notes without depending on GitHub API availability.

## [1.3.76] - 2026-10-30

### Added

- **Anthropic access**: Codex model providers and API Service support Anthropic Messages, with configurable authentication, model discovery or manual catalogs, and Claude conversations. Streaming, tools, web search and context compaction are supported; APIKEY.FUN Anthropic accounts can display balance and usage. Actual capabilities depend on the upstream service.
- **OpenAI official API usage**: Use the existing API Key to query spend, requests and tokens reported in UTC. An admin-key setup guide is available when usage-read permission is missing. Official spend is not displayed as remaining credit.
- **Codex project and chat repair**: Quick repair restores current local projects and chat assignments; full repair also supports historical snapshots and chat-index recovery. Cloud projects, credentials and chat contents are preserved, with local backups and interrupted-write recovery. Thanks @harryzhou0106-svg for the recovery reference ([#2955](https://github.com/jlcodes99/cockpit-tools/pull/2955)).
- **My skins**: Save, switch, rename, replace and delete local background images, with independent settings per skin. Restoring defaults keeps saved skins.
- **Request diagnostics**: Inspect request, history, tool and instruction sizes and account capacity recovery without recording request bodies, making large-request failures easier to investigate.
- **macOS release signing**: Apple Silicon, Intel and Universal releases support Developer ID signing and Apple notarization. Signed releases can be installed normally without manually removing quarantine attributes.

### Changed

- **API Service**: Use the Rust engine exclusively. Existing engine selections migrate while accounts, keys, ports and conversation history are preserved. Instance gateways and provider tests also use Rust, and installers no longer depend on the Go sidecar.
- **API protocol compatibility**: Improve Responses, HTTP/SSE and WebSocket conversations with connection recovery, continuations and steering, plus better handling of tools, compressed responses, legacy requests and usage accounting. Requests with output or evidence of tool execution are not automatically replayed.
- **Account and provider management**: Account overview and model providers share a complete editor for provider defaults and per-key models, while retaining account bindings and model synchronization settings. Existing providers remain available during background reconciliation, and failed saves can be retried in the dialog.
- **Account usage displays**: Official OpenAI API accounts show today's spend, requests and tokens, with a separate badge and filter based on the official endpoint. Other providers retain balance and quota displays. Details continue to show available usage, subscription and model statistics; a failed quota query without cached data shows an error.
- **Account cards**: APIKEY.FUN cards use a gold brand name and key background, and Codex subscription labels align to the right.
- **Release notes**: Read current GitHub Release notes when opening release history or the update dialog, so remote edits and removals appear on the next fetch. Failed loads can be retried in the dialog.
- **Project homepage**: Update the APIKEY.FUN sponsor link to apikey.fan while retaining the sponsor name and referral parameter.

### Fixed

- **Codex speed controls**: Restore the native Fast control in the model menu for newer ChatGPT/Codex clients. Speed controls remain available independently when quota UI compatibility is unsupported.
- **API Service continuations and account switching**: Recover verified complete history after incomplete responses, reconnects, service restarts or failed retries. When the original account runs out of quota, switch to an available account when safe. Invalid continuation references and identifiable GPT reasoning ciphertext rejections can be safely recovered and retried before output; instructions, readable summaries and paired tool results are preserved to avoid duplicate execution.
- **API Service quota and capacity recovery**: When the original account's reset time is known, recheck it within the configured wait budget. On capacity errors, try an available account first and use bounded same-account retries when no alternate is available. Return an appropriate error when the budget is exceeded or a retry is unsafe, rather than misreporting an invalid account binding. Based on [#2962](https://github.com/jlcodes99/cockpit-tools/pull/2962).
- **API Service connection recovery**: Detect HTTP/2 TLS stream failures and retire the affected connection. Repeated failures on the same route temporarily use HTTP/1.1 before restoring automatic protocol negotiation. Proxy settings and emitted tool calls are preserved, without automatically replaying executed actions.
- **API Service continuation compatibility**: Recognize legacy `session_id`, valid desktop and terminal host tool results, and omitted empty tool arguments in verified history, reducing false rejections during continuations and account switching while preserving caller and account isolation.
- **Codex models**: Official DeepSeek accounts use native Responses and retain reasoning levels; later DeepSeek models from third-party providers are recognized. GPT-6.1 Terra gains the Ultra reasoning option. Provider model synchronization can recover model lists taken over by the managed speed catalog while preserving user catalogs and model context settings.
- **Codex statistics and launch**: Include missing Token usage from continuation and branch sessions, and base dashboard recommendations on quota windows actually present. If instance settings change after opening the launch preview, start and restart use the current settings without overwriting a stale draft.
- **Background refresh and editing**: Keep provider cards and scroll position stable during refresh. Unsaved API Service routing, pricing, timeout, model, key, port, proxy, group selection and OAuth binding edits survive background updates; save failures appear in the active dialog.
- **Antigravity quotas and wakeup**: Show all available quota windows in floating cards and correct date hit-testing and tooltip positions in usage trends. Align automatic wakeup model lists and request parameters with the official client, covering Gemini 3.8 Flash, Gemini 4 Argon and Claude 5.5 effort tiers.


## [1.3.75] - 2026-10-27

### Added

- Add GPT-6.1 Terra to API Service models and cost estimates, including standard, Fast, Flex and long-context pricing.
- Add app background customization with four gradient presets, local image selection, a preview, intensity, blur and image positioning. The Custom tile shows a plus sign for choosing an image when none is saved. Changes take effect immediately and save automatically on this device, with a single Restore default action; account cards and controls keep their appearance.
- Apply Codex account-card skins based on the actual API endpoint, including APIKEY.FUN, ai.ahzm.top and yunmoor.com, while preserving account content and actions.
- Show the next Codex reset-credit expiry in its original position on account cards and the dashboard using the quota time style, highlighting approaching expiry; persist details, stagger refreshes around six hours with bounded concurrency, and update the shared cache immediately when details are opened. Thanks @iamvicliu ([#2724](https://github.com/jlcodes99/cockpit-tools/pull/2724)).
- Add Antigravity Gemini 4 Argon, Gemini 3.8 Flash, and Claude 5.5 model groups while preserving older models, effort distinctions, and custom group settings; default automatic rotation checks only model groups actually reported by the current account. Thanks @Chain813 ([#2915](https://github.com/jlcodes99/cockpit-tools/pull/2915)).

### Fixed

- Restore Ultrafast for supported Sol 6.1 and Astra models when local API Key profiles use the client's default model list, including Windows. Preserve the model list and custom catalogs, with selection and requests using the native speed flow.
- Align New API account-card quota bars with their remaining-quota labels, so the bar and available/total values use the same basis. Thanks @specetator ([#2923](https://github.com/jlcodes99/cockpit-tools/pull/2923)).
- Prevent canceling one API request from restarting the shared Sidecar and interrupting other requests when cancellation is mistaken for a timeout. Thanks @limaomei-pixel ([#2909](https://github.com/jlcodes99/cockpit-tools/pull/2909)).
- Restore flattened collaboration-tool calls to their declared namespace and name, preventing unsupported-call errors during agent coordination. Thanks @jamie950315 ([#2901](https://github.com/jlcodes99/cockpit-tools/pull/2901)).
- Prevent third-party models in the shared client catalog from being routed to ChatGPT accounts that do not support them, while retaining official Reserve model access. Thanks @jamie950315 ([#2902](https://github.com/jlcodes99/cockpit-tools/pull/2902)).
- Keep Gemini invalid-argument stream errors scoped to the affected request instead of incorrectly cooling down accounts; retain the upstream error for the caller. Thanks @jamie950315 ([#2904](https://github.com/jlcodes99/cockpit-tools/pull/2904)).
- Send Kiro enterprise device-authorization and token-refresh requests in the JSON format expected by AWS IAM Identity Center. Thanks @peisencn ([#2799](https://github.com/jlcodes99/cockpit-tools/pull/2799)).
- Preserve Claude Desktop Gateway privacy, permission, network, and model preferences when switching accounts, retaining the working configuration if a write fails; switch in the background without waiting for the old gateway’s in-flight request to finish. Thanks @fflow2023 ([#2907](https://github.com/jlcodes99/cockpit-tools/pull/2907)).
- Use background-detected version metadata for Antigravity quota requests when legacy installation metadata is unavailable, retaining the minimum protocol version. Thanks @moyuan10086 ([#2900](https://github.com/jlcodes99/cockpit-tools/pull/2900)).
- Keep data-management settings mounted after their first visit to reduce repeated backup scans, without loading them when other settings tabs are opened. Thanks @xhrxgr ([#2740](https://github.com/jlcodes99/cockpit-tools/pull/2740)).
- Use the official client's localized Ultrafast description in injected speed menus instead of overriding it with English text; preserve speed-tier selection and request parameters.
- Stop the development app and frontend server together when cancelling a local development run, preventing leftover windows and terminal logs while preserving unrelated app instances.
- Avoid false Codex launch failures when Windows process queries are temporarily unavailable. Confirm the process returned by the launcher, preserve history when a session check cannot begin safely, and show an unconfirmed launch with read-only status checks instead of prompting duplicate launches; a detected running instance updates the dialog to success.
- Unify missing Codex launch-path recovery across account switching, API Service, instances, CLI and native menu actions. Show the path dialog above other dialogs, support app selection, running-app detection and launch-on-switch settings, and resume the original operation after saving without duplicate launches on cancellation or failure.

### Changed

- Allow Repair chat index while Codex clients and CLI sessions are running. Back up and reset invalid indexes without changing chat records, detect concurrent changes before committing, and prompt a client restart afterward.
- Clear all published announcements so old notices and automatic announcement popups disappear after a successful client refresh.

### Acknowledgments

- Thanks @qxo for the log-content and regular-expression filtering contribution ([#2397](https://github.com/jlcodes99/cockpit-tools/pull/2397)). The existing background-worker implementation is retained, including filtering timeouts and cancellation.

## [1.3.74] - 2026-10-24

### Fixed

- Adapt to newer Codex clients, restoring native speed controls and quota notices for API services without OAuth and mixed OAuth/API profiles while preserving send restrictions for official, remote and image modes.
- Recognize compressed Codex chat heads in session lists and restore them safely; export and synchronize standalone compressed chats without changing the source history.
- Align Astra’s native question-dialog and clock tool capabilities and preserve the current Astra/Sol automatic review requirement without resetting saved model, reasoning or context preferences.
- Keep injected model, speed, quota and chat metrics attached to the focused conversation when multiple composers or model menus are open; new chats no longer reuse another chat’s identity or cached selection.
- Preserve concurrent chat history during restore and import, append chat index entries without replacing newer records, and allow safe index-repair retries. Respect the official client’s refusal to delete history still referenced by a branch and retain recovery backups when deletion is not confirmed.
- Keep selection counts and batch action states consistent during rapid Codex session selection; reserve count width and remove fading transitions from the selection toolbar.
- Fix some existing conversations, tool history and newer message types being rejected by local history checks in the Rust and Go API services. Preserve tool-call compatibility, account permissions, duplicate-execution protection and original upstream errors.
- Fix CLI Launch in Codex launch previews reopening the same preview or being hidden behind it; continue to the working-directory and terminal dialog with the confirmed settings, and keep failures visible in the preview.
- Preserve existing macOS Keychain access permissions when switching Antigravity accounts, avoiding repeated password prompts caused by resetting the credential's access policy.
- API Service Rust engine connection failures now identify the attempted proxy and distinguish timeouts, unavailable local proxies and confirmed proxy authentication failures, instead of masking them as upstream authorization failures. Account and upstream rejections retain their original errors.
- Recover Codex usage dialogs from temporary local read failures with bounded retries and resume queries after Cockpit reconnects, preserving verified data and pagination. Reduce repeated work in usage statistics queries.
- Prioritize the configured Codex client path on Windows, including official MSIX installations. Resolve package identity from the selected executable instead of letting an invalid StartApps AppUserModelId block launch. Discover alternative registered clients only after a confirmed pre-launch failure, and avoid duplicate launches when the result is uncertain.
- Accept Antigravity account files with a UTF-8 BOM after OAuth authorization without rolling back newer account notes. Validate encrypted backups before recovery, retain valid backups if recovery fails or is interrupted, preserve concurrent saves, and report missing encryption keys without replacing them.
- Keep Antigravity desktop account switches consistent when the client falls back from the system credential store to its local token file. Preserve `id_token` in both stores and report fallback synchronization failures instead of claiming success.
- Keep Codex account cards' request counts, token usage and costs visible while quota reset estimates update. Refresh statistics in the background without clearing unrelated accounts or windows, and clear expired-window counters when their quota resets.

### Added

- Add a dedicated Repair chat index entry to session management and the launch preview for editing and branching issues. It checks selected conversations and their ancestor history, backs up and resets out-of-bounds paginated indexes only when the original records are complete and the target client is stopped, and preserves chat records, accounts and provider settings.
- Add a default-on Session ID mapping switch in API Service routing options and member settings. Turn it off to forward the original client Session-Id and Thread-Id values. Both directions show a confirmation explaining identifier isolation and possible cache reuse trade-offs, without persistent inline text; changes take effect after saving.

### Changed

- Align Antigravity quota queries with official client v2.25.0 to include `Gemini 4 Argon (Weekly)` alongside `Claude (5h)`, `Claude (Weekly)`, `Gemini (5h)`, and `Gemini (Weekly)`, and display Antigravity account quotas as single-column per-window progress rows matching Codex.
- Align Antigravity incremental authorization with Antigravity-Manager v4.9.8 while retaining voice transcription permission. Use native OAuth request headers, refresh credentials with 15 minutes or less remaining, and retry `invalid_grant` once after a short delay before reporting failure. OAuth callbacks support IPv4 and IPv6 loopback addresses.

## [1.3.73] - 2026-10-22

### Changed

- Remove the Rust API Service engine's five-minute text request limit, 32 MiB full-response limit, 8 MiB accumulated output limit, and Chat conversion limits of 32 MiB and 4,096 items. Change the Codex stream event limit from 8 MiB to a 50 MiB per-line limit.
- Increase image API response limits from 32 MiB to 96 MiB and change the 64 MiB image upload limit from a combined request limit to a per-file limit. Keep the independent image API's five-minute total timeout.
- Remove the 30-second wait limit for the first client WebSocket message, change Chat provider stream limits from 8 MiB to 4 MiB per line, and cap the account concurrency wait queue at 100 requests.
- Restore optional OAuth quota reserves for API Service bindings, including 5-hour and weekly thresholds, safety margins, protection status and admission checks in both gateway engines. Quota reservation is unchecked by default for new bindings. Existing bindings keep their saved choice; enable protection again if an earlier version removed its settings.
- API Service clients use the same current-chat average output speed and input-token-weighted cache hit rate in the footer and overview, retaining the measurements after generation stops. Request records distinguish requested and returned speed tiers.
- Open and refresh recent API request records faster, with indexed summaries for new requests and immediate dialog updates. Existing request history is retained without a bulk rebuild.

### Fixed

- Activate quota compatibility in the current Codex API Service page on Windows and macOS without reloading the window or waiting for a later page load. Remove incorrect send blocking caused by exhausted subscription quota, hide the corresponding notice, and restore the local quota cache when enhancements stop.
- Show output speed and cache hit rates in the footer and overview with exactly one decimal place, discarding remaining digits without rounding; 99.99% displays as 99.9%.
- Reduce repeated account refreshes and statistics work after Codex switches, retaining confirmed counters during background refresh. Limit launch-time session checks and report timeouts or recovery failures inside the launch dialog.
- Keep verified request records visible during background refresh failures and when switching dialog tabs. Distinguish empty results, unlinked chats and unavailable services, and reject replies from previous chats or service bindings.
- Preserve verified current-chat average speed and cache measurements across brief database read failures, expire caches when their verification lapses, and clear measurements when the service binding or chat changes.

## [1.3.72] - 2026-10-21

### Added

- **Official-first API Service routing**: Prefer linked official ChatGPT access, then recover through the same account's local OAuth route or another permitted account after a safe, recoverable failure. Preserve explicit local-only choices, conversation and tool history, account permissions and quota limits. Official access uses default speed; local fallback retains the requested speed. Request details show the actual route and recovery results.
- **Account tests**: Rename Pelican test and add candy reasoning, distinct public benchmark cases, and fixed-answer mathematics, code tracing, long-context ledger and dependency-planning tasks. Show descriptive task names, expanded references and per-field results, distinguishing format compliance from final-answer correctness. Retired prompts and their original graders remain available in history. Plain-text replies can be compared alongside HTML; incomplete requests are not scored, and local results are separate from official leaderboards.
- **API Service usage overview**: A compact, readable dialog shows the selected model family’s GPT account quotas, DeepSeek balance or Grok quota alongside current-chat metrics and service statistics. Switch between current-chat and service-wide request records and load more without losing the scroll position. Account names, known subscription labels, requested and upstream models, authorization routes, token usage and performance follow API Service conventions. GPT API Key account counts load independently of request statistics and follow the current service/key account scope, retaining confirmed counts across chat changes and disconnections. The 660px dialog keeps request fields compact with internal horizontal scrolling when needed. Balance rows align provider, contributing account count and amount; dialog height adapts to overview content across both tabs, capped at 700px and 85% of the viewport, metric units are smaller, repeated overview models are collapsed, and clicking outside closes the dialog. Unlinked or unmeasured data stays unknown; incomplete historical statistics are marked as verified subsets.
- Keep Reauthorize available in the Codex launch preview, allowing credentials to be replaced for the existing account before an authorization failure.

### Changed

- Show API Service quota, speed and cache in one status strip with a light surface and a single purple accent dot; use blue for speed and account-overview colors for displayed quota percentages: green at ≥80%, yellow at ≥40%, orange at ≥10%, red below 10%, and “—” for missing data. Click to view details and refresh. Client output speed uses the same post-first-response timing as API Service, weighted over the current chat’s recent valid requests; unmatched chats or missing timing show “—”.
- Hide the ChatGPT subscription usage banner in API Service clients while preserving native notices and actual limits for ordinary accounts.

### Removed

- Remove automatic official-authorization prompts on API Service startup, page entry and ordinary account additions. Manual authorization remains in member management; batch additions continue for healthy accounts and report individual failures without changing saved access choices.
- Remove OAuth quota reserves, thresholds and safety margins from both API Service engines. Existing reserve settings no longer affect routing; actual quota exhaustion, key scopes and account concurrency still apply.

### Fixed

- Correct Windows update-package installer identification so automatic updates can select the appropriate installer format.
- Restore native dictation controls and transcription in Codex clients bound to API Service, following the client’s native capabilities and settings instead of overriding dictation. General audio APIs and realtime voice remain available.
- Recover Rust and Go API requests when quota errors arrive after stream handshakes, including accounts without official authorization. Cool down exhausted access before trying a safe fallback, respect upstream reset times and retain conversation and tool safety checks. Requests with delivered output or uncertain execution are not replayed; unsent candidates create no failure records and consume no upstream retry attempts.
- Fix the send button remaining disabled for independent API conversations when the linked ChatGPT quota is exhausted in mixed mode. Preserve unsaved drafts, rich content, active conversations and actual quota limits.
- Keep Cockpit-managed Codex realtime voice connections on the current API Service port after reconnection, while preserving custom voice endpoints.

## [1.3.71] - 2026-10-20

### Added

- **Official third-party ChatGPT access for API Service**: Link access to an existing Codex account and choose official access or the local gateway while retaining account details and quota displays. Includes access management, automatic renewal and reminder opt-out. Removing a service member retains access; Pelican and wakeups prefer linked official access. Official model and tool restrictions apply; image generation is unavailable.
- **Automatic Codex quota sync**: Active local OAuth accounts refresh quota every 5–30 seconds without API Service, respecting disabled accounts, plan filters and group settings.
- **OAuth quota protection**: Apply safety margins, near-reserve concurrency limits and quota confirmation before and after requests, with quota freshness and protection status visible.
- **Automatic capability fallback in API Service**: Find a compatible account within the current key’s authorized scope when needed, switching only after definite pre-execution rejection with safely replayable history.
- **Codex speed**: Restore Standard, Fast and Ultrafast, preserving defaults and saving user selections. Ultrafast cost estimates use 6× Standard rates.
- **Codex desktop enhancements, enabled by default**: Pure API-key sessions can use the native speed menu and microphone recording, cancel and retry controls without ChatGPT OAuth. Speed tiers follow model support; dictation uses the current instance’s transcription API and inserts text into the draft unless you explicitly choose to send. Native controls load automatically on a clean startup; startup loading, menu interaction and temporary busy states defer loading and are retried within the safe startup window, preserving windows already in use and unsent drafts. Mixed-mode local API conversations can continue when the bound ChatGPT subscription is exhausted. Quota badges make room during recording and in narrow windows. General Settings and Codex quick settings share configuration and aligned descriptions; explicit opt-outs are retained. Provider support and pricing still apply.
- Edit and view account tags directly on Pelican result cards.

### Changed

- Improve build caches and reduce duplicate compilation for macOS Universal packages.
- New API Service OAuth bindings reserve 30% of the five-hour quota and 10% of the weekly quota by default, preserving existing settings. Quota confirmation accelerates near the reserve.
- Proxy subscriptions update automatically with on-demand health checks. Existing node certificate exceptions remain in effect; ordinary TLS nodes retain certificate validation.
- OAuth account switches automatically preserve active external bridges verified against local integration records.
- Improve tool protocols, streaming responses and subagent history compatibility, with automatic adaptation and no extra switches or compatibility-model lists.

### Fixed

- Automatically unmount temporary DMG volumes after packaging and verification; retain temporary files and report errors when unmounting fails.
- Fix continuation failures involving host messages and legacy tool history after quota-triggered account switches, restarts or engine changes.
- Preserve TLS failure details and rebuild affected connection pools without forcing reauthorization or replaying partially delivered tool calls.
- Fix lingering Windows proxy processes holding ports, and startup blank screens caused by duplicate React runtimes in builds from SUBST drives or linked directories.
- Fix model-setting persistence and dialog menu layouts. Align GPT-6 Astra, Sol and Luna context defaults to 272,000 tokens with an 872,000-token maximum while retaining user settings.
- Preserve native Responses routes and independent API-key settings when only image capabilities change.
- Route frontend voice calls through Cockpit for managed Codex instances with client injection enabled.
- Fix duplicate update downloads and progress moving backward.

## [1.3.70] - 2026-10-16

### Fixed

- Fix some API service follow-up and sub-agent continuation failures, improving conversation continuity across restarts, engine and account changes.
- Remove fixed conversation request-size limits from the API service, improving large-history continuation and interrupted-read diagnostics.
- Fix Rust API service requests sometimes returning 503 after a restart before proxy settings are ready.

## [1.3.69] - 2026-10-16

### Added

- **Rust native API service**: Added Rust as the default API engine for new installations and the first upgrade, with Go still available as an option.
- **Grok and Cursor**: Display server-provided subscription values. Grok supports 4.7 model capabilities and pricing, and both API engines support client tool discovery, follow-up conversations and sub-agents, normalize search and reasoning responses, and refresh compatible request versions in the background. Grok recognizes The X Subscription shared allowance and actual reset period while retaining legacy plans; purchased credits and product usage shares are not treated as separate allowances. New authorizations include workspace permissions supported by the official CLI.
- **Antigravity desktop switching**: WebSocket requests can explicitly target desktop credentials without launching the client, or request a restart. Requests without a target retain the existing IDE behavior.

### Changed

- Platforms appear independently by default in the top navigation, except that Codex API Service remains grouped with Codex. Other untouched built-in groups are expanded while customized groups and layout choices are retained; grouping remains available in Top Layout.
- Removed the reverse-proxy risk warning and its confirmation step from API service actions.
- **Go API service**: Improved stability, account switching, conversation continuation and error handling.
- Updated built-in Codex models and defaults, removing GPT-5.5.

### Fixed

- Windows default-instance launches use the same custom `CODEX_HOME` as account switching, preventing startup with another directory's account.
- Grok device authorization uses the issuer's verification URL when no complete link is returned. Missing data-sharing preferences default to opting out, matching the official CLI, while explicit preferences remain unchanged. Usage below 100% no longer appears exhausted after rounding.
- Codex context settings show configuration conflicts and a reload action inside the active dialog. Failures retain the draft; successful reloads update the cancellation baseline.
- Codex launch-preview Model Management keeps the dialog and action buttons stable when menus open, with scrolling inside the model list.
- Codex desktop proxy entries try dispersed candidates when consecutive ports are unavailable, preserve account port ownership, and explain recovery failures without silently changing a running client's port.

## [1.3.68] - 2026-10-13

### Added

- API Key accounts with compatible Images API endpoints can now be selected as image sources in the built-in gateway. Choose a `gpt-image-2` or `gpt-image-2.5` family, then select each account's complete upstream model ID, including suffixes; other custom models match exact IDs. Synchronous single-image generation and editing use the selected provider and model; conversation routing remains unchanged.
- Image models discovered from saved account catalogs or added manually are kept locally until deleted, and deleted models are not rediscovered automatically. Account rows use compact model selectors that fit long names and small windows; missing model selections can be located across pages and filters. Model-directory operations can be retried after a timeout. Models in use cannot be deleted, and deletion during instance-gateway preparation prompts a retry.
- API Key image generation validates reference images, masks and returned images, and blocks downloads from local or private addresses. Public CDN redirects remain supported after destination checks. Upstream-reported usage remains recorded when image retrieval fails or is canceled.

### Changed

- Codex API Key accounts consistently display a custom name or the request URL's host, with a provider or localized account label as fallback. Account views, launch previews, image-source selection, request records, tray menus and quota notifications use the same naming rules.
- Adding a Codex API Key account defaults to Custom with an empty request URL. Loading sponsor providers no longer automatically selects a provider.
- Image main-model settings now prominently explain their role in the official image relay and distinguish them from the model that generates the image. Manual updates remain available when the official main model changes.
- Codex reasoning levels use the same Low → Medium → High → XHigh → Max → Ultra order in the editor, saved/imported configurations and generated client catalogs, while preserving valid explicit defaults and existing implicit defaults.
- API Service request details distinguish identifiable stream-open timeouts, stream idle timeouts and client cancellation. Recorded timeout thresholds can link to the corresponding field in Timeouts & Retries; other HTTP 504 errors retain their upstream diagnostics. Default timeout and retry policies are unchanged.
- The API Service restart action is labeled “Restart API service only” and explains that Codex windows stay open while active API requests may be interrupted. Repeated clicks no longer queue duplicate restarts, and failures remain retryable.

### Fixed

- API Service standard/fast changes apply to subsequent HTTP requests and new requests on the same WebSocket connection without restarting the gateway. Requests already in progress keep their original tier, and explicit client tiers still take precedence. If the running service cannot confirm the update, a localized message explains that the preference was saved and allows retrying.
- API Service request logs show compact Fast/Standard badges without prefixes; Fast uses an amber lightning badge. Details retain the requested tier and raw upstream report separately. Codex OAuth responses reporting `default` no longer overwrite a Fast request as Standard, and unavailable tier evidence remains unconfirmed. WebSocket handshakes rejected because the transport is disabled remain in diagnostics without counting as inference failures.
- The API Service quick panel shows usage statistics first. Request-body recording settings are grouped at the end of the service configuration in a section that is collapsed by default, preserving the existing statistics-card layout and recording preferences.

## [1.3.67] - 2026-10-11

### Added

- API service and API account cards use the same proxy button, preview and settings as ordinary accounts: follow the unified proxy, select an independent proxy, or connect directly. Saved settings are preserved and control the launched Codex desktop client's route while gateway upstreams keep their own settings. Proxy preparation failures stop launch with an explicit error.
- Codex Responses WebSocket connections forward response interruptions and support follow-up requests on the same connection. HTTP-backed turns interrupt only the matching response; late interrupts for known finished replies, including locally interrupted HTTP turns and replies completed while interruption forwarding waits, are safely ignored without stopping a newer reply, and interrupt forwarding keeps client reads and disconnect handling responsive. Upstream interruption rejections, including hosted-tool restrictions, are preserved without interrupting the current reply or preventing follow-up requests.
- API Service request logs and details show approximate output token speed for supported successful streaming requests, excluding first-response waiting. Completed replies retain valid measurements when the client disconnects afterward; interrupted or incomplete replies remain unmeasured. A weighted average covers valid samples on the current page, and unmeasured speeds explain short output, missing usage or timing, and failed or canceled requests.

### Changed

- Restore Standard/Fast controls in Codex account cards, lists, launch previews and the API Service page. Keep API defaults separate from account speed, carry account speed into the target instance on switching, and update the selected client profile. Fast request aliases are forwarded correctly, and an explicit Standard choice is no longer lost during protocol conversion or recorded as Fast. Standard remains the default; explicit request tiers and existing chats' own speed settings take precedence.
- Codex session visibility repair applies planned rollout timestamp corrections and reports only completed changes. Timestamp rollback preserves current rollout contents, including concurrent appends.
- New API Service OAuth bindings reserve 10% of both the 5-hour and weekly quotas by default. The binding dialog displays the configured percentages in a compact inline summary for direct editing; existing saved percentages and disabled reservations remain unchanged.
- Codex navigation centers its tab rail within the main content area and sizes it to visible tabs in wide windows. Session management uses compact search filters and maintenance actions; bulk actions appear only when sessions are available, and disabled destructive actions use a neutral style. Top-tab ordering reports local save failures with retry and is included in configuration backups.
- API Service request logs use aligned columns for request sources, accounts, token usage, estimated values and performance. Proxy and request ID columns can be toggled with saved preferences; narrow windows keep columns aligned through horizontal scrolling, with opaque fixed action columns. Refreshing preserves the current rows or empty state without a loading-message transition; refresh failures keep existing logs visible.
- API Service request details use compact latency and speed cards, clearer account attempt records and a dedicated snapshot view, with responsive layouts for small windows. Page titles, speed controls and card actions remain readable without squeezing each other.
- New API Service configurations default to two concurrent requests per account. Existing saved limits, including 0 (unlimited), remain unchanged.

### Fixed

- Disabling the application proxy restores the proxy and bypass environment inherited at startup, including when the application first starts with the proxy disabled.
- Codex API Service retains confirmed upstream rate-limit cooldowns when cancellation or a connection close overlaps an upstream failure, including before the first stream event is delivered, while stopping canceled client output promptly and keeping newer credentials unaffected.
- Codex OAuth conversations declare cached-only search tools when replaying search history during continuation or local context compaction, including Responses Lite, while preserving explicit tool choices.
- Codex OAuth HTTP requests recover once from specifically rejected historical reasoning or compaction ciphertext, preserving messages, reasoning summaries and tool results. Explicit error targets leave unmatched ciphertext untouched, and Unicode error text is handled safely. Rejected ciphertext is isolated by account, effective authentication headers and session so later requests can avoid resending it. Successful recovery includes the retry wait in first-response timing.
- Codex Chat compatibility shortens oversized tool-call IDs while keeping each call paired with results matching its original ID, rejecting orphan results and avoiding collisions with existing IDs.
- Instance gateways using Chat-compatible providers accept clean EOF after a valid finish reason and retain late usage data. Unfinished alternatives, incomplete function arguments, upstream errors, read failures and canceled requests are not mistaken for completed replies; translated Responses events retain valid SSE framing and consistent empty tool arguments across completion events.
- Codex compact account views retain account names and actions in narrow windows; account tables keep horizontal scrolling regardless of stylesheet loading order, and fixed account-list actions do not show underlying text. Dialog dropdowns stay above their owning dialog and fit the viewport, and backup-manager close actions remain visible while scrolling. Wakeup-task validation locates the affected field. Wakeup, OAuth binding, data-transfer, Codex launch-preview, announcement and API Service risk-notice dialogs keep keyboard focus within the topmost dialog, restore the previous control on closing; launch-preview child dialogs return to the control that opened them, Tab recovers into the topmost dialog after backdrop focus loss, and Escape follows visible dialog layering even when a lower dialog opens later; pending wakeup confirmations remain visible above other dialogs. Malformed data imports report invalid JSON instead of empty input. Status, CLI, diagnostic and backup-folder descriptions follow the selected language and actual behavior.
- Backup directory changes remain available after loading failures. Unreadable old backups can be left in place while switching to a writable folder; the recovery choice survives restarts without moving account or application configuration data. Slow backup reads show a retryable timeout instead of staying in a loading state.
- Codex accounts with expired, invalid or server-revoked authorization retain their reauthorization action in card, table and compact views, including when the saved error message contains no original error code. A network failure during forced Token refresh no longer reports otherwise valid authorization as expired or directs users to reauthorize without an authentication failure.
- Existing Codex conversations fall back to HTTP when Responses WebSocket transport is disabled, preserving conversation context without requiring a new chat.
- Codex voice calls through ordinary OAuth account pools route their control connection through the same local gateway as call creation, avoiding 404 failures while preserving explicit user voice endpoints.
- Codex quota and provider-balance badges follow the visible conversation composer after switching chats, keeping their position and selected-model display aligned with the current conversation.
- API Service preserves account-pool and Key bindings during temporary account-read failures and retries configuration recovery automatically within a bounded budget. Available accounts keep serving when some accounts cannot be read; affected Keys retain their original account scopes and recover automatically after the accounts are saved again. Running services can remain available when their unchanged configuration and credentials pass local verification. Recovery progress is visible, stale messages clear after recovery, and cases requiring manual intervention point to account and Key bindings. Disabling cancels recovery; deleted accounts, revoked Keys and tightened access scopes never fall back to the previous configuration.
- Codex OAuth accounts set to “No proxy” launch the desktop client with direct networking, without depending on Cockpit’s local relay after restart. Exiting Cockpit no longer disconnects these directly launched clients.
- Native Clash/Mihomo subscription nodes preserve their parameters without a Cockpit-maintained protocol or parameter allowlist; the installed engine determines compatibility during testing and use. Failed tests remain retryable, engine configuration errors are distinguished from connection failures, and previously rejected cached subscriptions show a refresh prompt. Local file access, system routing and persistent network integration boundaries remain enforced.
- Subscription download errors distinguish TLS failures, denied links and blocked redirects, avoiding a misleading redirect warning for unrelated network failures.
- Codex account proxy choices remain saved during background quota, subscription and credential updates, including switching nodes, following shared settings or disabling proxies.
- Codex history repair and synchronization preserve original rollout bytes and pagination cursors; stopped instances can receive matching history additions without replacing existing bytes. Unsafe partial paginated transfers, conflicting history merges, running-target history updates and stale rollout restores are rejected.
- Codex session imports reject packages whose manifest and rollout session IDs disagree. If a later session cannot save its index, earlier successful imports retain their index entries and only the failed session's staged file is removed.
- Scheduled Codex wakeups configured to require confirmation wait before sending. Cancellation, closing the confirmation, expiry, and restarts do not send or replay the claimed request.
- Removing an imported or legacy instance preserves its directory. Trashing the directory while removing an instance requires a matching instance owner and a record that Cockpit created the directory.
- Grok OAuth chat forwarding now sends the current stable client version to avoid rejection of the old pinned version. Quota queries use the same updated fallback when local Grok CLI version detection fails.
- Client-canceled API Service requests are no longer recorded as gateway errors: request logs classify them as 499 with the client-canceled category instead of mixing them with gateway faults.
- API Service model-unavailable errors follow the selected language, with consistent explanations across request routes.
- Retry-class errors such as account concurrency or quota cooldown now carry a safely exposed `Retry-After` time so clients can back off instead of retrying blindly.

## [1.3.66] - 2026-10-07

### Added

- API Service request logs now include first-response timing and request details with account attempts and failure stages. Optional bounded client and upstream request snapshots are stored locally, disabled by default, and saved bodies can be cleared separately. Recording choices survive concurrent configuration saves and application restarts.
- Codex Chat-compatible replies include web-search URL citations in streaming and non-streaming responses, using the standard Chat Completions citation format with text offsets that support multiple content parts and Unicode.
- Voice proxying supports native Codex backend call and sideband routes, dictation transcription, and OpenAI-compatible audio endpoints. OAuth accounts use ChatGPT transcription with JSON/text output and matching content types; API-key providers forward transcription, translation, speech and supported streaming responses, preserving audio and language hints within the existing account scope. Mixed pools select API-key credentials for speech and translation without escaping OAuth bindings; late audio failures and retry pauses do not invalidate newer credentials.
- Codex model management supports per-model reasoning defaults and JSON import/export of models, prices, aliases, and routing rules. Imports preview conflicts and explain missing, invalid or unsupported fields, preserving existing settings by default; account credentials and API keys are excluded, and imported prices update historical cost estimates in the background.
- API Service account-pool failures show a copyable request ID and failure time for log lookup. Diagnostics remain separate for each API Key, model and request type, so unrelated successes or late results cannot hide a newer failure.
- General Settings and the Codex settings dialog offer optional preservation of an already installed Codex Web GPT bridge during OAuth account switches. Only bridges verified against local integration records are kept; the option is off by default.
- API Service account-pool diagnostics show the affected accounts and distinguish scope mismatches, unmapped credentials, bound accounts not loaded in the service, and bound accounts absent from the current request candidate pool. Clients also receive localized explanations of scope selection failures.
- Account-pool diagnostics offer binding/configuration inspection and per-record clearing. Public API Keys open at their matching policy; image, internal and instance requests open the account page with guidance for the relevant settings. Clearing removes only the diagnostic record, preserving account authentication, quota and scheduler state; subsequent failures appear again.
- Image forwarding offers an optional main model separate from the image tool model. Leaving it blank keeps gpt-5.5; the selected OAuth accounts must support image_generation on the chosen model.
- Codex quota settings can select which OAuth plans receive scheduled platform and group refreshes. All plans remain selected by default; manual and current-account refreshes, token keep-alive, and other account types keep their existing behavior.
- Logs support content search and optional regular expressions, combined with log levels and copying matched entries. Filtering runs in cancellable workers with a time limit; log reads run in the background with bounded waits, and errors stay visible in the log dialog.
- General Settings offer an optional OLED palette with a pure-black background in dark mode and a white background in light mode; the existing default and other palettes remain available.
- Codex session usage offers a local-calendar “Today” range and daily estimated costs using the existing built-in model prices. Days containing unpriced models are marked as unavailable; the saved range and seven-day default are preserved.
- Floating quota windows offer a minimal quota view and adjustable background strength, shared with General Settings. Text stays clear; the existing full card and background remain the defaults.
- Codex session imports offer optional project-path mappings for moving chats between computers. Mappings update execution directories and matching permission paths without changing message text, and assign chats to existing destination projects when supported by the client. Leaving mappings empty preserves the existing import behavior.
- Startup page settings can select Antigravity APP and Antigravity IDE separately.

### Security

- Update TLS and QUIC dependencies to address published OpenSSL buffer-safety, certificate-revocation parsing and stream-reassembly memory exhaustion advisories.

### Fixed

- Codex API gateways preserve newer credentials when refreshes or older requests finish late, isolate rejected tokens during refresh, and retain active quota cooldowns.
- Codex WebSocket requests report upstream disconnects during activation and start a new response chain when the client changes context windows. Chat-compatible streams distinguish complete EOF from truncated output.
- Codex forwarding preserves compatible provider reasoning state and requested web-search sources.
- Codex automatic account switching and quota alerts use actual window durations for short-cycle and weekly thresholds, including weekly-only accounts whose limit appears in the primary window. Missing windows are ignored; responses without a duration retain the existing field mapping.
- API-key forwarding resolves all shipped model capabilities, preserving Responses Lite reasoning context for GPT-6.1 Sol.
- OAuth credential projection falls back to the access-token account ID when identity metadata is missing, while preserving an explicit stored ID and personal-access-token authentication.
- API Service recognizes explicit account-quota and deactivation errors before the first meaningful output and tries other authorized candidates. Requests that already produced meaningful output retain their existing handling to avoid repeated execution.
- WebSocket clients disconnecting while waiting for the first upstream response now cancel the request and release account concurrency slots, preventing silent upstreams from retaining resources.
- Automatically recognize HTTPS proxy subscription links with custom ports instead of rejecting them as ordinary proxy input.
- Keep unavailable subscription nodes visible when choosing custom proxy-group members, with their reasons and explicit per-node certificate permission; approved nodes can then be added without closing the editor or losing the draft.
- Rotate equally ranked, eligible Codex accounts evenly within each API Key scope and model, including when accounts temporarily leave or rejoin the pool. Different Keys and models no longer consume each other’s turns; existing routing priorities remain effective. Apply account scopes before quota reserves and backup selection so out-of-scope accounts do not block an authorized backup account or cause a misleading scope error.
- Preserve newer authorization, account edits and quota data when an in-flight Codex token refresh completes. Stale refresh responses and errors no longer overwrite or invalidate newly authorized credentials, and deleted accounts remain deleted.
- Editing a provider API key preserves its access mode, model settings and account records, and keeps default-instance, multi-instance, model-route and API-service account bindings valid. Failed reference updates retain the original account for retry.
- Different API keys at the same provider keep separate model catalogs, context settings and image capabilities; saving one key no longer overwrites another key's model configuration.
- Codex startup restoration settings save and reload consistently in General Settings and the Codex settings dialog; disabling restoration no longer silently returns to the enabled state.
- Mixed-model recovery no longer treats API-service or provider-gateway bindings as OAuth accounts, avoiding spurious missing-account errors.
- Failed provider gateway starts preserve the previous client configuration instead of leaving an unavailable local endpoint. Gateway stops record the instance, port and reason for connection troubleshooting; normally stopped gateways no longer count as failures.
- Windows default Codex launches no longer inherit managed-instance profile directories or user-data arguments.
- Keep declared API Key account scopes when an account is temporarily unavailable, including partially missing scopes. If no public Key can be resolved, preserve the last gateway configuration and authentication files instead of writing an unusable configuration.
- Show consistent public API service status across account cards, launch previews and settings. Disabling confirms port release, attempts to restore client configuration even if stopping fails, and keeps failures visible and retryable in the active settings dialog.
- Copied Codex instances use their own conversation history and local project mappings, including committed SQLite WAL data, folderless projects and legacy copies with outdated history indexes. Incomplete history is rejected before publishing the copy; copying runs in the background without blocking the instance registry, and cancelled attempts do not register an instance.
- macOS Codex shutdown requests target the selected instance directly, avoiding keyboard-control permission errors and changes to the foreground window while preserving cleanup of its background processes.
- CLI token refresh accepts responses that omit id_token, preserving rotated access_token and refresh_token credentials. Existing identity metadata is retained when available; desktop launch credential checks remain in place.
- Keep existing settings readable while saves wait on disk or configuration locks; failed saves retain the last saved values and lock waits time out instead of waiting indefinitely.
- Save account details entered before Codex OAuth completion, including passwords and 2FA secrets; local save failures keep the dialog open and can be retried without repeating authorization or clearing existing details.
- Preserve explicit parallel-tool settings on Codex API requests in the Rust forwarding and Chat conversion paths; requests carrying the Responses Lite marker retain its serial-call requirement, and Chat requests without an explicit setting retain the Lite model's serial default.
- Preserve the selected Antigravity client and group default across restarts instead of reverting to IDE during installation discovery or layout compatibility handling.
- Antigravity automatic account switching follows the selected APP / IDE client; APP switching uses the same system-credential writes and launch flow as manual switching.
- Session synchronization, restoration, and related operations on macOS recognize the updated CLI location bundled with ChatGPT / Codex while retaining compatibility with older clients.
- Sort Codex weekly quotas and reset times by their actual quota windows, including accounts with weekly-only limits, and place missing quota data last.
- Claude account-switch backups on Windows tolerate source-file EFS attributes when the destination cannot preserve them, keeping file content and the original file unchanged.
- Skip Linux tray menu rebuilding when visible content is unchanged to reduce repeated GNOME AppIndicator updates; failed updates remain retryable.
- Codex launch previews keep the title and launch actions visible when account details exceed the available window height, with scrolling inside the body. Token expiry previews distinguish request authorization from identity information instead of showing an authorization danger state solely for an expired id_token; refresh descriptions clarify that id_token updates only when returned upstream.
- Preserve distinct Skills, rules and `AGENTS.md` instructions in Codex instances instead of replacing them with the default profile when starting the client.
- Read Claude cookie databases with pending SQLite journals from a temporary snapshot without modifying the original profile; allow verification windows to open before login.
- Apply configured per-account concurrency and wait limits to instance provider gateways and fixed provider routes, holding slots until responses finish. Honor upstream Retry-After pauses for the bound account and upstream model.
- Mark explicitly revoked Codex access tokens as requiring authorization, stop reusing them for switching and quota requests, and clear that state when new credentials arrive.
- Keep explicitly configured models from Model Management visible in the automatic gateway catalog, including models newer than the built-in list.
- Honor explicitly edited long-context prices when estimating API Service request costs, including Standard and Flex requests on models with Priority prices. Unedited and legacy prices continue to follow the existing multipliers.
- Show success or detailed failure feedback when refreshing a single account, and restore the refresh button after completion.
- Localize the account-group All tab in every supported language.
- Recognize running default Codex desktop instances during session operations without requiring managed-profile arguments.

## [1.3.65] - 2026-10-02

### Changed

- Codex Pro badges now consistently show PRO 100, PRO 200 and PRO 500, with official tier values taking precedence. Distinct colors make tiers easier to identify; PRO 500 adds subtle light-sweep and sparkle effects that respect reduced-motion preferences.

### Fixed

- Fix Codex official-login credential recovery and account switching with Windows secure authentication storage. Failed final imports retain credentials and support retrying the import.
- Reduce stalls and duplicate profile requests when importing many Codex accounts, and prevent profile refreshes from overwriting newer account information.
- Improve Codex account switching and startup speed on Windows, reduce process-probe timeouts and repeated waits, and fix the black terminal window appearing during startup.
- Fix default-instance startup after switching from an account to API Service. Failed binding saves stop startup and report an error.

## [1.3.64] - 2026-10-01

### Changed

- Shared data directory entries now use `.cockpit_tools` / `.cockpit_tools_dev`. Existing installations automatically retain access through compatibility links, preserving stored accounts and running instance paths without manual migration. Codex provider previews show the actual configured storage paths.

### Fixed

- Fix Windows Codex switching and startup being blocked by a saved process ID that has exited or been reused by another program, while preserving instance ownership checks for ChatGPT processes.
- Fix configured proxies not reliably reaching Codex subprocesses when launching the default Microsoft Store instance on Windows.
- Fix Codex model-provider Responses streams buffering replies until generation ends; events now reach the client as they arrive.

## [1.3.63] - 2026-09-30

### Added

- Add official GPT-6.1 Sol cost estimates, including cached reads/writes, Fast/Flex rates and long-context pricing.
- Add GPT-6.1 Sol to built-in model catalogs, wakeup/Pelican selection, provider test candidates and native gateway model recognition. Existing default model choices are preserved, and GPT-6.1 Sol supports the `ultra` reasoning effort in wakeup tasks and Pelican tests.
- Model providers offer Pelican tests in the existing dialog, with saved provider/key/model selection, attributed results, shared history and retries. Tests use an isolated temporary gateway and resolve saved credentials again on retry.

### Fixed

- Provider chat tests share the wakeup default model (`gpt-5.6-luna`) for the local Responses gateway and prefer it when available in the provider catalog. Explicit model choices and provider-specific upstream models remain supported.
- Manual quota refresh now reports local proxy errors instead of failing without feedback.
- Antigravity metadata scanning no longer probes WSL paths on Windows, so it cannot start WSL or stall while looking for a local client.
- Pelican results stay on the batch you opened while other batches keep updating, and retrying a failed item resumes that batch instead of switching away.
- Codex account toolbar actions no longer crowd the search and filter fields in narrow windows.

### Changed

- Remove pre-5.5 GPT models from built-in catalogs, provider test candidates and legacy gateway shells. DeepSeek mappings use current shells; historical logs retain their original pricing support.
- Windows builds include an `x64-portable.zip` package with the host application and bundled resources; WebView2 is required and user data remains in the normal Windows profile.
- Codex proxy display styles are selected from the proxy preview; duplicate general and quick-setting controls have been removed.

## [1.3.62] - 2026-09-29

### Fixed

- Fixed Codex provider protocol changes not persisting, explicitly removed API keys returning during account sync, and incorrect image-capability and vision-routing readback.
- Fixed interrupted model-ID editing and incomplete cancellation rollback in mixed routing; context settings now require explicit model-management opt-in before saving.
- Fixed rejected DeepSeek Responses tool-search requests and incorrect rewriting of opaque reasoning IDs during protocol conversion.
- Fixed external account imports inferring or overwriting API endpoints; explicit upstream addresses in imported bundles are preserved.
- Fixed Antigravity same-email reimports failing to update in place. Legacy IDs, notes and existing bindings are preserved, and read failures do not overwrite the original account.
- Fixed stale quotas clearing Antigravity verification requirements, verification links selecting the wrong signed-in account, and quota failures for some free accounts.
- Fixed group edits overwriting Codex quota-refresh policies, concurrent saves losing membership changes, and writes proceeding after failed reads.
- Fixed API Service automatic recovery clearing exhausted quotas and active cooldowns prematurely, and credential-refresh races during startup. Credential writes are atomic, and refresh shutdown waits for in-flight workers.
- Fixed global API Service membership rules incorrectly removing account scope from mixed-model instance gateways.
- Fixed new-api usage treating raw quota counters as money or guessing currency units, and Antigravity personal accounts using enterprise quota endpoints.
- Fixed local proxy contention being reported as account quota failure. Reads briefly retry busy state, and idle proxy runtime records are safely reclaimed.
- Fixed Windows Store Codex managed-instance startup and account isolation, keyboard/input-method hangs, and passive path detection unintentionally starting WSL.
- Fixed working-directory and environment handling when launching Codex CLI through Ghostty. On macOS, credential changes identify a CLI daemon still holding the previous account.
- Fixed Claude OAuth refreshes overwriting newer credentials; rotated tokens synchronize to bound CLI profiles with bounded Keychain access.
- Fixed instance deletion handling shared or custom directories incorrectly, repeated scheduled wakeups, and disabled tasks continuing to run.
- Fixed TOTP countdown updates after closing the dialog, transparent dropdown backgrounds, and controls ignoring theme colors.
- Fixed API Service action buttons obscuring titles in narrow windows.
- Fixed Swift runtime discovery with newer Xcode toolchains and automatic updates becoming public before all packages are ready.

## [1.3.61] - 2026-09-27

### Added

- Codex accounts now have a compact recycle bin next to the intelligence test action. Deleted accounts stay locally for recovery and can be exported individually or all at once as reimportable JSON. Permanent deletion and emptying the bin can optionally export first; canceling or failing the export keeps the accounts. Restoring does not switch accounts, launch clients, or restore task and API Service bindings.
- Codex proxy preview now lets you check the current running node’s latency on demand, with account cards and the preview showing the same delay in milliseconds and check time.
- Cockpit now restores the original local proxy ports used by running Codex desktops after restarting or upgrading. Port conflicts remain visible and can be retried from the proxy preview, without restarting the desktop or keeping a separate background service.
- Codex account cards now offer Compact, Summary and Detailed proxy views, with single-row node and latency summaries and space-saving detail rows anchored above the footer actions. Switch the shared display preference in Codex settings, General Settings or the proxy preview; Compact remains the default, and the original Proxy button stays available in every view.
- Codex API request logs now show the recorded proxy node or direct connection for each request, including regular and streaming requests from official accounts, preserving past routes after proxy changes. Proxy entries without a known final node are identified in the tooltip; older logs show “Not recorded”.
- Data Management now lets you scan and permanently remove unused managed instance directories manually, protecting registered instances and directories used by running clients.
- Proxy management now supports drag-and-drop ordering and Move up / Move down actions, with the chosen order preserved after restarting.

### Changed

- Proxy resource “Assign” buttons now consistently open the assignment dialog, where subscription nodes can be selected before applying to accounts or the shared proxy.
- The proxy assignment account list now shows subscription badges using the same colors and badge style preference as the Codex account page.
- Removed the dedicated “Export failed accounts” button from the Codex account toolbar. Failed accounts can be moved to the recycle bin and exported there; the deletion confirmation now explains restoration and export.
- Expanded CodeBuddy quota details now scroll within the account card instead of stretching the page. Thanks [@xhrxgr](https://github.com/xhrxgr) ([#2608](https://github.com/jlcodes99/cockpit-tools/pull/2608)).
- API Service streams now report structured image failures and upstream truncation instead of synthesizing a successful completion; Codex proxy cancellation and WebSocket HTTPS proxy handling are also aligned with current upstream behavior.
- Chat and Responses requests preserve supported `service_tier` values (`priority` and `ultrafast`) while dropping unsupported values.
- Requests from official Codex accounts now carry routing information consistent with the selected model and service tier; API-key passthrough remains unchanged.
- New custom proxy strategies now default to a 30-second health-check interval, configurable in Advanced Settings. Saved strategy intervals and subscription-provided intervals remain unchanged.
- Codex desktop launches now also apply the enabled global proxy to Chromium when no account proxy is selected; proxy URLs containing credentials retain environment-only injection.
- Codex account requests, API service traffic, and desktop relays now share one stable account proxy entry and routing engine, avoiding independent node selections across channels while allowing existing connections to finish when the route changes.
- Stop writing the removed Codex remote-compaction switch or reporting local compaction as enabled merely because that setting was saved.
- Codex proxy preview and account proxy settings now offer separate shared, individual and no-proxy modes. Removing a proxy explicitly bypasses the shared proxy; desktop clients using the local relay keep their entry while new connections switch routes.
- Codex proxy preview now expands runtime history, recent requests and proxy logs vertically within one scrollable dialog body, keeping the title and footer actions visible.

### Fixed

- Pelican test error details now preserve upstream messages and error codes, incomplete-response reasons, and connection or decoding failures instead of replacing them with one generic message. Account credentials are redacted, and received output remains available when present.
- Fixed strict third-party Responses services rejecting Codex multi-agent conversation requests, while preserving the agent messages and their routing information. Thanks [@lwwtl](https://github.com/lwwtl) ([#2609](https://github.com/jlcodes99/cockpit-tools/pull/2609)).
- Fixed some non-streaming Responses requests timing out after the upstream had already finished, while preserving failed and incomplete response states. Thanks [@wzxsph](https://github.com/wzxsph) ([#2332](https://github.com/jlcodes99/cockpit-tools/pull/2332)).
- Fixed API Service retries attributing token usage to another account or losing its account attribution. Historical usage records are unchanged. Thanks [@yangeni](https://github.com/yangeni) ([#2379](https://github.com/jlcodes99/cockpit-tools/pull/2379)).
- Fixed closing the Codex launch preview during configuration saving still allowing a pending launch or instance switch to continue. Successfully saved configuration remains available. Thanks [@y4ho0](https://github.com/y4ho0) ([#2545](https://github.com/jlcodes99/cockpit-tools/pull/2545)).
- Completed Korean localization for the 2FA query page and OTP input guidance. Thanks [@jakero](https://github.com/jakero) ([#2595](https://github.com/jlcodes99/cockpit-tools/pull/2595)).
- Fixed account page titles and account filters falling back to English, and added Ctrl shortcuts to the Chinese interface scaling instructions. Thanks [@HUF457](https://github.com/HUF457) ([#2113](https://github.com/jlcodes99/cockpit-tools/pull/2113)).
- Fixed account switching on newer macOS ChatGPT clients leaving bundled background servers unrecognized. Switching now checks the target account binding before launch, reports local proxy entry failures instead of silently using another route, and keeps these failures distinct from authorization errors.
- Fixed Windows ChatGPT account switching mistaking an existing or managed instance for a newly started default instance; closing now checks instance ownership and startup confirms a stable new process. Windows desktop detection now targets ChatGPT.exe instead of the legacy Codex.exe.
- Fixed Codex provider gateway ID rewriting breaking encrypted reasoning validation when continuing conversations, while preserving message and tool-call ID compatibility handling.
- Deleting a Codex instance on macOS now also removes its corresponding application data directory.
- Fixed HTTP connection failures after switching Codex accounts with a proxy, and improved connection diagnostics for interrupted replies and compaction without recording credentials or conversation content.
- Preserve custom platform sidebar selections after updates and restarts, including Grok CLI.

## [1.3.60] - 2026-09-25

### Added

- **Codex proxy management**: import subscriptions or add proxies manually, use a shared proxy or per-account proxies, and assign them in batches. Switch nodes, test group latency, configure automatic selection, failover or load balancing, and view egress IPs, connection traffic and request logs.
- **Codex top navigation settings**: reorder tabs and customize the More menu.

### Changed

- **Support for newer WorkBuddy clients**: account switching and local account import.
- **Updated Codex model settings**: corrected default context windows for GPT-6 models, standardized auto-compaction thresholds, and updated GPT-5.6 Sol cost estimates.
- **Pelican tests and wakeups run independently**: the API Service no longer needs to be running.
- **New instances start blank by default**: copying an existing instance remains available.

### Fixed

- Fixed incorrect account errors, accounts becoming unavailable again after recovery, and duplicate streamed replies in the Codex API Service.
- Fixed leftover provider settings after switching back to an official Codex account, and Codex OAuth and Grok provider accounts overwriting each other when sharing an email.
- Fixed stalled client launches, scroll jumps in dialogs, and overlapping columns in the Codex instance table.

## [1.3.59] - 2026-09-23

### Added

- **Two new built-in models: GPT-6 Sol and GPT-6 Luna**: the account model catalog, the API-service model picker and wakeup model presets now include both official models, ordered like the official client (right after GPT-6 Astra and before the GPT-5.6 family). API-service cost estimates use the published per-token rates for Standard and Fast mode, with the same long-context multipliers as the other GPT-6 models. Users whose catalog still follows the official recommended set get both models added automatically, while catalogs you edited yourself are left untouched.
- **Quota rows now show an estimated full-window cost**: the 5h and Weekly quota rows add an `≈$` figure right after the `A $` amount, scaling this window's cost by the usage percentage so you can judge what the quota is worth. Nothing is shown when the window has no cost or no usage yet, and the existing quota, progress bar and reset time are unchanged.
- **DeepSeek models declare V2 collaboration capability in managed model catalogs**: API-service and DeepSeek catalogs retain the declaration after template overrides. Existing catalogs rebuild through the generator-version check; GPT and Grok declarations are unchanged.
- **Pelican testing is back**: Codex accounts can again run one shared prompt across selected accounts in parallel, inspect the generated results, HTML previews and side-by-side comparison, retry failed accounts, and clean up test records and generated files automatically by retention days or manually. Test requests go through the local API Service internal scheduler again, sharing account concurrency, token handling and quota cooldowns with wakeups.

### Changed

- **Built-in model labels now always carry the `GPT-` prefix**: wakeup and Pelican model presets, the model-management list and the managed model catalog now consistently show `GPT-6 Astra`, `GPT-6 Sol`, `GPT-6 Luna`, `GPT-5.6 Sol`, `GPT-5.6 Terra`, `GPT-5.6 Luna` and `GPT-5.5`. Upgrading adds the prefix to the old short labels (`6 Astra`, `5.6 Sol`, …) automatically, while model IDs and any display name you edited yourself stay unchanged.
- **Account re-authorization now opens the official login and keeps the account info visible**: the re-authorize entries on account cards, table rows and the account-issue dialog go straight to the official login tab, which now always shows the target account email and its note button, so the note can be checked or edited while re-authorizing.
- **Account risk detection has been removed**: the accounts overview no longer offers the risk-check entry or its dialog, account cards and table rows no longer show status labels such as Suspected risk or Unknown, and the API Service request log no longer annotates state lengths or classes. Wakeups and gateway forwarding no longer record state observations on the side. Existing local observation data is not deleted; collection and display simply stop.
- **The CodeBuddy accounts overview no longer lists local session files**: session browsing stays in the Sessions tab, so the overview no longer shows the local JSON/JSONL file list under the account list.
- **The Codex speed switch has been removed from the accounts overview**: account cards, list rows, the account action menu and the API service card no longer show the Standard/Fast tier picker.
- **The macOS DMG installer window now uses a two-row layout**: Cockpit Tools and the Applications link stay on the same row so the drag-to-install gesture is unchanged, while the note is renamed to `安装与常见问题.txt` and moved to a second row below them. The note covers installation first, then the "app is damaged" fix, recommending the no-password System Settings "Open Anyway" path with the Terminal command as the fallback.

### Fixed

- **Fixed the local gateway keeping stale credentials after re-authorization**: a completed re-authorization or local import now writes the fresh token into the API-service sidecar immediately and resets that account's scheduler and failure state in the background, instead of waiting for the next full reload, and the UI no longer keeps showing the previous failure.
- **Fixed API-service account recovery doing nothing once credentials are invalid**: recovery now forces a token refresh and pushes the fresh credentials to the local gateway first, and accounts whose credentials are invalid (upstream 401 invalidated oauth token) now offer re-authorization in the account-issue dialog instead of only reporting that recovery was submitted.
- **Fixed the memory peak of the one-time history cleanup on large history databases**: the third-party reasoning cleanup now scans and commits in batches, and the rollback backup is streamed to disk while scanning, so memory no longer grows with the number of matched rows. The backup file layout and coverage are unchanged and remain manually restorable.

## [1.3.58] - 2026-09-22

### Added

- **Account risk checks**: the accounts overview gains a Risk check entry that reads the official upstream `x-codex-turn-state` length: a `state` length of 312 marks the account card as Suspected risk right away, 292/332 count as normal and clear that mark, and any other length only reports an abnormal length. Checks, wakeups and API-service forwarding all record observations, and opening an account shows the time, state length and reason. Only the length is stored, never the raw state, and API key accounts are not included.
- **API-service request logs show the state length and suspected risk**: every request row carries the upstream state length, flags Suspected risk when `state` is 312, shows other lengths as-is, and marks No state returned when the header is missing.
- **Relay keys are now a horizontal table and can write the official configs to your machine**: the key list shows Name / API key / Models / Usage / Status / Added / Actions using only locally stored or queried data, and each row opens a "Use API key" dialog that detects the group from the key's real model list, renders the official Codex App, Codex CLI, Claude Code and Claude Desktop configs, and can write `~/.codex/config.toml`, `~/.codex/auth.json` and `~/.claude/settings.json` directly (existing files are backed up and merged, never overwritten). The previous Add to Codex / Add to Claude / Add to Claude CLI entries remain as buttons in the same row.
- **Codex launch preview remembers the target instance per card**: account cards, the API Service card, and model-provider cards each keep the last instance chosen in launch preview. Reopening the preview selects that instance again, and a deleted instance falls back to the default instance.
- **API Service can hand image generation to selected GPT accounts**: the launch preview gets the same Enable GPT image generation row as DeepSeek. Once enabled with GPT accounts chosen, image generation and image editing run on those accounts and consume their quota; chat requests keep using the service account pool. Leaving it disabled keeps the previous routing.
- **DeepSeek and Grok models now support Codex sub-agent collaboration**: dispatching, messaging and follow-ups work, and `wait_agent` can wait for results; Grok model catalog entries now declare multi-agent capability so new Grok sessions receive the collaboration tools. Official models are unchanged.
- **API-service request details show the requested and upstream model**: each log row keeps the client-requested model on the first line and always marks the model sent upstream on a second line; only rows without a recorded upstream model stay on a single line.
- **macOS DMG now ships the "app is damaged" troubleshooting note**: the installer window places a bilingual `"已损坏"急救说明 (README).txt` next to the app icon, explaining the Gatekeeper warning (the release pipeline does not use Apple Developer ID signing or notarization yet) and giving both the `xattr` command and the System Settings "Open Anyway" path.

### Changed

- **"Start minimized" is now off by default**: upgrading turns the switch off once and writes that to config; if you turn it back on later, it stays on.
- **Model management now follows the account pool and hides official models older than 5.5**: the default list only includes models the instance or API-service pool can actually serve. Official models below `gpt-5.5` are no longer listed by default, and official GPT / `gpt-reserve` stay hidden when the pool has no GPT capability. Grok provider accounts, plus accounts that only serve non-GPT models such as DeepSeek / GLM / Kimi (including mappings that borrow GPT shell names), never count as official GPT capability; third-party GPT relay keys provide official GPT models based on their own model list. Legacy catalogs that were never explicitly saved fall back to following the pool; only a user-saved list stops automatic updates, and an explicit reset returns to following the pool.
- **Third-party GPT relay keys now append their own model list to the available models**: GPT / Codex models fetched from the upstream (`gpt-5.5`, `gpt-5.6-*`, `gpt-6-astra`, …) are merged into that key's visible models and routing, keeping the client picker, launch preview, `/v1/models` and request validation in sync. GPT names outside the official set (such as `gpt-4o`) and DeepSeek-style shell aliases stay hidden.
- **Grok (xAI) models now use the Codex edit-file tool**: new Grok windows edit files through the native tool instead of falling back to shell commands.
- **Codex wakeups always run through the host-side API path**: the host sends the selected account credentials straight to the official endpoint, so no local Codex CLI is required and the API Service does not need to be running. There is no longer a CLI execution option. API key accounts cannot wake up; Agent Identity accounts use this direct path.
- **Wakeup now defaults to GPT-5.6 Luna and hides models older than 5.5**: wakeup tasks and manual tests no longer offer pre-5.5 presets (including `gpt-5.4`, `gpt-5.4-mini` and earlier custom presets). Existing tasks that pointed at those models move to GPT-5.6 Luna with the default reasoning effort.
- **Model catalog can set context per model**: choose model defaults, 516K / 460K, 1M / 900K, or custom context windows and compact limits. Settings are saved per model. In launch preview, Apply context writes immediately, and switching to custom opens the input fields while keeping the current values.
- **Removed the Codex Ultrafast option**: speed controls now offer only Standard and Fast. Previously saved Ultrafast preferences fall back to Standard.
- **Removed Pelican intelligence testing**: the testing entry and its background functionality are no longer available; existing local test history is not deleted.
- **Models in the same catalog now share one compaction hash**: switching models is less likely to trigger compaction solely because the hash changed.

### Fixed

- **Fixed Windows freezing after an account switch while the tray menu rebuilt**: Cockpit now reads tray labels in the background and applies the native menu in one UI-thread pass, so switching accounts no longer waits on dozens of tray `set_menu` round-trips.
- **Fixed official GPT models appearing with only DeepSeek / Grok accounts in the pool**: an OAuth account bound solely for GPT image-generation forwarding no longer counts as GPT capability, so the API Service launch preview and profile model catalog only list models the chat accounts can actually serve, while the image-forwarding account keeps its credentials.
- **Fixed third-party upstreams rejecting the same thread after switching models**: DeepSeek, Grok and similar upstreams no longer fail the next turn on replayed history.
- **Fixed strict Responses upstreams such as DeepSeek rejecting replayed tool calls**: missing tool-call IDs no longer cause the upstream to reject the request.
- **Fixed scrolling in Codex account forms moving the dialog off screen**: adding or editing API Keys and switching providers now keep their dialogs anchored, with long forms scrolling inside and action buttons remaining reachable.
- **Fixed unresponsive Codex launch previews when reopened**: background configuration loading no longer blocks closing the dialog or unrelated actions; slow reads offer a timeout and retry.
- **Fixed context-limit errors through the Codex gateway being treated as disconnects**: overflow is handed to the client for normal context-limit handling instead of reconnect loops.
- **Fixed Antigravity personal-account quotas showing 100%, incorrect window rows, and incorrect GCP ToS badges**: personal subscriptions are no longer treated as GCP accounts based solely on their plan; accounts without a real project query quotas with an empty payload, aligned with the official IDE, and stale placeholder projects or orphaned GCP tags are cleared. Account cards show only the Claude and Gemini 5h / weekly windows; missing windows render as no data instead of full, distant reset times no longer turn quotas into 100%, and model variants are no longer mistaken for hourly or weekly windows. Failed window-summary refreshes keep eligible cached windows with a stale-data indication; manual batch refresh bypasses the short-lived API cache. ([#2326](https://github.com/jlcodes99/cockpit-tools/pull/2326))
- **Disabled update reminders now suppress automatic popups** even if remote policy requests one or an update check is already running; manual update checks remain available.
- **Fixed ordinary Responses providers losing per-model image-input controls**, including model IDs with uppercase characters.
- **`gpt-5.5` and later models now default to image input**: namespaced or suffixed IDs such as `openai/gpt-5.6-sol` are covered too, so the Provider Gateway no longer treats them as text-only and drops images when the per-model capability table is empty. `gpt-5.4` and earlier, `gpt-reserve`, `gpt-image-*` and non-GPT models keep their previous behaviour, and explicit switches (including a manual off) still win.
- **Fixed legacy vision settings of custom Responses providers being lost after an upgrade**: upgrades expand the provider-level vision switch into per-model capabilities and persist them, and gateway config generation also backfills the per-model table from the account/provider switch, so images are no longer silently removed.
- **Fixed missing quota progress tracks on stacked dashboard cards**, without changing horizontal layouts or quota values.
- **Transient connection failures no longer masquerade as account-pool exhaustion**: TLS, EOF and connection-reset failures retry within the configured limit, while genuine authentication, quota and pool failures keep their existing handling.
- **API-service background maintenance no longer overwrites Codex configuration you changed yourself**: it stops updating profiles whose managed connection fields were changed externally and preserves user model and context choices. Stopping the service restores credentials still owned by its takeover without replacing a later login or an externally modified profile.
- **Fixed Grok requests failing in mixed model routing**: requests use the route's bound Grok account without falling back to another account.
- **Fixed Grok requests failing with "no available account (1 candidate, 0 for every other reason)"**: the host and the local gateway disagreed on the Grok provider name, so Grok models were registered on Codex accounts and then filtered out by API-key scope; provider names are now normalized so Grok requests only match Grok accounts.
- **Fixed managed model catalogs not refreshing after an app upgrade**: managed catalogs now carry a generator version stamp plus a content hash, and startup rebuilds a stale or unstamped catalog in the background instead of waiting for an account switch; the rebuild keeps the existing model list and display names.
- **Deleting a Grok account no longer prevents other API-service members from serving requests**.
- **Fixed missing Grok accounts and empty platform-filter results in the API-service members dialog**: asynchronously loaded accounts appear immediately, and switching platforms updates the list correctly.
- **Fixed inconsistent Grok streaming tool names and arguments**.
- **Fixed Codex quota refresh dropping already-refreshed credentials when a Grok query is slow or cancelled**, and the badge now updates when the refresh finishes.
- **Fixed Grok gateway credentials keeping the wrong expiry and, after a failed sync, retaining an old token or restoring a deleted account**.

## [1.3.57] - 2026-09-18

### Added

- **The Codex client quota badge now follows the selected model**: instances bound to the API service show each model's own badge style and its own popover. Native GPT models keep the three side-by-side `Accounts / 5h / Weekly` pills, and clicking one opens the account-pool popover (plan breakdown, a Grok platform quota row, balance rows, and the available / abnormal / cooling footer); Grok models show `● Build 94%` — a short product name plus the remaining percentage — and clicking it opens a Grok quota popover (product row, account count, remaining percentage); DeepSeek shows `● 余额 ¥19.11` (`Balance ¥19.11`) and opens a balance popover that lists the total balance per currency. Switching models switches the style and the popover together, only quota the current model really has is rendered (windows without data produce no pill), and the temporary placeholder text shown while the model picker is open or the reasoning effort is changed is never treated as a model name, so the badge cannot jump to another model's style. The refresh button is unchanged and now also re-fetches the balance and Grok quotas alongside the account pool.
- **The API-service members dialog now picks accounts across platforms (all platforms by default)**: Codex and Grok platform accounts share one member list with identical row interactions — selection, priority, image policy (disabled by default), tag and request count — while the trailing tag reads `Grok` and the quota shows only GrokBuild. A new platform filter defaults to **All platforms**. Selecting a Grok account makes it an API-service upstream and brings in the model catalog automatically (`grok-4.6 / grok-4.5 / grok-4.3` by default, editable under Models & Capabilities); the account can also be used in mixed model routing. Credentials stay managed by the Grok account, tokens refresh automatically, and the local gateway still starts per instance. Grok accounts are added only from this entry; the Add-account dialog no longer offers a Grok tab.

### Changed

- **Reordered the Add-account dialog tabs**: the order is now **Official login → OAuth authorization → Token / JSON → API Key → Import**, with official login first and selected by default when the dialog opens.
- **The API-service popover now shows a balance line**: instances bound to the API service still show only the account-pool and quota badges at the bottom, and opening the popover now shows a single `Balance ¥xx.xx` line below the quota breakdown. The value sums the DeepSeek accounts in the API-service pool whose official balance endpoint is available, merged per currency, and the line is hidden when no such account exists. No total, granted or topped-up breakdown is shown.

### Fixed

- **Fixed context compaction using the previously selected model (for example gpt-5.5)**: when the account pool has no account that can serve official GPT models (for example a Grok-only pool), API-service and instance profiles now force local compaction, so compaction runs on the **currently selected model** instead of sending a remote compaction request that still carries the old model ID. Pools with an OAuth subscription account or with provider accounts that declare GPT shell slots (DeepSeek gateway mode) are unchanged.
- **Fixed official GPT models still showing when the account pool has no GPT capability**: the client model list for API-service and provider-gateway profiles now reflects only what the pool can actually serve — with an empty pool, or with only third-party accounts such as Grok whose catalogs contain no GPT/Codex names, the official GPT set is no longer injected (hidden client-internal entries remain). OAuth subscription accounts and provider accounts that declare GPT shell slots behave as before.
- **Fixed `GPT-5.6 Reserve` still showing when the account pool has no GPT capability**: the API-service profile catalog only appends the quota fallback entry (`gpt-reserve`) when the catalog already contains an official GPT model or the user explicitly listed it, and the pooled model list no longer keeps it when no account can serve official models — a pool with only DeepSeek / Grok accounts no longer offers it.
- **Fixed the Grok provider account taking an extra row in the accounts overview**: a Grok account added to the API service is now represented only by its Grok platform row inside **Add to API service**, and no longer also appears in the overview account list and counts (the members dialog still receives the full account list, so its selection state is unaffected).
- **Fixed GPT-named requests being silently answered by DeepSeek and losing tool calls**: DeepSeek provider accounts no longer expose Codex built-in model IDs (`gpt-5.6-sol` / `gpt-5.6-terra` / `gpt-5.6-luna`) as client-visible models, and existing mappings are migrated to DeepSeek official slugs plus the current catalog shells. A provider gateway also stops falling back to its default upstream model for an undeclared Codex/GPT model ID, so a GPT request is reported as unavailable instead of being answered by a non-GPT upstream that can only return raw text tool-call markup (for example DeepSeek's `<||DSML||...>`).
- **Fixed the DeepSeek balance badge overlapping the API-service quota badges after switching an instance binding**: switching the binding left the previous injection's host node and timers behind, so both badge rows were drawn on top of each other. API-service injection now cleans up a leftover balance host, and switching to a DeepSeek binding cleans up a leftover quota badge, so only the injection matching the current binding stays in place.
- **Fixed upstream content-moderation 4xx trapping a Codex thread in reconnect loops**: when an upstream such as DeepSeek returns a content-moderation 400/403 (`Content Exists Risk` and similar), the local gateway no longer forwards the raw error; it completes the turn with HTTP 200 and a clear notice that the turn was blocked and the model should be switched. Ordinary validation errors, quota and rate-limit responses are unchanged.
- **Fixed mixed model routing silently turning on "Launch at login" and "Start minimized"**: enabling an instance's third-party API routing also wrote `app_auto_launch_enabled` and `startup_minimized` into the global config, so both switches were turned on without telling you. Routing no longer touches those general settings and both switches are controlled only by you; the enable-confirmation dialog no longer says launch at login will be turned on.

## [1.3.56] - 2026-09-16

### Fixed

- **Fixed losing the current task after context compaction**: compaction now summarises the current task before continuing instead of resetting the context window and losing it.
- **Fixed Official login closing the client right after launch with no importable sign-in data**: the injected script path was not normalized on Windows, which aborted the client during startup. The path is now normalized, and when the injection does not take effect Cockpit falls back to the official native flow instead of failing the sign-in, so the default **Intercept the browser jump** switch works again.
- **Fixed multi-open instances failing to start after a Store version update (access denied / os error 5)**: a Store update moves the package while the stale path was kept, so every launch was rejected by Windows and only a manual **Reset path** recovered it. Cockpit now resolves the path from the registered Store package and retries automatically.
- **Fixed the PowerShell fallback dropping extra environment variables when a direct WindowsApps launch is denied**: the fallback now forwards the extra environment variables, including the `NODE_OPTIONS` used for temporary-login injection.
- **Fixed "the client is running but Cockpit reports it as stopped" after a Store version update**: process detection required the executable full path to match exactly, so a new package folder made the real PID unreadable. Store package paths are now treated as the same instance when they share the same package family and executable name (non-Store paths still require an exact match).
- **Fixed DeepSeek rejecting a whole turn because tool calls and their outputs were out of position**: DeepSeek validates tool calls by position — the calls of one assistant turn must stay contiguous and their outputs must follow that batch directly, otherwise the whole request is rejected (`No tool output found for tool call ...` when a message sits between a call and its output, and a missing `reasoning_text` when a parallel batch is split by its own outputs) and the thread cannot continue. Requests sent to DeepSeek now restore the order per batch: consecutive calls stay adjacent and their outputs follow the batch, while history that is already valid passes through byte-for-byte.
- **Fixed DeepSeek rejecting a whole request because replayed reasoning text was missing**: DeepSeek's thinking mode requires `reasoning_text` on replayed reasoning items. Requests sent to DeepSeek now restore that text, and every other request passes through byte-for-byte.

### Changed

- **Fixed "Official sign-in" always failing on the Store build of Codex with "the Store package folder may have been replaced by an update"**: Windows refuses to let processes outside the package execute the official client under `C:\Program Files\WindowsApps\...` (`os error 5` / `Access is denied`), and PowerShell's `Start-Process` goes down the same refused path, so the direct launch and its fallback fail together even though the path itself is perfectly valid — re-detecting the path can never fix it. When both fail, the launcher now falls back to a **package-identity activation** (`Invoke-CommandInDesktopPackage`), which carries `CODEX_HOME`, the isolated user-data directory, and the `NODE_OPTIONS` injection used by official sign-in into the real client, restoring multi-instance and "Official sign-in" on the Store build. The failure message now states the real cause and suggests repairing or reinstalling the Store build of Codex.
- **Store launch failures no longer surface a raw internal error string**: they now use the shared Windows operation dialog, which explains the cause and offers a **Re-detect path and retry** button, and the diagnostics can be copied together with the error.
- **Parallel tool calls are now disabled in requests to DeepSeek through the gateway**: this reduces the number of parallel batches that corrupt call and output order, and the batch-order restore covers histories that are already on disk.

## [1.3.55] - 2026-09-16

### Fixed

- **Fixed context compaction failing for DeepSeek accounts behind an instance gateway or the API Service**: starting with 1.3.53 the managed provider was written with the name `OpenAI`, so the client treated the upstream as official and sent compaction to DeepSeek, which does not support it — compaction always failed and the conversation could not continue, showing an error where compaction happens. The name is no longer `OpenAI`, so DeepSeek and other third-party upstreams use local compaction again, matching 1.3.51 and 1.3.52; configurations that already carry the old name are corrected automatically on the next start, and no rebinding is needed. Accordingly, official accounts behind the local gateway or the API Service use local compaction as they did in 1.3.52.
- **Fixed wakeups and Pelican tests failing after they were routed through the API Service**: starting with 1.3.54 scheduled and manual wakeups and Pelican test runs are handled by the same local API Service process, but the internal request still applied the direct-upstream path handling and turned the client path (`/v1/responses`) into the upstream path (`/responses`) before sending it to the service. The service only registers `/v1/*` routes, so wakeups ended in a 404 `endpoint not supported` and Pelican tests failed one step earlier, locally, with "only /v1 or /backend-api/codex paths are supported". Internal requests now keep the API Service's public path, so wakeups and Pelican tests work again while still sharing the service's account selection, token refresh, concurrency and quota-cooldown scheduling.

## [1.3.54] - 2026-09-16

### Added

- **Added an Official login flow that signs in through the official client and cleans up right away**: the add-account dialog gained an **Official login** tab. It prepares a one-off temporary profile under the app data directory the same way a blank multi-open instance is created, opens the official Codex client and lets that client perform a real sign-in. Clicking **Continue** inside that official client no longer jumps to your browser: the authorization URL generated by the official client is shown in the dialog with one-click copy, so you can paste it into any browser on this machine, or use **Open in default browser** to continue right there (the URL is generated entirely by the official client — Cockpit never rewrites, rebuilds or replaces any parameter and never takes part in the authorization callback or the token exchange; if it cannot be captured this time the dialog says so and the official client opens your browser as usual). The tab offers an **Intercept the browser jump and show the authorization URL here** switch, enabled by default; turning it off restores the official flow, where the client's own **Copy sign-in link** action is still available. As soon as Cockpit reads the credentials it closes that client and hard-deletes the temporary profile directory, the instance runtime directory and the macOS Keychain entry, so no credential copy is left behind, and it then refreshes that single account's quota and profile in the background, so no manual refresh is needed. Success, failure and cancellation all run the same cleanup, including when you close or cancel the dialog, and anything left behind by an unexpected exit is removed on the next start and by a cleanup sweep every 10 minutes afterwards. The default instance and multi-open instances are untouched, and the temporary profile never appears in the instance list.
- **The Codex API Service now runs automatic mixed routing across every account**: accounts are no longer filtered by type, so OAuth accounts, `OpenAI API Key` accounts, Chat Completions / DeepSeek accounts and other provider-gateway accounts all join the collection. The profiles bound to the service list the pooled models in the Codex model switcher with each model shown once and the GPT recommended set always first, so they can be selected directly: GPT entries follow the official client's recommended set with matching names (`GPT-6 Astra`, `GPT-5.6 Sol`, `GPT-5.6 Terra`, `GPT-5.6 Luna`, `GPT-5.5`) and the quota fallback is now shown as **GPT-5.6 Reserve**, while older compatibility models such as `gpt-5.4` still route for existing clients without appearing in the switcher. DeepSeek accounts follow the same rule as the DeepSeek gateway mode by listing exactly the models in the account's own model list (`DeepSeek-V4.1-Flash`, `DeepSeek-V4-Pro`) with the same three reasoning levels (low / high / max), and a DeepSeek account that owns a vision-capable model advertises image input on its models and automatically sends image requests to the vision model, so pictures still work when a text-only model such as Pro is selected. Requests try the native Codex pool first, models that only exist on a Chat Completions / DeepSeek account are translated to that provider's protocol and forwarded automatically, and when the first account fails before any response byte is sent the same model is retried on another account that provides it. The account picker no longer marks those accounts as unsupported, and the routing view is generated when the service starts without rewriting your saved configuration.
- **Getting the local account can now target any instance**: clicking **Get Local Account** still reads the account directly when only one instance exists, but when multiple instances are found (the default instance included) it lists them first and lets you choose which one to read, showing each instance's name, profile directory and running state. The default instance and multi-open instances are both read from their own profile using the same rules the official client stores credentials with (`auth.json` or the macOS Keychain), so accounts that only exist in a multi-open instance no longer have to be exported and imported by hand; when a read fails the error is shown inside the instance picker so another instance can be chosen right away.

### Changed

- **DeepSeek models in the Codex API Service now default to the highest reasoning level**: models pooled from DeepSeek accounts keep the official low / high / max levels but declare `max` as their default, both in the client model catalog and in the gateway model list. Together with the API Service enabling the `max` effort in the taken-over profile, a DeepSeek model that has no stored effort yet — or whose current effort is not supported by that model — starts at the highest level; an effort you already picked in the model picker is left untouched.
- **Taking over a profile for the Codex API Service now enables the `max` reasoning effort**: the Codex client's available reasoning efforts do not include `max` by default, so profiles taken over by the service now append `max` to `[desktop] enabled-reasoning-efforts` in that profile's `config.toml`, keeping every existing effort and its order and only writing the key when it is missing. Models that only declare low / high / max (such as DeepSeek) therefore offer all three levels in the model picker, matching the DeepSeek gateway mode.
- **Codex wakeups and Pelican tests now run through the API Service process**: scheduled and manual wakeups and Pelican test runs no longer open their own upstream connection; they are sent through the same local API Service that handles every other request, so account selection, token refresh, quota cooldown, per-account concurrency, retries and request logging are shared with the rest of the traffic. Turning the API Service off only closes the external entry, so wakeups and Pelican tests keep working and their runs show up in the API Service request log as **Internal scheduler**; the process stops together with the app.
- **Codex sign-in and account switching now store credentials the way the official client does**: the `auth.json` written to the desktop client on account switch now matches the official codex layout — OAuth accounts carry `auth_mode: "chatgpt"` with no leftover `type` field, `last_refresh` uses the official timestamp format and is omitted entirely (instead of written as `null`) when the update time is unknown, personal access token (`at-`) accounts keep the official credential-only shape, and both `auth.json` and its backup are restricted to owner-only (`0600`) permissions. OAuth sign-in now falls back to local port 1457 when 1455 is taken instead of reporting a port conflict. Quota and rate-limit-reset queries no longer pretend to be web requests: they send the official codex `User-Agent` (`Codex Desktop/<version> (<os> <version>; <arch>)`) and `originator`, and drop the web-only `Referer`, `sec-fetch-*`, `OpenAI-Beta` and `oai-language` headers.

### Fixed

- **Fixed automatic and manual compaction failing on DeepSeek instance gateways**: once an instance is bound to a DeepSeek provider gateway, its profile is taken over by the local gateway account, and that takeover removed the DeepSeek compaction fallback written on account switch, so compaction went through the remote `responses/compact` / `compaction_trigger` path. The gateway rewrites third-party reasoning into the official `summary` shape to stay compatible with official accounts, while DeepSeek requires the plain `reasoning_text` to be passed back in thinking mode, so the upstream rejected the request with `The reasoning_text in the thinking mode must be passed back to the API` and the conversation could not continue after a failed compaction. Taking over a profile for a provider gateway now writes the DeepSeek compaction fallback back into that profile (disabling `features.remote_compaction_v2` and enabling `features.token_budget`), so compaction returns to the local path. Startup recovery also writes it once when the gateway is still healthy and the profile is not taken over again, so upgrading does not require rebinding; switching away restores your settings from the existing backup.
- **Fixed compaction failing when the Codex API Service account pool contains DeepSeek**: DeepSeek has no server-side compaction — `/responses/compact` returns 404 and a `compaction_trigger` item only produces a plain message, while Codex remote compaction requires exactly one compaction output item, so any compaction request scheduled onto a DeepSeek account is guaranteed to fail, after first being rejected with `The reasoning_text in the thinking mode must be passed back to the API`. Profiles taken over by the API Service now switch compaction back to the local path (disabling `features.remote_compaction_v2` and enabling `features.token_budget`) whenever a DeepSeek upstream account exists in the account pool or in a routing channel. Only those two compaction keys are touched, so `service_tier`, web search and other settings of the official accounts in the same pool are unaffected, and disabling the API Service or detaching the takeover restores the exact pre-takeover values from the existing backup. The same applies to DeepSeek channels inside mixed model routing.

## [1.3.53] - 2026-09-14

### Changed

- **The Codex API Service provider now follows the official remote-compaction path**: its managed provider display name is written as `OpenAI`, matching the official client's provider capability check so automatic and manual history compaction use the remote `/responses/compact` flow. Existing managed profiles are reconciled as well, while requests still go through the configured local gateway and the selected upstream remains responsible for handling compaction.

### Fixed

- **Fixed incomplete historical tool calls breaking old Codex sessions on strict Responses upstreams**: Codex requests now repair missing `function_call` / `custom_tool_call` call IDs only when the call can be paired with its output, preserve existing IDs and replay namespaces, and remove anonymous orphan outputs instead of assigning synthetic `call_missing_output_*` IDs. This prevents old transcripts from failing with `No tool call found for function call output` through both the local API gateway and provider-gateway paths.

## [1.3.52] - 2026-09-14

### Added

- **DeepSeek instances now show the account balance under the composer**: instances bound to a DeepSeek account show a balance badge below the composer regardless of the start mode (gateway list, CDP injection, or official direct). Clicking it reveals the total, granted, and topped-up balances plus availability and currency, and the value can be refreshed manually. It comes from DeepSeek's official balance endpoint, refreshes every 60 seconds, and keeps the last valid value when a query fails. The badge follows the **Show API Service quota** toggle and is not injected while that toggle is off.
- **Instance gateways are now visible from the account overview**: the API service card shows an **Instance gateways** entry with the total count and an abnormal badge. It opens a read-only dialog listing every instance-level local gateway (provider gateway and mixed model routing) as a card that aligns the instance and live status (running / started but unreachable / port in use / stopped / not started) above the bound account, local address, protocol and upstream models, with a copy-address control on the address row and Restart and Stop stacked on the right. Long lists scroll inside the dialog body only, so the title, Refresh and Close stay reachable.
- **Instance gateways now recover after the host restarts**: provider gateway processes are rebuilt in the background at startup while the profile is still bound to a gateway account and the gateway had been started before (or the Codex instance is still running), with bounded retries and the failure reason shown in the instance gateway dialog. Their local port is now stored per profile, so a Codex instance that is still open keeps the same endpoint instead of pointing at a stale port; if that port is taken, a free one is picked instead.
- **Pelican tests now report token usage and 5-hour quota**: each account column shows the tokens consumed by that run plus the 5-hour quota consumed (or remaining when no delta is available), and the result detail dialog shows the remaining quota and reset time. Usage comes from upstream response headers when present and falls back to the account quota endpoint.
- **Statistics & Logs now show the Codex request speed**: every request log row shows the tier that actually ran (**Fast**, **Ultrafast** or **Standard**; other client-requested tiers such as **flex** are shown as their raw tier value), so it is clear which requests really ran in Fast mode. The value comes from the tier the upstream actually served, then the tier the client requested, then the tier the app injects for the current speed, so downgraded or standard requests are no longer left blank.
- **Codex account export and import now carry tags and groups**: exporting the **Cockpit Tools** format writes each account's tags, account name, account structure and folder (group) name, and importing that file restores the tags and grouping — an existing group with the same name is reused and a missing one is created from the file — so the same categories can be shared across devices and people. Files exported by older versions contain no such fields and import exactly as before; external formats such as `auth.json`, `sub2api` and `cpa` are unchanged.
- **Codex speed now supports the official Ultrafast tier**: the speed picker in the account overview, launch preview and instance form offers **Ultrafast** (official service tier `ultrafast`) next to Standard and Fast, and account switching and launching write the official client's current storage — the top-level `service_tier` key in `config.toml` (Fast writes `priority`, Standard writes `default`) while the legacy `[desktop] default-service-tier` and the persisted client state are kept — so the chosen speed survives a switch. The managed Codex model catalog advertises the tier for `gpt-5.6-sol` exactly like the official client, the API service forwards `service_tier: "ultrafast"` instead of dropping it, and request logs label it **Ultrafast** (cost estimates use the Fast-tier rates until an official rate exists).

### Changed

- **Model management is now off by default and is no longer switched on by mixed model routing**: the first launch after upgrading turns off any previously enabled **Model management**, restores the official model catalog and only does this once — afterwards the switch is entirely yours. Mixed model routing no longer touches that switch: the model catalog it needs applies only while the instance runs and is restored automatically when the instance stops or Cockpit exits, leaving other accounts and instances untouched.

### Fixed

- **Fixed third-party reasoning history breaking sessions moved to a strict Responses upstream or to an official account**: reasoning items returned by third-party providers (such as DeepSeek) carried the visible reasoning text in `content` and a non-official `encrypted_content` value, which the official Codex backend rejects with `Invalid 'input[i].content': array too long. Expected an array with maximum length 0` and `The encrypted content ... could not be verified`, so sessions used with those providers could no longer be continued through the official account or a direct Responses API key, including during automatic compaction. The local gateway now rewrites that text into a legal `summary`, leaves `content` empty and drops any `encrypted_content` that is not a real official signature on the response path for both streaming and non-streaming responses, through the API service and through provider gateways, so newly written history stays compatible; history written earlier is migrated once in the background at startup instead of being re-scanned on every account switch or launch, and that migration cleans both the history database and the session logs (`sessions` / `archived_sessions`), only reads reasoning entries and only backs up what it changes instead of copying the whole history database. Session logs that are still being written are skipped and picked up on the next start.
- **Fixed third-party accounts losing their own models after mixed model routing was used**: switching to a DeepSeek or other API key / provider account no longer has its model catalog overwritten by **Model management**, so the account's own models (such as DeepSeek Flash / Pro) show up again, and those account switches no longer clear the catalog you saved in model management.
- **Fixed account switching being blocked by mixed model routing**: mixed model routing now only applies while an instance is bound to a directly signed-in OAuth subscription account. Switching an instance (or the default instance) to a normal account, an API key account or the API service now turns the routing off automatically (channel configuration is kept) and releases its gateway, instead of failing the switch or the launch with a request to bind an OAuth account.
- **Fixed instance gateways surviving after their instance was closed**: instance-level gateways now only exist while the instance runs — closing the instance stops them and restores the takeover configuration, and they are no longer listed in **Instance gateways**. Gateways of running instances gained manual **Stop** and **Restart** actions (stopping a mixed model routing gateway also turns off that instance's mixed model routing while keeping its channel configuration).
- **Fixed leftover mixed model routing errors after deleting accounts**: deleting an instance's OAuth base account, or an API account used by one of its routes, now turns off that instance's mixed model routing automatically (channel configuration is kept) and releases its gateway, instead of repeatedly failing to recover the gateway and reporting an error unrelated to the deletion.
- **Fixed account switching and launching failing on instances with third-party API routing enabled**: the launch preview now saves the selected routing account as the instance binding whenever it differs from the instance's effective binding, so choosing a directly signed-in OAuth subscription account no longer fails with a request to bind such an account; the message also states how to fix the binding.
- **Fixed Open location and Open session file doing nothing for sessions on multiple instances**: the session manager used to ask for an instance ID through a native prompt, while the location column only shows instance names, so any wrong ID simply failed to open. The session manager now shows an in-app instance list and opens the instance whose name is listed in the location column, and any failure reason is reported inside that dialog. ([#2129](https://github.com/jlcodes99/cockpit-tools/issues/2129))
- **Fixed session names in the Codex session manager not matching the official client**: session titles now follow the official client's display rules — the display name the client keeps first, and the first message truncated when no title has been generated — instead of relying on `session_index.jsonl` alone, so untitled sessions no longer show as a raw session ID. Group headers now use the official project name as well, so renaming a project in Codex is reflected in the session manager.
- **Fixed sessions still showing in Codex after being deleted in the session manager**: moving sessions to the trash now goes through the official Codex delete flow, so they leave the official conversation list, the state database and the local session directory without restarting the client. When the official flow is unavailable, the previous file-based deletion is used and the result message states that Codex has to be restarted to sync.
- **Fixed Windows tray minimize stopping background quota refresh**: when any periodic account refresh is enabled, closing to tray now hides the main window instead of destroying its WebView, so the existing refresh scheduler keeps running. With all periodic refreshes disabled, the previous memory-saving WebView destroy behavior is preserved.
- **Fixed strict Responses upstreams rejecting replayed tool calls with `missing field call_id`**: Codex requests now repair historical `function_call` / `custom_tool_call` items that lack a call ID before forwarding, match the corresponding outputs to the synthesized ID, and preserve existing IDs. This covers both the local API gateway and provider-gateway paths.
- **Fixed HTTP-only custom Responses providers being ignored when model catalog sync is enabled**: a missing `wireApi` now defaults to Responses in the provider override check, and WebSocket-disabled custom providers keep their managed HTTP-only provider even when the model catalog is synced to Codex, so `supports_websockets = false` remains effective and Codex no longer attempts `wss://.../responses`.
- **Fixed Codex session affinity not failing over after a credential quota failure**: wrapper selectors now forward result notifications to the session-affinity selector, so a failed bound account is unbound and the next request can move to another eligible account. The routing form also lets Session Affinity be turned off while the service is running; only the routing save operation disables the control.
- **Fixed Windows Store Codex launches being reported as failed after the app actually started**: when the Store activation entry worked but the new process could not be matched, the launcher fell back to directly starting the protected `WindowsApps` executable and returned `ACCESS_DENIED (os error 5)`. The launcher now resolves PowerShell through `powershell.exe`, the absolute Windows PowerShell path, then `pwsh.exe`; treats an already-running Codex as success; skips direct execution of `WindowsApps` paths; and shows an actionable message instead of a misleading launch failure.
- **Fixed dialogs hiding content or actions at constrained window heights**: after dialog heights were capped, competing account-picker styles could disable body scrolling, while flexible body sections could still be squeezed to zero height. API service and group account-picker dialogs now keep every section at its content height and scroll inside the body with the header and footer visible, so totals, quota pools, configuration sections, and actions such as **Cancel**, **Save Collection**, and **Add Accounts** remain reachable. The Pelican result detail dialog also keeps its close action fixed while long result content scrolls independently.
- **Fixed valid project trust entries being deleted for non-ASCII (such as Chinese) project paths**: entries like `[projects.'E:\中文项目\店铺管理']` in Codex `config.toml` are valid TOML, but the config sanitizer treated any non-ASCII header as unsafe and removed the whole section (including from `config.toml.bak`), so those projects had to be trusted again. Only headers that are missing `]` or cannot be parsed as a TOML table are removed now, while valid Unicode paths and `\uXXXX` escapes are kept unchanged.
- **Fixed the official client asking to sign in again after switching between API and ChatGPT accounts**: the official `forced_login_method` restrict setting in `config.toml` allows only one login method, so accounts of the other type were reported as "Not logged in" even though the switch had written valid credentials. Switching now aligns that key with the account being written (API accounts → `api`, OAuth accounts → `chatgpt`) whenever the stored value conflicts with the credentials, and leaves configs that never set the key untouched so the official client keeps detecting the login method from `auth.json`. ([#2209](https://github.com/jlcodes99/cockpit-tools/issues/2209))
- **Fixed the `preferred_auth_method` setting being left behind after switching to DeepSeek**: the key is now recorded together with the other DeepSeek temporary overrides and restored to the user's original value (or removed when the user never set it) after switching away, so returning to an official ChatGPT account no longer keeps the DeepSeek value. ([#1961](https://github.com/jlcodes99/cockpit-tools/issues/1961))
- **Fixed Windows Claude Desktop switching failing to back up the profile while its files were still locked**: before backing up, the switch now confirms the profile was really released by copying the Chromium-locked files (`Network\Cookies`, LevelDB `LOCK`, …) through the same path the backup uses, and if they are still held it force-closes the remaining Microsoft Store / MSIX `claude.exe` processes by package path (including Electron child processes such as the network service, and excluding the Claude Code CLI) before retrying. When the files remain locked the user gets a readable “quit Claude Desktop completely, then retry” message instead of the whole switch aborting with `os error 32`. ([#2161](https://github.com/jlcodes99/cockpit-tools/issues/2161))

## [1.3.51] - 2026-09-13

### Added

- **OAuth binding row in the launch preview**: API Key accounts get an **OAuth binding** row right above the force-refresh-token row, styled like the other rows, that shows the current binding and lets you bind or change it, plus an authorization-error badge and a **Re-authorize** action when the bound account needs it. The description states that after binding, launching is identical to a normal account and every OAuth capability is available (remote compaction, browser control, and more), while conversations still run on the current API Key provider. The model provider launch preview offers the same row and shares one binding dialog with the account overview.

### Fixed

- **DeepSeek model metadata now matches the official declaration exactly**: in official-direct and desktop-injection modes the client used to display capabilities borrowed from GPT models as if they belonged to DeepSeek (a fast tier and plan gating that do not exist), and the multi-agent capability and minimum client version differed from what DeepSeek declares. Instance catalogs now use the complete official `models.json` entries.
- **Built-in web search is disabled and conflicting settings are cleaned up when switching to DeepSeek**: previously the client could still issue web-search requests that the upstream does not support, and leftover reasoning-effort, compaction-prompt and service-tier settings in config.toml were forwarded to the upstream and could fail. Switching now disables the built-in web search per the official setup and temporarily removes those conflicting keys, restoring the original values on switch-away.
- **Fixed requests being rejected after switching a cross-provider thread to an official account**: when a thread alternates between DeepSeek and an official GPT account, reasoning items produced by the third party in its history made the official backend reject the request with an `input[i].content` validation error (`array_above_max_length`), breaking both normal turns and automatic compaction. Before forwarding to an official account the gateway now clears that field and drops reasoning items that only carry third-party reasoning text with no reusable reasoning state.
- **Fixed old threads failing after switching from the DeepSeek gateway to a plain account**: a thread used on a third-party provider keeps reasoning items with visible thinking text in its history, while an official direct account requires those items to be empty, so the whole request (normal turns and automatic compaction alike) was rejected after switching. Switching and launching now clean those history items up front, with a backup written first, and only for plain accounts that talk to the official backend (gateway-bound accounts keep the request-level cleanup).

## [1.3.50] - 2026-09-13

### Added

- **DeepSeek can bind GPT accounts for image generation**: enable it in the launch preview and pick GPT accounts, and image requests from the built-in Codex image tool run on those accounts while the conversation stays on DeepSeek.
- **Model providers gain the Codex launch preview**: starting a model provider now opens the same launch preview as the account overview (account, provider, models and usage, context management, and more) and binds the instance on confirm. DeepSeek picks its start mode there (gateway list / CDP injection / official direct).
- **Context management moves into the launch preview**: the Add account, Edit API Key, and model provider edit dialogs no longer expose per-model context; it is configured per instance in the launch preview.
- **DeepSeek auto-compaction fallback**: switching to DeepSeek writes a local fallback compaction config and switching away restores the previous values, leaving other accounts untouched.
- **Sponsor route changes are applied automatically**: when a sponsor's base URL changes, saved providers and accounts are rewritten to the new address (APIKEY.FUN now serves apikey.fan).
- **Per-account concurrency for the Codex API service**: limit how many sessions one account can run at once; full accounts fail over to idle ones and a timed-out wait returns a readable reason.

### Changed

- **More stable dialog sizing**: dialog sizes no longer depend on the CSS bundle order, and tall dialogs scroll inside the body so the title and action buttons stay reachable.
- **Pelican testing matches the local API service**: requests use the same client fingerprint as the local API service, reducing the chance of upstream risk-control flags.

### Fixed

- **Fixed image requests being rewritten to the provider model in the instance gateway**: image requests executed by ChatGPT accounts are no longer renamed to the provider model and rejected upstream.

## [1.3.49] - 2026-09-12

### Changed

- **Let DeepSeek model lists be user-defined with per-model image support**: the default models are now the official `deepseek-flash` (DeepSeek V4.1 Flash) and `deepseek-v4-pro` (legacy names keep working), and the model list comes from account data, so upstream models can be added or removed freely and image input can be toggled per model (official Flash defaults to on, custom models default to off). The model list, image support, and thinking levels flow into both the local gateway listing and the CDP-injected model list.
- **Focus the DeepSeek provider dialog on the selected protocol**: under Responses only the model catalog and the per-model image switch remain, while the provider-level image toggle, the image model list, and the image routing model are hidden. The context column now uses the same presets as Codex (follow official / 516K / 1M / custom).
- **Compare Pelican results side by side**: tests open a compact dedicated result dialog with one email column and canvas per account. Progress, failures and retries stay inside each cell; failed cells expose compact error, retry, and raw-reply actions, while successful cells open the HTML preview directly. Browser opening remains available from the detail dialog.
- **Open Pelican results in the browser**: a one-off local address (random port, random path, expiring after 15 minutes, at most two at a time) serves the result page. The page injects a CSP plus a sandbox lockdown script that disables networking, WebRTC, and dialog APIs, and the listeners close when test data is cleared.
- **Preserve OpenCode Go conversation sessions**: provider gateway requests now forward an existing `x-opencode-session` or derive it from the client's session identity, with an opaque fallback when no identity is available.

### Fixed

- **Preserve the selected DeepSeek thinking level**: switching accounts or starting an instance no longer resets the reasoning effort to `high`, so the `low` / `high` / `max` level chosen in Codex is preserved.
- **Narrow the scope of CDP injection changes**: model list detection now requires real model descriptors, so queue, thread, and other generic arrays are left untouched, and the default model is written back only when the user explicitly switches models, which reduces backend writes during a running turn. The injected script also no longer throws at the end of every run because of a removed constant, restoring model-switch state reporting over CDP.

## [1.3.48] - 2026-09-11

### Changed

- **Strengthen cross-platform regression checks and release gates**: PR validation now runs the TypeScript, release-script, Go sidecar, and core Rust regression suites, with platform-specific checks before Windows, Ubuntu x86_64 / ARM64, and macOS Intel / Apple Silicon / Universal builds.
- **Improve security reporting and code scanning**: replace the placeholder vulnerability guidance with an actionable reporting policy, clarify credential redaction requirements, and include the Go sidecar in CodeQL analysis.
- **Align release documentation with the actual workflow**: document the current multi-platform assets, Tauri updater signing, target manifests, legacy `latest.json`, `SHA256SUMS.txt`, and Homebrew Cask process.
- **Improve release state management**: keep releases in draft until all platform assets and verification files are ready, preventing an incomplete latest release from being published after a failed build.
- **Unify Codex API provider configuration**: API Key accounts now use their saved model provider as the canonical source for endpoints, keys, model catalogs, protocol and Responses WebSocket settings. The API Key editor displays the provider's protocol and WebSocket state, while provider configuration remains managed in the model provider editor. The Add Codex Account and Edit API Key dialogs now match the model provider dialog width.
- **Make the bundled sidecar the sole production Codex API gateway**: remove the retired in-process legacy gateway and its rejected-field retry path from production, while keeping the shared transport helpers needed by tests. API Service requests now use one consistent routing, account selection, quota handling, and upstream error payload path.
- **Improve Codex API transport and failover behavior**: Responses streams preserve official nested error details and sequence numbers, handle split CRLF frames, and retain WebSocket prewarm follow-ups and named tool outputs. Capacity and `model_not_found` failures can rotate accounts correctly, permanently rejected OAuth credentials stop retrying, canonical request sessions can populate custom headers, unsupported Unicode regexes are removed from Codex tool schemas, and the `gpt-image-2.5` variants are recognized. Cockpit-specific API-key scoping, instance gateways, Responses Lite, Agent Identity, and the existing `gpt-5.5` / `gpt-image-2.5` image defaults remain unchanged.
- **Remove legacy Codex fingerprint and client-policy controls**: remove local device/session/full fingerprint rewriting, official-client-only restrictions, third-party-client exceptions, related account settings, and sidecar metadata projection. Legacy fields remain readable for backup/import compatibility; API-key authentication, account scoping, account credentials, Agent Identity compatibility, import/export, and instance-specific gateways remain available.
- **Keep API Service request logs and timeout settings focused on the single gateway**: remove obsolete New/Old mode labels and filters, and describe the remaining timeout controls as stream timeouts.
- **Keep startup responsive while persisting platform layouts**: hydrate durable UI preferences in the background, serialize saves, protect newer revisions from stale windows, and show an in-dialog retry action when loading or saving fails. Platform-layout migrations no longer create misleading writes during startup.

### Fixed

- **Preserve Grok CLI accounts during index recovery and listing**: recover missing, empty, or damaged indexes from encrypted account details without deleting accounts, rewriting newer data, or silently dropping unreadable credentials. Recovery runs off the UI thread with single-flight protection and bounded timeouts, and failures retain the original data for retry.
- **Preserve custom platform ordering across updates**: migrate existing layouts to durable storage, reconcile newer saved layouts without overwriting changes made during startup, and load preferences without blocking the first screen.

## [1.3.47] - 2026-09-09

### Added

- **Add Pelican tests for Codex accounts**: run the same editable prompt across selected accounts in parallel, inspect generated results and HTML previews, retry failed accounts, manage account tags, and automatically or manually clean up test records and generated files.
- **Configure the API Service image-generation model**: choose `gpt-image-2.5` or `gpt-image-2`, or enter a custom image model from the service panel or a dedicated settings dialog opened above Force Refresh Token in the launch preview. New and existing configurations default to `gpt-image-2.5`, and changes are applied to image generation and editing requests after saving.

## [1.3.46] - 2026-09-09

### Changed

- **Route image-generation requests through `gpt-5.5` by default**: the official ChatGPT account channel no longer reliably accepts `gpt-5.4-mini` as the base model for this image path, so the previous transformed request could be rejected upstream with an incompatibility error. The local API Service now uses `gpt-5.5` as the Responses base model while keeping `gpt-image-2` as the image tool model.
- **Improve Codex protocol compatibility**: normalize tool schemas by removing unsupported JSON Schema dialect metadata, sanitize tool names for Codex upstream rules, recover uniquely identifiable tool namespaces, preserve `service_tier` and cache-write token usage, explicitly forward omitted function-tool `strict=false`, and classify retry-advised server errors as eligible for Codex account failover.
- **Harden Codex failure and collaboration handling**: simplify large constant tool-schema unions, detect silent zero-token `response.incomplete` terminations, keep quota failures scoped to the affected credential, and restore dotted collaboration tool names after multi-agent optimization.

## [1.3.45] - 2026-09-08

### Fixed

- **Keep DCP-injected quota data aligned with the Cockpit account pool**: quota snapshots now carry account plan types, transient account-file refresh or read failures preserve the last valid quota, and `0/0` is shown only when the account pool is confirmed empty. This prevents the injected quota panel from flickering between valid data and “no quota stats”.
- **Prevent Windows crashes from stack overflow during Codex quota refreshes**: reduce main-thread stack usage during quota refreshes to prevent unexpected application exits during manual or automatic refreshes. Quota history and existing post-refresh behavior are preserved.
- **Show the usage statistics area only on the Statistics & Logs tab**: the Service Overview, Client Key, Account Pool, and Models & Capabilities tabs no longer repeat the range picker, metric cards, or trend chart.
- **Show account recovery feedback inside the account-issues dialog**: successful recovery now reports its result in the active dialog. Recovering the full collection also clears stale aggregate pool diagnostics left by older Sidecars, while single-account recovery preserves unrelated account issues.

### Changed

- **Prioritize manual Codex quota refreshes with bounded resource usage**: manual and background refreshes have independent lanes, each with at most one active account and sixteen queued accounts; duplicate requests for the same account share one refresh. Manual refreshes defer not-yet-started background work from the current round until the next round without interrupting requests already running. Queue waits and execution each have a two-minute timeout, task resources and waiters are released on completion, and busy, timeout, and interruption messages are localized.
- **Run mixed-routing monitoring only for enabled instances**: enable monitoring when mixed routing is configured, stop its background checks and automatic recovery when disabled, and leave unrelated instances and the independent API Service untouched. Disabling a route does not interrupt an active Codex session; its configuration changes take effect on the next launch through Cockpit.
- **Restore API Service process monitoring and guarded recovery**: detect unexpected Sidecar exits and retry recovery within the existing limits while the service is enabled. Port cleanup checks the Sidecar command line and parent ownership before stopping a process; manual restart, request retries, and account-pool failover remain available.
- **Restore mixed-routing configuration cleanup on exit**: restore inactive previously managed profiles on Cockpit exit while preserving profiles still used by running Codex sessions. Ordinary profiles without mixed routing are not included in its process checks.

## [1.3.44] - 2026-09-08

### Changed

- **Restore earlier API Service behavior following Windows crash reports**: return Sidecar exit handling and port cleanup to their 1.3.42 behavior in response to reports of the main application exiting while API Service was running in 1.3.43.
- **Restore Codex API Service process-status behavior from 1.3.42**: remove the per-second Sidecar exit monitor and automatic restart triggered by process exits or status reads. An unexpected Sidecar exit is reported when status is read; manual restart, existing request retries, and account-pool failover remain available.
- **Restore API Service port cleanup behavior from 1.3.42**: remove Sidecar command-line and parent-process ownership checks. Startup handles a detected old service as before; the existing Clear Port action terminates processes occupying the configured port and restarts the service if enabled, retaining the existing port-fallback behavior and confirmation text.

### Added

- **Separate Codex context settings from model management**: ordinary accounts follow the official model catalog by default and use the Cockpit catalog only after the user explicitly enables and confirms model management. Enabled catalogs can add, remove, reorder, and adjust models but no longer update automatically with the official catalog; a one-click reset restores the current release's Cockpit default model list, order, reasoning levels, and default model, with no disk changes until Apply Configuration is confirmed. Model management no longer sets per-model context windows or compaction thresholds, and legacy overrides are removed automatically. The standalone compact Context Management dialog offers Follow official, `516K / 460K`, `1M / 900K`, and Custom options, writes overrides through the current Codex instance's official top-level settings for every account in that instance, preserves them across account switches, and removes them when returning to official defaults.
- **Custom ordering for Codex visible models**: model rows can now be reordered by dragging, and newly added models are inserted after models from the same source. The Codex model picker follows the saved order after the next launch through Cockpit.
- **Preserve Team quota history for Business accounts** ([#2293](https://github.com/jlcodes99/cockpit-tools/pull/2293)): after an account moves to usage-based Business mode, the last Team quota and expected reset times remain visible. Historical data is isolated by user and workspace and is clearly marked as a local snapshot rather than currently available quota.

### Fixed

- **Support the Homebrew 6 Cask installation flow** ([#2279](https://github.com/jlcodes99/cockpit-tools/pull/2279)): remove the deprecated URL verification argument and migrate post-install quarantine cleanup to `postflight_steps`, preserving existing installation behavior without deprecation warnings.
- **Preserve per-execution WebSocket usage accounting** ([#2292](https://github.com/jlcodes99/cockpit-tools/pull/2292)): every execution on a long-lived Responses WebSocket connection records and deduplicates its own token usage while retaining account attribution; failed handshakes and token-limit blocks continue through the existing diagnostics path.
- **Fix Antigravity GCP ToS account eligibility and state loss during switching** ([#2286](https://github.com/jlcodes99/cockpit-tools/pull/2286)): account switches and instance launches prepare GCP ToS and project metadata before injection, encode the OAuth metadata correctly, and preserve existing IDE model, feature, and history caches. GCP ToS accounts are identified in the account UI, and switching synchronizes credentials to existing Antigravity and Antigravity IDE data directories.
- **Fixed Codex API Service account recovery remaining unavailable or appearing stuck**: account recovery no longer waits on durable state writes, ignores stale failures from requests that started before recovery, uses per-account progress feedback, and returns a visible timeout instead of leaving the dialog busy. Accounts and API keys are preserved. Normal Sidecar stops prefer a graceful exit where supported.
- **Fixed third-party API routing being impossible to disable**: disabling routing now persists an explicit off state while retaining channel configuration, so reopening settings or changing the bound account no longer enables it again. Running instances apply the change on the next launch through Cockpit without interrupting the current session.
- **Fixed instant voice under mixed routing**: voice call setup and realtime control connections now use the same local gateway and account. Exiting Cockpit no longer restores profiles for Codex instances that are still running, avoiding subsequent `401` failures in the active session.
- **Fixed missing Fast and Ultra options for third-party GPT models**: known GPT models with a channel prefix retain the corresponding reasoning levels, speed tiers, and context capabilities while continuing to follow the user-saved model order.
- **Fixed draft and notice state in model-routing configuration**: refreshing accounts no longer overwrites unsaved channel configuration, channels with no selected models can be saved, and the account-switch preview now shows its save-success notice correctly.

Thanks [@we1jia](https://github.com/we1jia) for the contribution ([#2259](https://github.com/jlcodes99/cockpit-tools/pull/2259)).

## [1.3.42] - 2026-09-07

### Fixed

- **Recover Codex API Service capacity failures before output starts**: HTTP and WebSocket requests retain their initial handshake events while retrying temporary model-capacity failures within the existing retry budget. Failures after output starts are reported without replaying generated content.
- **Keep capacity failures separate from account quota exhaustion**: temporary capacity failures no longer cool down healthy accounts and are returned as retryable server errors; quota, authentication, and policy failures retain their existing handling.
- **Keep Codex API Service OAuth identity headers consistent**: the outgoing `Version` header now matches the `User-Agent` version. API Key passthrough and instance-specific provider gateways remain unchanged.
- **Recover Codex accounts with usable Credits**: accounts with positive or unlimited Credits remain eligible when regular quota windows report zero, while accounts with confirmed exhausted regular quota and no usable Credits enter API Service cooldown.
- **Expand local account-pool recovery**: recoverable scheduler and quota-cooldown states can be restored when the pool has no selectable account, manual recovery can clear the selected account's local cooldown state, and removing an account from API Service clears its runtime scheduler and quota state.
- **Repair Codex profile configuration safely**: invalid `config.toml` files are restored from a valid sibling backup when possible, quarantined when recovery is unavailable, and valid UTF-16 files are rewritten as UTF-8 so account switching, launch, and provider configuration can continue.
- **Release abandoned Codex refresh locks promptly**: a token-refresh lock whose owner process has exited is reclaimed immediately, while a live owner is still protected from lock stealing.

## [1.3.41] - 2026-09-06

### Changed

- **Align the model-list manager dialog with the Codex model configuration dialog**: use the same desktop width and height limits, and let the model rows fill the available dialog space so the full catalog remains visible and scrollable.
- **Default usage statistics to the last 7 days**: API Service and session-management usage details now open on the most recent seven days while retaining daily, weekly, monthly, and custom range selection.
- **Remember the last selected statistics range**: API Service, the service settings dialog, and session usage details now restore the user's daily, weekly, monthly, or custom date selection; preset ranges are recalculated against the current date.
- **Add a statistics and log-detail refresh action**: the Statistics & Logs panel can now refresh the current range and request details without clearing statistics, resetting filters, or changing the current page.
- **Add usage trend charts to API Service and session management**: API Service shows a responsive hourly/daily trend for request-log tokens, request count, and estimated cost, while session management shows daily token and request trends from its existing session-log summary.
- **Unify the visual style of Codex statistics and session management**: use a hero summary, input/cache/output metric cards, rounded gradient trend chart, and session-item layout; add the floating tooltip, vertical indicator, node highlight, and multicolor metric hierarchy; session trends run chronologically, with token badges shown only for positive points that do not collide, while edge labels stay inside the chart without changing data sources or actions.
- **Use the official Astra display label**: show `6 Astra` consistently in the managed model catalog and API Service while keeping the request model ID as `gpt-6-astra`.
- **Add the official experimental context-management switch (off by default)**: it can be enabled from Codex Settings, Quick Settings, or the current Codex configuration; turning it off removes this experimental setting and returns to the official default behavior. Fully restart Codex after either change; the switch does not alter the context window, compaction threshold, or API Service.
- **Clarify the experimental switch label**: the UI now shows `Enable experimental_mode = true (experimental context management)`, matching the official configuration item that is written.

### Fixed

- **Fixed single-account recovery clearing every account's health state**: recovering one account from the abnormal-account dialog now clears only that account's scheduler and pool diagnostics while leaving other abnormal accounts visible.
- **Update Codex client identity fallback and preserve API Key passthrough headers**: OAuth fallback headers now use the current `0.153.4` baseline, while API Key HTTP and WebSocket requests retain the downstream client's `User-Agent` and `Originator` instead of being rewritten to the old `0.146.0` identity.
- **Automatically recover accounts blocked by Sidecar scheduler state**: API Service now treats `auth_available=false` scheduler cooldowns as recoverable pool failures, so an all-unavailable account pool can enter the automatic recovery path instead of requiring manual reset.
- **Align injected quota badges with API Service effective windows**: when the weekly quota is exhausted, the CDP-injected 5-hour badge now follows the API Service and reports 0 instead of summing raw account values above 100%.

## [1.3.40] - 2026-09-05

### Added

- **Persistent manual Luna Reserve option**: API Service and Codex managed catalogs expose `gpt-reserve` even when no account is currently eligible, without automatically selecting it, changing the default model, or fixing a compaction threshold. Requests retain the `gpt-reserve` ID and select only OAuth accounts within the current API key's scope whose regular allowance is unavailable, reserve allowance is allowed, and server banner is `luna_reserve`. If no account qualifies, the request fails without switching to ordinary accounts or other models. Explicit model access restrictions still apply, and disabling managed model visibility returns visibility control to the official client.

### Changed

- **Restore one retry after an expired Codex OAuth token**: Codex Alpha Search now refreshes the selected Home credential and retries once after an upstream `401`, matching the normal Codex request recovery behavior.
- **Automatically recover temporarily unavailable local-access accounts once before retrying**: when an account pool has candidates but none can be selected, Cockpit Tools resets their runtime scheduler state and retries the original request; if the retry still finds no usable account, the response explains that automatic recovery was attempted.
- **Persist disabling third-party API routing from the confirmation action**: turning routing off now saves the disabled state immediately while leaving the current running session untouched; the change takes effect on the next Codex launch.
- **Isolate Codex session affinity by API key scope**: the same Codex session no longer reuses an account binding created under another client API key, preventing a restricted key from being routed to an account outside its scope.
- **Return Codex model capabilities by client version**: the model catalog now filters incompatible `max`/`ultra` reasoning efforts by `client_version` while preserving official model aliases, context windows, priorities, service tiers, and supported reasoning levels; Astra uses the confirmed official capability template.
- **Completed the Codex API Service HTTP, Responses, and WebSocket paths**: added the Codex client-model route, Responses/WebSocket streaming events, connection keepalive and Ping, upstream event and quota-header merging, handshake `Retry-After` handling for quota errors, and compatibility fallback when local upgrades fail.
- **Supported Codex multi-agent and forked sessions**: added compatibility for the `collab_spawn` delegation marker, orphan delegation, fork/subagent session hierarchy, and parent/child session identity so collaborative requests continue on the correct session.
- **Improved Claude/OpenAI protocol translation**: corrected tool-call and `tool_result` ordering, tool adjacency, JSON Schema `required` strictness, reasoning text delta/summary mapping, and preservation of Codex-to-Claude cache-write usage.
- **Strengthened Codex authentication, scheduling, and quota-state consistency**: improved OAuth refresh and `401` retries, concurrent refresh merging, model-level cooldown and quota-exhausted state, post-retry error attribution, alias/subagent selection, and candidate-account fallback to avoid cooling accounts for recoverable requests.
- **Completed streaming usage and diagnostics**: separated first-packet timing from effective TTFT and added stream-mode markers, WebSocket response observation, retry-scoped response headers, and request-level diagnostics for more accurate quota and failure reporting.
- **Kept non-Codex model catalogs independent**: this API Service sync updates only Codex model entries and the shared low-level capabilities required by Codex, without overwriting other providers' model configuration.

## [1.3.39] - 2026-09-05

### Added

- **GPT-6 Astra Ultra reasoning support**: Astra now advertises and accepts the `ultra` reasoning effort in the model capability catalog and API requests, matching the official client.

## [1.3.38] - 2026-09-05

### Added

- **Claude Desktop login component uninstall**: the Claude account dialog can now remove the locally downloaded Electron sign-in runtime and unfinished login profiles to free disk space without deleting saved Claude accounts.
- **6 Astra model compatibility**: exposes the official `gpt-6-astra` model ID and `6 Astra` display name across the API Service, account switching, visible-model catalog, wakeup presets, and provider sidecars; it is listed first in those model lists, with the 1.05M context window, `max` reasoning effort, Fast-tier metadata, and local cost estimation. It remains opt-in at selection time and does not change the default model.

### Changed

- **Improved Claude sign-in component cache management**: the uninstall area is now a dedicated cache card that shows actual disk usage and separates the description, confirmation actions, and button layout; storage calculation runs in the background without blocking the account dialog.
- **Disabling the visible-model catalog now restores official model visibility**: saving the setting off removes the active `model_catalog_json` override and Cockpit-managed catalog state, while leaving any user-owned catalog file untouched; the official Codex client then determines model availability from its own account permissions.
- **Generated 2FA codes are retained in query history automatically**: entering a valid 2FA secret in the 2FA manager or an account-note dialog now adds it to recent queries as soon as a one-time code can be generated, even if the account note is closed without saving; query history is no longer automatically evicted after 50 entries.

### Fixed

- **Fixed Claude Gateway mapping dialogs becoming misaligned when toggling the 1M context checkbox**: the custom checkbox now has its own positioning context, keeping mapping rows and dialog content stable when the 1M option is clicked or enabled. ([#2229](https://github.com/jlcodes99/cockpit-tools/issues/2229))
- **Fixed mixed model routing configurations being rejected by the internal `__provider_gateway__` identifier**: internal Provider Gateway binding markers are no longer treated as user-facing route namespaces or account IDs, allowing valid OAuth subscription bindings and API Key routes to be saved and launched successfully. ([#2222](https://github.com/jlcodes99/cockpit-tools/issues/2222))
- **Fixed official-session and international quota-request issues for imported CodeBuddy accounts**: international CodeBuddy billing requests now include the required `User-Agent`, and JSON-imported CodeBuddy, CodeBuddy CN, and WorkBuddy accounts preserve `expires_at` so switching to the official client does not immediately invalidate the session. ([#2194](https://github.com/jlcodes99/cockpit-tools/pull/2194))
- **Fixed Responses Lite compatibility for API Key upstreams**: API Service now normalizes the Responses Lite request headers and tool-call parameters sent to API Key upstreams, reducing upstream rejections in multi-turn requests. ([#2169](https://github.com/jlcodes99/cockpit-tools/pull/2169))
- **Fixed Windows toolbar controls being covered by the drag layer**: toolbar buttons remain fully clickable after the window is scrolled. ([#2187](https://github.com/jlcodes99/cockpit-tools/pull/2187))
- **Codex API Service no longer cools accounts for upstream transport failures**: DNS failures, offline connections, and connection-refused errors remain retryable without changing account or model cooldown state.

## [1.3.36] - 2026-09-02

### Added

- **Automatic Codex takeover restoration on startup**: when enabled, Cockpit Tools restores the last active Codex proxy takeover and visible-model configuration during launch, with a Settings switch to control the behavior.

### Fixed

- **Fixed existing Codex context settings being removed when saving visible models, model routing, or a copied instance**: catalog-only and routing saves now preserve existing `model_context_window` and `model_auto_compact_token_limit` values in `config.toml`; profiles that did not configure them remain on the default behavior, and failed transactions restore the previous values.
- **Fixed Provider Gateway cleanup affecting model catalogs and default models it did not own**: cleanup now runs only when Provider ownership state or an explicit legacy Provider catalog is present; enabled experimental catalogs are reapplied after routing is disabled, normal exit cleanup, startup rollback, or watchdog fallback. Enabling an experimental default also records the original `model` state first so disabling restores the prior value or the original unset state.

### Upgrade Notes

- If an affected version already removed these fields, Cockpit Tools cannot determine whether the previous values were `1M/900K`, `516K/460K`, or custom values and will not guess. Restore the original values in `config.toml`, or open **Codex Settings → Visible Models → Manage** and reselect the context and compaction preset or custom values for the affected models, then restart Codex and verify with a new task.

## [1.3.35] - 2026-09-01

### Added

- **Mixed model routing for Codex Desktop**: Codex instances can optionally route selected models or namespaces to configured third-party API providers while keeping official subscription models on the official route. The launch preview now provides the routing switch, provider/model selection, and synchronized model visibility.
- **DeepSeek V4 Flash Vision support**: The dedicated `deepseek-v4-flash-vision-exp` model is now exposed with image-input metadata, allowing Codex to send `input_image` content through the native and provider-gateway paths.
- **Cursor quota-failure filtering and batch deletion**: quickly find accounts whose quota lookup failed and delete all filtered failures in one action.

### Changed

- **Codex API Service account issues now use an account-only view**: the dialog no longer shows a separate pool-level summary; every unavailable account shows the affected model and failure reason, with per-account or bulk recovery when available.
- **Unified account-add dialog sizing across platforms**: desktop dialogs now use the same 760px wide-dialog baseline as Codex while continuing to fit the available width on mobile screens.
- **Mixed-routing lifecycle isolation**: third-party provider gateways are managed per Codex profile, and disabling routing or stopping a profile restores the Cockpit-managed `config.toml` state. Aborted or failed launches also perform the same fallback cleanup.
- **Coalesced tray-menu rebuilds**: duplicate rebuild requests within a 150 ms window are merged, reducing repeated disk reads during account changes.
- **Sidebar layout survives updates**: the layout is persisted to `ui_preferences.json` in the data directory and restored after upgrades, including remapping legacy platform entries.

### Fixed

- **Restored WorkBuddy, CodeBuddy, and CodeBuddy CN quota queries against current official clients**: OAuth and refresh headers, WorkBuddy endpoints and versioned login parameters, personal and enterprise billing payloads, response parsing, unlimited quotas, and WorkBuddy's shared sign-in file layout now follow the latest official behavior; failed refreshes preserve the previous quota snapshot.
- **Fixed Qoder OAuth completion leaving the dialog open without showing the account**: authorization now confirms that the new account is persisted and visible in the list before closing the dialog; list failures or a missing account keep the dialog open and report failure instead of showing a false success.
- **Fixed Qoder account switching on macOS reusing the previous in-memory session**: the current `Qoder IDE.app` main process is now detected and closed before credentials are injected and the default instance is relaunched.
- **Fixed Codex API Service activation ignoring the selected instance**: activating from a non-default instance now prepares and launches that profile instead of always changing and starting `__default__`.
- **Aligned ZCode quota queries with the 3.10.2 desktop client**: official source metadata and device identity headers are now sent so the service does not reject requests as `parameter error`; numeric-string balances and reset timestamps are accepted, and a successful no-plan response preserves the plan label while clearing stale failures.
- **Aligned Devin/Windsurf quota-request metadata with the official client**: quota queries now read the installed product and Language Server versions dynamically instead of sending stale `1.0.0` placeholders that current servers can reject.
- **Aligned Claude Web quota parsing with the current official client**: the account manager now reads the `limits[]` usage envelope (including session, weekly, Sonnet-scoped, and extra-usage meters) returned by the installed Claude desktop client.
- **Fixed Codex API Service high-volume statistics repeatedly copying unbounded in-memory event history**: historical logs are now aggregated from SQLite as a stream, the runtime keeps only the latest 100 events, and persistence no longer duplicates the event list.
- **Expired Codex subscriptions are classified by effective plan**: expired Plus/Pro accounts now display and group as `FREE`, and local API Service free-account limits use the effective plan as well.

Thanks [@enenH](https://github.com/enenH) ([#2159](https://github.com/jlcodes99/cockpit-tools/issues/2159)), [@we1jia](https://github.com/we1jia) ([#2155](https://github.com/jlcodes99/cockpit-tools/pull/2155)), [@HUF457](https://github.com/HUF457) ([#2110](https://github.com/jlcodes99/cockpit-tools/pull/2110)), [@yifayun](https://github.com/yifayun) ([#2089](https://github.com/jlcodes99/cockpit-tools/pull/2089)), [@Jonesxq](https://github.com/Jonesxq) ([#1986](https://github.com/jlcodes99/cockpit-tools/pull/1986)), and [@TakaSoap](https://github.com/TakaSoap) ([#2056](https://github.com/jlcodes99/cockpit-tools/pull/2056)) for their contributions.

## [1.3.34] - 2026-08-28

### Added

- **Manual Codex OAuth Token refresh**: refresh an account's credentials from the account overview and review the result, failure reason, retry, or reauthorization action in a dedicated dialog.
- **Account-pool diagnostics**: when no account can handle a request, the account-pool dialog explains the selection result and provides recovery actions.
- **Per-account image-generation policy**: API Service account pools can enable or disable image generation for individual accounts without affecting text requests.

### Changed

- **Unified Codex authentication flow**: account overview, default and managed instances, API Service, and API Key OAuth bindings now use the same credential preparation, refresh, reauthorization, progress, and result handling.
- **Client authorization state is informational**: an observed client login-page redirect no longer blocks switching or API Service use; an explicit upstream authorization revocation remains the highest-priority state.
- **OAuth authorization follows the official desktop entry point** and remains usable without a local Codex client; browser authorization now allows up to 10 minutes, and the client-version default can be managed remotely, cached locally, or overridden in Settings.
- **Profile isolation and quota refresh efficiency**: API Service and managed instances keep independent provider gateways, while batch quota refresh reduces repeated process probing and request contention.
- **Launch actions are recoverable**: users can cancel, retry, reauthorize, or skip eligible non-blocking failures from the active launch dialog.
- **Subscription information is labeled as “Subscription validity”** so it is distinct from Token expiration.

### Fixed

- **Fixed stale OAuth credentials being restored after reauthorization, switching, quota refresh, or profile synchronization**, preventing accounts from reverting to an older Token.
- **Fixed client login-page observations leaving stale or delayed account-card state**: the account overview now updates the recorded client status promptly and keeps it separate from API authorization failures.
- **Fixed account-pool errors being hidden after dispatch failures**: unavailable-account results now retain pool diagnostics and display localized recovery information in the account-pool dialog.
- **Fixed API 401 results being shown as API Service available**: the account status now reflects an actual upstream rejection.
- **Fixed account cards remaining in a loading state after cancelling a switch**.
- **Fixed text requests being rejected solely because image generation is unavailable**, and corrected affected controls that displayed browser-native gray button styles.

## [1.3.33] - 2026-08-27

### Changed

- **The account overview and managed instances now share the same Codex client launch experience**: “Switch and launch” from the account overview, the default instance, and managed instances now use the same launch progress and authentication-result presentation, including consistent `access_token` and `id_token` expiration, refresh, and reauthorization states. Authorization or launch failures can be retried from the same dialog, and the original launch resumes after reauthorization succeeds.

## [1.3.32] - 2026-08-26

### Changed

- **Codex OAuth accounts are no longer restricted by cross-instance occupancy**: the same account can be used by the default instance, managed instances, API Key bindings, and API Service without being blocked merely because another instance is using it.
- **Switching the default Codex instance is safer**: concurrent changes from development and production builds now report a conflict immediately, preventing one environment from reverting a switch completed by the other. API Service now closes the official client still using the default instance before taking it over.
- **Codex launch preview now shows OAuth token expirations**: standard OAuth accounts display the local expiration and relative remaining time for both `access_token` and `id_token`, including clear near-expiry and expired states.
- **Automatic quota refresh now processes accounts in sequence**: manual batch refresh keeps its existing concurrency, while background refresh uses a steadier request pace to reduce short bursts of rate limiting and connection contention.
- **Codex experimental-model context presets now use compact labels**: preset values and compaction thresholds use a shorter format to reduce crowding in the model editor dialog.

### Fixed

- **Fixed older Codex OAuth credentials overwriting newer tokens**: account switching, reauthorization, instance launch, and local credential synchronization now prefer newer valid credentials, preventing an account from reverting to stale tokens and encountering remote revocation or sign-in failure again.
- **Fixed Codex clients starting with an expired `id_token` and then redirecting to sign-in**: default instances, managed instances, and API Key accounts bound to OAuth now refresh an expired or near-expiry `id_token` before launch. If no valid token can be obtained, the shared reauthorization flow is shown; managed-instance flows open the OAuth dialog directly and resume the original instance after authorization succeeds.
- **Fixed authorization state becoming inconsistent after binding OAuth to a Codex API Key or API Service**: bound accounts now show authorization issues with a direct reauthorize action, and reauthorized credentials are synchronized to API Service. Accounts with a usable `access_token` remain available to API Service and are not counted as failed accounts.
- **Fixed stale account state remaining visible after OAuth reauthorization**: the account list, current account, and API Service binding state update immediately after authorization and can no longer be restored to their pre-authorization state by an older response that finishes later.
- **Fixed Codex client launch failures still being reported as a successful account switch or API Service activation**: launch failures now retain a clear error result and retry action instead of treating a completed credential change as proof that the client is usable.
- **Fixed Codex local import sometimes using stale OAuth credentials**: OAuth accounts are imported from the official credential store, including macOS Keychain, while API Key, Agent Identity, and personal access token imports retain their existing behavior.
- **Fixed Codex API Service text tests being blocked by image-capability checks for some accounts**: ordinary text tests no longer advertise image-generation tools to upstreams without image capacity, while actual image-generation requests remain unaffected.
- **Fixed Codex batch quota refresh repeatedly probing desktop processes on Windows**: a refresh batch reuses one runtime detection result, reducing PowerShell subprocesses and avoidable waits. Thanks [@popokcn](https://github.com/popokcn) for contributing ([#2106](https://github.com/jlcodes99/cockpit-tools/pull/2106)).

## [1.3.31] - 2026-08-25

### Fixed

- **Fixed deleted Codex accounts reappearing and reauthorization continuing with stale credentials**: deletion now remains authoritative even when an older quota or profile task finishes later, successful empty account lists clear the local UI cache, and newly authorized credentials cannot be overwritten by an older account snapshot or the previous live `auth.json`. Deleting and authorizing the same account again now keeps the new Token and no longer causes a stale-credential 401 during the following switch.
- **Fixed the official account check affecting Codex instance startup**: `accounts/check` now runs only for actual account switches, including the automatic continuation after OAuth reauthorization; starting an existing instance keeps the previous local credential preparation behavior and is no longer turned into a 401 reauthorization failure by this check.
- **Fixed image generation being unavailable in the new Codex API Service version**: conflict handling is restored when the official `image_gen` tool and hosted `image_generation` tool are both present, including top-level tools, nested `additional_tools`, historical `response` metadata, and `tool_choice`. HTTP, streaming, and Responses WebSocket requests now select the correct image capability instead of sending both tool systems and being rejected upstream.
- **Fixed the API Service experimental model catalog preemptively blocking image generation**: when the selected accounts have OAuth image-generation capacity, the gateway restores `gpt-image-2` visibility even if the experimental model catalog omits it, then continues normal account routing; the model remains hidden when capacity is unavailable or explicit model filters exclude it.
- **Fixed non-image tool compatibility for Codex Responses Lite and WebSocket requests**: Lite catalog detection and recursive filtering are restored for `function`, `custom`, client-side `tool_search`, namespaces, and `allowed_tools`, while unsupported `web_search`, server-side `tool_search`, empty tool choices, and invalid input namespaces are removed. HTTP and WebSocket requests now behave consistently, preserving collaboration and other supported tools after the proxy refactor.
- **Fixed Payload rules not matching Gemini CLI sources**: the `gemini-cli` source protocol is normalized to `gemini` again, so existing Gemini-scoped default, override, and filter rules continue to apply.
- **Fixed Cursor API usage being hidden in the floating card**: the floating card now shows Cursor's three primary quota bars—Total Usage, Auto + Composer, and API Usage—without changing the two-bar limit for other platforms.

## [1.3.30] - 2026-08-25

### Changed

- **Codex account switching and multi-instance launch checks now follow the official client**: client availability is based on a usable `access_token` and the official account-check result; refresh is attempted only when the access token is invalid or the official check explicitly returns unauthorized. The `id_token` is no longer a switch or launch gate, preventing an expired identity metadata token from incorrectly blocking an account.
- **Account-usage conflicts can now be dismissed directly**: when an OAuth account is already running in another instance, the conflict dialog provides both a Close action and a top-right close button; dismissing it only closes the prompt and never stops, focuses, or transfers an instance.

## [1.3.29] - 2026-08-24

### Added

- **Codex adds a unified launch preview**: before starting OAuth accounts, API Keys, or the local API Service from the account overview or instance manager, users can review account, quota, usage, and target-instance status in one dialog, switch the target instance and runtime speed, manage visible and default models plus per-model reasoning, context, and compaction settings, repair session visibility, and use common account actions. Account launches can explicitly choose Switch or Switch and Start, and client state changes only after confirmation.
- **Codex history now supports full provider migration and catalog repair**: migrate provider metadata across `sessions` and `archived_sessions`, update provider, user-event, workspace-path, and local-catalog records across all session SQLite databases, restore missing catalog rows, remove accidental sub-agent entries, normalize global workspace state, and warn when encrypted history may not continue across providers. Preview, selected-session, and multi-instance scopes remain available, with rollback backups and stopped-target protection before writes.
- **Codex accounts now support device-code authorization**: choose browser OAuth or device auth at any time, open the Codex security setting when device codes need to be enabled, enter the verification code, and let Cockpit complete sign-in and account setup without using local callback port `1455`. Browser and device authorization also request the read and invoke scopes required by Codex Connectors.
- **Codex API Service now supports Live and Realtime APIs**: create WebRTC calls, connect sideband and Realtime WebSockets, issue client secrets, create sessions and transcription sessions, translate Realtime content, and control calls with hangup, accept, reject, and refer operations.
- **Codex API Service adds expanded request and conversation capabilities**: requests can use HTTP/SSE or Responses WebSocket transport, preserve reasoning replay across turns, run Multi-Agent V2 workloads, and expose the expanded Codex model catalog.

### Changed

- **Codex quick session repair now follows the official sidebar visibility rules**: it checks only the target instance's official `state_5.sqlite` and referenced rollouts, filters by the active provider, active state, preview, rollout path, and root-session source, fills missing previews for visible sessions, and avoids scanning or rewriting archived, sub-agent, or unrelated history files.
- **Codex session-repair provider discovery is now faster**: target-provider candidates are read only from each instance's `config.toml` and official `state_5.sqlite`; opening the repair dialog no longer scans rollout files under `sessions` or `archived_sessions`.

### Fixed

- **Fixed Linux installers being missing from the official Release**: fixed a Linux-target compilation failure in Codex desktop process detection, restoring AppImage, deb, and rpm release builds for both x86_64 and aarch64.
- **Fixed standalone OAuth launches being reported as expired after that OAuth account was bound to an API Key account**: combined profiles now retain the actual OAuth credential owner and recover the latest tokens rotated by the official client before launch. Unbinding, rebinding, or moving between stable, development, and managed instances no longer causes an old `refresh_token` to be reused and rejected as `refresh_token_reused`, while the original API Key provider configuration remains intact.
- **Fixed Codex API Service usage being duplicated across members of the same Team/Workspace**: account-window statistics now use Cockpit's local account ID, so multiple local accounts that share one upstream `account_id` keep separate request and token totals.
- **Fixed abnormal Codex API Key accounts showing generated `api-key-xxxx` identifiers instead of custom titles**: the account health dialog now prefers the manually assigned account name and falls back to the generated identifier only when no custom name is configured.
- **Fixed quota refreshes being misreported as account errors while the official ChatGPT/Codex client is running**: quota queries now require only a valid `access_token` and no longer rotate the `refresh_token` because the `id_token` is nearing expiry or a proactive keepalive interval elapsed. When the official client owns the RT, Cockpit can still fetch current quota with a valid AT; if a newer AT must be awaited, the previous quota is retained without exposing the internal RT-ownership notice or marking the account as a quota failure.

## [1.3.28] - 2026-08-23

### Fixed

- **Fixed account switching for the official ChatGPT/Codex desktop app on Linux/Ubuntu and completed its instance lifecycle support**: Cockpit detects the official `chatgpt` installation and applies the same transactional credential checks and refresh, occupancy protection, desktop-runtime shutdown, profile-service shutdown, credential writes, and relaunch used on macOS and Windows. Managed instances use isolated `CODEX_HOME` and Electron user-data directories, can be detected and stopped independently, and can be focused when Linux window-control tools are available.
- **Codex CLI mode no longer closes the official desktop client by mistake**: when CLI mode is explicitly selected, switching accounts and starting, stopping, or closing all instances manages only the associated profile services and configuration; App mode on macOS, Windows, and Linux continues to manage the official desktop runtime.
- **Fixed Trae Work CN / Trae Solo CN accounts being overwritten by stale local sessions or classified as Trae CN**: runtime sessions now synchronize tokens only when the platform matches while preserving the OAuth platform, host, scope, device-key, and ExchangeToken context. Non-running `storage.json` snapshots participate only when they are newer than the saved credentials, preventing platform drift and loss of the current refresh flow.
- **Fixed Trae Work CN accounts being reclassified as Trae CN after refresh**: runtime snapshots after OAuth now synchronize tokens only when account identity, platform, and credential freshness match. Stale `storage.json` data can no longer replace `platformId`, callback metadata, device keys, or Exchange context, and snapshots from another Trae platform are rejected explicitly to prevent reclassification or invalidating the current authentication flow.

### Added

- **Windows system operations now use a unified recovery dialog**: when account switching, instance lifecycle actions, API Service sidecars, port cleanup, backups, or exports encounter access denial, `os error 5`, file-in-use errors, or missing programs, a top-level dialog shows the original cause and redacted details with retry, manual-resolution, open-location, and copy-error actions. Supported client processes can continue through one-time Windows authorization within a restricted safety boundary, while non-critical background probes remain silent.

### Changed

- **Official release builds now use more parallel execution**: macOS Universal builds alongside the platform packages, checksum and Homebrew finalization run in parallel, and Cask PRs that are already mergeable no longer fail during auto-merge, reducing wait times for later releases.

## [1.3.27] - 2026-08-23

### Fixed

- **Fixed Windows Codex account switching being blocked by system permissions**: restored the stable official-client close and launch path without directly invoking the internal WindowsApps `codex.exe app-server daemon stop`, preventing “Access denied (os error 5)” or an unavailable PowerShell executable from aborting the switch.

## [1.3.26] - 2026-08-23

### Fixed

- **Fixed Windows account switching failing in the new Codex version**: fixed the official `Codex app-server daemon stop` step failing with “Access denied (os error 5)” for `codex.exe` under WindowsApps, which prevented the account switch from continuing.

## [1.3.25] - 2026-08-23

### Changed

- **Codex account switching and reauthorization are more reliable**: resolved cases where switching required another login or newly authorized account state and credentials did not take effect; after authorization, the original account switch or instance launch can continue.
- **Codex client authorization is now evaluated separately from API Service availability**: when the client needs reauthorization but the API token still works, the account remains available to API Service and is not counted as invalid.
- **Codex multi-instance launches now protect account occupancy**: the same OAuth account cannot be used by multiple official instances at once; you can locate the active instance, choose another account, or transfer account use.
- **Codex API Service now recovers automatically from local port conflicts**: when the original port is unavailable, the service selects another local port while keeping accounts, API keys, and pool settings intact.
- **Behavior backups now use bounded retention**: Claude, Codex, WorkBuddy, CodeBuddy, and related session and configuration repair backups keep the newest copy per source and instance instead of consuming disk space indefinitely.

### Fixed

- **Fixed Codex API Service streaming conversations hanging and identities leaking across conversations**: streaming responses now finish cleanly and each conversation keeps an independent session identity.
- **Fixed Codex API Service stats resetting after an account is added again**: usage is attributed by the official Codex account ID, so request counts, token usage, and account cost remain after reauthorizing or re-importing the same official account.
- **Fixed Codex default-instance detection and lifecycle failures**: the default instance and its background processes can now be detected, started, and closed correctly.
- **Fixed Codex instances with WebSocket disabled repeatedly attempting WebSocket connections**: API Service now preserves each instance's current WebSocket setting.

### Added

- **Grok account switches can sync OpenCode sign-in**: optionally sync OpenCode when switching Grok accounts and restart OpenCode so the new account takes effect immediately; accounts using custom third-party endpoints do not overwrite the existing sign-in. Thanks @FB208 ([#2002](https://github.com/jlcodes99/cockpit-tools/pull/2002)).
- **Backup storage can now be moved to another drive**: macOS and Windows users can choose a new local backup folder in Settings; existing backups remain available after migration, with storage usage visible and cleanable by source.
- **Codex accounts can be exported as official `auth.json` files**: OAuth, API Key, and Agent Identity accounts are exported in their corresponding formats, with separate files for multiple accounts.
- **Codex model catalogs now support per-model context windows and compact limits**: each model can use defaults or custom values, synchronized for both the Codex client and API Service.

## [1.3.24] - 2026-08-20

### Fixed

- **Fixed account switching with the latest Codex release and aligned it with the current official authentication flow**: before replacing the active credentials, Cockpit saves the current account's latest official auth state; the default file store reads `$CODEX_HOME/auth.json`, while explicitly configured `keyring` / `auto` stores use the matching `Codex Auth` entry. Account switches are serialized, and rewritten OAuth auth files preserve unrelated official or custom fields while removing stale account credentials, reducing cases where switching back requires another login.

### Changed

- **Codex OAuth login and token refresh now use the official credential-facing client identity**: token exchange and refresh requests send the matching `originator` and `User-Agent` pair used by the official client.
- **The Codex launch-after-switch setting now sits with the Codex App launch path**: its description also makes clear that enabling it starts or restarts Codex App after an account switch.

## [1.3.23] - 2026-08-19

### Changed

- **Codex OAuth device fingerprint defaults to Session again and isolates API Service identity per account**: accounts that were not explicitly set to Device or Full use Session; accounts that 1.3.22 switched to Off on upgrade also return to Session. Session mode issues a stable installation / session / thread / turn identity per account and rewrites parent/fork lineage plus workspace paths, Git remotes, and commits so local accounts do not share one environment identity. After startup, the local API service is synced away from the previous default-off write; Off / Device / Full can still be chosen manually.
- **Codex Business monthly credits now show as a single remaining line**: when credits remain, the card shows `Credits: amount` without a progress bar; the row is hidden when remaining is 0.
- **Disabled the top-right promotional ad**.

### Fixed

- **Linux can resolve and launch Antigravity correctly**: configured paths, `PATH`, install-root and `bin/` layouts, and the user-local `~/.local/share/antigravity-ide` install are supported, with execute-permission checks; Debian packages now include `libsecret-tools` because official credential switching calls `secret-tool`. Thanks @KirschBluteX ([#1944](https://github.com/jlcodes99/cockpit-tools/pull/1944)).

## [1.3.22] - 2026-08-18

### Added

- **Codex now supports visible-model catalog management**: the new version migrates older catalogs once to the shipped official visible-model list; afterward, models can be added, edited, or removed in a dedicated manager, with each model following official reasoning levels or using a custom reasoning-effort set, and any visible model can be marked as the default. The setting remains consistent across the default profile, extra instances, and account switches while respecting user-managed catalogs.
- **Added Codex OAuth client policies**: use the Codex top-right Settings popover to enable app-server access, then configure official-client-only access, app-server access, and device-fingerprint mode in bulk or per OAuth account; changes are synchronized to the local API service.
- **macOS launch terminals now include Ghostty**: Claude CLI and Codex CLI can open directly in Ghostty. Thanks @Jonesxq ([#1948](https://github.com/jlcodes99/cockpit-tools/pull/1948)).
- **Codex terminals can launch on Linux**: the system terminal is used first, then gnome-terminal and konsole. Thanks @Jonesxq ([#1950](https://github.com/jlcodes99/cockpit-tools/pull/1950)).

### Changed

- **Visible models in Codex settings now use a read-only summary**: the main settings dialog only shows the current list; click “Manage” to edit model IDs, display names, and reasoning efforts in a dedicated dialog, keeping the main settings surface compact.
- **Codex OAuth device fingerprint now defaults to Off for everyone**: existing accounts are switched to Off on upgrade; Session / Device / Full can still be turned back on manually.
- **Codex OAuth fingerprint and client policies are managed from the Codex Settings popover**: fingerprint convergence now supports Off / Device / Session / Full and is synchronized with the local API service without blocking the settings page.
- **Codex API Service now runs through the sidecar gateway**: the legacy gateway option and its legacy-only timeout fields are retired, and existing legacy collections migrate to the sidecar mode automatically.
- **Codex API Service default estimates now match the public price book**: `gpt-5.6-luna` is $0.2 / $0.02 / $1.2 and `gpt-5.6-terra` is $2 / $0.2 / $12 (input / cached-read / output per million tokens). Accounts that still used the previous defaults pick up the new rates; later requests are estimated with the new prices, and existing stats are left unchanged.
- **API Service usage on Codex account cards is shown only after the account joins the pool**: request count, tokens, and account cost stay hidden until then.
- **Interface scaling now supports smaller sizes down to 30%**, making dense settings and management pages usable in smaller windows.
- **The bundled CLIProxyAPI source path is now `sidecars/cockpit-cliproxy/third_party/CLIProxyAPI`**: the previous `cdk/CLIProxyAPI` directory has been replaced; local sidecar builds should use the new path.

### Fixed

- **Selecting a MiniMax preset now keeps image-input support**: only `MiniMax-M3` accepts images; `MiniMax-M2.7` stays text-only. Thanks @octo-patch ([#1968](https://github.com/jlcodes99/cockpit-tools/pull/1968)).
- **Codex Business accounts can show monthly credits**: remaining amount, total, and reset time are parsed and displayed. Thanks @Jonesxq ([#1953](https://github.com/jlcodes99/cockpit-tools/pull/1953)).
- **macOS API Service sidecars no longer inherit the Cockpit app identity**: LAN gateway access no longer fails for that reason. Thanks @Jonesxq ([#1947](https://github.com/jlcodes99/cockpit-tools/pull/1947)).
- **Menu-bar quota keeps refreshing after close-to-tray**: when menu-bar quota is enabled, the main window is hidden instead of tearing down the WebView. Thanks @Jonesxq ([#1952](https://github.com/jlcodes99/cockpit-tools/pull/1952)).

## [1.3.21] - 2026-08-15

### Added

- **Codex now supports an optional experimental model catalog**: add and edit experimental model IDs and display names for the default profile and extra instances, with `gpt-5.6-sol-wm` / `GPT-5.6 Sol WM` provided initially. Custom experimental models are available in the Codex client and Cockpit API Service; the setting stays enabled across account-type switches and respects user-managed model catalogs.
- **Delimited Antigravity account imports support auxiliary email addresses and Google refresh tokens**: a valid refresh token can restore the signed-in account directly, while missing or invalid tokens still preserve the password, auxiliary email, and 2FA details as a pending profile. Account exports preserve the auxiliary email as well.

### Changed

- **Codex settings are flatter and save immediately**: the config file, context presets, custom values, experimental models, account-switch integrations, quota display, and auto-switch controls now share the outer settings level; presets, fields, and switches persist without separate Save or Refresh buttons, and consecutive edits are saved in order.

## [1.3.20] - 2026-08-14

### Added

- **Codex MiniMax Token Plan and Zhipu/GLM Coding Plan accounts can now show quota**: refresh to see remaining percentage, plan, and reset time. Thanks @Jonesxq ([#1929](https://github.com/jlcodes99/cockpit-tools/pull/1929)).
- **Codex model providers add OpenCode Go, and OpenRouter includes the Luna Pro model**: OpenCode Go can be selected as a Chat Completions provider with its current model catalog. Thanks @Jonesxq ([#1922](https://github.com/jlcodes99/cockpit-tools/pull/1922)).
- **Existing Codex model-provider API keys can be edited in place**: the provider entry stays, and linked Codex accounts pick up the new key. Thanks @Jonesxq ([#1923](https://github.com/jlcodes99/cockpit-tools/pull/1923)).

### Changed

- **Considering long titles such as Codex Spark, the account quota layout was adjusted**: the title sits above the bar so progress bars stay aligned.
- **DeepSeek in Codex now exposes its real reasoning levels**: `low` / `high` / `max`, instead of Codex default `medium` / `xhigh`. Thanks @Jonesxq ([#1931](https://github.com/jlcodes99/cockpit-tools/pull/1931)).

### Fixed

- **Closed guides, account groups, and custom sort now survive updates**: dismissed gateway / risk / sidebar prompts are stored on disk, old localStorage keys still count as dismissed, and incomplete account lists no longer wipe group members or custom order. Group files also fail closed and write atomically. Thanks @Jonesxq ([#1933](https://github.com/jlcodes99/cockpit-tools/pull/1933), [#1919](https://github.com/jlcodes99/cockpit-tools/issues/1919)).
- **CodeBuddy CN and WorkBuddy enterprise accounts now show real usage**: when the personal resource API returns empty, the official enterprise usage API is used. Thanks @Yuyang-0423 ([#1911](https://github.com/jlcodes99/cockpit-tools/pull/1911)).
- **Provider usage lookup now works when the base URL is only a host root**: the configured URL is tried first, then `/v1`. Thanks @Jonesxq ([#1926](https://github.com/jlcodes99/cockpit-tools/pull/1926)).
- **Switching Codex to the built-in OpenAI provider no longer overwrites a user-selected unmanaged `model_provider`**. Thanks @Jonesxq ([#1930](https://github.com/jlcodes99/cockpit-tools/pull/1930)).
- **WorkBuddy scheduled check-ins now fire more reliably**: the scheduler wakes after config changes, checks once at startup, and retries when the activity is temporarily closed. Thanks @Jonesxq ([#1932](https://github.com/jlcodes99/cockpit-tools/pull/1932)).
- **Codex API Service request logs now record reasoning effort**. Thanks @Jonesxq ([#1924](https://github.com/jlcodes99/cockpit-tools/pull/1924)).

## [1.3.19] - 2026-08-14

### Changed

- **Codex account quota labels are now short and stay on one line**: `5h` / `7d` / `5w`, model-specific windows like `Spark 7d`, and Code Review as a short label. Full names remain in the hover tooltip.

## [1.3.18] - 2026-08-14

### Added

- **Codex third-party model catalogs support a per-model context window**: set it on the model list when adding or editing an API Key, in the model-provider editor, or on the API Service mapping table. Official and DeepSeek catalogs keep vendor values unless you enter one; other models fall back to Compact settings or 128000. After saving, both the Codex client catalog and the API Service model list report that window; restart Codex to apply it there.
- **First launch and post-update startup show a progress bar**: the window no longer stays blank while the app is loading.
- **Codex account cards show usage from the last full window to now**: official accounts in the API Service pool display request count, tokens, and account-billed cost (`A $`); empty windows still show `0 req`, `0`, and `A $0.00`.
- **Codex session management adds session usage**: real token usage is aggregated from local session logs, independent of official remaining-quota percentages and without requiring traffic to go through API Service.

### Changed

- **Official Codex quota bars are now compact, with reset time on its own line aligned to the quota label**.
- **Codex API Service official OAuth outbound identity now matches official clients**: paired `codex-tui` identity is used by default and downstream client user-agents are not forwarded; session headers use `Session-Id` and include window and thread identifiers.

### Fixed

- **Fixed the app appearing frozen on a white screen after install or update**: startup now shows progress, and first paint no longer waits on remote fonts.

## [1.3.17] - 2026-08-13

### Added

- **Codex model providers support native DeepSeek Responses**: use DeepSeek Flash / Pro directly in Codex with the official Responses API by default; Chat Completions is still available when needed, and eligible accounts can view their balance. Thanks @usertianziyang for providing some of the ideas ([#1839](https://github.com/jlcodes99/cockpit-tools/pull/1839)).
- **Codex OAuth accounts support device fingerprint modes**: choose Session / Device / Full / Off per account or in batch, with Session as the default; other account types such as API Key are unaffected.
- **Codex API Service client keys support an optional total token budget**: set a total token limit per client key and refuse further calls once it is used up; keys without a limit stay unlimited. Thanks @ndhao164 ([#1870](https://github.com/jlcodes99/cockpit-tools/pull/1870)).
- **WorkBuddy supports a per-account built-in browser**: open pages like the growth center in a separate window so account logins never mix. Thanks @xhrxgr ([#1896](https://github.com/jlcodes99/cockpit-tools/pull/1896)).
- **WorkBuddy auto check-in now runs in the background**: scheduled check-ins continue when the main window is closed and only the tray stays running. Thanks @xdd666t ([#1772](https://github.com/jlcodes99/cockpit-tools/pull/1772)).
- **Trae accounts support optional auto check-in**: set a per-account schedule, off by default, with no impact on normal account use. Thanks @xhrxgr ([#1834](https://github.com/jlcodes99/cockpit-tools/pull/1834)).
- **Antigravity accounts support local profile details**: save notes, 2FA, password, phone number, and a mail inbox for verification codes; fields can be pre-filled before authorization, and export can include or omit sensitive data.
- **Adding or editing a Codex API Key can reuse an existing key from the same provider**: a new key can still be entered manually.
- **Codex API Service accounts can be removed directly from the account list**: members no longer need to be managed inside the service panel.

### Changed

- **WorkBuddy merges existing local sessions when session sharing on switch is enabled**: conversation history is far less likely to disappear after an account switch. Thanks @xhrxgr ([#1880](https://github.com/jlcodes99/cockpit-tools/pull/1880)).
- **Antigravity local account data is now encrypted as a whole file**: existing accounts migrate automatically on first read, and original data remains intact.
- **Codex API Service stability improved for multi-turn chats and streaming replies**.

### Fixed

- **Fixed some API Key providers being unable to keep WebSocket connections**: providers with WebSocket enabled can now maintain a stable real-time connection.
- **Fixed custom relays with WebSocket explicitly disabled being switched back to the official connection path**: the relay setting is now respected. Thanks @yaobii-lab ([#1867](https://github.com/jlcodes99/cockpit-tools/pull/1867)).
- **Fixed local API services on other ports being rejected as upstreams**: a local API service on any port can now be used as the upstream.
- **Fixed Sub2API imports turning full OAuth accounts into access-token-only accounts**: the full OAuth login state is preserved after import. Thanks @Jonesxq ([#1886](https://github.com/jlcodes99/cockpit-tools/pull/1886)).
- **Fixed custom API Key names disappearing in the Codex account overview and related flows**: custom names are now displayed correctly. Thanks @andrew05060414 ([#1817](https://github.com/jlcodes99/cockpit-tools/pull/1817)).
- **Fixed Codex API Service incorrectly reporting a missing model when request compression is enabled**: compression no longer triggers false missing-model warnings. Thanks @DragonLingLuo ([#1836](https://github.com/jlcodes99/cockpit-tools/pull/1836)).
- **Fixed Multi-Agent collaboration treating encrypted messages as plain task text**: collaboration messages are now handled correctly.
- **Fixed namespaced tool calls failing on the second turn of a conversation**: tool calls can now continue across multiple turns. Thanks @Jonesxq ([#1887](https://github.com/jlcodes99/cockpit-tools/pull/1887)).
- **Fixed thinking Chat providers rejecting multi-turn Codex conversations**: thinking providers can now handle multi-turn conversations normally.

## [1.3.16] - 2026-08-02

### Added

- **Codex `at-*` personal-access-token accounts can set a ChatGPT Workspace ID**: Token / JSON imports recognize `account_id`, camelCase fields, and `ChatGPT-Account-Id` in headers / custom headers; the account-note dialog can view, copy, and edit the Team / Workspace UUID, then persist it and synchronize it to the API Service sidecar. When no real workspace ID is available, Cockpit no longer substitutes its local account ID as the upstream account ID.
- **Codex sub2api export supports API Key and access-token-only accounts**: API Key accounts use native sub2api `apikey` credentials; access-token-only accounts carry the real token expiry and enable automatic pause on expiry; OAuth exports include the official client ID, user and organization identity, login provider, access-token and subscription expiry, with default concurrency 3 and priority 50.

### Changed

- **Codex API Service transparently aligns with the latest Responses compatibility strategy**: official Codex OAuth preserves namespaces on function, custom-tool, generic-tool, and MCP call items, while API Key, custom-upstream, and Compact requests remove incompatible namespaces; missing, `null`, or blank instructions use the corresponding model's official base instructions; GPT-5.6 Sol / Terra / Luna use Responses Lite only when every route is official Codex, while custom or mixed providers use full Responses to retain tools such as `web.run`.

### Fixed

- **Fixed expired encrypted reasoning or compaction content terminating Codex conversations**: HTTP, streaming HTTP, Compact, and downstream WebSocket paths remove stale `encrypted_content` before any output, preserve reusable history, and retry safely once; the same error cannot loop indefinitely, and large integer request fields retain exact precision.
- **Fixed `response.failed` rate limits being reported as HTTP 400**: events whose `error.code` or `error.type` contains `rate_limit` now map to HTTP 429 so API Service can apply its existing retry or account-switch policy.
- **Fixed tool-result arrays, images, and namespace tools being lost when converting Responses to Anthropic**: text and image results become Anthropic content blocks, empty arrays receive an explicit result, top-level and `additional_tools` definitions are merged, and custom tool calls, tool-use/result pairing, plus streaming and non-streaming namespace restoration remain consistent.
- **Fixed tool-output images being dropped when converting Responses to Chat Completions**: data image URLs and nested `input_image` / `image_url` parts move into attributed user multimodal messages while preserving tool-call order, reply adjacency, and the original JSON semantics of media-free outputs.
- **Fixed Codex Team / Workspace accounts sometimes showing the personal Free subscription**: subscription parsing now matches organization ID first, then falls back through account ID, the default account, and a paid plan so multi-workspace responses select the correct record.
- **Fixed sub2api reimports showing Access Token lifetime as subscription validity**: imports now read subscription time only from `subscription_expires_at` / `subscription_active_until` and no longer treat generic account or credential `expires_at` fields as the Plus / Team subscription expiry.
- **Fixed failed Codex export conversion silently falling back to Cockpit Tools format**: when selected accounts use an unsupported type or incomplete credentials, the export dialog now shows an explicit error and keeps the selected format instead of generating a mismatched file.
- **Fixed Claude Desktop Gateway model-mapping inputs sometimes losing focus or resetting while edited**: mapping rows now use stable identities, so changing the upstream model, desktop model, or 1M-support toggle no longer causes React to rebuild the active row.
- **Fixed desktop and Start Menu shortcuts both disappearing when Windows updates from `1.3.15`**: update mode preserves existing shortcuts and repairs only the exact `1.3.15` upgrade state where both are missing; normal manual installs still remove historical product-name shortcuts without restoring a single shortcut the user intentionally deleted.

## [1.3.15] - 2026-07-29

### Added

- **Grok CLI supports third-party API Key endpoints**: when adding an account, users can choose official xAI or an OpenAI-compatible third-party endpoint and configure its Base URL, model ID, and API key; API-key accounts use an isolated `GROK_HOME`, do not overwrite the official OAuth login, and inject the key only into the corresponding CLI process.
- **CodeBuddy CN adds optional local-session sharing when switching accounts**: the switch is off by default; when enabled, account switches merge local session content and restore databases, create a local backup before changes, and do not upload session content.
- **Codex model-provider one-click test supports choosing the model first**: pick a model from selected providers’ catalogs, enter a custom model ID, or keep auto discovery instead of always testing a fixed preferred model. ([#1729](https://github.com/jlcodes99/cockpit-tools/issues/1729))
- **Codex API Service request logs show reasoning effort and service tier**: when the request carries `reasoning.effort` / `reasoning_effort` or `service_tier`, the log list shows those values so users can verify what was actually called. ([#1690](https://github.com/jlcodes99/cockpit-tools/issues/1690))
- **Codex can hide relay-station quota**: a setting in Settings and the Codex quick-settings popover hides mid-relay / New API style balance panels to reduce clutter; the preference is stored in user config. ([#1692](https://github.com/jlcodes99/cockpit-tools/issues/1692))
- **Editing a Codex model provider with many API keys supports searching the existing-key list**. ([#1750](https://github.com/jlcodes99/cockpit-tools/issues/1750))
- **WorkBuddy supports configurable auto check-in**: off by default; users can set per-account random check-in windows and log retention, and saved accounts are never checked in while the feature is disabled.
- **macOS menu bar can show live quota**: off by default; users can pick the monitored platform and optionally show an account-prefix badge.
- **MFA vault supports Google Authenticator migration QR batch import**: `otpauth-migration://` payloads can be scanned and saved into local MFA records in bulk.
- **Claude quota display can switch between used % and remaining %**: used percentage remains the default; enabling remaining % only changes presentation while auto-switch and alert thresholds still use the used ratio.

### Changed

- **ChatGPT Web Session imports now support quota viewing only**: they are no longer registered automatically as Agent Identity accounts and are not added to the Codex API Service account pool; after import, quota can still be checked, but switching, launching the official client or CLI, joining API Service, and OAuth binding are blocked.
- **Codex API Service now transparently aligns official Multi-Agent V2 requests with upstream behavior**: only Codex Desktop and `codex-tui` requests are eligible; the gateway refreshes `spawn_agent` model details, normalizes encrypted agent messages, converts them for non-Codex upstream protocols, and restores the collaboration namespace in responses without adding a user-facing workflow or setting.
- **Codex API usage now follows canonical token accounting v2**: cache reads, cache writes, uncached input, non-reasoning output, and reasoning output use mutually exclusive buckets, while contradictory or unknown upstream data is explicitly classified as `inconsistent` or `unclassified` to prevent cache and reasoning token double-counting.
- **Codex API Service account members now support explicit Highest, Normal, and Lowest usage priorities**: priority tiers apply consistently across every routing strategy and session affinity; Highest accounts are used first, Normal accounts keep the selected routing behavior, and Lowest accounts are used only when the higher tiers are unavailable. Existing backup-account settings remain compatible as Lowest priority.
- **Codex API Service routing options now expose session affinity and its expiry in the main service page**: users can enable or disable affinity and set the same 60–86,400 second TTL available from the member-management dialog.
- **Responses relay API Key projections now use the built-in OpenAI provider with `openai_base_url`**: this aligns desktop switch projections with official direct routing and avoids the local-access provider id for ordinary relays.
- **CI build-matrix and release workflows are faster**: preflight work is split into parallel jobs with improved caching and matrix scheduling.

### Fixed

- **Fixed Codex API Service average latency including failed or zero-ms transport errors**: latency averages now count successful requests only. ([#1657](https://github.com/jlcodes99/cockpit-tools/issues/1657))
- **Fixed Windows NSIS reinstalls/updates leaving duplicate desktop shortcuts**: the installer removes known prior desktop and Start Menu shortcuts for Cockpit Tools before creating the current ones. ([#1656](https://github.com/jlcodes99/cockpit-tools/issues/1656))
- **Fixed strict Chat Completions providers such as xAI returning HTTP 400 after Codex automatic context compaction**: Responses-to-Chat-Completions conversion now omits `tool_choice` when no effective tools are available, preventing the client from entering a reconnect loop. ([#1727](https://github.com/jlcodes99/cockpit-tools/issues/1727))
- **Fixed ChatGPT Web Session imports failing when Agent Identity runtime registration returned HTTP 403**: this format no longer attempts runtime registration and is imported as a quota-only account.
- **Fixed Windows Desktop session working-directory normalization when paths use the `\\?\\` prefix**.
- **Fixed layout breakage when custom icon localStorage writes hit quota errors**.
- **Fixed Windows CLI quick launch opening a bare PowerShell window for the `system` terminal**: when Windows Terminal is available the launch goes through `wt`, otherwise the previous PowerShell fallback remains.
- **Fixed hardcoded Chinese fallback strings on the Codex API Service page and related controls**: missing i18n keys and default strings are filled in.
- **Fixed Codex Responses losing context or contaminating later requests after HTTP/WebSocket transport changes, upstream 1009 closes, or failed tool turns**: incremental requests remain bound to the original WebSocket and credential, unsafe continuation requires a full replay, 1009 no longer rotates credentials, and failed turns never commit to the global tool cache.
- **Fixed third-party Responses requests failing immediately when upstream explicitly rejects `input[N].namespace` or `max_output_tokens`**: only explicit 400 unknown/unsupported-parameter responses remove the rejected field and retry, retaining the upstream six-attempt limit, body-state deduplication, and tool-item type checks.
- **Fixed Codex Responses input item IDs longer than 64 characters being rejected upstream**: overlong IDs are shortened deterministically by Unicode character count with collision avoidance, while overlong reasoning items carrying encrypted content are removed according to the upstream compatibility rule.
- **Fixed Codex API Service mixed-plan account pools routing Spark requests to accounts without access**: the gateway derives per-account model exclusions from quota entitlements and filters ineligible accounts before session affinity and other routing rules; both OAuth pools and API Key pools scoped to selected accounts now send Spark requests only to accounts that support it. Thanks @kin001 ([#1759](https://github.com/jlcodes99/cockpit-tools/pull/1759)).
- **Fixed Codex account switching resetting official `[features]` settings such as Memories**: pre-launch cleanup now preserves the complete official features table while continuing to repair only Cockpit-owned configuration formatting. Thanks @we1jia ([#1734](https://github.com/jlcodes99/cockpit-tools/pull/1734)).
- **Fixed quota overlays not recovering when Cockpit restarts while managed Codex instances remain open**: startup now discovers the already-running default and multi-instance processes in the background, recovers their actual CDP ports, and restores profile-specific injection without blocking the main window.
- **Fixed stale API Service model catalogs remaining after switching a Codex profile back to built-in OpenAI mode**: Cockpit removes only its reserved catalog and takeover backup while preserving arbitrary user catalogs, so later account switches or API Key catalog synchronization no longer reuse stale models. Thanks @kin001 ([#1718](https://github.com/jlcodes99/cockpit-tools/pull/1718)).
- **Fixed New API accounts showing no quota when the provider returns token-allocation or billing-only fields**: account, dashboard, and provider views now share normalized `quotaLimit`, `quotaRemaining`, and `accessUntil` fallbacks. Thanks @kin001 ([#1712](https://github.com/jlcodes99/cockpit-tools/pull/1712)).
- **Fixed Codex startup or session-visibility repair failing on binary or invalid UTF-8 rollout files**: repair now handles only plain `rollout-*.jsonl` files and skips unreadable entries with diagnostics instead of cancelling startup. Thanks @kin001 ([#1710](https://github.com/jlcodes99/cockpit-tools/pull/1710)).
- **Fixed xAI image generation and editing requests being omitted from usage statistics**: successful requests, upstream failures, rate limits, and request-construction failures now publish usage events with the actual requested model. Thanks @Ac-spider ([#1629](https://github.com/jlcodes99/cockpit-tools/pull/1629)).
- **Fixed fast Codex batch imports sometimes remaining indefinitely in the preparing state**: when scanning completes before the frontend receives the session ID, the persisted terminal preview is reconciled immediately without changing the import protocol or credential format. Thanks @HUF457 ([#1716](https://github.com/jlcodes99/cockpit-tools/pull/1716)).

## [1.3.14] - 2026-07-22

### Added

- **Web Sessions can be registered automatically as Agent Identity accounts**: confirmed imports are added to the Codex API Service account pool automatically and can be exported and imported across devices; these accounts are limited to API Service use and do not support normal account switching, client or CLI launch, or OAuth binding.

### Fixed

- **Fixed custom Responses API Key accounts with “Sync model catalog to Codex” enabled being rejected by Codex API Service**: model-catalog synchronization continues to affect only direct account switching and instance-specific gateways, no longer changes API Service pool eligibility, and keeps Chat Completions accounts isolated behind instance-specific gateways.

## [1.3.13] - 2026-07-22

### Fixed

- **Fixed Codex official direct wakeup failing for K12 Agent Identity accounts**: wakeup requests now generate `AgentAssertion` credentials dynamically, register and persist a missing or invalid task, and retry safely once while preserving the existing wakeup behavior for regular OAuth accounts.

## [1.3.12] - 2026-07-22

### Fixed

- **Fixed Agent Identity users in the same K12 workspace overwriting each other**: accounts are now distinguished by the combined ChatGPT account and user identity; reimporting the same user still updates the existing account and preserves its saved metadata, while accounts saved by the previous release keep their existing identifier.

## [1.3.11] - 2026-07-22

### Added

- **Codex accounts and API Service support the new Agent Identity authentication flow**: users can import Agent Identity accounts from official `auth.json`, JSON/JSONL, and Sub2API backups, including Sub2API's PKCS#8 v1 Ed25519 keys, keep Team workspaces separated by ChatGPT account, and switch them into official Codex; quota, rate-limit reset, HTTP, streaming Responses, Compact, image, and WebSocket requests dynamically generate `AgentAssertion` credentials, while missing or invalid tasks are registered, persisted, and recovered automatically without changing existing OAuth, Access Token, PAT, or API Key accounts.
- **Codex API Service quota overlay now supports manual refresh and account-pool health details in the ChatGPT client**: a compact refresh action beside the account and quota badges refreshes the API Service account pool, shows an in-place spinner while refreshing, and updates the displayed account count, 5-hour quota, weekly quota, available/abnormal/cooldown counts, and plan groups when complete; an empty account pool is shown immediately as zero accounts and zero quota.
- **Codex CLI launch dialogs support fast previews and launch options**: the account and instance pages can remember a recent working directory, choose Terminal.app, iTerm2, PowerShell, pwsh, Windows Terminal, or cmd, and quickly generate the corresponding command; the instance runtime is prepared only when the user copies the command or runs it in a terminal, while stale or broken CLI paths are skipped so another working CLI can be selected, including Codex bundled with the official client.
- **CodeBuddy and WorkBuddy add a “Share Local Sessions on Switch” setting**: it is off by default; when enabled, account switches merge sessions and restore state in the real local session directories and databases, create local backups before changes, and do not upload session content.

### Changed

- **Codex API Service supports configurable session affinity and expiry**: users can set a session-affinity TTL from 60 to 86,400 seconds, keeping account binding for a session key during that period.
- **Codex API Service gateway preparation and account refresh are now observable background flows**: the UI reports preparation and account-refresh progress, while OAuth credential refresh runs after the gateway is available instead of blocking startup on the entire account pool.
- **Custom Codex Responses model catalogs support official display-model mapping**: synchronized catalogs use recognizable official display names in the Codex client while requests remain routed to the configured upstream models.

### Fixed

- **Fixed an occasional PowerShell `0xc0000142` dialog during Windows restart**: Cockpit Tools now observes the system shutdown notification early, pauses background injection, and blocks new PowerShell or other background child processes before Windows ends the session; normal operation resumes if shutdown is cancelled, without changing the app auto-launch setting.
- **Fixed multi-instance pages flashing back to a loading state after re-entry or actions**: instance lists now keep already loaded or locally cached data visible while refreshing in the background, then replace it silently; the loading state appears only when no displayable data exists on the first load.
- **Disabling Codex API Service now restores managed Codex profile files**: Cockpit Tools removes only the API Service fields it owns from `config.toml`, restores the pre-takeover `auth.json`, deletes injected profile artifacts and model cache, preserves unrelated user settings and other gateway backups, and no longer silently re-enables a disabled service when starting an instance that remains bound to it.

---
## [1.3.10] - 2026-07-19

### Added

- **Codex API Service can show account count and quotas in the ChatGPT client**: the feature is enabled by default; after restarting the corresponding Codex instance, the API Service account count together with 5-hour and weekly quota appears below the composer and follows window and composer layout changes. Users who do not need the feature or encounter display issues can turn it off in Settings.
- **Codex Token / JSON input shows per-account progress for bulk imports**: JSON arrays, Sub2API account arrays, newline-delimited JSON, and token lines are imported sequentially while the status area and import button show real progress such as `1/10` and `2/10`; single-account objects remain intact, and partial failures preserve successful imports while reporting the failed count and reasons.

### Changed

- **Codex account deletion now provides fast, immediate feedback**: an account disappears from the UI as soon as it is removed from local persistent storage, while API Service pool cleanup and gateway synchronization continue in the background instead of blocking the delete action.

### Fixed

- **Fixed Codex accounts remaining temporarily visible after Windows batch deletion**: the account list now reconciles with the local account store as batch progress advances and when a job is paused, completed, or manually cleared; deleting every account is allowed to synchronize an empty list, and deletion events refresh the floating card window, so a failed switch is no longer required before stale accounts disappear.
- **Fixed the Add Note button in the Codex authorization dialog losing its project styling**: note actions rendered inside the portal now use the same pill-button styling as the accounts page instead of falling back to the browser-native button appearance.

---
## [1.3.9] - 2026-07-17

### Changed

- **Trae CN / TRAE SOLO CN quota and plan logic aligned with official v2 and community work (#1281)**: CN account refresh prefers pay v2 (`ide_user_pay_status` / `ide_user_ent_usage`) and falls back with `user_current_entitlement_list`; recognizes CN product types such as `CNExpress(100)` and `Pro+ Pack(5)`; shows fast-request remaining counts and Solo pack concurrency, uses “synced, remaining pending” when data exists but remaining quota cannot be derived, and avoids guessing free remaining; the CN add-account flow documents full JSON only (no raw token). Thanks @sqmw ([#1281](https://github.com/jlcodes99/cockpit-tools/pull/1281)).

### Fixed

- **Fixed Windows current-user NSIS updates unexpectedly requesting administrator privileges (#1642)**: when Tauri cannot identify the installer bundle type, the updater now selects NSIS for writable user-level installations and keeps the conservative MSI fallback for protected directories; explicit NSIS/MSI metadata remains authoritative, so genuine system-level MSI installations keep their existing update behavior. Thanks @xdd666t ([#1642](https://github.com/jlcodes99/cockpit-tools/pull/1642)).
- **Fixed Codex Responses Lite dropping namespaced collaboration tools (#1647)**: namespace tool definitions are now preserved across top-level `tools`, nested `input[].additional_tools`, payload overrides, and namespace `tool_choice`; derived GPT sessions can again use `spawn_agent`, `wait_agent`, `send_message`, `followup_task`, `interrupt_agent`, and `list_agents`, while Sol / Terra / Luna shorthand in spawn requests is normalized to the exact GPT-5.6 model IDs. ([#1647](https://github.com/jlcodes99/cockpit-tools/issues/1647))
- **Fixed expired or stale Codex accounts sometimes remaining visible after deletion (#1646)**: removing an account no longer waits for API Service gateway restart or fails solely because pool reconciliation is unavailable; pool references are persisted first, gateway reconciliation continues in the background, and local deletion proceeds so the account disappears immediately without requiring another valid account to be added. ([#1646](https://github.com/jlcodes99/cockpit-tools/issues/1646))
- **Fixed HTTP 200 Responses streams treating upstream overloads as non-retryable `400` errors (#1651)**: `server_is_overloaded` / `service_unavailable_error` now trigger short credential cooldown and safe account failover before any output is sent, while `model_at_capacity` is treated as a retryable capacity limit; terminal Responses errors preserve a valid `response.failed` SSE event so Codex reports the real upstream failure instead of a generic disconnected stream. ([#1651](https://github.com/jlcodes99/cockpit-tools/issues/1651))

---
## [1.3.8] - 2026-07-17

### Added

- **Existing Codex accounts can be added directly to Codex API Service (#1628)**: eligible accounts already imported into Cockpit can now be added from the card, list, or table view without leaving the current page; the action reuses the incremental account-pool flow and keeps the existing restrictions for Free accounts, pending authorization, and incompatible API keys. Thanks @Ac-spider.
- **Kiro supports AWS IAM Identity Center sign-in**: the add-account dialog now supports AWS Builder ID and Enterprise device authorization; Enterprise sign-in accepts an AWS Region and IAM Identity Center Start URL, while successful accounts preserve their client-registration context and write the official AWS SSO cache files so token refresh and real Kiro account switching continue to work.

### Fixed

- **Fixed Codex conversations stopping when image tool results reached text-only third-party models**: Provider Gateway now advertises image input according to each model's actual capabilities; when the selected model has neither image support nor a valid vision route, `view_image` results and historical images are replaced with an explicit omission notice and the conversation continues on the current model, while configured vision routes still switch automatically and remain preserved across app restarts.
- **Fixed managed Codex instances on macOS sometimes being reported as started before their GUI was ready**: instances now launch through LaunchServices with `open -n -a`, while `CODEX_HOME`, `CODEX_ELECTRON_USER_DATA_PATH`, and the isolated `--user-data-dir` are preserved; Cockpit resolves the real ChatGPT process PID and no longer stores the temporary `open` launcher PID or zombie processes.
- **Fixed macOS Codex launches remaining pinned to the legacy `/Applications/Codex.app` after the official client moved to `/Applications/ChatGPT.app`**: exact legacy official paths are migrated through the guarded config update before the app root is resolved, while custom locations and systems without the ChatGPT app remain unchanged. (#1631) Thanks @jackychanisnotme.
- **Fixed Responses streams emitting incomplete or concatenated JSON events**: transport fragments are buffered until they form a complete event, while narrowly valid concatenated event documents are separated into independent SSE frames, preventing client parse failures and lost follow-up events. (#1632) Thanks @Ac-spider.
- **Fixed long Responses conversations failing with `Item with id not found` while history storage is disabled**: orphan reasoning IDs without usable encrypted content are removed before replay, valid reasoning signatures and explicit `store=true` requests remain unchanged, and large histories are rebuilt in one pass. (#1634) Thanks @Ac-spider.
- **Fixed compatible Chat Completions providers omitting tool-call IDs and breaking Codex tool execution**: deterministic fallback IDs are preserved across streaming and non-streaming Responses events without replacing IDs supplied by conforming providers. (#1633) Thanks @Ac-spider.
- **Fixed image-only `gpt-image-*` models being dispatched through Chat Completions**: invalid requests now return a clear `400` before occupying account-pool concurrency, while Responses and dedicated image endpoints keep their existing behavior. (#1630) Thanks @Ac-spider.

---
## [1.3.7] - 2026-07-16

### Added

- **Codex API Service is now a first-class platform entry**: it has its own navigation identity and page entry, with collection members and operations moved out of the regular Codex accounts page; existing platform layouts attach it to the Codex group once, while the dashboard, floating card, and data transfer treat it as an accountless service page; the page shows whether it is current and provides an explicit action to enable the service and switch the default Codex instance.
- **Codex API Service client catalog includes GPT-5.6 Sol / Terra / Luna**: official model metadata covers context windows, search-tool capability, and reasoning efforts through `max` / `ultra` (where the model supports them), with Responses Lite routing for these models.
- **Codex API Key provider changes synchronize linked account snapshots**: editing a managed model provider updates the linked API Key accounts' endpoint, wire protocol, model catalog, vision capabilities, and WebSocket support while preserving account usage metadata.
- **Codex API Service can add accounts without leaving the current page**: the existing Codex OAuth, Token / JSON, API Key, and local-import flows open in place; new accounts can join the API Service automatically, empty collections offer direct add/manage actions, nested import and account-note dialogs remain usable, and operation feedback can be dismissed independently.

### Changed

- **Codex pages preserve loaded state while switching**: the Codex account page and API Service page remain mounted after first use, so switching between them keeps existing data visible while refreshes run in the background.
- **Main window size and position memory is now opt-in and off by default**: window state is saved and restored across restart or tray rebuild only after users enable it under Settings → General, so existing users are not affected by position restoration by default.
- **Codex client catalog advertises search tools only for official template models on Codex credentials**: synthesized or non-Codex-routed models no longer claim `supports_search_tool`, reducing broken tool-search attempts on incompatible routes.
- **Codex API Service Ollama-compatible model metadata recognizes GPT-5.6 and deeper reasoning efforts**: family/context mapping covers `gpt-5.6*`, and thinking efforts accept `max` / `ultra` in addition to `low` / `medium` / `high` / `xhigh`.
- **Codex API Service Responses WebSocket is now an account-pool routing toggle**: it is off by default for new and existing configurations; only OAuth API Service profiles and their multi-instance profiles use WebSocket after users enable it under Account Pool → Routing Options, while third-party ProviderGateway profiles remain disabled.

### Fixed

- **Fixed Codex client catalog overwriting template context limits**: the API Service no longer forces a hard-coded `max_context_window` of `1000000` on every model; official template values (including GPT-5.6) are preserved, and defaults fill only missing fields on synthesized models.
- **Fixed Codex Desktop Responses Lite sessions that send `tools: null` and lose tool definitions**: tool definitions carried in `additional_tools` input items are merged into the upstream request, custom tool history is replayed, and freeform tool outputs with content-part arrays are flattened so the model still sees available tools and prior tool results.
- **Fixed Codex account deletion removing the local file before API Service pool cleanup completed**: deletion now removes the account from the API Service pool through the same path as manual removal before deleting local credentials, preventing a false deletion failure followed by an empty JSON export.
- **Fixed new Codex conversations on Chat Completions providers briefly failing with `auth_unavailable` before recovering**: WebSocket support for Chat Completions is now always normalized to `false` when provider settings are loaded, created, or updated, and its editor no longer shows the WebSocket toggle; provider-gateway profile takeover explicitly writes `supports_websockets = false` regardless of the previous profile value; the Sidecar also prevents provider-gateway requests from entering the Codex WebSocket auth route.
- **Fixed Codex multi-instance shared-directory creation failing under standard Windows permissions or cross-drive paths**: shared directories now use an in-process native NTFS junction API instead of PowerShell or `mklink`; if junction creation is unavailable, Cockpit safely falls back to copying the directory and refuses to overwrite a non-empty target.
- **Fixed the main window briefly appearing and then moving off-screen during position restore**: minimized-window coordinates are no longer saved, and restored positions must overlap a current display or they are cleared and the window is centered.
- **Fixed managed Codex instances from the Windows Store being able to open the default account by mistake**: when `CODEX_HOME` and the instance data directory cannot be passed reliably, Cockpit no longer falls back to Store AppUserModelID activation or an arbitrary default Codex process; launch is blocked with guidance to switch that instance to CLI mode.
- **Fixed pending or incomplete OAuth accounts being able to enter the Codex API Service**: these accounts remain visible with an explanation in the member picker but cannot be selected until authorization completes; the backend pool applies the same eligibility rule so accounts that cannot serve API traffic are not persisted.
- **Fixed Codex batch deletion remaining stuck at `0/N` after accounts were removed**: the job now removes the selected accounts from the API Service pool once before deleting local account files, bounds that cleanup to five seconds as best effort, and the account page polls until the job pauses, completes, or fails before refreshing and clearing successful jobs.
- **Fixed Codex API Key provider WebSocket changes not propagating to existing linked accounts**: saving a managed provider now updates the linked API Key account snapshots and rewrites the current `config.toml` when applicable, so later normal account switches keep `supports_websockets = true` for eligible custom Responses providers; Chat Completions and built-in OpenAI remain disabled.
- **Fixed Codex sidecar streaming bootstrap retries reading the legacy single-account retry setting**: the new API Service now uses its dedicated streaming bootstrap retry value. (#1572, PR #1617) Thanks @kin001.
- **Fixed Kiro IAM Identity Center refresh failing after the imported token expired**: `clientIdHash` now resolves the exact AWS SSO client registration file so the stored client ID and secret can be reused. (#1300, PR #1614) Thanks @kin001.
- **Fixed Wakeup omitting available models that were missing from upstream sort metadata**: valid map-only models are now retained with deterministic fallback ordering. (#1313, PR #1613) Thanks @kin001.
- **Fixed Claude Desktop quota refresh remaining blocked after a Cloudflare challenge**: failed direct requests can fall back to a cooldown-protected Electron page-context probe, with the original diagnostics preserved if the probe fails. (#1337, PR #1612) Thanks @kin001.
- **Fixed Grok account listings being able to surface a known persisted test fixture**: only the complete fixture fingerprint is cleaned, so real accounts are not matched by email alone.

---
## [1.3.6] - 2026-07-16

### Added

- **Main window UI zoom shortcuts (#1601)**: on macOS use ⌘+/⌘- to zoom and ⌘0 to reset to 100%; on Windows/Linux use Ctrl combinations; steps match Settings → General → UI Scale (90%–150%), persist to `ui_scale`, and survive restarts.
- **Codex API Service stats show cached tokens**: usage cards display cached token counts alongside input/output. Thanks @JesmonX for #1593.
- **Codex API Service concurrent image distribution and per-account image limits**: in-flight image generation/edit jobs default to one per account, prefer idle accounts and queue locally; image requests can bypass session affinity; Settings allow 1–16 concurrent image jobs per account. Thanks @phatchau036 for #1578.
- **Provider presets include MiniMax M3 / M2.7**: Codex and Claude-related presets expose MiniMax-M3 and MiniMax-M2.7 and update docs links. Thanks @octo-patch for #1558.

### Changed

- **Reverted the 1.3.1 multi-task Codex batch-import queue (#1286) and restored the 1.3.0 import dialog flow**: importing local JSON still opens a single-session batch-import modal instead of multi-task queuing or the bottom-right global task strip; “check accounts before import” stays off by default, can be turned on for live list progress, and you select accounts after parse/check finishes; cancel, resume, and minimize with view/dismiss on the accounts page remain available.
- **Codex session visibility repair runs in the backend for the selected instance before launch**: after switching OAuth / API / API Service, Cockpit no longer relies on a frontend repair progress dialog and reconciles on the next launch of that instance. Thanks @deanjo for #1563.
- **Codex API Service App Speed payload hot-reloads without restarting the sidecar**: active streams are not interrupted; request logs gain a `service_tier` column with migration for existing databases. Thanks @kin001 for #1587.
- **Quota pools show real usage windows**: primary windows are no longer always labeled `5h`; aggregation follows the windows reported on each account. Thanks @kin001 for #1587.
- **Floating card platform dropdown only lists platforms enabled under Platform Layout → Show in menu bar**, keeping layout order. Thanks @happyplum for #1596.
- **Windows NSIS install mode is current-user only (`currentUser`)**: the app installs under the user local AppData tree so install and auto-update no longer request administrator rights by default, which helps managed/school/enterprise accounts. Thanks @xdd666t for #1602.

### Fixed

- **Fixed Windows close-to-tray destroying the main WebView so floating-card reopen only worked once**: after tray destroy, residual `main` handles are cleared and the window is rebuilt on the UI thread, navigation is deferred until remount, and the main HWND is focused correctly. Thanks @happyplum for #1595.
- **Fixed tray Quit not actually exiting after the main window was destroyed to tray**: mark an explicit user exit before quit so `ExitRequested` no longer keeps the process alive for tray-only mode. See #1595 / #1600.
- **Fixed Codex multi-instance create/copy not applying the selected bound account**: after the profile is initialized and before create returns, credentials are written for `bind_account_id` so the new instance does not keep the source account. Thanks @kin001 for #1604 / #1599.
- **Fixed reused API keys getting duplicated when switching managed providers**: add/edit flows carry the previous provider identity and move the shared key to the newly selected provider while preserving saved labels and timestamps when possible. Thanks @kin001 for #1605 / #1597.
- **Fixed Grok CLI OAuth accounts looking expired too easily when the official CLI and Cockpit both refresh tokens**: before quota refresh or launch injection, Cockpit now picks the newest **same-account** credentials from the account store, the managed profile `auth.json`, and official `~/.grok/auth.json` (matched by principal / user id / email), prefers a still-valid access token without racing a refresh, and only falls back to refresh or re-auth when nothing usable remains.
- **Fixed local sidecar build failure after the concurrent-image merge**: session affinity and image-request selectors are combined correctly so Go no longer fails on an unused `affinitySelector`.
- **Fixed global tag delete in the account tag editor using only a browser `confirm` and being easy to mis-click**: deleting a suggested “existing tag” now opens an in-app confirm dialog (no overlay dismiss) and only then removes the tag from all accounts. See #645.
- **Fixed Codex account cards collapsing tags too early**: up to eight tags are shown with wrapping before `+N`, so three short tags are no longer forced into a collapsed chip. See #962.
- **Fixed account timestamps that used 12-hour clocks on some locales and made AM/PM hard to read**: list/create times use a fixed 24-hour format. See #859.
- **Fixed mixed monospace/system fonts on Codex cards, error text, OTP/mail previews, and session IDs**: UI text sticks to the design-system sans font; mono only where codes need it. See #1089.
- **Fixed the top error banner still showing after an account was deleted**: successful deletes clear the page-level error message on Antigravity, Codex, and shared provider account pages. See #1160.
- **Fixed Codex batch-import sticky task bars that could not be cleared after a failed or empty import**: the bar always offers dismiss; running jobs can cancel and dismiss; restoring a session with no selectable accounts clears the leftover task automatically. See #1445.
- **Fixed the Codex model-provider page with no gap between the select-all row and the provider cards**: selection bar and card grid spacing are restored. See #1164.
- **Confirmed add-account and other dialogs only close via explicit close/cancel actions, not by clicking the dimmed overlay**, matching the project modal rule and the #999 report.
- **Codex overview filters gain 0% quota and expired subscription options, and clarify the auth-failure filter label**: multi-select can isolate exhausted OAuth quotas or expired subscriptions alongside existing plan/valid/error filters. See #1156 / #681.
- **Codex can export all auth-failed accounts in one action** from the overview selection bar (JSON export modal). See #992.
- **Codex batch import supports optional bulk tags**: enter comma/space-separated tags before import; they are applied to successfully imported accounts. See #1166.
- **Fixed Codex custom sort mode resetting after switching tabs**: when the custom-sort flag is active, sort mode restores to custom on remount instead of a stale saved sort field. See #1123.
- **Fixed Antigravity list/card layout forgetting after leaving the page**: view mode always persists, independent of the “remember filters” switch. See #1200.
- **Portuguese (Brazil) locale keeps full key coverage with native strings** for the new filter/export/import UX keys (and existing parity checks). See #860.
- **Main window size and position are remembered across restarts and tray reopen**: resize/move are saved; close-to-tray destroy and full quit also snapshot geometry; the next launch and tray recreate restore width/height (and position when available), respecting the existing min size. See #948 / #1132.

---
## [1.3.5] - 2026-07-16

### Added

- **Codex API Service proxies Responses Lite web search**: the local gateway adds `/v1/alpha/search` (plus a direct-compatible path), schedules an OAuth account, and forwards to ChatGPT Codex alpha search so Lite web.run search works again.
- **Codex API Service supports Responses WebSocket**: the gateway exposes a `GET /v1/responses` upgrade route; local API Service profiles advertise WebSocket support so the client can use WS instead of always falling back to SSE.
- **Grok CLI supports full account export and re-import**: export keeps credentials for recovery; add-account tabs match Codex (OAuth · Token / JSON · API Key · Local import) so you can paste official `auth.json` or Cockpit export JSON, or pick a JSON file.
- **Codex quota error cards show a short summary with a details modal**: cards keep a compact summary (including HTTP status summaries); full error bodies (including HTML/body dumps) open via View Details so long failures no longer blow up the list layout.

### Fixed

- **Fixed model pricing settings that could not be saved**: non-long-context models (such as `gpt-5.4-mini`) may leave the long-context token threshold empty; save is blocked only when the value is invalid, or long-context price tiers are set without a valid threshold. Thanks @andrew05060414 for #1592.
- **Fixed WorkBuddy daily check-in status not matching the official client**: status queries prefer the official Buddy fuel-station endpoint `checkin-activity-status` (with fallback to `checkin-status`); the UI state machine matches the official available / claimed / inactive flow; accounts with `today_checked_in` show as Claimed, and a successful claim updates local state first then refreshes in the background so success no longer stays Not Checked In or Unavailable.
- **Fixed deleting a Grok account that was bound to an instance**: delete now clears default/multi-instance bindings automatically, so you no longer need to unbind first.
- **Fixed legacy “disable image generation” settings that left image gen clickable while the gateway hid `gpt-image-2`**: collection-level `Disabled` / `ImagesOnly` now migrate to `Enabled`, matching the 1.3.4 removal of the disable UI.
- **Fixed OAuth-backed local API Responses Lite requests that incorrectly injected hosted tools and failed or broke image generation**: HTTP, SSE, and WebSocket paths filter unsupported hosted tools while keeping client-executed tools. Thanks @kin001 for #1577.
- **Fixed WorkBuddy multi-instance data directories not matching the official layout**: defaults resolve and create the official `~/.workbuddy` config root and `~/.workbuddy/app` Electron userData layout, and start instances with the correct `WORKBUDDY_CONFIG_DIR` / `WORKBUDDY_USER_DATA_DIR`.
- **Fixed Windows app paths showing the `\\?\` extended prefix**: load, detect, save, and Settings display now strip `\\?\` / `\\?\UNC\` so users see normal drive-letter or UNC paths.

---
## [1.3.4] - 2026-07-15

### Added

- **Codex API Service Client Keys support per-key account routing and model policy**: each key can inherit the service account pool or use a custom ordered pool with a pinned priority account; keys can restrict allowed/excluded models and model prefixes; OAuth-bound and provider-gateway keys keep a fixed account scope instead of inheriting or clearing it; the sidecar enforces the selected pool and isolates session affinity per client key. Thanks @kin001 for #1470.
- **Client Keys show per-key usage for today, this week, and this month**: each key surfaces request count, compact token totals, success rate, and estimated cost using local calendar boundaries (local midnight, Monday, and the first day of the month). Thanks @kin001 for #1470.
- **Codex API Service supports random account routing**: new requests can distribute across eligible accounts while preserving session affinity, cooldown, account health, quota reserve, and model eligibility rules.
- **Optional immediate SSE 200 responses for the sidecar gateway**: commits `200 OK` and an `: accepted` SSE comment before the upstream stream opens; disabled by default, with upstream failures reported as SSE errors after headers are committed.
- **Codex API Service request logs can show and filter by multi-instance source**: instances bound to the local API service record a source marker; the log list displays the instance name, and the filter is a dropdown of instance names (no need to remember directory IDs).

### Changed

- **Removed the `image_generation` disable feature**: the previous request filtering and OAuth local-gateway workaround for providers returning `Image generation is not enabled` are no longer used; image generation remains available through the normal Codex API path.
- **Devin/Windsurf no longer participates in background token keepalive**: Cockpit will not automatically refresh and write back the local login without an explicit user action, avoiding background macOS Keychain prompts; manual account switching and bound-instance startup still inject credentials when requested.

### Fixed

- **Fixed Grok CLI still showing a “current” badge when “sync official login on switch” is off**: with the switch off, account switches no longer track a global current account and the overview no longer shows the current badge; with it on, official login sync and the current badge still work as before.
- **Fixed OAuth-backed Codex API Service requests failing or losing image tools on Responses Lite models**: regular Lite requests now filter unsupported hosted tools, while image-generation requests automatically use full Responses and preserve hosted `image_generation`, `image_gen.imagegen`, and `image_gen` namespace tools; pure API-key service behavior remains unchanged.
- **Fixed GPT-5.3-Codex-Spark missing from model selection and profile catalogs**: Spark now appears in the model selector and generated Codex profile catalogs, with quota progress available when the account reports it. Thanks @kin001 for #1470.
- **Fixed OAuth binding conflicting with Codex API Service image-generation settings and inconsistent local/third-party projection**: OAuth-bound profiles use `requires_openai_auth = true` so the OAuth login remains active; local loopback API Service always allows image-generation projection; third-party providers only write actor and related headers when the model catalog explicitly includes `gpt-image-2`, and clear stale actor headers when it does not, so the client does not open image gen and hang on Confirming; multi-instance profiles and takeover checks follow the same rules.
- **Fixed the “copy source instance” dropdown failing to open or closing immediately when creating multi-instance profiles**: the control now uses a stable portal-mounted select so parent re-renders no longer tear down the open menu.
- **Fixed Codex accounts failing to batch-import or batch-delete under special Windows mount paths**: batch operations are no longer blocked when their task snapshot directory cannot be created, and existing directories are no longer recreated.
- **Fixed Codex wakeup tasks still listing accounts after they were deleted**: deleting accounts now prunes matching `account_ids` from wakeup tasks; load / save / run also drop missing accounts; tasks with no remaining accounts are removed; cards, edit drafts, and test lists only show accounts that still exist.

---
## [1.3.2] - 2026-07-15

### Highlights

- **Fixed Codex API Service accounts not appearing and account additions hanging after an upgrade**: pricing and statistics migrations now run in background batches so accounts and existing statistics appear first; maintenance is single-flight and merges safely instead of overwriting newer configuration with a stale snapshot.
- **Fixed disabling `image_generation` not taking effect for OAuth-bound accounts**
- **Windows app-path detection now checks running processes**: app discovery no longer performs broad disk scans, and detection tasks have bounded timeouts with clearer guidance to start the target app first.

### Added

- **Grok CLI can optionally sync the official login on account switch**: the setting defaults off and keeps using a separate `GROK_HOME`; when enabled, OAuth switches for the default instance update the official `~/.grok/auth.json`. API keys launch through `XAI_API_KEY`, while additional instances always stay isolated.

### Changed

- **Startup and account-maintenance work now runs without blocking the UI**: wakeup restoration, Deep Link initialization, account-encryption migration, local-account auto-import, and background token-keeper scans no longer block the main window or account reads; slow work has timeouts, deduplication, and failure fallback.
- **Account-detail migrations now use safe background rewrites**: upgrades return usable accounts before rewriting legacy encryption or formats; if an account is updated or deleted meanwhile, the stale migration result is discarded instead of restoring old data.

### Fixed

- **Fixed Codex session-type filtering being inconsistent with bulk actions**: visible groups, selected sessions, and stale selections now follow the active conversation / external / subagent filter.
- **Fixed older asynchronous account requests overwriting newer add, delete, or switch results**: account lists and current-account state now accept only the latest response, avoiding regressions to an empty list or stale account.
- **Fixed deactivated Codex workspaces still appearing healthy**: `deactivated_workspace` now surfaces as an abnormal account state.

---
## [1.3.1] - 2026-07-14

### Highlights

- **Codex API image generation compatibility restored**: third-party API Service and API Key providers can use built-in Codex image generation again; providers exposing `gpt-image-2` and managed instances now receive the required configuration.
- **Codex account sync over SSH**: manage hosts, test connections, sync `auth.json` / `config.toml`, verify remote hashes, sync after account switches, and reload the remote Codex app-server/daemon when possible.
- **Optional Hermes auth sync on Codex switch**: OAuth account switches can update `~/.hermes/auth.json`; API Key accounts are skipped and sync failures do not block switching.

### Added

- **Settings can auto-import local client accounts**: turning the switch on immediately scans official-client logins and imports current accounts, then keeps importing when those clients switch accounts; the scan can be turned off anytime, and the system keychain may prompt once.
- **Codex API Service tiered pricing, long-context thresholds, and historical cost recalculation**: the default price book covers current Codex models (including GPT-5.6 Sol / Terra / Luna); costs resolve across Standard / Standard (long context) / Priority bands with Flex support; long-context thresholds and rates are configurable; saving or upgrading defaults can recalculate historical estimates.
- **Global “Reduce motion” setting**: tones down page fades, modal transitions, shadows/blur, and smooth scrolling while keeping essential loading feedback.
- **“Add to API Service” members support backup marks and a routing shortcut**: toggle backup on each member row and switch routing strategy next to Free-account restrict; custom routing still owns priority/weight, and backup applies under every routing strategy.
- **Codex can import personal access tokens (`at-*`) for API Service / sidecar**: import common JSON exports or line-based token lists; access-token accounts write sidecar auth metadata for reverse-proxy and local-access use.
- **Codex Token / JSON import accepts personal access tokens (`at-…` / `personal_access_token`)**: paste a single `at-…` line, JSON with that field, or `auth.json`; without refresh/id, auth is stored in the official `personal_access_token` shape (no separate add-account tab). Thanks @daodeqing for the idea and scenario reference in #1448.
- **Settings → General can set a startup page**: choose a fixed page on cold start, or “Remember last” to restore the previous page (default).
- **Optional Hermes auth sync on Codex switch**: when enabled in Settings, OAuth account switches write `openai-codex` credentials into `~/.hermes/auth.json` (`providers` + `credential_pool`); API-key accounts are skipped and failures do not block the switch. Thanks @iwillwill-ALLWILL for the idea and scenario reference in #1434.
- **Theme color packs (Nord / Tokyo Night / Catppuccin / Gruvbox / Everforest)**: Settings → General can layer a color pack on light/dark. Thanks @letr1n1ty for the idea and scenario reference in #1399.
- **External network kill switch + WebDAV domain allowlist**: when off, blocks WebDAV sync, remote announcements, and auto update checks, and can restrict WebDAV hosts. Thanks @YSheldon for the idea and scenario reference in #1104.
- **Account detail encryption at rest (AES-256-GCM)**: Antigravity account tokens and provider account detail files are stored in local envelopes with automatic plaintext migration/rotation; index/summary files stay plaintext. Thanks @YSheldon for the idea and scenario reference in #1104.
- **WebSocket session auth for high-risk account ops**: token export, account add, and account delete over the local WebSocket require the per-process auth token published in `server.json`. Thanks @YSheldon for the idea and scenario reference in #1104.
- **Codex SSH account sync**: SSH tab manages hosts, tests connection, syncs `auth.json`/`config.toml` with remote hash verification, auto-syncs after switch, and reloads the remote Codex app-server/daemon when possible. Thanks @enyihou for the idea and scenario reference in #1404.
- **Codex plan badge can use style-only variants (outline / soft / mono)**: quick settings pick a chrome style while the plan text stays the raw plan value. Thanks @vs2pk0 for the idea and scenario reference in #772.
- **Codex sessions classify as conversation / external / subagent** with a session-manager type filter (defaults to conversations); open rollout files with the OS app, multi-instance same-ID sessions require picking an instance, and total-only token stats display correctly. Thanks @andrew05060414 for the idea and scenario reference in #1510.
- **Unified Codex batch-import task queue**: one or many JSON files open the same dialog, with a choice between pre-import account checks and direct import without checks; parsing, checking, and account writes can all continue in the background with phase-specific progress, and completed scans prompt for review; the bottom-right stack shows up to three jobs and can expand to the full queue; cancelling an import stops remaining accounts while preserving completed results. Thanks @kerryNie-user for the idea and scenario reference in #1286.
- **Codex model-provider API keys can be renamed explicitly**: reusing the same key no longer overwrites a saved display name.
- **CodeBuddy local session file manager**: account page can scan and open local session-related file locations. Thanks @eye-gu for the idea and scenario reference in #1188.
- **CodeBuddy local session file listing (first slice)**: best-effort scan of common CodeBuddy data paths for session-like JSON/JSONL files. Thanks @eye-gu for the idea and scenario reference in #1188.
- **Managed local LB provider id `cockpit-codex-lb`** is exposed for wiring local API as a stable provider name. Thanks @Enjoyoer for the idea and scenario reference in #980.

### Changed

- **Removed the Gemini CLI account-management platform**: navigation, account/instance pages, tray, floating card, auto-refresh, import/export, and related local settings are gone; Antigravity Gemini model quota rows are unchanged.
- **Codex default model prices and local billing rules were upgraded**: upgrades re-seed local prices (clear prior overrides and bump the price-book version) and recalculate historical estimates; long-context cached rates match the public book.
- **“Add to API Service” member order matches the account overview**: the dialog no longer has its own sort controls—overview order is the member-list order.
- **Grok account and floating cards show fuller remaining quota**: weekly and product remaining percentages, with compact plan aliases mapped for display.
- **Floating card follows the main-window platform focus**: e.g. Grok when the main window is on Grok, with the selection remembered across windows instead of staying locked on Antigravity.
- **Tray minimize can destroy the main WebView to free memory**: close-to-tray destroys the main WebView while tray/backend keep running; reopening from tray recreates the window (falls back to hide on failure). Thanks @F0RLE for the idea and scenario reference in #686.
- **Codex account cards use denser padding/action spacing** for overview grids. Thanks @amoorkie for the idea and scenario reference in #1287.

### Fixed

- **Fixed Codex built-in image generation for third-party API Service and API Key providers**: capable providers that expose `gpt-image-2` now write the required auth gate and actor header, and registered multi-instance profiles receive the same configuration independently.
- **Fixed Codex model-provider batch tests that could not be exited while running**: the dialog can now be closed or the task cancelled at any time; cancellation stops remaining provider tests, interrupts the active request, and cleans up the temporary provider gateway.
- **Fixed “Show model-specific quota” not restoring GPT-5.3-Codex-Spark rows**: Spark additional rate limits are no longer dropped in the parser, so the quick-settings switch can show or hide them like other `additional:*` windows. Thanks for the idea and scenario reference in #1540.
- **Fixed Codex token re-import for the active account leaving the running client on the old credential**: when the imported account is already current, Cockpit re-activates it so auth.json / local projection picks up the new token without a manual switch. Thanks @lishunsheng-dev for the idea and scenario reference in #1325.
- **Fixed Windows API Service bind errors that did not mention reserved/excluded ports**: AddrInUse messages check `netsh` excluded TCP ranges and hint to change the port or inspect Hyper-V/WSL reservations. Thanks @tanzui for the idea and scenario reference in #1297.
- **Fixed Windows Antigravity data-dir detection when `Antigravity IDE` and `Antigravity` both exist**: prefer the candidate that actually has `state.vscdb`. Thanks @A-Gan for the idea and scenario reference in #1314.
- **Fixed Local API Service 404 for Responses URLs wrongly appended to a Chat Completions base**: `/v1/chat/completions/v1/responses` (and compact) route to the Responses handlers. Thanks @lawyer112 for the idea and scenario reference in #932.
- **Fixed Windows updater falling back to NSIS when the install bundle type cannot be proven**: unknown bundle type now falls back to MSI. Thanks @snvtac for the idea and scenario reference in #1320.
- **Fixed Grok CLI auth and background-refresh races that caused 401s or lost quota**: billing/user calls send the required auth header; soft refresh adopts CLI-rotated local credentials first, retries on invalid grants, and keeps cached quota when a query fails.
- **Fixed Codex / Grok multi-account batch quota refresh failures under high concurrency**: Codex group and local-access batch refresh go through a backend concurrency limit; Grok full refresh is similarly limited and retries billing transport failures with short backoff; Grok progress bars use remaining percent for width.
- **Fixed Codex API Service cost estimates that disagreed with tier, long-context, and service_tier handling**: Priority uses absolute rates when present, otherwise a multiplier; long-context adjusts input/cache/output rates for the whole session when total input exceeds the threshold; the default book covers available models such as GPT-5.6.
- **Fixed “Add to API Service” member-row plan/column misalignment and hard-to-hit backup toggles**: columns stay aligned; clicking the email selects the row, and the full backup control toggles backup without fighting row selection.
- **Fixed Codex API Service members sometimes appearing empty during startup**: persisted members remain intact until the account list finishes its first load, late stale state responses are ignored, and the dialog can still be closed while loading or saving instead of appearing frozen.
- **Fixed Windows and Linux release-package build failures**: enabled the Windows system API features required for process detection and removed invalid tray attributes left behind after Gemini CLI removal.

---
## [1.3.0] - 2026-07-13

### Added

- **Added Grok CLI (Grok Build) platform account management**: supports xAI Device OAuth and API Key accounts, local and auth.json / JSON import-export, real default-client account switching, reauthorization after credential failure, per-account working directories for launch, quota queries and alerts, tags and filters, batch operations, CLI path settings, and isolated multi-instance profiles via `GROK_HOME` on macOS, Windows, and Linux.
- **Codex account import can sync eligible accounts into the API Service pool**: after a successful import, matching accounts can be appended automatically based on preference, with skip reasons for ineligible accounts and a follow-up guide to open API Service.
- **Codex API Service custom routing supports backup accounts**: accounts marked as backup are used only when every regular account is unavailable; new requests prefer the regular pool again once it recovers.
- **Accounts added or imported inside a group join that group automatically**: opening Add Account from a group assigns successful OAuth, token, local, and file imports to the current group for Codex and Antigravity. Thanks @yxc0915 for #1525.
- **Codex can show or hide model-specific quota rows**: a quick setting toggles additional quota lines such as GPT-5.3, defaults to visible, remembers the preference, and applies to account cards and instance previews. Thanks @iwillwill-ALLWILL for #1424.

### Changed

- **Codex plan filters and quota summaries support dynamic plans**: local access, custom routing, wakeup, and model-provider binding share the same plan-filter and quota-summary rules instead of a fixed plan list.
- **Codex API Service request logs show account display names**: log rows prefer the account presentation name so multi-account traffic under one API key is easier to tell apart. Thanks @lcpdeb for #1312.
- **Windows CLI and background process launching is more consistent**: console windows stay hidden by default on related startup paths, reducing black-console flashes during use.

### Fixed

- **Fixed high CPU and memory usage on long Codex API Service conversations**: input role/metadata and built-in tool normalization now run in linear passes instead of repeatedly scanning the full JSON document for every item, while explicit proxies reuse HTTP transports to reduce connection and allocation overhead.
- **Fixed Codex overview filters that looked like missing accounts**: when group, tag, search, plan, or folder filters hide some accounts, the page shows visible/total counts, lists active filter chips, and offers one-click clear-all; plan “All” is labeled as all plans so it is not confused with the full account list; stale group filter IDs are dropped after groups load.
- **Fixed auto-switch “all accounts” scope keeping a stale selected-ID list**: switching to or loading `all_accounts` clears residual selected account IDs for Codex and Antigravity so config matches runtime (which already monitors every account in that mode).
- **Fixed Cockpit startup automatically rewriting Codex configuration**: enabled Codex API Service and sidecar processes still recover automatically with Cockpit, but startup no longer takes over or restores Codex profiles and does not rewrite `config.toml` or `auth.json`; existing writes now occur only after explicit service enable/disable, account switching, binding, or instance launch actions.
- **Fixed Codex API Key switch and sidecar rebuild writing a localhost upstream `base-url`**: local-access runtime endpoints are no longer synced back into the account's real upstream URL; sidecar `codex-api-key` entries avoid loopback addresses and try to recover the real Base URL from model-provider config, preventing gateway `no auth available` failures. See #1526.
- **Fixed Codex batch-import task bars that stayed on the account page after a failed or empty import**: closing an invalid preview discards the task, and the sticky task bar can also be dismissed manually. See #1445.
- **Fixed Codex CLI / Node discovery when installed via nvm, fnm, or asdf under GUI launches**: wakeup and CLI detection now scan common version-manager directories. See #1496.
- **Fixed Codex account cards showing noisy GPT-5.3 Codex Spark additional quota rows**: Spark-related additional rate-limit windows are hidden from the default account presentation. See #1523.
- **Fixed Codex request-log error tooltips showing only truncated text**: the list still shows a compact message, while hover reveals the full error detail. Thanks @lcpdeb for #1319.
- **Fixed account-group saves that looked successful after a disk write failure**: failed writes now surface as errors instead of leaving a false-success cache state. Thanks @yxc0915 for #1525.

---
## [1.2.0] - 2026-07-12

### Added

- **Added ZCode platform account management**: supports Z.ai and BigModel OAuth and API Key accounts, local and JSON import/export, real account switching, quota queries, tags, filters, batch operations, launch-path settings, and isolated multi-instance management on macOS, Windows, and Linux.
- **Antigravity accounts can now use a persistent custom order**: select custom sorting to arrange accounts by dragging or with move buttons, reopen the editor from the toolbar, and keep the order across reloads as accounts are added or removed. Thanks @khanra17 for #1501.
- **Codex model providers can enable Responses WebSocket per provider**: each provider can persist its WebSocket transport capability, which is synchronized to the account and Codex configuration when adding accounts, editing credentials, switching providers, or starting instances; Chat Completions and built-in OpenAI remain disabled. Thanks @longwQaQ for #1512.

### Changed

- **Codex model loading now uses dynamic discovery**: removed the CDP-based `codex_model_injector` and Cockpit-managed static model catalog overrides; the official client now discovers models from the active provider or profile-local gateway, while user-defined model catalogs remain intact.
- **Codex Chat Completions providers now use stable client model aliases**: upstream models are mapped to official-client-compatible model slots and translated back before requests are sent, with generated profile overrides cleaned up when no longer needed.
- **Codex OAuth offers an in-app incognito WebView on macOS**: Windows and Linux continue to use the regular browser and manual callback flow without showing this option.

### Fixed

- **Fixed legacy Antigravity launch fallback opening Antigravity IDE on Windows**: taskbar shortcut matching now excludes Antigravity IDE when Cockpit is launching the legacy Antigravity app. Thanks @khanra17 for #1453.

---
## [1.1.10] - 2026-07-11

### Fixed

- **Client Key usage ranges now follow local calendar boundaries**: daily usage starts at local midnight, weekly usage starts Monday at local midnight, and monthly usage starts on the first day of the month instead of using rolling 24-hour, 7-day, and 30-day windows. The range labels now read Today, This week, and This month.

---
## [1.1.9] - 2026-07-11

### Changed

- **Client Key routing and usage are easier to scan**: the shared usage range now sits above the service totals, identifies its rolling 24-hour, 7-day, or 30-day window, and each Key separates its routing-account scope from labeled request, token, success-rate, and estimated-cost metrics.

### Fixed

- **Refreshing statistics now expires old events from rolling windows**: state snapshots recompute all three time windows against the current time, while switching the range updates the already-loaded view immediately without waiting for another backend reload.

---
## [1.1.8] - 2026-07-11

### Fixed

- **Client Key usage now refreshes reliably when switching daily, weekly, and monthly ranges**: range changes reload the latest local statistics and rebuild each Key's request, token, success-rate, and cost view from the selected window.
- **Local Windows packages now include a sidecar compatible with OAuth quota-reserve startup arguments**.

---
## [1.1.7] - 2026-07-10

### Changed

- **Compact per-client-key token usage**: client-key rows now render token totals with the same compact notation as service totals, such as `56.7M`.

---
## [1.1.6] - 2026-07-10

### Fixed

- **Fixed Codex API Service compatibility snippets duplicating `/v1`**: OpenAI and Responses now use the service's existing `/v1` base URL, while Anthropic, Gemini, and Ollama receive the correct service-root paths.

---
## [1.1.5] - 2026-07-11

### Added

- **Codex API Service client keys can use independent account-pool scopes**: each key can inherit the service pool or select its own OAuth and API Key accounts, with the selected scope shown alongside that key's request, token, success-rate, and estimate totals.
- **Codex API Service can protect quota on its bound OAuth account**: separate 1-100% reserves can be configured for the 5-hour and weekly windows; HTTP, WebSocket, embedded-gateway, sidecar, and session-affinity routing remove only the bound account from the eligible pool when either remaining quota reaches its reserve, while missing, stale, invalid, or failed quota snapshots fail closed.
- **OAuth quota protection is continuously monitored and visible**: while API Service is running, the bound account quota refreshes every minute and after successful use with request throttling; sidecar mode hot-reloads the dynamic quota snapshot without restarting, and the Codex account card shows the effective window, remaining quota, and reserve when quota is near or below the configured threshold.

### Changed

- **Announcement popups now work across the entire app**: announcements are checked from a persistent app-level host instead of only when the dashboard is open, with throttled background, focus, and visibility refreshes; popups wait for existing dialogs to close and do not repeat when navigating between pages.
- **Codex account selectors now share the account-overview behavior**: overview search state is persisted, and the API Service member picker plus OAuth binding selector reuse the same search, plan and validity, tag, group, sort direction, and custom-order rules; OAuth accounts without a usable `refresh_token` remain visible but disabled with an explanation instead of disappearing from the picker.
- **Codex API Key usage refresh is centralized across account views**: scheduled refreshes update eligible API Key accounts, and cached usage is shared between the dashboard, account overview, and model provider manager; providers without usage-query support are remembered to avoid repeated requests, while manual refresh can force a retry.
- **Desktop updates and release assets now resolve the exact target**: Windows MSI and NSIS, macOS Apple Silicon and Intel, and Linux AppImage, DEB, and RPM packages for x86_64 and ARM64 receive separate signed manifests and stable asset names; legacy `latest.json` remains available until all target builds finish so older clients do not receive incomplete release metadata.

### Fixed

- **Fixed scoped client keys bypassing their selected account pool at the sidecar**: account IDs are now carried into the sidecar manifest and enforced before credential selection.
- **Fixed session affinity leaking an account choice between client API keys**: affinity cache entries are now namespaced by client key, so different keys may safely use the same downstream session identifier without crossing account-pool scopes.
- **Fixed the release metadata version drift**: frontend, Tauri, and lockfile package versions now stay aligned.
- **Fixed Codex 5.6 Responses Lite request compatibility**: `gpt-5.6-sol`, `gpt-5.6-terra`, and `gpt-5.6-luna` now advertise and enforce disabled parallel tool calls, the Responses Lite header is preserved across `/responses`, `/responses/compact`, HTTP, and WebSocket paths, and non-Lite models retain an explicit `parallel_tool_calls: false` setting.
- **Fixed Windows official ChatGPT launch-path migration**: discovery now prefers the ChatGPT Store package over legacy Codex packages, migrates saved official Codex Store paths when ChatGPT is available, rejects keyword-matching helper executables, and preserves custom executable paths.
- **Fixed invalid Codex quota responses being treated as fully available**: missing or out-of-range `used_percent` values and account-preparation failures are persisted as refresh errors instead of producing misleading remaining quota or bypassing quota protection.

---
## [1.1.4] - 2026-07-10

### Changed

- **Expanded Codex 5.6 model catalog compatibility**: official-client and API Service model responses now preserve the display names, ordering, default and supported reasoning levels, Ultra capability, and priority service tier metadata for `gpt-5.6-sol`, `gpt-5.6-terra`, and `gpt-5.6-luna`.
- **Improved Codex API Service streaming compatibility through proxies**: requests to `chatgpt.com` now use the standard Go HTTP transport instead of the custom uTLS HTTP/2 connection that could produce `tls: bad record MAC`; Anthropic continues to use its existing uTLS transport.

---
## [1.1.3] - 2026-07-10

### Added

- **Added support for the latest official Codex 5.6 model entries**: API Service, managed official-client model catalogs, and wakeup model presets now include `gpt-5.6-sol`, `gpt-5.6-terra`, and `gpt-5.6-luna`; existing users receive the new presets without replacing custom presets.

### Changed

- **Codex OAuth API Service compatibility is closer to the official client**: OAuth-backed text conversations no longer inject the hosted `image_generation` tool, while image endpoints remain available and API Key accounts keep their existing image-generation behavior.
- **Codex local access profile takeover keeps managed model catalogs refreshed**: already-attached official client profiles are rewritten when needed so updated model catalogs continue to reach the client.
- **Settings no longer shows the top promotion banner by default**.

### Fixed

- **Fixed Codex API Service requests that mix official `image_gen.imagegen` tools with hosted `image_generation`**: the Rust gateway and Go sidecar now remove the hosted image tool and matching `tool_choice` when the official image tool is already present.

---
## [1.1.2] - 2026-07-10

### Added

- **Added support for the official Codex client renamed to ChatGPT**: launch-path detection, Store/Appx discovery, process scanning, window focus, and app-server resolution now recognize both ChatGPT and legacy Codex clients on Windows and macOS.

---
## [1.1.1] - 2026-07-08

### Changed

- **Chinese app multi-open terminology is unified**: Chinese UI, docs, announcements, and runtime messages consistently use `应用多开`.
- **Codex wakeup and API Service model lists now prefer current GPT-5.4+ models**: legacy GPT-5.1 through GPT-5.3 Codex presets are pruned from defaults and migrated out of existing wakeup presets, while the official wakeup fallback uses `gpt-5.4`.
- **Antigravity suite navigation is more consistent**: Antigravity instances, wakeup tasks, and wakeup verification stay in the Antigravity suite context and are available from the overview tab header.

### Fixed

- **Fixed Codex token refresh authority conflicts between Cockpit and API Service**: the API Service sidecar no longer performs its own OAuth auto-refresh when launched by Cockpit, and refreshed Cockpit tokens are written through to sidecar auth files to reduce `refresh_token_reused` failures. Thanks @wuuconix for #1442.
- **Improved Codex API Service performance with large account pools**: starting, stopping, and rebuilding the local sidecar configuration now avoids unnecessary auth-file rewrites, removes only stale auth files, and does not start the gateway just to disable it.
- **Reduced app-exit stalls caused by Codex API Service shutdown**: app exit now schedules local gateway cleanup asynchronously instead of blocking the main Tauri event loop.
- **Fixed Codex sensitive note metadata being dropped during import**: JSON, auth-file, batch, access-token, refresh-token, and full-token imports now preserve password, 2FA secret, phone number, mail query URL, and notes when present.
- **Fixed dropdown and instance account-picker jitter**: dropdown panels no longer recalculate position from their own internal scrolling, selected items scroll into view without smooth-scroll loops, and repeated identical placement updates are skipped.
- **Fixed tag editing state when switching Codex accounts**: opening the tag editor for another account resets the modal to that account's tags and notes.
- **Improved dark-mode tag filter visibility**: single tag filter controls have clearer contrast and active styling in dark mode.

---
## [1.1.0] - 2026-07-07

### Added

- **Trae suite support**: Trae, TRAE SOLO, Trae CN, and TRAE SOLO CN now support local import, OAuth login, account switching with each client's real on-disk rules, quota refresh, launch-path settings, app icons, dashboard entries, and default grouping under Trae.
- **Trae suite authorization is separated by client and region**: international and CN clients use their own authorization, callback, token exchange, refresh, and local storage rules so accounts from different Trae clients stay isolated.
- **Codex account notes now include delivery fields and mail-code preview**: account notes can store password, 2FA secret, mail query URL, phone number, and remarks; mail query URLs can be refreshed, opened in the browser, copied, and preview the first continuous six-digit verification code found outside HTML tags.
- **Codex pending OAuth drafts, browser imports, and exports support the new note fields**: pending authorization cards can keep the same note details before authorization finishes, and supported export formats can include sensitive note fields only when explicitly enabled.
- **Codex account cards can show additional rate-limit data**: more locally available plan and rate-limit fields are preserved and displayed. Thanks @iwillwill-ALLWILL for #1405.
- **Codex API Key account bundles can sync managed model catalogs**: custom Responses API Key bundles write an account-specific model catalog, include the auto-review model when needed, and clean up the managed catalog when it no longer applies. Thanks @usertianziyang for #1429.

### Changed

- **Navigation and account overview state persist more predictably**: the app remembers the selected page, account overview filters, intentionally empty filter values, temporary tab filter state, and selected tabs more consistently. Thanks @xdd666t for #1351.

### Fixed

- **Fixed Codex opaque access-token imports and access-token-only account switching**: `at-...` credentials and access-token-only accounts can be imported, switched, and reported with clearer status without inventing a refresh token. Thanks @iwillwill-ALLWILL for #1412 and #1425.
- **Fixed macOS startup-minimized behavior**: startup minimized with a hidden Dock icon no longer shows the main window briefly before hiding. Thanks @FateLightX for #1406.
- **Fixed Windows Antigravity legacy current-account readback**: legacy account detection now handles system credential mode. Thanks @khanra17 for #1370.

---
## [1.0.5] - 2026-07-05

### Added

- **Codex can filter by real plan types such as `K12`**: these accounts are easier to find and clean up.
- **Codex account overview now includes one-click wakeup tests**: OAuth accounts can be selected quickly for wakeup checks.
- **Codex API Service now supports first-account routing**: requests can stay on the first account in the account pool.
- **Codex request logs now support estimate recalculation**: historical request estimates can be recalculated with current model prices.
- **Codex session visibility repair now supports previews**: users can preview the affected scope before running a repair.
- **Codex sessions now support export previews, import/export, and background progress**: users can confirm the session list, total size, and save location before export, import packages into a target instance, and track transfers with a minimizable progress dialog.
- **Codex sessions now include Trash management**: users can review Trash size, restore sessions, or permanently delete one, selected, or all trashed sessions.
- **Codex account notes now show a copyable email**: the note dialog shows the account email for easier sign-in and account checks.

### Changed

- **Improved background performance**: large account lists create less background refresh, request, and UI pressure.
- **Improved Codex batch import and batch deletion**: flows now support continuation, background progress, and failed-item retry.
- **Improved the Codex account-note 2FA picker**: the dropdown shows secret names, notes, current codes, and short secret previews more clearly.
- **Unified bulk selection across platform account pages**: Cursor, Gemini, GitHub Copilot, Kiro, Qoder, Trae, Windsurf, Zed, and CodeBuddy account pages now use a consistent bulk action flow.
- **Improved top banner stability**: temporary remote config failures no longer make the banner state jump around.

### Fixed

- **Fixed Codex account list and deletion errors caused by stale index records**.
- **Fixed Codex saves possibly overwriting existing configuration fields**.
- **Fixed Codex token refresh and API Service 401 retry issues**.
- **Fixed Codex session lists sometimes using inaccurate ordering**.
- **Fixed app update relaunch being blocked by API Service shutdown failures**.
- **Improved multi-platform switching, launch path detection, and current-account readback**.
- **Improved Cursor and Zed error messages**: authorization failures and 401 issues are easier to diagnose.

---
## [1.0.4] - 2026-07-04

### Important Notice

We are sorry for the disruption caused by the platform package and hot-update changes introduced in `1.0.1` through `1.0.3`. In some environments, those changes caused package installation, upgrade, account switching, and Codex API service issues. For `1.0.4`, we are rolling the app implementation back to the stable `0.26.5` baseline so account management, switching, and core workflows remain reliable.

The platform package work will be redesigned and verified more carefully before it returns. Users on `1.0.x` can upgrade directly to `1.0.4` without manually downgrading.

### Changed

- **Restored the stable `0.26.5` implementation**: temporarily rolls back platform package, bundled package, and remote platform UI changes.
- **Restored the previous account and switching flows**: account lists, authorization, switching, tray state, and related core workflows return to the stable `0.26.5` behavior.
- **Paused the official platform zip hot-update channel**: package installation, upgrade, rollback, and host compatibility rules will be reviewed before this capability is reintroduced.

### Known Notes

- `1.0.4` does not include the platform package capabilities added in `1.0.1` through `1.0.3`.
- If a user already installed `1.0.x` platform packages, this version prioritizes restoring the previous host-managed behavior; platform package cleanup and redesign will be handled separately.

---
## [0.26.5] - 2026-06-20

### Added
- **Codex model providers can now be tested in one batch**: the model provider page can select saved providers, run real conversation tests through the local gateway, show the tested protocol and model, and select failed or unused providers for deletion together with their linked Codex API Key accounts.
- **Codex model providers now support custom ordering**: provider cards can be arranged manually with the same style of ordering controls used by account overviews.

### Changed
- **Codex model-provider tests now reuse the same local gateway paths as real use**: Responses-native providers test through the regular API Key account pool, Chat Completions providers test through provider gateway, and test requests carry provider, key, model, and run diagnostics to upstream-compatible services.
- **Codex binding and test flows now handle `image_generation` compatibility consistently**: API Key, API Service, and model-provider OAuth binding can disable the `image_generation` tool for text conversations, while API Service and provider tests temporarily apply the same text-only filter without removing image models.
- **Codex API Service now keeps session affinity enabled by default**: new and migrated local gateway configurations prefer stable routing for the same conversation, reducing account-switch churn and the chance of triggering provider risk controls, while still allowing users to turn it off later.

### Fixed
- **Codex sidecar streaming retries are less aggressive after retryable failures**: bootstrap retries now use throttled backoff delays and clearer unavailable-auth status handling, reducing dense retry bursts during transient failures. Thanks @lcpdeb for the contribution in #1268.
- **Responses-native Codex API Key accounts bound to OAuth now use the profile local gateway when `image_generation` is disabled**: official Codex profiles route text conversations through localhost for filtering, while Chat Completions accounts continue to use the instance provider gateway branch.
- **Codex local gateway filtering now wins after payload overrides**: when text conversations disable `image_generation`, payload rules can no longer re-add the hosted image tool before the upstream request.
- **Codex instance binding changes no longer leave stale profile sidecars running**: switching a profile from a gateway-backed provider to a regular account, API Service, or another provider stops the old sidecar before applying the new binding.
- **Codex API Key cards keep provider switching available in the card body**: the duplicate bottom action remains removed, but the inline provider switch entry is available again for saved provider changes.

---
## [0.26.4] - 2026-06-19

### Added
- **Claude Desktop launch targets are easier to choose on Windows**: Settings and quick settings can scan WindowsApps, Start menu entries, and a custom scan root, then let users pick either the Microsoft Store app target or a real `Claude.exe`.
- **Codex reset-credit details are clearer**: Codex accounts can show available reset credits with richer detail and expiry information before users choose to reset usage.

### Changed
- **Claude default and multi-instance startup paths are separated more clearly**: the default desktop account can use the official Windows app target, while multi-instance launches guide users to select a real `Claude.exe` path.

### Fixed
- **Windows Claude startup and path scanning no longer flash black command windows**: helper probes now run hidden while resolving Store, WindowsApps, and executable launch targets.
- **Windows in-app updates are less likely to be blocked by background helper processes**: Cockpit now stops its related background components before restart or update so files such as `cockpit-cliproxy.exe` can be replaced cleanly.

---
## [0.26.3] - 2026-06-19

### Added
- **Claude now supports more third-party model services**: when adding a Claude API account, users can choose common providers and have connection details and model setup filled automatically.
- **Claude third-party model setup is easier to complete**: model mappings are generated from available models, so users only need to confirm how real models map to Claude-selectable models, with new mappings filled in automatically when more models are added.

### Changed
- **Claude default-account launch now feels closer to the official app**: switching the default account launches Claude in the normal official flow, while multi-instance launches remain separately managed.
- **Claude third-party account details are more complete**: accounts keep provider, model capability, and display information so account cards and model catalogs stay consistent.
- **Codex API Key account pages are cleaner**: duplicate provider-switch shortcuts have been removed, and card actions stay stable when more buttons are visible or the window is narrow.

### Fixed
- **Codex now fills the correct address when adding APIKEY.FUN accounts**: when APIKEY.FUN or another sponsor provider is selected by default, the account name and Base URL follow that provider instead of the OpenAI address.
- **Claude signed-in accounts recover more easily from stale local paths**: when a usable local sign-in snapshot still exists, the account list can repair the record and reduce false "login unavailable" states.

---
## [0.26.2] - 2026-06-18

### Fixed
- **Codex provider gateway now preserves versioned provider base paths**: Chat Completions providers whose Base URL already includes a version root such as `/api/coding/paas/v4`, `/api/coding/v3`, or `/v2/coding` now route to the provider endpoint without adding an extra `/v1`.
- **Codex wakeup no longer pauses when the legacy CLI is missing**: wakeup state and overview availability now follow the official direct-chat runtime instead of the old CLI probe, and the saved-state notice reflects the backend result.
- **Dashboard Codex API cards look correct in dark mode**: Codex API Key mini cards on the dashboard now use a dark-theme surface instead of inheriting the light sponsor-style gradient.

---
## [0.26.1] - 2026-06-18

### Added
- **Codex reset credits are now visible and usable**: Codex accounts can show available reset credits and reset the 5-hour quota when credits are available.
- **The app can now start minimized**: General settings now include a startup-minimized option that minimizes the main window after launch while keeping Dock, taskbar, and tray restore available.

### Changed
- **Claude quota refresh now runs silently**: Claude sign-in accounts use local cookies to request the Claude Web API instead of opening an Electron helper in the background.

### Fixed
- **Codex reauthorization now updates the original account**: reauthorizing an expired Codex OAuth account updates the selected account instead of creating a duplicate, and removes duplicate records with the same identity when possible.
- **Trae login now works with the latest official flow**: Trae authorization has been updated for the current official client behavior, fixing recent login failures.
- **GitHub Copilot login now supports the latest authorization flow**: GitHub Copilot authorization has been updated to fix recent login failures.
- **Codex provider gateway tool use is more stable**: Claude Code tool calls routed through Codex no longer leak unmatched tool-call records to upstream responses.

---
## [0.26.0] - 2026-06-18

### Added
- **Claude platform management is now available**: Cockpit can manage Claude and Claude CLI accounts in one workspace and show them as one Claude platform across navigation, dashboard, layout, and floating cards. It supports Claude sign-in, Claude Code OAuth/API Key accounts, Claude Gateway provider setup, quota and identity cards, APIKEY.FUN prefill, and separate Claude/CLI instance launch flows.
- **Antigravity now distinguishes Desktop and IDE instance management**: Antigravity and Antigravity IDE use separate launch/runtime targets, icons, instance stores, and PID detection so each client can be managed independently.

### Changed
- **Codex session visibility repair keeps switching lightweight**: account/API switches no longer run heavyweight repairs inline, while the manual repair dialog keeps selectable repair depth, progress feedback, and session-level targeting.
- **Account import/export and modal flows are more consistent**: export dialogs, group pickers, destructive confirmations, and modal error handling use the shared preview/confirmation patterns more consistently across platforms.

---
## [0.25.7] - 2026-06-15

### Added
- **APIKEY.FUN now has a fuller key workspace**: saved keys can retain the last queried balance, automatically reload the first saved key when the page opens, show usage details, read the current key's available model list, and prefill Codex provider setup without directly creating the target account.
- **Codex session management now supports targeted session copy and recovery workflows**: selected sessions can be copied to a target instance, moved to the trash, restored later, selected across all projects, and inspected with copied session IDs while target instance choices follow the same order as the instance list.

### Changed
- **Gemini quota display now uses quota-summary buckets**: Gemini quota refresh reads `retrieveUserQuotaSummary` so account pages, dashboard cards, tray items, and native menus can show Gemini and third-party 5-hour and weekly quota windows more consistently. Thanks @xdd666t.
- **Codex session visibility repair now separates light and deep paths**: post-switch automatic repair only updates the `state_5.sqlite` session records used by the official sidebar, while manual Repair Visibility can choose deep repair to scan rollouts, `session_index.jsonl`, and SQLite indexes before rebuilding the official sidebar state.
- **Codex fast service tier now maps to `priority` more reliably**: fast-tier requests preserve the intended priority behavior through local access, instance launch, Responses payload conversion, and sidecar manifests. Thanks @lcpdeb.
- **Model-provider usage querying is shared across Codex and APIKEY.FUN**: provider balance and usage checks now use a common service path, keep cached usage visible while refreshing, and classify unsupported usage endpoints consistently.

### Fixed
- **Windows Codex account switching now closes the real running app**: switching the default account also matches Store/default-launched Codex processes that use the official app data directory instead of the managed directory.
- **Windows Codex launch argument handling is more robust**: empty argument lists and Windows command construction are handled more defensively during Codex startup. Thanks @lcpdeb.
- **Codex session copy and restore are safer for duplicate sessions**: restoring or copying a session now treats an existing identical session as idempotent, avoids overwriting different sessions, and keeps session index metadata aligned with the restored rollout.
- **Codex API Service startup failures now carry better diagnostics**: the sidecar reports startup stages and the desktop app waits longer for the ready event, making startup timeout errors easier to diagnose.

---
## [0.25.6] - 2026-06-09

### Added
- **Codex API Service now exposes broader protocol-compatible endpoints**: the same local service can serve OpenAI Chat and Responses, Anthropic Messages and token counting, Gemini model/generation/count-token routes, and Ollama model/chat routes, with provider-gateway translation for Chat Completions-backed accounts.
- **Codex API Service now shows protocol connection examples**: the API Service page lists copyable OpenAI, Responses, Anthropic, Gemini, and Ollama environment snippets plus the supported model-catalog endpoints.

### Changed
- **Codex account deletion is now lightweight for large account sets**: deleting accounts removes the account records and the API Service main account-pool entries without scanning remaining accounts, clearing deep API Service references, or reloading the gateway.
- **Codex batch file import skips quota checks by default**: file import now parses files into the existing selectable preview list first, keeps quota checks behind an opt-in toggle, and preserves the import-selected flow.
- **Codex account bulk actions can now target all matching results**: after selecting the current page, users can explicitly select every account matching the current filters before deleting or moving them to a group.

### Fixed
- **Codex Chat Completions providers can start through their instance provider gateway again**: provider-gateway accounts now use their own eligibility check while the global API Service regular account pool continues to exclude Chat Completions API Key accounts.
- **Codex quota refresh failures now update the account list state**: when a usage request records a quota error such as an invalidated token, the account list and current account state are reloaded even though the refresh action returns an error.
- **Windows Antigravity shortcut launches now resolve the real app process more reliably**: launching through a pinned shortcut hides the helper console output and waits briefly for the actual Antigravity PID instead of returning only the transient `cmd` process.
- **Windows Antigravity account switching and auto-start no longer create duplicate taskbar icons**: launching through the managed shortcut path now avoids leaving an extra taskbar entry during account switching or automatic startup.

---
## [0.25.5] - 2026-06-08

### Changed
- **Antigravity IDE and Antigravity account switching now preserve official OAuth metadata**: OAuth imports, refreshes, local IDE state injection, account records, and official Language Server wakeup now keep the OAuth client key and `id_token`, and Antigravity IDE local state updates `userStatus` plus enterprise project preferences from the same token metadata.
- **Antigravity Desktop account switching now follows one auth write path per client version**: Antigravity 2.0+ writes the system credential path, while older Desktop builds keep using the SQLite state database, avoiding mixed credential writes during switching.

### Added
- **Codex default-account switching can now mirror auth state into WSL on Windows**: settings and quick settings expose a WSL Codex directory option, and default account switching writes the selected `auth.json` and `config.toml` projection into that directory, including API Key accounts bound to OAuth.

### Fixed
- **Antigravity non-enterprise switching clears stale enterprise preferences**: switching away from enterprise accounts removes the previous enterprise project preference from the local IDE state.
- **Windows WSL and proxy helper probes no longer flash console windows**: WSL network-prefix detection and Windows registry proxy lookup now launch their helper subprocesses with hidden console flags.

---
## [0.25.4] - 2026-06-08

### Added
- **WebDAV and local backup retention days can now be configured independently**: WebDAV backup cleanup can use its own retention policy instead of sharing the local backup retention setting.

### Changed
- **Codex API Service account-pool changes now return without waiting for a gateway reload**: saving API Service members and removing deleted accounts from the pool update local state first and trigger a single background gateway reload, keeping the add/delete flows responsive on large account sets.
- **Large Codex account pickers now paginate their results**: the API Service member picker and Codex wakeup account pickers show paged account lists, reducing UI work when more than 1,000 accounts are present.
- **Codex account-page large-list work is more focused**: API Service member saving reuses the current account snapshot instead of issuing another full account read, and team-account profile hydration only targets the current page.
- **APIKEY.FUN presentation is clearer in dark mode**: the partner relay copy now says “official Cockpit partner relay”, and the APIKEY.FUN page adds dark-theme styling for panels, inputs, buttons, cards, messages, and key rows.

### Fixed
- **Deleted Codex accounts are fully removed from API Service references**: account pools, scoped API keys, custom routing rules, account model rules, runtime cache, response affinity, cooldowns, and bound OAuth references are cleaned when accounts are deleted.
- **Codex API Service sidecar no longer restarts for quota-only manifest changes**: sidecar fingerprints ignore volatile remaining-quota fields while still detecting real routing and account changes.
- **Codex API Service excludes Chat Completions API Key accounts from the regular account pool**: accounts that require the instance-specific provider gateway are no longer selectable for the global API Service pool, and the member picker shows an explicit unsupported status.
- **Codex API Service is more stable on large local datasets and large requests**: startup raises the process file-descriptor soft limit on macOS/Linux, oversized declared HTTP request bodies are rejected before reading, and the sidecar can resolve macOS/Windows system proxy settings into an explicit upstream proxy URL.
- **CLIProxyAPI sidecar preserves Codex reasoning effort for manifest models**: model registry entries now keep static thinking support for Codex models and aliases, so requests such as `reasoning.effort = high` survive the sidecar translation path.
- **Restoring backups no longer overwrites unrelated configuration fields**: import and restore flows preserve configuration values outside the restored backup scope.
- **MFA backup fields are handled more safely during backup transfer**: backup import/export avoids unsafe dynamic handling of MFA backup fields while keeping the related locale keys in sync.
- **WebDAV service URL input now aligns with the other settings fields**: the WebDAV address field uses the same width behavior as neighboring settings controls.
- **Pull request builds are more reliable on Windows runners**: PR builds now use the dedicated Tauri CI config file instead of inline JSON arguments that can be misparsed by Windows shells.

---
## [0.25.3] - 2026-06-07

### Fixed
- **Codex Chat Completions providers now use isolated local gateways per instance**: API Key accounts configured for Chat Completions start a dedicated provider gateway for the target Codex profile with its own local port, avoiding conflicts with the global API Service gateway or other Codex instances.
- **Codex default-instance process matching now follows the official client launch shape**: the default desktop instance is detected without requiring `CODEX_HOME` or a managed profile directory, improving launch state, stop behavior, PID tracking, and window focus for the official default instance.
- **Codex config.toml cleanup no longer removes user-managed provider settings**: Cockpit now only removes its own provider-gateway model catalog and model override, preserving external `model_catalog_json`, custom providers, and other user configuration.
- **Windows provider-gateway sidecars no longer open visible console windows**: background sidecars launched for Codex provider gateways keep the Windows hidden-console startup behavior.

---
## [0.25.2] - 2026-06-06

### Added
- **Codex Chat Completions providers can now launch directly from account switching**: API Key accounts configured for Chat Completions, including common domestic model providers, automatically enable the local provider gateway, write the model catalog, and select the provider model when switching accounts.
- **Codex API Key accounts can be edited again**: account cards and account lists restore the edit action for saved API Key accounts, allowing users to update the key, Base URL, protocol, model catalog, vision capability map, and vision routing model without recreating the account.
- **Codex batch import is easier to monitor and control**: importing multiple JSON files now scans accounts one by one, shows live progress, summary stats, and a flat account list, supports resuming after cancellation, provides quick selection for all or healthy accounts, and still lets users manually include abnormal accounts before importing.
- **Codex provider gateway now supports explicit vision routing**: providers can configure a default vision routing model so image requests move to a capable model when the selected model does not support images.
- **Codex default-instance launching is more reliable across macOS and Windows**: default Codex launches use the platform app entry where possible, probe the launched process more accurately, and fall back to the executable path when the system entry cannot be resolved.

### Changed
- **Codex provider image handling is now predictable**: unsupported image input returns `unsupported_image_input` when no routing model is configured, while routed image requests preserve the original image payload instead of replacing it with placeholder text.
- **Codex model injection is narrower and less intrusive**: the injector now targets the specific Statsig config ID (`107580212`), removes broad object-graph traversal, and marks the simplified behavior with injector version `2`.
- **Codex provider management is easier to scan**: provider cards use shorter labels, and provider settings include clearer vision-model and routing-model guidance.
- **Original sidebar spacing is tighter**: the capsule sidebar uses smaller padding and item gaps so the original layout feels less sparse.

---
## [0.25.1] - 2026-06-06

### Changed
- **Codex model-provider switching is more reliable**: switching between model providers, API Key accounts, and regular accounts now applies to the active Codex configuration sooner and repairs history visibility when needed, reducing cases where conversations disappear after switching.
- **Codex model providers now preserve the user's previous model choice**: switching back from a third-party model provider to a regular account restores the earlier official model selection instead of leaving the previous provider model behind.

### Fixed
- **Fixed Codex launch issues for some Windows installations**: Codex now starts more reliably from Windows Store or protected install locations while keeping the intended instance directory, launch arguments, and environment settings.
- **Fixed third-party models being treated as unavailable by the local gateway**: models already listed in a provider catalog, such as `deepseek-v4-pro`, no longer fail with an incorrect “not available for this API Key” message.
- **Fixed provider protocol choices not being fully saved with API Key accounts**: adding, editing, or quick-switching providers now keeps the selected Responses-native or Chat Completions mode so future launches match the UI configuration.
- **Fixed provider models sometimes not appearing in Codex quickly enough**: when the model catalog is written slightly later than the Codex page loads, Cockpit now waits and patches the model list more reliably.

---
## [0.25.0] - 2026-06-06

### Added
- **Codex model providers now support a full provider-management workflow**: the Codex model provider page adds multiple API Keys per provider, searchable API Key and instance pickers, provider search/filter/sort, bulk selection and deletion, provider service panels, OAuth binding, and quick enable actions that align with the account page card interactions.
- **Codex third-party API Key quota detection now supports `new-api` and compatible third-party usage providers**: Cockpit detects supported quota endpoints, caches the detected provider type, keeps previous quota data visible, follows the existing quota refresh strategy, and renders provider-specific core metrics across account cards, dashboard cards, model provider cards, service panels, and the macOS menu bar.
- **Codex provider protocol selection is now explicit**: provider setup defaults to Responses-native mode except for known Chat Completions providers, exposes a styled protocol selector with inline help, and only uses the local gateway for Chat Completions providers.
- **WebDAV backup synchronization**: Settings now includes WebDAV backup sync configuration, service wiring, locale coverage, and data-transfer support for synchronizing Cockpit backup data. Thanks @xdd666t.
- **Codex wakeup and session-repair improvements from community PRs**: wakeup requests now include the official `StartCascadeRequest.source` field, and Codex visibility repair reconciles `session_index.jsonl` before repair. Thanks @Slone123c and @andrew05060414.

### Changed
- **Codex model providers can now connect Chat Completions models such as `deepseek-v4-pro`**: Responses-native providers stay in direct mode, while Chat Completions providers use the local gateway for protocol conversion and only show gateway-related model catalog and image-input controls when that protocol is selected.
- **Codex model provider cards and service panels now reuse the account-page quota presentation**: provider cards keep cached quota data visible, expose manual refresh controls, render `new-api` and compatible third-party usage fields with provider-specific layouts, and keep provider details in one scrollable service panel.
- **Codex OAuth login is more stable on Linux**: OAuth callback handling avoids duplicate completion and improves the Linux login flow.

### Fixed
- **Codex provider OAuth binding now takes effect when enabling a model provider**: model provider OAuth binding is synchronized to the actual API Key account used for launch, matching the account page behavior.
- **Codex wakeup through the official Language Server no longer fails because of a missing request source**: wakeup requests now inject the official `StartCascadeRequest.source` field expected by the upstream service. Thanks @Slone123c.
- **Codex session visibility repair now reconciles `session_index.jsonl` before repairing visibility**: the repair flow updates the session index so hidden or stale sessions can be repaired more reliably. Thanks @andrew05060414.

---
## [0.24.12] - 2026-06-03

### Added
- **Codex API Service now more closely follows official Codex client traffic behavior**: sidecar requests use stronger client fingerprinting, reasoning/signature replay support, sanitized request signing, and expanded Responses/WebSocket handling; the maintained Legacy/WebSocket gateway also fills Codex client metadata and turn metadata while dropping invalid reasoning signatures, so account-pool requests look more consistent with official client flows.
- **Codex wakeup tasks now support execution modes**: each Codex wakeup task can run directly or require confirmation with a configurable timeout before execution. Thanks @Ac-spider.

### Changed
- **Codex API Service errors now preserve fuller diagnostics**: local API Service tests, request logs, and upstream failures keep more complete error details so operators can distinguish auth failures, quota failures, proxy issues, and upstream response problems.
- **Codex API Service account-pool health now avoids marking quota-refresh-only failures as abnormal accounts**: non-auth quota refresh failures no longer have the same effect as 401-style authentication failures, reducing unnecessary account exclusion.
- **Codex API Service gateway compatibility is kept across Legacy, Sidecar, and WebSocket paths**: routing, usage capture, image handling, reasoning output, and stream completion behavior are aligned across the maintained gateways instead of favoring a single path.
- **Account-level refresh settings now match platform-level refresh controls**: account overrides use the same preset set as platform defaults and support custom minute values without offering inconsistent 30/60 minute presets. Thanks @Ac-spider.
- **Windows Antigravity Desktop version detection is more reliable**: executable metadata probing passes the target path through the process environment, adds uninstall-registry `DisplayVersion` fallback, and reuses cached version information before choosing the Desktop auth mode. Thanks @insane66613.

### Fixed
- **Codex API Service auth projection no longer writes invalid OAuth auth files for API Key bindings**: API Key accounts bound to OAuth snapshots without `id_token` now keep the API Key auth shape instead of producing an invalid OAuth `auth.json`. Thanks @luoyanglang.
- **External import Deep Links no longer treat the executable name as an import argument**: single-instance and startup import handling skips `argv0`, avoiding misleading diagnostics and failed WSL import handling. Thanks @Disaster-Terminator.
- **Dashboard Antigravity quota cards now display grouped quota data before canonical-model fallback**: accounts whose quota only maps through display groups no longer appear as having no data. Thanks @Hao-Wu.
- **Codex wakeup execution-mode controls now use the standard form styling**: the execution-mode selector keeps the same height, padding, border, focus state, and typography as the rest of the wakeup task form.
- **Codex launch paths are re-detected after updates when the saved path becomes stale**: if the stored Codex launch path no longer resolves, the launch flow detects the current install location and writes it back to configuration, reducing manual path repair after app updates.

---
## [0.24.11] - 2026-06-01

### Added
- **Codex API Service account pools now support account-level disabled model rules**: each account can configure blocked models, apply rules in bulk, and have Legacy, WebSocket, and Sidecar routing avoid accounts that cannot serve the requested model.
- **Codex wakeup tasks now use direct official Codex chat**: wakeup runs through the selected OAuth account without requiring Codex CLI or a running local API Service, follows the saved upstream proxy and timeout settings, parses official streaming responses, and shows the execution result as official direct chat.

### Changed
- **Codex API Service account-pool controls are visually more consistent**: the Codex API/Cockpit API copy, scheduling options, checkboxes, form control heights, and typography now use a more aligned layout.
- **Codex OAuth binding now accepts any OAuth account with `refresh_token`**: binding filters no longer require the account to pass the normal-account validity shortcut, and the binding description matches the actual eligibility rule.
- **Codex launches now repair session visibility when the launch credential changes**: default and managed instance launches run session visibility repair before startup when a credential switch is involved.

### Fixed
- **Codex config.toml managed rewrites now preserve more user configuration**: API account switching no longer rebuilds the entire model provider table, API Service takeover restore keeps current plugin settings, and repeated blank lines are collapsed when writing the active config.
- **Windows Antigravity local account import now reads the current system credential path**: local import uses Windows Credential Manager `gemini:antigravity` credentials and reuses the refresh-token import flow, while non-Windows platforms keep the state database path.

---
## [0.24.10] - 2026-05-31

### Added
- **Codex API Service testing now uses a built-in streaming chat dialog**: the API Service test action opens a dedicated chat dialog, sends real `/v1/chat/completions` requests through the local service, streams assistant output back into the dialog, and no longer depends on Codex CLI execution.
- **Codex API Service cards now show account-pool health at a glance**: the account card and setup panel summarize available, abnormal, and cooled-down accounts while keeping quota-pool statistics separate.
- **Codex multi-instance session records now have a settings panel with manual and automatic sync**: the Codex instances page adds a dedicated record-sync settings dialog, keeps manual full sync available, and can automatically merge local session records only after all Codex instances are stopped.
- **Codex macOS and Windows multi-instance launches now adapt to the latest Codex app runtime**: managed Codex instances on macOS and Windows pass both `CODEX_ELECTRON_USER_DATA_PATH` and `--user-data-dir` so each `CODEX_HOME` gets a stable isolated Electron app data directory.
- **macOS app bundles now include an explicit Info.plist override**: packaged bundles use the Cockpit Tools display name and set `LSRequiresCarbon` to false.
- **Wakeup tasks now support an optional confirmation mode**: scheduled Codex wakeup tasks can notify first, then run only after the user confirms within the timeout window, helping users verify VPN or proxy readiness before wakeup. Thanks @Ac-spider.
- **Accounts can now override automatic refresh intervals individually**: account-level refresh settings can override platform defaults or disable automatic refresh for specific accounts while keeping unset accounts on inherited defaults. Thanks @Ac-spider.

### Changed
- **Codex API Service routing now skips known unhealthy accounts**: accounts with repeated blocking authentication, preparation, free-account restriction, or quota failures are excluded from Legacy routing and Sidecar launch manifests so healthy accounts are preferred.
- **Codex API Service diagnostics now use direct local gateway requests**: service tests call the local OpenAI-compatible endpoint through Cockpit's Tauri backend, avoiding Codex CLI-specific behavior while preserving local gateway, API key, model, and upstream validation.
- **Codex OAuth binding now only allows OAuth accounts with `refresh_token`**: API Key account binding and Codex API Service binding both filter and validate on `refresh_token`, and stale bindings without it are removed during API Service state sanitization.
- **Codex API Service client Base URL host is now configurable**: users can choose `localhost` or `127.0.0.1` for the Base URL written to Codex Provider and copied to clients, without changing the service bind address.
- **Add-account dialogs no longer close when the overlay is clicked**: account add modals across supported platforms stay open unless the user uses the explicit close/back action or Escape.
- **Codex API Service account rows now surface token usage earlier**: account-level statistics show compact token usage beside request result details, and the legacy local access account grid orders metrics before quota.
- **Instance toolbar actions are now compact icon buttons**: create, start all, stop all, refresh, and Codex sync settings controls use consistent icon-only actions with accessible labels.
- **Codex default-instance restarts are faster after account switching and API Service activation**: when the profile has already been prepared, Cockpit skips duplicate bound-account injection and pre-start idle thread sync, uses cached Windows Store AppUserModelId detection, and prefers fast PID-based close/start probes with phase timing logs.
- **`npm run tauri` now prepares the Windows build toolchain before launching Tauri**: the wrapper still runs version sync first, then loads the Visual Studio Build Tools environment and Go binary path on Windows before invoking the local Tauri CLI, with fallback to the existing shell environment when the toolchain hook is unavailable.

### Fixed
- **Tauri startup no longer fails on the notification plugin configuration**: the app configuration no longer passes an invalid object to `plugins.notification`, avoiding a startup panic during application initialization.
- **Antigravity Windows account switching is now more tolerant of version-detection failures**: Cockpit falls back safely when the installed Antigravity version cannot be detected, tries both system credentials and the legacy SQLite state database, and only fails when both injection paths fail. Thanks @xdd666t.
- **Antigravity Windows version detection now passes the executable path as a PowerShell argument**: this avoids path quoting issues, keeps UTF-8 JSON output, and preserves hidden console-window startup behavior.
- **Codex API Service gateway probes no longer duplicate the `/v1` path**: fallback health checks now preserve Base URLs that already include `/v1`, preventing false `endpoint not supported` failures during local API Service diagnostics. Thanks @wjh4sg.
- **Windows Antigravity 2.0 local data directory and process detection now support `Antigravity.exe` installs**: local import, default profile injection, switching, launch, and PID matching prefer the `%APPDATA%\Antigravity` and `Programs\Antigravity` layout while retaining the `Antigravity IDE` fallback. Thanks @li6535202.
- **Antigravity install-version detection now checks common Linux install roots**: Linux detection includes `/usr/share` and `/opt` paths for Antigravity and Antigravity IDE targets. Thanks @vadbes46.
- **Windows Codex multi-instance shared storage no longer depends on symlink privileges**: shared directories now use directory junctions, shared files are copied into instance profiles, and existing reparse-point directory links are recognized during sync.
- **Windows Codex shared-directory junction creation is more reliable**: Cockpit now creates junctions with PowerShell `New-Item -ItemType Junction` first, falls back to a quoted `mklink /J` command, and reports both command results with source and target paths when creation fails.
- **Windows Codex default instance detection now follows the current app data layout more reliably**: the default app user data path recognizes `%APPDATA%\Codex\web\Codex`, filters helper/resource Codex processes from main-process matching, and avoids treating a reused Store-launched instance as a newly started process.
- **Codex managed-process shutdown now verifies that target PIDs actually exited**: graceful and forced close flows recheck the original managed PID set and return a clear manual-close error when a process remains alive instead of silently reporting success.

---
## [0.24.9] - 2026-05-26

### Added
- **CLIProxyAPI sidecar now supports xAI accounts and executor routing**: xAI OAuth, token refresh, model thinking configuration, executor binding, and related service tests are included so xAI accounts can participate in the sidecar account pool.
- **Codex API Service sidecar now exposes OpenAI-compatible image and video endpoints**: `/v1/images/generations`, `/v1/images/edits`, and video handlers are relayed through Codex Responses tooling with streaming, multipart image input, response-format conversion, and usage capture support.
- **CLIProxyAPI sidecar now includes Codex client model catalog generation**: the sidecar can fetch Codex client models, ships a generated Codex model catalog, and uses the catalog alongside built-in model definitions.
- **Home relay mode now supports cluster discovery and mTLS enrollment**: Home JWT enrollment can request and verify client certificates, configure TLS Redis clients, discover cluster nodes, and fail over to healthier Home targets.
- **Codex API Service usage statistics now separate client-canceled and incomplete-stream results**: totals, account rows, and request summaries show successful, failed, canceled, and stream-incomplete counts separately.
- **Codex API Service now exposes configurable timeout and retry controls**: the full API Service page adds advanced controls for Sidecar stream timeouts, image stream timeouts, open attempts, keep-alives, bootstrap retries, Legacy request/upstream/stream timeouts, WebSocket timeouts, upstream send retries, and single-account short retries, with built-in long-wait/short-wait presets and custom preset saving.

### Changed
- **Codex account API provider defaults now prefer OpenAI Official**: the Cockpit API preset is hidden from the normal preset list while existing Cockpit API Base URLs remain recognized as Cockpit-managed custom providers.
- **CLIProxyAPI sidecar request handling now has stronger metadata, logging, and auth-file management**: request metadata, response wrapping, auth-file project IDs, partial auth-file updates, Redis queue handling, and sanitized request logs were expanded with focused coverage.
- **Codex API Service stream handling now uses runtime timeout settings**: Sidecar and Legacy gateways read their stream, WebSocket, retry, and connection timeout profile from the saved API Service configuration instead of relying on fixed in-code values.
- **Codex synced-session metadata rebuild is now best effort**: project index repair continues when metadata rebuild fails and keeps session visibility updates focused on available data. Thanks @OvOYu.

### Fixed
- **Codex local access port changes now remain available after a bind failure**: users can adjust the port after startup binding fails instead of being blocked by the failed state. Thanks @Disaster-Terminator.
- **Codex synced session project visibility now repairs missing or stale project indexes more reliably**: synced thread metadata is rebuilt from available session files and official app metadata without blocking on non-critical rebuild failures. Thanks @OvOYu.
- **Codex account switching now refreshes the local account list before switching**: stale account selections are rejected with a clear message when the account has already disappeared from local storage.
- **Codex API Service now classifies incomplete upstream streams separately from generic failures**: legacy and sidecar errors such as disconnected streams, incomplete EOF, and missing completion events are migrated and counted as `stream_incomplete`.
- **Trae account auth storage now handles iCube cipher records correctly**: encrypted auth records are read and written through the matching cipher-storage path in both the shared core and Tauri modules. Thanks @wuhua111.
- **Forked PR builds no longer require unavailable signing secrets**: the build matrix only applies signing configuration when the required secrets are available. Thanks @OvOYu.

---
## [0.24.8] - 2026-05-25

### Added
- **Codex API Service now supports gateway mode switching between Sidecar and Legacy modes**: gateway mode can be changed from the account card and the full API Service page, request logs record and filter by mode, and logs are tagged as `[sidecar]` or `[legacy]` for easier diagnosis.
- **Codex API Service now exposes a debug log switch**: when enabled, Cockpit records legacy gateway request phases, sidecar executor traces, upstream timing, selected account details, stream completion state, and timeout diagnostics while keeping normal request logs available.
- **Codex API Service now supports the hidden `codex-auto-review` reviewer model in both gateway modes**: Sidecar and Legacy gateways expose the internal reviewer model in local `/v1/models`, mark it hidden in the Codex client model catalog, and forward `/v1/responses` reviewer requests unchanged so Codex automatic approval review no longer fails local model policy validation.
- **Codex API Service now guides users to the gateway switch from the account card**: a one-time opaque guide highlights the new gateway selector without adding the selector back to the quick setup modal.

### Changed
- **Codex API Service now writes the local client Base URL with `localhost`**: generated Codex provider config uses `http://localhost:<port>/v1` instead of `127.0.0.1`, reducing the chance that local proxy stacks intercept the client-to-sidecar loopback request.
- **Codex-launched processes now receive managed loopback proxy bypass settings**: launched Codex CLI and official app-server processes merge inherited `NO_PROXY` / `no_proxy` values with Cockpit-managed loopback entries for `127.0.0.1`, `127.0.0.0/8`, `localhost`, `::1`, and `::1/128`.
- **Sidecar proxy selection now follows the legacy gateway priority**: API Service proxy, Cockpit global proxy, inherited environment proxy, and system/default proxy discovery are resolved through the same priority model used by the old gateway.
- **Codex API Service quick setup modal now stays focused on service setup**: the new/old gateway mode switch was removed from the modal, while the full API Service page and account card remain responsible for mode switching.

### Fixed
- **Codex API Service no longer lets loopback requests get routed through local proxy tools as easily**: Cockpit now injects loopback bypass rules and health diagnostics can identify when Clash/FlyingBird-style local proxies are intercepting `localhost` or `127.0.0.1` API Service traffic.
- **Sidecar streaming now fails fast on startup and idle stalls**: stream-open timeout, retry handling, idle timeout, completion-state validation, and clearer diagnostics prevent long silent hangs before the first byte or after a partial stream.
- **Sidecar startup is more reliable across platforms**: Cockpit waits for the sidecar stdout `ready` event, development builds resolve the local sidecar binary first, Go sidecar sources are tracked by the Tauri build script, and Windows sidecars avoid unreliable parent-PID termination checks.
- **Legacy gateway streaming and WebSocket handling now has stronger timeout and disconnect behavior**: upstream connect, stream idle, stream total timeout, heartbeat flush, broken-pipe classification, and first-chunk/completion diagnostics make long-running requests easier to recover from and debug.
- **Codex API Service request log storage now preserves gateway mode and diagnostics consistently**: database migrations add the gateway mode field and related indexes so full-page request logs can distinguish Sidecar and Legacy traffic.

---
## [0.24.7] - 2026-05-24

### Added
- **Codex API Service now runs through a bundled CLIProxyAPI sidecar and Cockpit relay**: Cockpit Tools builds and packages `cockpit-cliproxy`, generates sidecar config, manifest, and auth files from managed accounts and client keys, keeps the existing Base URL/API key workflow, and relays OpenAI-compatible Chat Completions, Responses, image, streaming, and CORS preflight requests through CLIProxyAPI's Codex executor.
- **Codex API Service now supports model pricing and estimated value statistics**: built-in pricing presets cover current Codex models including `gpt-5.5`, custom USD-per-million token prices can be edited from the model page, and totals, account/model/key breakdowns, and request logs show estimated value from each request's stored price snapshot.
- **Codex API Service request logs now include request-level diagnostics**: sidecar events carry stable request IDs, selected auth/account metadata, HTTP status, retry details, sanitized upstream error messages, client-cancel classifications, and account routing context so failures can be traced from the UI.
- **Codex account subscription terms can now be refreshed manually**: OAuth accounts with missing or expired subscription information expose a refresh action in card and table views, with query attempts, successes, retry windows, and last errors persisted on the account record.
- **Antigravity 2.0 desktop account switching now writes the official system credential**: desktop Antigravity versions `2.0.0` and later write the official `gemini` / `antigravity` credential into macOS Keychain, Windows Credential Manager, or Linux Secret Service, while older desktop builds continue to use the legacy state database path.

### Changed
- **Codex API Service runtime takeover now preserves official Codex profile files**: enabling the service backs up profile `auth.json` and `config.toml` before writing the managed `codex_local_access` provider state, and disabling the service restores backed-up files or removes only Cockpit-owned entries.
- **Codex API Service now keeps the default Codex profile attached while the service is enabled**: state snapshots inspect the default profile, report config/auth attachment status, and retry takeover if the expected Base URL or API key is stale.
- **Codex API Service sidecar now uses Cockpit's relay runtime around CLIProxyAPI v7.0.2**: Cockpit owns the HTTP listener, request policy, model policy, usage capture, and local statistics pipeline while CLIProxyAPI provides Codex auth synthesis, account selection, refresh, retries, and executor behavior.
- **Codex API Service sidecar streaming now normalizes OpenAI-compatible SSE output**: streamed Chat Completions and Responses traffic is framed consistently, JSON chunks and `[DONE]` are converted to SSE when needed, hop-by-hop and proxy-only headers are filtered, and local CORS preflight behavior matches the local gateway.
- **Codex history visibility repair now updates both rollout metadata and `state_5.sqlite` thread rows**: repair backups include the SQLite database when needed, invalid databases are skipped with a clear result message, and the summary reports the number of updated SQLite records.
- **Codex multi-instance launches now detect account/API credential source changes**: launching an instance after switching between managed account credentials and API credentials surfaces the existing session visibility repair dialog and runs the same cross-instance repair flow.
- **Codex API Service request log storage now persists diagnostic and pricing fields**: log rows keep request ID, HTTP status, sanitized error details, estimated USD value, and the input/output/cached-input price snapshot used for that request.
- **Local runtime and configuration persistence now uses shared atomic writes and corrupt-file quarantine**: config, announcements, instance stores, OAuth pending files, wakeup state/history/verification, tray layout, update state, fingerprints, Zed runtime, Codex API state, and Codex API log storage isolate invalid files before rebuilding safe defaults.
- **Antigravity desktop account switching now resolves the installed auth mode dynamically**: Cockpit detects the installed desktop version before switching, writes legacy state DB data only for builds below `2.0.0`, and lets current desktop builds surface their native failure reason directly in the account page.

### Fixed
- **Codex history visibility repair no longer rewrites session chronology when updating rollout files**: rollout provider rewrites, backups, and restores now preserve the original file modification time when possible, and non-critical timestamp restore failures do not block the repair flow.
- **Codex API Service streaming responses no longer leak incompatible upstream headers or malformed chunks**: streaming relay responses now keep one expected event-stream content type, preserve safe upstream headers, drop proxy-only headers, normalize partial SSE frames, and emit `[DONE]` in OpenAI-compatible SSE format.
- **Codex API Service default profile attachment now repairs stale local Base URL or API key state**: when the service is enabled, stale `codex_local_access` provider config is detected and rewritten instead of leaving the official Codex profile pointed at an old port or key.
- **Antigravity desktop launch detection now prefers the current macOS executable name**: legacy Antigravity.app resolution checks `Contents/MacOS/Antigravity` before `Electron`, matching the current desktop package layout.

---
## [0.24.4] - 2026-05-23

### Added
- **Codex API Service now has a dedicated management page**: service status, access URLs, client keys, account pool, model rules, routing options, health state, and request logs can now be managed from one Codex API Service entry.
- **Codex API Service now supports named client API keys and per-key model policies**: keys can be created, renamed, disabled, rotated, deleted, and constrained with model prefixes plus allowed/excluded model lists.
- **Codex API Service now bridges official Codex backend and WebSocket request paths**: `/backend-api/codex/responses`, `/backend-api/codex/responses/compact`, and Responses WebSocket upgrades can run through the local managed-account gateway.
- **Codex API Service now exposes image-generation compatibility through `gpt-image-2`**: `/v1/images/generations` and `/v1/images/edits` are mapped to Codex Responses image tooling with service-level image modes and account capability checks.
- **Codex API Service now records usage statistics and searchable request logs**: daily, weekly, monthly, and all-time usage is tracked by account, model, and client key, with filters for model, account, key, request type, status, and error category.
- **Development runs now have an isolated Cockpit Tools Dev profile**: `npm run tauri:dev` starts the dev app with its own Tauri identifier, data directory, API port, and window branding.

### Changed
- **Codex API Service modal now stays focused on quick setup with a View All Features shortcut**: advanced stats, request logs, image-generation controls, and named key management now live on the dedicated page.
- **Codex API Service routing now includes session affinity, configurable retry behavior, and account health tracking**: repeated turns can stay on one account while cooled-down, exhausted, or image-ineligible accounts are skipped before the next selection.
- **Codex official app speed selection now writes the current official `config.toml` desktop service-tier key**: Standard removes the managed tier and Fast writes `priority`, matching the current Codex client storage.
- **Shared Cockpit data files now resolve through one data-directory path**: account groups, device state, config state, and Codex API Service state follow the same configured or profile-specific data directory.
- **Documentation now includes Portuguese README/donation pages and WSL2 Ubuntu 24 build guidance**: localized project documentation and Linux build notes are available alongside the existing English and Chinese docs.

### Fixed
- **Codex access-token-only and session-token imports no longer get forced into reauthorization because `refresh_token` is missing**: imports accept `session_token`/`sessionToken`, managed projections keep the expected `refresh_token` field, and proactive refresh skips accounts that cannot refresh.
- **Dashboard and platform switching now keep grouped Antigravity/Codex entries consistent**: grouped cards are deduplicated, Codex API Service navigation stays inside the Codex group, and the switcher no longer treats the current extra page as a platform mismatch.

---
## [0.24.3] - 2026-05-21

### Changed
- **Emergency fix for Codex Local API Service routing when no explicit proxy is configured**: API proxy URL, Cockpit global proxy, and environment proxy variables are still preferred in order, while the service now falls through to reqwest's system proxy discovery instead of stopping before the system auto-proxy path can be used.
- **Antigravity installed-version lookup now separates quick badge reads from full scans**: the overview badge starts after a short delay, uses cached metadata when possible, and completes a longer scan in the background so version display does not block the page.
- **Codex plan badges now reuse the raw account plan value with shared styling**: account cards, summaries, and routing views keep backend/local plan labels unchanged while using one presentation path for badge classes.

### Fixed
- **Windows Antigravity 2.0 local data directory and process detection now support `Antigravity.exe` installs**: when the official client is installed under `Programs\Antigravity` and stores user data in `%APPDATA%\Antigravity`, local import, default profile injection, switching, launch, and PID matching prefer that layout while retaining the `Antigravity IDE` fallback.
- **Legacy Antigravity account switching no longer fails when installed-version metadata is unavailable or unparseable**: cached known versions still block Antigravity `2.0.0` and later, while missing cache data allows the legacy path to proceed.
- **Codex custom routing account lists now keep their header and rows within a bounded scroll area**: the modal body scrolls correctly and plan badges keep stable sizing in narrow layouts.

---
## [0.24.2] - 2026-05-21

### Fixed
- **Emergency fix for Codex Local API Service proxy routing after v0.24.1**: empty API proxy URLs now fall back to the Cockpit global proxy and then explicit environment proxy variables (`HTTPS_PROXY`, `HTTP_PROXY`, or `ALL_PROXY`), and the gateway refuses official upstream requests when no proxy URL is available instead of falling back to unintended direct upstream access.
- **Codex Local API Service upstream failures now identify the active proxy source**: 502 diagnostics and logs report whether the API service proxy, Cockpit global proxy, environment proxy, or missing proxy configuration was used so users can correct network routing quickly.

---
## [0.24.1] - 2026-05-21

### Added
- **Antigravity overview now shows the installed version for the selected target**: the version badge follows the active Antigravity or Antigravity IDE target so users can confirm which local client is being managed.

### Changed
- **Antigravity is now managed as one group with separate Antigravity and Antigravity IDE targets**: Platform Management keeps the Antigravity group first, and the group switcher controls which target is used for overview actions, version lookup, and account switching.
- **Legacy Antigravity switching is now gated by the installed version**: Antigravity versions below `2.0.0` continue to use the legacy disk and launch paths, while Antigravity `2.0.0` and later are blocked with guidance to use Antigravity IDE.
- **Codex Local API Service proxy configuration now uses a dedicated API proxy URL**: the service validates the configured proxy address, applies it only to API upstream traffic, and uses direct upstream access when the address is empty.

### Fixed
- **Antigravity IDE path and version detection now follows the renamed official install layout**: macOS, Windows, and Linux detection distinguish legacy Antigravity from Antigravity IDE and resolve the correct app metadata and executable candidates.

---
## [0.24.0] - 2026-05-20

### Changed
- **Antigravity integration now aligns with the official Antigravity IDE client**: default app paths, user data directories, process detection, wakeup Language Server metadata, README copy, and UI labels now use Antigravity IDE, while local import and account switching read/write the official `antigravityUnifiedStateSync.oauthToken` state.
- **The MFA vault now exposes shared parsing and TOTP generation helpers**: saved-code management and quick-code UI reuse the same secret parsing, deduplication, history migration, refresh timer, and code generation behavior.

### Added
- **Codex Local API Service can now choose its upstream proxy mode**: API Service settings can switch between following the app's global proxy and connecting directly to the official upstream, with the selected mode persisted for gateway requests.
- **Codex OAuth authorization now has an inline 2FA quick-code picker**: the add-account dialog can show saved MFA secrets, refresh countdowns, and one-click code copying, and reauthorization opens with the target email shown and copyable.

### Fixed
- **Antigravity IDE automatic detection now handles the renamed official install locations**: default app and Language Server resolution covers `/Applications/Antigravity IDE.app`, Windows `Antigravity IDE.exe`, and Linux `antigravity-ide`, including migration away from legacy macOS paths.
- **Antigravity Unified State writes now preserve other synced entries**: OAuth token injection replaces only the `oauthTokenInfoSentinelKey` row instead of overwriting the whole topic, so other sentinel rows remain intact.

---
## [0.23.11] - 2026-05-19

### Added
- **Codex Local API Service now supports custom account routing**: API Service collections can choose Custom routing, set per-account priority and weight, batch-edit selected accounts, and persist normalized routing rules for gateway account selection.
- **Codex token import now accepts ChatGPT/Codex session JSON**: imports can read direct or wrapped session JSON containing accessToken/session fields and normalize it into the existing Codex OAuth token flow.

### Changed
- **Codex Local API Service upstream connection failures now show actionable network/proxy diagnostics**: gateway failures now record the 502 failure state and surface clearer guidance for network, proxy, or `chatgpt.com` reachability issues.

---
## [0.23.10] - 2026-05-18

### Fixed
- **Codex CLI now works reliably through the local API service with Cockpit-managed OAuth accounts**: `/v1/responses` requests are normalized for Codex client compatibility before forwarding to the existing upstream pipeline.
- **Codex startup no longer hits a model refresh shape mismatch**: the local `/v1/models` endpoint now serves the Codex client response format when requested by Codex clients.
- **Local Codex API service traffic now bypasses localhost proxy interference**: loopback addresses are merged into `NO_PROXY`/`no_proxy` so local gateway requests stay direct even when a system proxy is configured.

---
## [0.23.9] - 2026-05-17

### Added
- **Codex token import now accepts accessToken-only and common third-party export formats**: Codex imports can read raw JWT access tokens, `accessToken`/`access_token` fields, camelCase token JSON, line-delimited token input, and OpenAI OAuth accounts from common third-party export JSON.
- **macOS menu bar icon style is now configurable**: Settings can switch between the system template status icon and the original color app icon, and the selected style is applied immediately when settings or imported user config change.

### Changed
- **Codex API Key account switching now writes the official runtime provider state**: API Key accounts write the selected provider as a managed `codex_local_access` provider with the bearer token in `config.toml`, preserving the configured provider identity while avoiding stale `openai_base_url` state.
- **Codex OAuth imports now preserve more identity metadata from access tokens**: accessToken-only imports derive email, user ID, plan, account ID, organization ID, and subscription expiry when those claims are available.

### Fixed
- **macOS packaged builds now keep the template menu bar icon visible**: the template tray asset is normalized to menu-bar size before use and the template flag is applied again after tray creation.
- **Codex built-in OpenAI switching now clears managed API Key runtime provider state**: switching back to the built-in path removes Cockpit-managed provider/token entries while preserving unrelated manual providers.
- **Cursor quota badges now use the intended mid-level style for 70%+ usage**: quota indicators no longer use the warning style before reaching the critical range.

---
## [0.23.8] - 2026-05-17

### Added
- **Codex OAuth bindings can now be cleared from the binding dialog**: API Key accounts and the Local API Service expose an explicit unbind action when an OAuth account is already linked.

### Changed
- **Codex API Key accounts and the Local API Service now treat OAuth binding as optional**: unbound entries continue to run through their original API Key flow, while bound entries keep using the selected OAuth login state with the configured provider.
- **Codex OAuth binding copy now matches the optional behavior**: the binding dialog explains the unbound and bound runtime paths instead of presenting OAuth binding as required.

---
## [0.23.7] - 2026-05-16

### Added
- **Gemini account switching on Windows can now sync default credentials into WSL**: when switching the default Gemini account, Cockpit can copy `oauth_creds.json` and `google_accounts.json` into WSL `~/.gemini` and clean stale `gemini-credentials.json`.
- **Modal keyboard/back interactions were expanded across account and tool dialogs**: major dialogs now support `Esc` close and explicit back actions to improve keyboard and layered-modal workflows.

### Changed
- **Gemini WSL sync now has a user-facing toggle in both Settings and Quick Settings**: the new `Sync WSL Configuration` option is enabled by default and controls whether switch-time credential sync is applied.
- **Codex OAuth-binding account picker now uses the same subscription badge style as the main account view**: plan badges in the binding modal follow the same visual classes and plan color semantics as Codex account cards/tables.
- **Homebrew Cask metadata has been updated after v0.23.6**: cask version/checksum references were refreshed to match the latest packaged artifact state.

### Fixed
- **GitHub Copilot switching/import now supports VS Code shared storage on Windows**: account import and token injection now read/write both legacy `User/globalStorage/state.vscdb` and shared `.vscode-shared*/sharedStorage/state.vscdb`, with shared-storage-first lookup and legacy fallback for mixed installs.

---
## [0.23.6] - 2026-05-16

### Added
- **Codex API Key accounts and the Local API Service can now bind an OAuth account**: API-key based Codex usage keeps the selected OAuth account as the login identity while the API Key account or Local API Service provides the runtime provider.
- **Codex OAuth binding now has a searchable account picker**: the binding dialog supports search, plan/status filters, tag filters, sorting, pagination, and compact single-select rows for faster account lookup.

### Changed
- **Codex Local API Service now requires an OAuth binding before launch/test calls**: service activation and health checks use the bound OAuth login state together with the Local API Service provider settings.
- **Codex account overview now shows OAuth binding inline for API Key and Local API Service entries**: binding status is visible from the account card, and the Local API Service preview keeps two member accounts visible.
- **Codex OAuth binding dialog has been redesigned**: the dialog uses a more compact layout, an internal account-list scroll area, and a layered blue/teal visual treatment so the save action remains visible.

---
## [0.23.5] - 2026-05-16

### Added
- **Codex Local API Service now has a real CLI health check with actionable diagnostics**: the API Service dialog can send a real Codex CLI request through the local gateway, then show the tested model, latency, returned output, and the exact failure stage when something breaks.
- **Codex Local API Service access scope is now configurable**: new API Service collections start as local-only, and users can explicitly switch the listener between Local Only and LAN access from the service dialog.

### Changed
- **Codex Local API Service status now describes what users can actually access**: the account card and API Service dialog show the selected access scope instead of a fixed Local/LAN label.
- **Codex external imports now preserve API endpoint settings for Cockpit API accounts**: supported import links can carry an API Base URL so imported Codex API-key accounts are ready to use with the expected provider settings.
- **Antigravity floating cards now show more quota context**: Antigravity account popovers can display up to three quota items instead of two.

### Fixed
- **Codex Local API Service now releases its port before applying app updates**: update restarts stop the in-process gateway before installing or relaunching, wait for the original port to become bindable, and show an in-dialog error if the service cannot be stopped.
- **Codex account switching now keeps local sessions visible after provider changes**: switching between normal Codex accounts and API Service mode repairs affected local history visibility when the underlying provider changes.
- **Kiro account imports no longer merge distinct accounts that only share an AWS profile ARN**: account matching now ignores ARN values as user IDs and deduplicates by real user identity, email, or refresh token.

---
## [0.23.4] - 2026-05-14

### Added
- **Codex Local API Service now exposes a LAN URL when available**: the account overview and API Service dialog can switch between the local URL and detected private LAN address, and copy the selected address for use from other devices on the same network.

### Changed
- **Codex Local API Service upstream requests now follow the app's global proxy settings**: the gateway rebuilds its upstream HTTP client when proxy settings change, honors `no_proxy`, and supports SOCKS proxy URLs.

### Fixed
- **Codex API Key provider state now matches non-OAuth local gateway behavior**: API Key providers are written without OpenAI-auth or websocket requirements, and switching back to built-in OpenAI removes managed API-key provider blocks while preserving unrelated manual providers.
- **Codex session visibility repair now restores more hidden local threads**: SQLite repair now marks threads with a first user message as user-visible, fills missing `thread_source`, and keeps provider-only database schemas working.

---
## [0.23.3] - 2026-05-13

### Added
- **Codex official app speed can now follow accounts, the Local API Service, and managed instances**: account cards/tables, the API Service card, and Codex instance rows/forms can choose Standard or Fast, persist the selected launch speed, and write the official global state before account switches, API Service activation, and managed app launches.

### Changed
- **Codex default app launches now prepare the real launch state before restart**: managed launches can auto-detect the Codex app path when it is missing, close the default Codex process by home/process scan instead of relying only on the saved PID, and write the selected speed before starting Codex.
- **macOS Dock and menu bar reopening now use the shared main-window recovery path**: reopening restores, unhides, activates, and focuses the main window through the same backend routine.

### Fixed
- **Windows source builds no longer fail when the previous debug executable is still running**: Tauri dev/build now clears the stale `target\debug\cockpit_tools.exe` process before Cargo replaces the debug binary.

---
## [0.23.2] - 2026-05-12

### Added
- **Codex instances now support Windows launch and process detection**: Windows can resolve Codex paths, identify managed instance processes by app user-data directory, and open Codex CLI sessions through PowerShell, Windows Terminal, or cmd.
- **Codex session management can copy selected sessions into a target instance**: selected sessions can be restored into one Codex instance, existing session IDs are skipped, target files are backed up, and running targets are called out when a restart may be needed.

### Fixed
- **Codex API Key sessions no longer disappear when switching between different API providers**: API Key accounts now write a single runtime provider into `config.toml` with the selected base URL and Responses wire API, and built-in OAuth switching removes that runtime provider state.
- **WebKit LocalStorage WAL files no longer grow without a startup checkpoint on macOS**: the app now checkpoints WebKit LocalStorage SQLite databases in the background on startup to prevent large WAL files from accumulating over time.

---
## [0.23.1] - 2026-05-12

### Changed
- **Republished from the mainline state to replace the withdrawn v0.23.0 build**: this release keeps the stable v0.22.22 code path and excludes the experimental PR integration that was accidentally published as v0.23.0.

---
## [0.22.22] - 2026-05-12

### Added
- **Codex model-provider management now supports new provider presets**: the account and model-provider flows can recognize and manage the newly added provider options for API-key based Codex usage.

### Removed
- **CodeBuddy CN daily check-in has been removed**: the account-page check-in entry, check-in dialog, instance-page check-in badge, frontend service calls, and desktop commands have been removed from the CodeBuddy CN path.

---
## [0.22.21] - 2026-05-10

### Added
- **Official Linux release artifacts are back in the release pipeline**: CI builds Ubuntu x86_64 and ARM64 targets, publishes AppImage/deb/rpm updater metadata, and README install guidance lists Linux packages again.
- **Codex accounts now support standalone account notes**: account notes can be saved manually from the account overview and are stored with each Codex account record.

### Changed
- **Codex quota refresh network failures are now presented as retryable refresh notices**: request-send failures show a lighter refresh-failed badge and manual retry copy instead of implying a full quota or authorization error.
- **Codex account cards and tables now expose note editing inline**: accounts with API Service membership show the note action beside the service badge, while every account also has a note action in its row/card controls.

### Fixed
- **Codex Local API Service now handles upstream `response.done` SSE completion events**: chat, image, and Responses adapters can read named SSE events, capture usage including cached tokens, and convert completed responses when upstream omits the `type` field in the data payload.
- **Streaming `/v1/responses` requests now stay passthrough**: stream requests keep their upstream streaming adapter instead of being converted through the non-streaming response parser.

---
## [0.22.20] - 2026-05-06

### Added
- **Windsurf account management now supports the Devin Auth account system introduced for new 2026-04+ accounts**: email/password login, `auth1_` token import, refresh, and instance switching can use the Devin auth1 → session → one-time token → IDE token flow, while preserving Devin account/org IDs and user-status data needed by the IDE.
- **Windsurf accounts now default to a recommended sort**: the account overview adds a Recommended sort option that scores accounts from saved daily/weekly quota, reset timing, and plan-cycle timing so accounts with more useful remaining capacity surface first.
- **Backup Manager now produces and exports platform-aware archives**: scheduled/manual backups keep the restorable JSON file and a matching ZIP archive, show platform account counts, support platform filtering, and can download the full JSON, the ZIP, or one platform's JSON.
- **Codex Local API Service now shows its quota pool on the account overview**: the API Service card summarizes member accounts by subscription tier with separate 5-hour and weekly quota totals, and exposes a full quota-pool dialog when there are more tiers to inspect.

### Changed
- **Codex account loading now accepts more portable managed-account files**: token/API-key detail files with portable JSON shapes can be recovered into the current account model, including API provider metadata, timestamps, account IDs, organization IDs, and subscription/plan fields.
- **Codex account overview now treats the Local API Service as the current entry when it is active**: the current marker moves from the underlying account to the API Service card on this page, while the rest of the app keeps its existing current-account logic.
- **Codex Local API Service cards now align with regular account cards**: the card keeps the same action-bar rhythm and hover styling as normal accounts while keeping member previews and quota-pool stats stacked in the body.
- **Codex instance account selection now identifies API Key providers**: API Key accounts show their provider inline in instance quota previews and can be searched by provider name.
- **File writes for account/config state now use a shared synced atomic path**: account indexes, OAuth pending state, `config.toml`, group/sync settings, OpenCode/OpenClaw auth files, and backup files write through temp-file replacement with validated backup restore behavior.
- **Quota and token refreshes now use the primary refresh path directly**: provider refresh flows no longer wait on a hidden delayed retry before surfacing the actual failure.
- **Homebrew Cask metadata has been caught up with the v0.22.19 release artifact**: the cask version and checksum now point to the 0.22.19 universal DMG.

### Fixed
- **Windsurf Devin accounts switch into instances with fresher IDE credentials**: instance launch pre-refreshes Devin accounts, writes stable installation/onboarding/sign-in/user fields, and includes Devin account/org/protobuf status data to avoid launch-time signed-out or permission-denied states.
- **Account lists no longer disappear when storage temporarily returns an unexpected empty result**: shared account stores keep the current cached accounts/current account during abnormal empty reads, while still allowing real empty results after intentional deletion.
- **Backup restore and retention now handle JSON/ZIP pairs consistently**: backup reads can fall back from a damaged or missing JSON file to its archive, and cleanup removes expired JSON and ZIP backups together.

---
## [0.22.19] - 2026-05-05

### Added
- **Codex external account-import links now support remote import bundles**: the `import_url` deep-link parameter can fetch an HTTP/HTTPS JSON import bundle, import accounts one by one, and show a dedicated progress dialog with totals, success/failure counts, and copyable failed items.

### Changed
- **Codex account imports now refresh OAuth quota data in the backend**: local, JSON, and file imports refresh imported OAuth accounts after saving, skip API Key accounts, then update account and tray state from the refreshed records.
- **Codex import bundles now accept more portable JSON shapes**: remote and pasted JSON imports can read root arrays, nested string payloads, direct Codex token objects, and JSON Lines with one account object per line.
- **Codex portable export output now normalizes Cockpit Tools JSON**: Cockpit Tools exports produce portable token/API-key JSON, while CPA documents preserve token refresh and expiry metadata.
- **Codex PRO plan handling now aligns bare `pro` accounts with CPA 20x semantics**: accounts without an explicit `prolite` marker are shown as PRO Max/20x and ranked as the 20x tier by Local API Service routing.
- **Codex session-visibility repair now keeps only the latest repair backup per instance**: old session-visibility repair backup directories are pruned before running a new repair to avoid long-term backup buildup.

### Fixed
- **Codex OAuth imports no longer fail when email only exists in the OpenAI profile claim**: `id_token` parsing now reads `https://api.openai.com/profile.email` when the top-level email claim is absent.
- **External import links now honor automatic token import requests**: token/payload links with `auto_import=true` submit automatically, and repeated delivery of the same import request within a short window is ignored.

---
## [0.22.18] - 2026-05-04

### Added
- **Codex Local API Service now supports the official image-generation API path**: the local gateway exposes `gpt-image-2`, accepts `/v1/images/generations` and `/v1/images/edits`, maps image requests to Codex Responses `image_generation`, and injects the image-generation tool into regular Responses/chat sessions so Codex's official imagegen skill can use the same local API service.

### Changed
- **Codex API/account switching now repairs session visibility automatically**: switches between OAuth accounts, API Key accounts, and the local API Service show the detected source and target credential types, run visibility repair in the dialog automatically, and show the repair result without requiring a separate manual repair click.
- **Codex quota refresh errors now avoid implying account damage**: transient quota refresh failures now say that the latest quota could not be fetched and the account status is unaffected.

### Fixed
- **Codex session visibility repair and sync no longer fail on invalid state databases**: unreadable, corrupted, or incomplete `state_5.sqlite` files are skipped with a clear repair summary, while valid rollout and SQLite records continue to be repaired or synchronized.

---
## [0.22.17] - 2026-04-30

### Changed
- **Codex API/account switching now keeps account changes and session-visibility repair separate**: switching between OAuth accounts, API Key accounts, and the local API Service now completes the real account change first, then shows a post-switch “Codex Sessions Hidden” dialog with an explicit Repair Visibility action, in-dialog repair results, and a “don’t show again” option.

### Fixed
- **Codex API Service activation no longer shows the session-visibility dialog after cancellation**: canceling the API Service risk notice stops the activation flow without showing the post-switch repair guidance.
- **Codex account switching no longer auto-runs history visibility repair in the backend**: normal account switching no longer waits on rollout/SQLite repair work, avoiding stuck processing states when users only want to switch accounts.

---
## [0.22.16] - 2026-04-30

### Changed
- **Codex OAuth token management now uses a guarded official-client refresh path**: refresh requests use the official JSON payload with connector scopes, account refresh reloads newer official Keychain/auth snapshots for the same account before rotating tokens, and TokenKeeper performs an 8-day guarded keepalive so refreshed token chains are written through before stale `refresh_token` values are reused.
- **WorkBuddy account switching now writes the shared client auth file directly**: switch, inject, and local import flows use `CodeBuddyExtension/Data/Public/auth/workbuddy-desktop.info` instead of VS Code `state.vscdb` secret injection, matching the current desktop client storage shape without requiring a prior Keychain-backed secret store.
- **GitHub Copilot account presentation now distinguishes PRO+ premium entitlement**: plan badges, filters, dashboard cards, floating cards, instance badges, and quota presentation recognize PRO+ and show premium request usage as used/total when exact counters are available.
- **Trae OAuth login now normalizes app version and product detection**: login context discovery accepts app directories and executable paths, and auth requests now use a minimum supported app version of `3.5.54` instead of falling back to stale plugin/version fields.
- **Codex account overview now supports custom account ordering and safer API-mode switching**: users can persist a custom display order, and switching from OAuth to API Key/API Service shows a session-visibility notice with an optional one-time repair action.

### Fixed
- **Codex auth failures now explain the real refresh-token failure mode**: reused, expired, revoked, invalid, or missing refresh tokens ask the user to log in again, while `unsupported_country_region_territory` tells the user to change network region without marking the account as permanently requiring reauthorization.
- **Instance auto-refresh no longer interrupts active instance menus or modals**: background refresh pauses while inline menus or instance dialogs are open.

### Removed
- **Official Linux/Ubuntu release support has been removed**: release workflows no longer build Ubuntu packages, updater metadata no longer requires Linux AppImage/deb/rpm assets, and official documentation now lists macOS and Windows as the supported desktop platforms.

---
## [0.22.15] - 2026-04-29

### Changed
- **Codex Local API Service now listens on local and LAN interfaces**: the gateway binds to all IPv4 interfaces while keeping the app's own base URL on `127.0.0.1`, so LAN clients can connect through the host machine's LAN IP without a separate Windows `portproxy` rule.
- **Codex Local API Service now accepts larger Codex client payloads**: the request read limit increases from 8 MB to 32 MB to accommodate larger code-context requests before they are forwarded upstream.
- **Codex API Key account handling is now save-only from the add-account modal**: API Key imports refresh the account list after saving, remove the separate add-and-switch action, and show empty quota/subscription states instead of linking out to OpenAI usage.
- **Codex plan detection now recognizes current PRO tier aliases**: `pro-5x` and `codex-pro-5x` map to PRO Lite, while `pro-20x` and `codex-pro-20x` map to PRO Max.

---
## [0.22.14] - 2026-04-28

### Added
- **Codex Local API Service routing can now prioritize accounts whose subscriptions expire sooner**: account pool routing adds an `Expiry Soon First` strategy that reads saved subscription expiry metadata and then falls back to plan tier and remaining quota ordering.

### Changed
- **Codex account overview no longer keeps a separate subscription-expiry filter**: the accounts page removes the expiry filter control and clears its persisted filter state while keeping subscription metadata available in account details.
- **Codex Plus accounts now use a distinct badge treatment**: account lists, Local API Service member views, dashboard cards, floating cards, and instance badges can style Plus separately from other plan badges.

---
## [0.22.13] - 2026-04-27

### Fixed
- **Codex quota refresh no longer forces OAuth token rotation only because `id_token` expired**: quota refresh again uses the `access_token` validity and only refreshes tokens when the access token is expired or the quota API reports token invalidation, avoiding unnecessary refreshes that could lead to 401 responses.

### Changed
- **Codex subscription metadata now uses neutral missing-information wording**: subscription columns, filters, cards, and tooltips now say subscription info or term, and missing subscription metadata is shown as unavailable instead of asking the user to reauthorize.
- **Codex PRO Lite and PRO Max accounts now keep PRO filtering while using distinct badges**: account lists, local API access, dashboard cards, floating cards, and instance badges can style `pro_lite` and `pro_max` separately without moving them out of the PRO filter group.

---
## [0.22.12] - 2026-04-27

### Fixed
- **Codex Local API Service port conflicts are now recoverable in-app**: gateway restart stops the previous listener before rebinding, occupied-port failures show a clear cleanup action, and the configured local port can be cleared before restarting the service.

### Added
- **Codex account lists now surface subscription expiry**: OAuth accounts persist `chatgpt_subscription_active_until`, display expiry state in compact, card, and table views, support expiry filtering/sorting, and include subscription expiry metadata in compatible third-party exports.
- **GitHub Copilot accounts can now import the current local VS Code session**: the import modal can read VS Code's selected Copilot GitHub login and matching GitHub auth session, validate it through official GitHub/Copilot APIs, and save it as a managed account.

---
## [0.22.11] - 2026-04-26

### Changed
- **Codex token management now uses Cockpit's account store as the single authority**: managed Codex workflows no longer auto-read unmanaged official `auth.json` or Keychain snapshots back into Cockpit before injection, preventing stale local credentials from overwriting refreshed account-center tokens.
- **Codex managed CLI runs now preserve rotated refresh tokens more reliably**: account-scoped execution serializes token refresh, projection writes, official CLI execution, and post-run token sync from Cockpit-marked managed homes so a rotated `refresh_token` chain is written back before another managed consumer can reuse the old value.
- **Codex API Key handling now masks secrets by default**: API Key account cards and credential inputs hide keys unless explicitly revealed, and reveal state resets when switching accounts or managed provider keys.
- **Dashboard current-account cards now stay populated for account-management-only users**: when a platform has managed accounts but no resolved current account, the dashboard shows the first account from the account data instead of an empty current-account slot.
- **Original sidebar layout now supports up to three platform entries**: Platform Layout can select up to three sidebar entries in the original layout, and the sidebar shows all three before moving remaining platforms under More Platforms.

### Added
- **Dashboard platform cards now include a quick hide action**: platform cards can be hidden directly from the dashboard while using the same dashboard visibility setting managed by Platform Layout.
- **Codex model preset management is easier to reach from provider configuration**: the Codex model provider manager can open the preset editor directly, reducing the steps needed to maintain wake-up model presets.

### Fixed
- **Windows tray menu refresh no longer deadlocks after runtime updates**: tray rebuilds no longer wrap Tauri menu construction in an extra main-thread dispatch, so background account, quota, or layout refreshes keep menu clicks, navigation, and window restore actions responsive.

---
## [0.22.10] - 2026-04-24

### Changed
- **Windsurf Auth1 account injection now matches official client token semantics**: Auth1 flows now keep `devin-session-token$...` as the primary access token for local session writes, inject `sessionToken` / `authMethod=auth1` into local auth status when available, and stop relying on the extra synthetic-API-key recovery request.
- **Windsurf launch now defaults to window reuse instead of forcing a new window**: default start commands no longer force `open -n`; instance and default launches follow normal app reuse behavior.
- **Codex JSON export now supports CPA multi-document workflows in one modal**: CPA exports can render per-account cards, save each account JSON separately, or batch-download all generated files into a chosen directory.

### Fixed
- **Export failures are now surfaced inside the active export modal**: copy/save/open-directory failures now appear in-modal with anchored error messaging, and stale error states are cleared when retrying, toggling preview state, switching format, or closing the modal.
- **Windsurf extension state now writes compatible pending migration tokens for supported prefixes**: supported tokens (`sk-ws-01-`, `devin-session-token$`, `cog_`) are written into `windsurf.pendingApiKeyMigration`, preventing repeated migration loops after startup.

---
## [0.22.9] - 2026-04-23

### Added
- **Windsurf account login/import now supports Auth1 accounts and Devin Session Tokens**: token import can read `devin-session-token$...`, password login auto-detects Firebase vs Auth1, and Auth1 sessions can recover synthetic API keys plus plan snapshots.
- **Log Viewer now supports switching log files and filtering by level**: the modal can browse managed `app.log` / `codex-api.log` files and filter entries by `INFO` / `WARN` / `ERROR`.

### Changed
- **Codex Local API Service now removes the manual `Speed` selector and follows upstream default tier behavior**: the modal no longer exposes the tier control, request rewriting no longer injects `service_tier`, and the stats range keeps the last selected view.
- **Codex Local API Service streaming and routing are now lighter under account pools**: `/v1/chat/completions` stream responses are transformed chunk-by-chunk instead of full-buffer replay, prepared accounts are cached briefly for routing, and request stats are flushed asynchronously in batches.

### Fixed
- **Codex account injection now uses account-store tokens as the source of truth**: current-account resolution and profile injection stop reading managed local auth snapshots back into the store, preventing stale local state from overriding refreshed credentials.

---
## [0.22.8] - 2026-04-22

### Added
- **Codex Local API Service now supports a `Speed` selector (`Standard` / `Fast`) with persisted defaults**: the account-page API Service modal can save the default tier, and gateway request rewriting now injects `service_tier: "fast"` for `/v1/responses` (including chat-completions translated requests), while standard mode keeps the field unset.
- **Codex switching now supports restarting a user-specified host app after switch/activate**: Settings and Quick Settings add the `Restart specified app when switching Codex` toggle plus path picker/input controls, and backend runtime restarts the configured app path after account switch or API Service activation.

### Changed
- **Local API Service upstream retry now honors retry hints with bounded jitter backoff**: transient `429/5xx/timeout` statuses can retry using `Retry-After` (HTTP header or upstream hint parser) under a total retry budget, instead of fixed single-account status retries.

---
## [0.22.7] - 2026-04-22

### Added
- **Codex API Service now exposes an OpenAI-compatible `/v1/chat/completions` entry that is translated to the official Responses protocol internally**: model snapshot aliases, tools/tool_choice, response_format, and streaming tool-call deltas are normalized in both directions so third-party clients can call the local gateway directly.
- **Codex API Service management now shows `API Port URL` and selectable `Model ID` values**: the modal supports one-click copy and reads model options from backend runtime state.
- **Desktop startup now includes an `AppRuntimeGuard` fallback layer**: render crashes and chunk-load failures show an in-app error panel with details and a refresh action.

### Changed
- **Codex API Service upstream dispatch now retries transient failures more predictably**: request-send errors and single-account transient 5xx/timeout statuses now use bounded backoff retries, while 429 usage-limit responses continue to honor model-level cooldown.
- **Trae refresh flow now protects accounts bound to running clients/instances**: manual refresh, batch refresh, and token keeper switch to usage-only refresh for protected accounts, while still updating quota/usage snapshots.
- **Trae switch/start flow now uses stricter pre/post account validation**: account is refreshed before inject/start, post-start performs strict check-login with silent remediation when needed, and switch now aborts if existing Trae process cannot be closed cleanly.
- **Codex account switching now always runs session-visibility repair checks**: provider changes are explicitly logged while non-provider changes still run consistency checks.

---
## [0.22.6] - 2026-04-21

### Added
- **External provider import now handles deep-link wakeups across startup and runtime paths**: startup arguments, single-instance wakeups, `deep_link.on_open_url` / `get_current`, and macOS `RunEvent::Opened` now all route through the same import handler with pending payload delivery.
- **Codex API Service member management now includes a persisted `Limit Free Accounts` toggle**: collection settings add `restrictFreeAccounts` (default `true`), so Free-plan accounts can be explicitly allowed when needed.

### Changed
- **Codex API Service account filtering now follows the persisted Free-account restriction end-to-end**: save flow, runtime collection sanitization, and request proxy candidate filtering now use the same rule instead of always hard-blocking Free plans.
- **Antigravity external-import token handling now auto-normalizes raw OAuth refresh tokens before opening the add-account modal**: `1//...` payloads are automatically wrapped into JSON (`{"refresh_token":"..."}`) to reduce manual token conversion.

---
## [0.22.5] - 2026-04-20

### Fixed
- **Trae account upsert now uses `user_id` as the primary identity key and falls back to email only when needed**: imports no longer merge different users just because emails match, and placeholder `unknown` email values are excluded from identity matching.
- **Cursor plan badge normalization now maps `pro_student` to `pro`**: student Pro subscriptions now render the expected Pro badge instead of exposing raw membership text.

### Added
- **Codex API Service switch now prompts to enable the service when it is currently disabled**: the account-page action shows a warning modal and supports one-click `Enable and Switch` before proceeding.

### Changed
- **Gemini default-instance settings now persist `working_dir` end-to-end**: list/update/start/stop flows all read and return the saved working directory instead of forcing it to empty.
- **API Service activation paths no longer auto-run session visibility repair**: switching to service mode now focuses on applying the real profile change, while history-repair remains an explicit operation.

---
## [0.22.4] - 2026-04-19

### Added
- **Settings now include an in-app Release Notes viewer with per-version download actions**: the About section adds a `Release Notes` button, opens changelog history in a modal, and provides direct download actions for each listed version.

### Changed
- **Updater backend now exposes structured release history parsed from bundled changelog files**: the desktop command `get_release_history` reads `CHANGELOG.md` / `CHANGELOG.zh-CN.md`, parses `Added/Changed/Fixed/Removed` sections, and returns locale-aware results with list limits for frontend rendering.
- **Codex Local API Service member eligibility now excludes Free-plan and API Key accounts end-to-end**: backend collection sanitization/request routing and frontend selection/save flows now enforce the same rule, while unsupported accounts are visibly marked and non-selectable.
- **Codex Local API Service default/empty state is now stabilized for first-run and missing-collection scenarios**: runtime auto-seeds a disabled collection when absent, the overview card keeps deterministic base-url/API-key placeholders, and empty-state guidance is rewritten to the new start flow.

---
## [0.22.3] - 2026-04-19

### Added
- **Codex Session Manager now supports per-session Token usage stats on demand**: expanding a session group fetches input/output/total token counts from rollout `token_count` events, shows loading states in-row, and avoids full-file rescans via backend chunked tail parsing plus metadata cache.
- **Codex local API Service actions now show a risk notice before first start/switch**: starting the service or switching into service mode now requires explicit acknowledgement, with an optional local `don't show again` choice.

### Changed
- **Codex quick config now uses unified presets across entry points**: Quick Settings, the Model Providers quick-config modal, and the instance editor all support `Default / 516K / 1M / Custom`, write `model_context_window` and `model_auto_compact_token_limit` directly, and validate both fields as positive integers.
- **Codex instance quick-config now writes to the target instance's real `config.toml`**: backend commands can read/save/open the effective profile path for each instance instead of only targeting the default home.

---
## [0.22.2] - 2026-04-18

### Changed
- **Codex API Service now adds persisted overview controls and time-window stats**: the overview card can be collapsed in list mode, Settings and Quick Settings can hide or restore the entry, hiding the entry also disables the current local service, and the service panel now switches between daily, weekly, and monthly stats.
- **Current-account resolution now follows Cockpit's explicit selection instead of fallback guessing**: provider injections persist the current-account mapping, GitHub Copilot is included in that flow, and account index repair/delete paths no longer silently repoint the current account to the first remaining record.
- **Auto backup retention now defaults to 15 days with a one-time legacy migration**: existing configs using the historical default `3` are upgraded to `15` once, while later user-selected values (including `3`) are preserved and no longer auto-overwritten.

---
## [0.22.1] - 2026-04-18

### Added
- **Account overview pages now support platform-scoped filter persistence (disabled by default)**: Quick Settings adds a `Remember overview filters (except search)` toggle, and when enabled the app persists per-platform view mode, tag/group filters, and sort preferences.
- **Backend OAuth token keeper is now enabled for long-running desktop sessions**: Cockpit starts a periodic token keepalive worker on app startup and refreshes near-expiry OAuth tokens across supported providers with backoff and tray-state refresh hooks.

### Changed
- **Antigravity auto-switch now supports Credits threshold triggers in addition to quota thresholds**: Settings and Quick Settings add Credits monitoring controls, trigger reasons now include credits context, and candidate ranking now prefers higher quota then higher remaining Credits.
- **Codex API Service card now stays fixed as the first entry card across overview layouts**: the service card no longer gets split into a separate region, empty-state actions now use a centered `Add Account` CTA, and plan badges in the member picker are aligned with account-page badge styling.

---
## [0.22.0] - 2026-04-18

### Added
- **Merged upstream workspace/CLI changes from PR #490 (`dcdeda2`, based on `ca5aade`)**: the repository is migrated to a Cargo Workspace, introduces `cockpit-core` as shared Rust logic, and initializes `cockpit-cli` with the first account list/switch flow for Cursor and Gemini.
- **Codex now includes full local API Service management on the account pages**: an inline service card plus a dedicated panel can manage collection members, API key visibility/reset, service port, direct activate/test actions, and account collection edits in one workflow.
- **API Service now records and displays usage metrics for totals and per-account views**: request counts, token usage (input/output/cache/reasoning), average latency, and success rate are all visible in the service panel.

### Changed
- **Integrated Codex account/export adjustments from `5a2d970`**: Codex import now preserves `auth_file_plan_type` (`prolite`/`promax`) from file metadata and uses it in plan badges (`PRO 5x` / `PRO 20x`); compatible third-party export payload now includes `exported_at`, `type/version`, `proxies`, and per-account `concurrency/priority`.
- **Codex instance binding now supports a dedicated API Service target (`__api_service__`)**: account pickers, instance search, and Codex instance labels now recognize and display API Service mode consistently.
- **Starting a Codex instance in API Service mode now applies the switch on the real profile directory**: startup uses the same persisted on-disk path as normal instance switching, and triggers history-visibility repair when the effective provider changes.
- **Activating API Service from Codex accounts now syncs default runtime pointers**: Cockpit clears the default current-account pointer and updates the default Codex instance binding to API Service mode.
- **Cockpit startup now auto-restores saved local API gateway runtime state**: previously enabled API Service settings are resumed without manual reactivation.
- **Codex quota error messaging for network failures is now normalized**: manual-refresh hints no longer expose raw backend error details.
- **New API Service locale keys are now fully synchronized across all supported locales**: `zh-CN`, `en-US`, `en`, and the remaining non-English locale packs all ship with matching keys.

---
## [0.21.4] - 2026-04-16

### Added
- **Codex account export now supports Cockpit Tools, a common third-party export format, and CPA formats**: the export dialog can switch formats before preview, copy, or save so Codex credentials can be moved directly into each target tool.
- **Instance account pickers now support tag filtering while binding accounts**: instance dropdowns can search and narrow accounts by tags, making large account pools easier to bind without memorizing email addresses.
- **Account pages now support keyboard refresh shortcuts**: `Cmd/Ctrl + R` and `F5` on Windows trigger the visible page refresh action without clicking the toolbar button.

### Changed
- **Tag-grouped account views now surface the default group first and keep scroll position after saving tags**: newly added untagged accounts are easier to find, and editing tags no longer jumps long lists back to the top.
- **Codex and GitHub Copilot table layouts are refined for large screens**: subscription badges stay on one line, sticky action columns blend with row backgrounds, and 2K-width tables read more cleanly.
- **Floating card startup is now disabled by default for new configs**: fresh installs no longer auto-open the floating card window on launch unless users opt in.

### Fixed
- **GitHub Copilot OAuth account import now always issues a fresh device code for each new attempt**: retrying after a failed authorization no longer reuses an expired 8-digit code or require an app restart.

---
## [0.21.3] - 2026-04-13

### Added
- **Windsurf account onboarding now supports email/password sign-in again, including batch import**: the add-account dialog now supports single-account login plus batch import from JSON arrays or delimiter-based text, and failed rows return explicit line-level error feedback while successful logins immediately sync managed account data.
- **Codex account groups now support in-group quick add, direct removal, and group deletion workflows**: users can enter a group as a scoped view, add more accounts from a picker, remove one or many accounts from that group, and delete the group with in-modal confirmation and error feedback.

### Changed
- **Shared Accounts and Codex account pages now expose faster group-entry actions around folder views**: group cards, table rows, and in-group breadcrumb toolbars now provide direct add-account actions, and moving Codex accounts between groups excludes the current source group to avoid no-op targets.
- **Opening the live Codex `config.toml` now goes through the desktop backend instead of frontend path opening**: Quick Settings and the model-provider quick config card now resolve and open the active file through the Tauri opener command for more reliable desktop behavior.

---
## [0.21.2] - 2026-04-13

### Added
- **Settings now support data backup/import bundles for accounts and app config**: export or import accounts only, config only, or both together; config restore covers groups, instances, wakeup tasks, current-account refresh settings, and Codex model-provider data, while legacy account-only backups remain importable and report when some bindings need remapping or a restart is required.
- **Settings now include a Backup Manager for scheduled local backups**: Cockpit can create one managed backup per day, keep backups in the app data `backups` directory with configurable retention, and let users run a backup immediately or import/delete existing backup files from the same dialog.
- **Codex Session Manager now supports restoring trashed sessions back to their original instances**: restored sessions recover the rollout file, the `session_index.jsonl` entry, and the `state_5.sqlite` thread row together instead of requiring manual file repair.

### Changed
- **Provider account pages now share a unified pagination and filter experience**: page size is configurable per platform, selection and grouping stay consistent across table and grid views, and tag/sort dropdowns auto-flip to remain usable in small windows.
- **Gemini account tables now surface Pro / Flash quota status directly in list view**: quota summaries are visible without switching back to card layout, making remaining capacity easier to scan.
- **Instance account pickers now open in anchored floating menus that stay visible near window edges**: long account lists keep the active option in view, and Trae instance search now also matches display names in addition to email and plan text.
- **Codex account switching now auto-repairs historical session visibility only when the effective provider changes**: after a successful switch, Cockpit compares the provider before and after the change and only then repairs rollout/session metadata together with `state_5.sqlite`.

### Removed
- **Windsurf account onboarding no longer includes email/password login**: the add-account dialog now focuses on OAuth, token, and local JSON import flows.

### Fixed
- **Quota refresh failures now surface explicit warning and empty states across provider account pages**: Cursor, Gemini, GitHub Copilot, Kiro, Qoder, Trae, Windsurf, Zed, and the aggregated Accounts page now persist the last quota-query error, show a visible failure badge/message, and fall back to a clear `No quota data` state instead of silently rendering blank or ambiguous quota panels.
- **Codex account state now stays aligned with the live local OAuth session more reliably**: current-account detection, switch preparation, quota refresh, and wakeup runs reuse newer local auth data and write refreshed tokens back to managed homes, reducing stale-token mismatches.
- **Background auto refresh now runs through a unified scheduler**: quota refresh and current-account refresh jobs across providers are less likely to overlap or double-trigger, improving refresh stability.
- **Trae token refresh now preserves regional auth context when rewriting local auth state**: refreshed sessions keep the host, region, and refresh-expiry metadata needed for follow-up injection flows.

---
## [0.21.1] - 2026-04-11

### Added
- **Codex instances now support choosing Desktop vs CLI launch mode per instance**: CLI mode can persist a working directory, shows launch-mode state in the instance list, and after switching an instance it can prepare a runnable command for copy or direct terminal execution on macOS.
- **Codex Model Providers now include quick controls for the active `~/.codex/config.toml`**: the manager can toggle `model_context_window = 1000000`, manage `model_auto_compact_token_limit`, open the live config file, and show a write preview before saving provider changes.

### Changed
- **Codex API-key accounts now persist provider identity together with the Base URL and sync matching `model_provider` / `model_providers` entries into `config.toml`**: managed-provider selection and API-key credential updates now stay aligned with the actual Codex runtime provider config.
- **Gemini launch dialogs now support choosing the target terminal before direct execution**: launch-command popups for default and instance Gemini CLI flows can copy the command or run it in the selected supported terminal instead of only relying on the saved default terminal.

---
## [0.21.0] - 2026-04-11

### Added
- **Codex now includes a dedicated Model Providers workspace for API-key accounts**: manage compatible providers and multiple API keys in one place, reuse them while adding or editing API-key accounts, and quick-switch existing API-key accounts to a saved provider/key pair directly from the account page.
- **Bahasa Indonesia is now available as a supported UI language**: the locale registry, settings language picker, and documentation language list now include Indonesian.

### Changed
- **Gemini CLI launch now supports a configurable default terminal plus direct in-terminal execution from the launch dialog**: users can choose the preferred terminal in Settings, then copy the launch command or run it directly from the dialog after switching an instance.
- **Codex Session Manager now adds one-click historical visibility repair across instances**: it repairs rollout files and `state_5.sqlite` provider metadata from each instance's root `config.toml` `model_provider`, and creates backups before writing.
- **Windows desktop WebSocket access now allows WSL-side clients through a detected local-network whitelist**: Cockpit can now accept local plugin/runtime connections coming from WSL bridge networks instead of loopback only.

### Fixed
- **Local account persistence now uses atomic writes with backup-assisted recovery across providers**: account index/detail JSON writes create backups first and can auto-restore from `.bak` files when a recoverable parse failure is detected, reducing local data corruption risk.

---
## [0.20.19] - 2026-04-07

### Changed
- **All platforms now support a dedicated current-account refresh interval with matching Quick Settings entry points (default: 1 minute)**: each platform can tune current-account refresh cadence independently without changing that platform's full quota auto-refresh interval.
- **Wakeup tasks now support an `After startup` trigger with optional delay for both Antigravity and Codex**: enabled startup tasks are dispatched automatically after app launch, while regular scheduler loops skip startup-only tasks.
- **Codex wakeup runtime setup now supports explicit `codex` / `node` path configuration with required-path hints**: when auto-detection fails, users can provide executable or directory paths in the runtime guide and recheck/apply immediately.
- **Auto-switch scope now supports selecting specific accounts (not only model groups)**: Antigravity and Codex can now limit auto-switch monitoring and candidate selection to selected account IDs from Settings and Quick Settings.
- **System settings now include app auto-launch control with native autostart sync**: desktop config now reads and applies real OS autostart status through the autostart plugin instead of frontend-only state.

### Fixed
- **Codex account import now fails fast on disk-full conditions with clear progress feedback**: import now performs a writable precheck and returns explicit disk-space errors instead of partial silent failures.
- **Instance directory deletion now consistently moves directories to recycle/trash across platforms**: deletion now uses unified trash semantics instead of mixed platform-specific removal paths.

---
## [0.20.18] - 2026-04-04

### Changed
- **Codex CLI detection now scans common user-level install paths in the home directory**: runtime lookup now includes `~/.npm-global/bin`, `~/.local/bin`, `~/.cargo/bin`, `~/.volta/bin`, `~/.yarn/bin`, and `~/bin`, improving detection reliability for non-system installs.
- **Wakeup scheduling now aligns crontab/interval previews with actual runtime rules**: both desktop and frontend now validate full 5-field crontab syntax (including ranges, steps, list values, and weekday normalization), interval windows support overnight ranges, and quota-reset tasks can use fallback trigger times outside the configured time window.
- **Gemini token sync now prioritizes keychain credentials and enforces project-aware quota refresh**: local credential loading merges macOS keychain and file data, account switching writes tokens back to keychain while cleaning legacy file-keychain artifacts, and quota requests now require and pass the resolved project id consistently.
- **Antigravity quota refresh now distinguishes manual-batch vs automatic refresh triggers**: auto refresh continues skipping disabled/forbidden accounts, while manual batch refresh keeps full-account processing behavior.

---
## [0.20.17] - 2026-04-01

### Changed
- **Antigravity auto-switch now supports model-group scope selection (`any_group` / `selected_groups`) and group-level threshold evaluation**: quick settings can target specific display groups, config now persists selected group IDs, and candidate selection follows monitored-group thresholds.
- **Codex shared-resource link sync now force-rebuilds mismatched instance links instead of blocking with manual-merge errors**: when shared directories/files diverge from global defaults, stale instance targets are removed and recreated as symlinks automatically.

### Fixed
- **Antigravity account switch failure now rehydrates current-account state before returning errors**: the account store refetches account lists/current account and emits account-change events only when the effective current account actually changes, preventing stale UI state after failed switches.

---
## [0.20.16] - 2026-03-31

### Added
- **Gemini accounts now support per-account GCP project selection from live cloud projects**: account cards/tables now provide a project settings dialog that lists accessible projects, supports switching back to automatic project resolution, and persists the selected project id.
- **Codex instances now auto-link shared Skills/Rules/AGENTS resources during create/start flows**: `skills`, `rules`, `vendor_imports/skills`, and `AGENTS.md` are synchronized against default Codex Home with migration and conflict guards.

### Changed
- **Gemini quota refresh and CLI launch now prefer the configured project id when available**: project selection is refreshed after save, project id is shown in account rows/cards, and launch commands inject `GOOGLE_CLOUD_PROJECT`.
- **Current-account-first ordering is now unified across account pages and instance pickers**: active current accounts are promoted before other sort keys in Antigravity, Codex, Gemini, Cursor, Windsurf, Kiro, Qoder, Trae, Zed, GitHub Copilot, CodeBuddy CN, and WorkBuddy views.
- **OpenCode switch-related defaults are now disabled by default**: `sync_on_switch` and `auth_overwrite_on_switch` now default to off in config loading, settings initialization, and wakeup task context.
- **Codex code-review quota visibility now defaults to hidden**: local preference now requires explicit opt-in to show this metric.
- **Updater dependency graph now includes reqwest socks capability for the updater path**: improves compatibility when global proxy is configured as `socks5://`.

---
## [0.20.15] - 2026-03-30

### Added
- **A dedicated 2FA Manager page is now available in Classic sidebar navigation**: users can query Base32 secrets, view rolling OTP codes, save favorites, review recent history, and import/export saved records as JSON from one workspace.

### Changed
- **Codex multi-account local storage is now unified under `~/.antigravity_cockpit` with one-time migration from legacy paths**: existing `codex_accounts.json` and account detail files are copied to the new directory without overwriting newer files.
- **Grid-view batch selection is now consistent across account pages**: `Select All` is now shown in grid mode for platform account pages and shared suite views, including grouped-by-tag rendering.
- **2FA page labels and actions are now fully wired to i18n keys across locales**: navigation labels, confirmations, table headers, and action text no longer rely on hard-coded UI strings.
- **The log viewer modal footer now includes an explicit close action**: users can dismiss the dialog directly from the footer without relying on header controls.

---
## [0.20.14] - 2026-03-28

### Added
- **CodeBuddy CN and WorkBuddy now share one account workspace and check-in flow with synchronized capabilities**: both platforms now use the same account list/table rendering, check-in modal interactions, and parsing/normalization pipeline so account actions and quota display behavior stay consistent.
- **CodeBuddy CN now supports daily check-in end-to-end**: the account page and desktop command layer now include check-in API integration, status presentation, and in-context check-in dialog interactions.

### Changed
- **CodeBuddy CN quota presentation now uses a four-category model with unified aggregation logic**: quota data is reorganized into `base`, `activity`, `extra`, and `other` groups, and shared suite models now drive account-page and dashboard totals consistently.
- **Settings now complete CodeBuddy CN and WorkBuddy refresh controls in one loop**: quick settings and settings page now expose aligned refresh options for both platforms and reuse shared auto-refresh wiring.
- **Cloud Code quota requests now build metadata and User-Agent from detected official Antigravity installation details**: local quota fetching and onboarding now derive IDE version, platform, and client headers dynamically (including `x-goog-api-client`) instead of relying on hard-coded version/header values.

### Fixed
- **CodeBuddy instances and dashboard cards now resolve account type and quota aggregation more accurately**: instance rows now follow shared account-type mapping and dashboard cards no longer mix incorrect aggregates across providers.
- **Check-in i18n keys are now fully aligned across locales (including ar and zh-tw)**: missing keys are added and duplicated English fallbacks are removed to keep localized check-in UI complete.

---
## [0.20.13] - 2026-03-28

### Changed
- **Antigravity wakeup now aligns official Language Server startup flags by selected client version mode**: Wakeup Tasks and Account Verification now expose an `>=1.21.6 / <1.21.6` selector, the selection is persisted locally and synchronized to desktop runtime, and the wakeup gateway now appends `--random_port` only for `<1.21.6` mode to match older official client behavior.
- **Wakeup account pickers now support combined search + type/tag/group filtering with visible-scope batch selection**: task editing, manual tests, and account verification can all filter by account type, tags, and groups (including ungrouped), while “select all” now operates on the currently filtered result set.
- **Codex API Key credential input now validates field intent before save/import**: API Key values that look like URLs are rejected, Base URL must be a valid HTTP(S) URL, and duplicate API Key/Base URL values are blocked to prevent swapped-input mistakes.
- **Codex missing-path dialogs now support disabling launch-on-switch directly in place**: users can keep account switching/login-overwrite behavior while turning off automatic Codex app launch, and once disabled the missing-path prompt will no longer keep reappearing.

---
## [0.20.12] - 2026-03-27

### Changed
- **macOS tray interactions now align left-click and right-click behavior with native expectations while clearing stale menu highlight state**: left-click release now focuses and restores the main window, right-click press opens the tray context menu, and native menu teardown explicitly clears status-item highlight to avoid a stuck highlighted icon.
- **Antigravity account store persistence now keeps only minimal account snapshots and recovers gracefully when localStorage quota is exceeded**: persisted token fields are sanitized, quota snapshots exclude heavy model payloads, and quota overflow now auto-cleans legacy/new cache keys instead of repeatedly failing writes.

---
## [0.20.11] - 2026-03-27

### Added
- **Codex now includes a dedicated Session Manager for multi-instance thread sync and trash cleanup (thanks @GiZGY, PR #324)**: users can sync missing session threads across instances from one place and move selected sessions to Trash with per-session visibility and grouped workspace context.
- **Codex wakeup manual tests can now be cancelled while running**: test runs now carry a cancellation scope, the desktop wakeup execution can terminate in-flight Codex CLI processes, and the execution-results dialog supports explicit in-run cancellation.

### Changed
- **Homebrew cask metadata has been refreshed to keep packaged distribution in sync with the latest release assets**: the cask formula has been aligned with the current published binaries and checksums.

---
## [0.20.10] - 2026-03-27

### Added
- **Antigravity wakeup manual tests can now be cancelled directly from the active test dialog**: each test run now carries a cancellation scope through the desktop wakeup pipeline, so cancelling stops in-flight wakeup requests cleanly and shows a dedicated cancellation notice instead of waiting for every request to finish.

### Changed
- **Classic sidebar navigation is now flatter and keeps existing layout preferences through a unified local-store migration**: classic mode no longer depends on expandable grouped sections, remaining entries appear directly in `More`, the collapse handle moves with transform-based animation, and legacy sidebar preference keys are migrated into the new persisted store on upgrade.
- **Antigravity account cache persistence is now consolidated into a unified persisted store with legacy-key migration**: cached account lists and current-account snapshots are rehydrated from the new store while older local keys are migrated and cleaned up automatically.

---
## [0.20.9] - 2026-03-25

### Added
- **Added a classic sidebar layout mode with full platform navigation, collapsible sidebar width, grouped-entry expansion, and an in-sidebar logs entry**: users can now switch from the compact original rail to a full-height classic navigation shell that supports inline group children and adaptive scaling in constrained window heights.

### Changed
- **Sidebar layout configuration now supports mode-specific behavior across Settings and platform layout management**: Settings now provides an `Original / Classic` layout selector, first-time entry into classic mode syncs sidebar entries from dashboard visibility, and the platform layout modal now allows unlimited sidebar selections in classic mode while keeping the original mode limit.
- **Antigravity account quota display groups are now fixed to built-in model families (Claude / Gemini Pro / Gemini Flash)**: account page rendering now uses predefined display groups directly, and no longer depends on manual group-settings configuration.
- **Documentation now includes Arch Linux AUR installation paths**: README and README.en.md now document both source-built (`cockpit-tools`) and prebuilt (`cockpit-tools-bin`) AUR packages.

---
## [0.20.8] - 2026-03-24

### Fixed
- **macOS shell-launched proxy environments now remain effective when Cockpit's in-app global proxy is not explicitly enabled**: app startup and config saves now restore the proxy variables inherited at launch instead of clearing them outright, so workflows such as `export http_proxy=... && open -a 'Cockpit Tools'` continue to work unless users intentionally override proxy settings inside the app.

---
## [0.20.7] - 2026-03-24

### Changed
- **Floating account cards now stay synchronized with account imports, deletions, OAuth completions, and current-account switches across windows**: provider pages and account stores now emit shared account-sync events, so floating cards refresh immediately after account management actions instead of waiting for manual reloads or window refocus, while instance-bound floating cards keep their bound account view.
- **Windsurf official quota panels on the account page now render daily and weekly progress bars with separate low and critical warning colors**: quota items that come from Windsurf's official plan snapshot now use the shared quota-progress styling instead of showing percentage text only, making the remaining-risk state easier to scan at a glance.

### Fixed
- **Current-account detection now follows real local state more tightly after sync, deletion, switching, and empty-list transitions**: provider stores clear stale current-account ids when no accounts remain, current-account changes are propagated immediately after sync/delete/switch flows, and instance-bound floating cards no longer blank out just because the platform cannot resolve a separate current account at that moment.
- **Windsurf quota-billed accounts now keep quota mode and convert official remaining-percent fields into used-percent displays consistently across the account page, tray, macOS native menu, and diagnostic report**: quota views now treat `dailyQuotaRemainingPercent` / `weeklyQuotaRemainingPercent` as remaining quota and fall back to exhausted usage when quota billing omits those fields, so quota-backed accounts no longer slip into credit-mode presentation or invert their usage percentage.

---
## [0.20.6] - 2026-03-24

### Changed
- **Codex wakeup account selection now shows primary and secondary quota badges inline**: wakeup account chips display two compact quota indicators beside the masked account context, so users can compare standard quota state before selecting accounts without opening the full account view.

### Fixed
- **Cross-platform desktop Rust builds now keep Codex and Qoder helper modules aligned with target-specific compilation rules**: Codex CLI install hints now compile cleanly on both macOS and non-macOS targets, and Qoder OAuth path utilities are no longer gated behind a Unix-only import.

---
## [0.20.5] - 2026-03-24

### Fixed
- **Windsurf quota-billed accounts now show the official used-percent values consistently across the account page, tray, macOS native menu, and diagnostic report**: daily and weekly quota usage is now read directly from the upstream usage fields instead of being inverted as if it were remaining percentage, preventing quota progress from being displayed backwards or incorrectly pinned to exhaustion.

---
## [0.20.4] - 2026-03-24

### Added
- **Codex wakeup now supports model presets and per-task reasoning-effort selection end-to-end**: wakeup tasks and manual tests can pick a managed model preset plus reasoning effort, execution records now store the model metadata, and wakeup runs pass `model` / `model_reasoning_effort` directly into Codex CLI execution.
- **Codex wakeup scheduling now supports quota-reset triggers with window selection**: tasks can run after `primary_window`, `secondary_window`, or either reset window, and the scheduler computes due and next runs from real account quota reset timestamps.

### Changed
- **Quota-reset wakeup tasks now enforce a fast Codex quota refresh cadence**: when at least one enabled quota-reset task exists, Codex auto refresh is adjusted to every 2 minutes so reset-trigger detection stays timely.
- **Desktop updater now supports reminder opt-out and per-version skip**: settings include an update reminder toggle, users can skip a detected version from the update dialog, skipped versions are ignored by subsequent checks, and the sidebar quick-update entry follows the reminder setting while preserving in-progress or ready states.
- **Account page view mode persistence is now unified across providers, including the new Codex compact view**: Codex overview adds a compact layout mode, and provider pages persist list/grid preferences with platform-scoped local storage keys.
- **Codex wakeup task summaries and execution details now mask displayed account emails**: task cards and execution result rows now hide full email addresses while preserving account context text and selected model metadata.
- **The floating account card window now disables the native window shadow**: the transparent desktop floating-card window is configured without the system shadow layer.

---
## [0.20.3] - 2026-03-24

### Fixed
- **Desktop update prompts now stay on a single app-controlled check flow instead of being re-checked inside the popup**: startup and manual checks now reuse the same updater result, detected updates are no longer lost because the dialog performs a second `check()`, silent downloads reopen the same dialog in the ready-to-restart state, and the app performs one startup check followed by hourly polling while it remains open.

### Changed
- **Codex wakeup now keeps a managed per-account `CODEX_HOME` instead of creating a temporary profile for every run**: each account now reuses a stable local wakeup home, `auth.json` is rewritten atomically before execution, and wakeup runs no longer create and delete a fresh temporary profile directory on every trigger.
- **Windows process probing now uses a single inline PowerShell path without temporary script fallback**: Windows detection and launch helpers no longer write transient `.ps1` files or invoke `ExecutionPolicy Bypass` as a fallback when inline PowerShell execution fails.

---
## [0.20.2] - 2026-03-23

### Fixed
- **Bundled macOS Codex wakeup builds now detect Homebrew-installed Codex CLI and its Node runtime without depending on the terminal PATH**: the desktop app now augments packaged GUI detection with standard macOS CLI install directories, resolves the `codex` launcher and required `node` interpreter through the same runtime search path, and prevents released `.app` builds from falsely reporting that Codex CLI is not installed when it is available under `/opt/homebrew` or `/usr/local`.
- **Windows Codex wakeup CLI checks no longer flash a black console window during runtime probing**: Codex CLI version probing and wakeup command launches now apply the hidden-window process flags consistently, so packaged desktop builds no longer briefly open a console window when checking CLI availability or running a wakeup command.

### Changed
- **Codex wakeup CLI probing now writes targeted desktop logs for packaged-app diagnosis**: CLI rechecks, version probing, runtime resolution, and wakeup execution now emit `[CodexWakeup][CLI]` log lines with the resolved search directories, launcher path, Node path, and process failure output so packaged-app environment issues can be diagnosed directly from `app.log`.

---
## [0.20.1] - 2026-03-23

### Added
- **Codex wakeup tasks now include an always-available execution details view**: each task card adds a dedicated details icon that opens the same execution-results dialog used by manual tests, so users can inspect queued accounts before a run starts and keep watching the same panel when a scheduled run begins.

### Fixed
- **Codex wakeup task cards now guard manual runs and count trigger history by task run instead of per-account records**: clicking the manual-run action now requires confirmation before immediately waking accounts, and the history badge reflects grouped task/test executions instead of inflated per-account totals.
- **Release asset publishing now keeps updater bundles in a single GitHub release before merged metadata is rebuilt**: the release workflow now creates one draft release up front and uploads matrix artifacts by `releaseId`, preventing split draft releases from breaking merged `latest.json` and `SHA256SUMS.txt` generation across macOS, Windows, and Linux.

---
## [0.20.0] - 2026-03-23

### Added
- **Codex now includes a dedicated Wakeup Tasks workspace for OAuth accounts**: the Codex page adds a `Wakeup Tasks` tab where users can create daily/weekly/interval jobs, check Codex CLI availability and install hints, run manual wakeup tests, preview upcoming runs, and review per-account execution history with live progress.

### Changed
- **Codex wakeup execution is now backed by persisted desktop scheduling instead of page-local state only**: task definitions and run history are saved locally, the desktop app starts a background scheduler on launch, manual task runs refresh Codex account data after completion, and Windows wakeup runs launch the Codex CLI without showing a console window.

### Fixed
- **Modal failure feedback is now kept inside the active dialog across account, wakeup, verification, fingerprint, and instance flows**: delete/save/bind errors now keep the modal open, render in a dedicated in-modal error area, auto-scroll to the failing section, and clear stale errors before the next submit or when the modal closes.

---
## [0.19.2] - 2026-03-23

### Fixed
- **Windows floating-card action buttons no longer get swallowed by window dragging hit-tests**: clicking the floating card's close, pin, and account-navigation controls now consistently triggers the intended action instead of being misclassified as a drag start when the pointer lands on SVG icon nodes.

---
## [0.19.1] - 2026-03-23

### Fixed
- **Bundled macOS menu-bar builds no longer crash when opening the native Swift tray menu**: native menu provider icons are now bundled into the main app resources and loaded from the packaged app bundle, so clicking the menu-bar entry in the released `.app` no longer triggers a missing-resource assertion in `Bundle.module`.

---
## [0.19.0] - 2026-03-23

### Added
- **Added a dedicated floating account card window with current/recommended account preview, quick switch, pinning, and instance-bound overlays**: the app can now show a compact floating card on startup or on demand from Settings/Tray, supports per-instance floating cards bound to managed instances, remembers window position, and provides close-confirm guidance plus direct navigation back to the main page.
- **macOS tray interaction now includes a native Swift popover menu for account overviews and switching**: the menu-bar entry now opens a native provider switcher and account card panel backed by synced platform snapshots, with direct actions for switching accounts, opening details, and reopening the main window.

### Changed
- **Provider current-account resolution is now unified around real local bindings and runtime state instead of browser-only guesses**: Cursor, Gemini, Kiro, Windsurf, CodeBuddy, CodeBuddy CN, Qoder, Trae, WorkBuddy, and Zed now resolve their current account through backend store logic, and dashboard/account pages/tray/floating card all reuse the same current-account state instead of diverging through `localStorage`-only fallbacks.
- **Platform account export now follows the accounts currently visible on the page after filtering**: bulk export on provider pages now exports the filtered account list shown in the current view, and when some visible accounts are selected it exports only those visible selections instead of including hidden selections from outside the current filter scope.
- **Current-account refresh now propagates to runtime surfaces immediately after sync or switch**: Antigravity client sync now refreshes the tray after reading local client state, provider stores refresh current-account state after account fetch/switch, and shared account pages no longer hardcode the `Available AI Credits` label outside locale keys.

---
## [0.18.3] - 2026-03-22

### Added
- **Provider account indexes now auto-repair from local detail files when the index is missing, empty, or corrupted**: Codex, Cursor, GitHub Copilot, Gemini, Kiro, Qoder, Trae, Windsurf, CodeBuddy, CodeBuddy CN, WorkBuddy, and Zed now back up the broken index, rescan per-account detail JSON files, rebuild the account list in recency order, and write the recovered index back to disk before the page continues loading.

### Changed
- **Account pages now show unrecoverable local file corruption more directly**: shared provider account pages now reuse the corrupted-file parser so users see the damaged file name instead of only a generic error when automatic repair cannot recover the index.

---
## [0.18.2] - 2026-03-22

### Changed
- **Account groups now follow the real local persistence path instead of browser-only storage**: group definitions are now saved in `~/.antigravity_cockpit/account_groups.json`, legacy `localStorage` data is migrated on first load, and moving accounts between groups updates the persisted group file rather than only changing frontend state.
- **Grouped account management on the account page is now denser and easier to operate**: list and compact views surface group rows inline, selected accounts inside a group can be moved to another group or removed directly from the breadcrumb actions, and the group member picker reuses the same tier/tag filters as the main page.

### Added
- **Account tag editing now supports per-account notes saved with the account record**: the tag modal can edit up to 200 characters of notes alongside tags, and the new notes field is written through the account persistence layer so it stays available across restarts.

---
## [0.18.1] - 2026-03-22

### Changed
- **Zed account presentation is now unified across the account page, dashboard, and tray**: Zed plan labels now strip the `zed_` prefix and display the remaining raw identifier in uppercase, dashboard badges reuse the same visual treatment as the main account page, and `Edit Predictions` summaries keep single-line `used / total` output in compact cards.
- **Zed menu-bar behavior now follows the saved platform layout and desktop-derived status fields consistently**: disabling Zed in the tray layout no longer gets reverted by legacy migration, the side-menu/platform-layout entry is available again, and tray summaries now match the main page by showing `Edit Predictions` plus overdue status instead of stale token-spend rows.

---
## [0.18.0] - 2026-03-22

### Added
- **Zed account management is now supported end-to-end with official native-app OAuth, JSON import, local current-session import, and real credential apply-back into the official client**: added a dedicated Zed account page, local account storage/indexing, current-session runtime controls, and account apply/restart behavior aligned with the official desktop credential slot.
- **Zed is now integrated into dashboard summaries, global account transfer bundles, and platform settings**: dashboard cards, transfer export/import, launch-path configuration, auto-refresh cadence, and quota-alert settings now include Zed.

### Changed
- **Zed quota display now follows the desktop client's actual account API instead of browser billing pages**: the page now focuses on `Edit Predictions` and overdue-invoice status from `/client/users/me`, supports importing the currently signed-in local account, and logs the raw refresh payload for diagnostics.
- **Zed platform presentation has been tightened for the current rollout**: the app now uses the official Zed application icon, the add-account modal is aligned with the shared `OAuth / Token / Import` structure, and the side-menu entry is hidden while menu maintenance remains paused.

---
## [0.17.8] - 2026-03-21

### Fixed
- **Codex API Key accounts now write the official `openai_base_url` key into `~/.codex/config.toml` when a custom base URL is configured**: account switching and local injection no longer persist the incorrect `base_url` key, so Codex can read the configured upstream API endpoint correctly.

---
## [0.17.7] - 2026-03-21

### Changed
- **Windsurf usage summaries in both dashboard and tray now stay aligned with the official quota vs. credits billing model**: quota-billed accounts now show daily quota usage, weekly quota usage, and extra usage balance, while credits-billed accounts keep the credits-left breakdown without being misclassified by enum-style billing strategy values.
- **Dashboard account cards now render platform-specific quota structures more faithfully across multiple providers**: Kiro, Gemini, CodeBuddy, CodeBuddy CN, Qoder, Trae, and WorkBuddy cards now show the correct remaining/used summaries, reset or expiry timing, and related status details through the shared account presentation layer.

---
## [0.17.6] - 2026-03-20

### Changed
- **Windsurf usage-mode detection now follows the official billing-strategy enums end-to-end**: the account page now normalizes raw `BILLING_STRATEGY_*` values before deciding between quota and credits, preventing official quota accounts from being misclassified when Windsurf stores enum-style strategy strings.
- **Windsurf quota panels now keep the official three-field summary visible**: quota-billed accounts now always render daily quota usage, weekly quota usage, and extra usage balance, defaulting the extra-balance row to `$0.00` when the local snapshot does not include an upstream balance value.

---
## [0.17.5] - 2026-03-20

### Changed
- **Windsurf account usage now follows the official billing mode presentation**: quota-billed accounts now show daily/weekly quota usage, reset times, and extra usage balance, while credits-billed accounts show combined credits left with prompt/add-on breakdown.
- **Manual help entry is now unified across dashboard and overview headers**: dashboard and platform overview headers now reuse one shared help icon button with consistent sizing, hover feedback, and navigation behavior.

---
## [0.17.4] - 2026-03-20

### Changed
- **Account plan filtering now supports multi-select across major account pages**: Accounts, Codex, Cursor, Gemini, GitHub Copilot, Kiro, Qoder, Trae, Windsurf, CodeBuddy, CodeBuddy CN, and WorkBuddy pages now allow selecting multiple plan/status types in one pass.
- **Plan filter interaction is now unified through a shared dropdown component**: introduced reusable multi-select filter UI with selected-count indicator, one-click clear, and consistent filtering behavior across provider pages.

---
## [0.17.3] - 2026-03-20

### Added
- **Desktop now includes a built-in live log viewer for runtime diagnostics**: added a floating log entry button in the main window, with latest-log tail view, auto refresh, line-limit control, clear/copy content, copy log path, and one-click open log directory.
- **Backend log commands now support latest-file snapshot and bounded tail reads**: added latest `app.log*` discovery, tail line clamping, and cross-platform log-directory open commands for frontend diagnostics.

### Changed
- **CodeBuddy and WorkBuddy usage-state rendering is now unified with explicit abnormal details**: account cards/tables now show a normalized abnormal state with a detail modal and masked account context, and CodeBuddy/WorkBuddy instance quota previews now use shared dosage-notify renderers for consistent output.

---
## [0.17.2] - 2026-03-20

### Changed
- **Windows Codex launch now aligns to the Microsoft Store system registration entry by default**: startup now prefers Store AppUserModelId (`shell:AppsFolder`) instead of directly executing `WindowsApps/.../Codex.exe`, with exe-path fallback only when Store entry launch is unavailable.
- **Windows Codex launch precheck now validates Store installation availability first**: launch-path readiness now succeeds on detected Store registration entry and only falls back to executable-path validation when needed.

### Added
- **Windows Codex launch logs now explicitly expose startup strategy selection**: launch logs now print whether `system-store-entry` or `exe-path` was used, including matched app id/path and resolved pid for troubleshooting.

---
## [0.17.1] - 2026-03-20

### Added
- **Network settings now support a managed global proxy for launched platform processes**: added `global_proxy_enabled`/`global_proxy_url`/`global_proxy_no_proxy`, with env injection into Cockpit-launched platform apps and instance start flows across macOS/Linux/Windows.
- **GitHub Copilot switching now supports OpenCode sync controls and launch toggle**: added quick-settings/general-config options to control GitHub Copilot app auto-launch, OpenCode auth overwrite, and OpenCode restart after switch.

### Changed
- **OpenCode restart toggles now follow auth-overwrite dependency in both Settings and Quick Settings**: when auth overwrite is turned off, related restart toggles are now automatically turned off for both Codex and GitHub Copilot switch flows.

---
## [0.17.0] - 2026-03-19

### Added
- **Codex account switching now supports an optional OpenClaw login-overwrite toggle**: Settings and Quick Settings now expose `openclaw_auth_overwrite_on_switch`; when disabled, only Codex is switched and OpenClaw keeps its current login state.

### Changed
- **Codex-to-OpenClaw credential sync now writes and verifies `openai-codex:default` end-to-end**: switch flow now updates OpenClaw `auth-profiles.json`, cleans stale `openai-codex:*` profiles, syncs candidate paths, and validates account/email/expiry consistency with Codex credentials.
- **macOS Codex switching now updates keychain `Codex Auth` alongside `auth.json`**: keeps external-cli/OpenClaw credential reads aligned with the active Codex account.
- **OpenClaw post-sync runtime refresh now retries reload/restart for faster effect**: after sync it attempts `secrets reload` and `gateway restart`, then performs one retry and logs actionable diagnostics if consistency checks still fail.

---
## [0.16.3] - 2026-03-19

### Added
- **Kiro Enterprise/IdC local-import accounts now support AWS IAM Identity Center OIDC refresh path**: the refresh flow now prefers OIDC token refresh with local IdC context and falls back to Kiro `refreshToken` endpoint for compatibility.

### Changed
- **Kiro plan/tier badge text now follows raw subscription values first**: account and instance views now prioritize `plan_name`/`plan_tier`/usage raw labels to stay aligned with official client naming.
- **Kiro import parser now keeps Enterprise refresh context fields**: JSON import now carries `authMethod`, `login_option`, `startUrl`, `client_secret`, and related IdC fields for post-import refresh continuity.
- **Kiro flow-notice localization now reflects actual Enterprise refresh network scope across all supported languages**: wording now explicitly covers AWS OIDC calls and required OIDC auth fields.

---
## [0.16.2] - 2026-03-19

### Added
- **Codex API Key accounts now support custom Base URL end-to-end with local persistence**: API Key add/import/switch flows now read and write `base_url` (including `config.toml`) and keep account metadata synced with local auth files.
- **Codex API Key accounts now support in-place credential editing**: account cards/tables add an edit action for API Key + Base URL, and backend updates account id/index, current-account mapping, and instance bindings in one operation.

### Changed
- **Codex quota-error cards/tables now provide direct OAuth reauthorize action for token-invalid scenarios**: `401`/`token_invalidated`-like errors can jump back into OAuth authorization from the quota error area.

### Fixed
- **Local-import account lists now refresh more reliably across pages**: shared provider, Codex, Qoder, and generic accounts pages add a short delayed refetch after import to avoid transient index-write lag.
- **Trae refresh diagnostics are now richer for non-JSON upstream responses**: parse errors now include HTTP status, key response headers, and a safe body preview to speed up troubleshooting.

---
## [0.16.1] - 2026-03-18

### Added
- **Codex now supports API Key account onboarding and import paths end-to-end**: added dedicated API Key add flow, `auth_mode=apikey` persistence in `~/.codex/auth.json`, and JSON/local import compatibility for API Key records.

### Changed
- **Codex account cards/tables now adapt to API Key account behavior**: API Key accounts support inline rename, show masked key metadata, hide unsupported quota-refresh actions, and provide a direct link to OpenAI Usage.
- **Codex backend refresh/injection paths now skip OAuth-only operations for API Key accounts**: profile/quota refresh and refresh-all scheduling bypass API Key accounts while keeping account switching and auth-file write behavior aligned with local storage rules.
- **Codex instance account picker now uses the same presentation display name logic as the account list**: renamed API Key accounts are shown consistently in instance selection.

---
## [0.16.0] - 2026-03-18

### Added
- **Cross-platform account transfer center in Settings**: Added one-click export/import for all platforms with a unified JSON bundle schema, platform-level import progress, and modal/file workflows.
- **Platform grouping and quick-switch UX across core surfaces**: Added editable platform groups (name, icon, default child, child-level metadata), group switcher in headers, grouped cards on dashboard, and grouped entry rendering in side navigation and layout modal.
- **Custom group icon library with local persistence**: Added icon upload, reuse, and cleanup for group/child icons in platform layout configuration.

### Changed
- **Tray layout model now supports ordered entries plus platform groups**: tray persistence now stores `orderedEntryIds` + `platformGroups`, and tray menu rendering now understands grouped entries while keeping manual ordering and visibility controls.
- **macOS app launch flow now aligns around LaunchServices `open -n -a` with PID probing for isolated instances**: Antigravity/Codex/VS Code/CodeBuddy/CodeBuddy CN/WorkBuddy plus Qoder/Trae/Cursor/Kiro/Windsurf start paths now use consistent launch semantics and post-launch PID matching for target profiles.
- **Account refresh reliability improved with delayed retry across providers**: Antigravity quota refresh and multiple provider token/profile/quota refresh paths now perform one delayed retry with unified logs before surfacing failure.
- **Codex OAuth add-account flow now supports in-place token-exchange retry**: OAuth error state now exposes a retry action for token exchange without restarting the full authorization flow.
- **Settings, dashboard, and navigation visuals were updated for grouped-platform operations**: added new layout/modal/switcher/transfer styles and supporting locale keys across all supported languages.

---
## [0.15.1] - 2026-03-16

### Changed
- **Codex auto-switch and quota alerts now support independent `primary_window`/`secondary_window` thresholds end-to-end**: backend config normalization, candidate selection, cooldown keys, and post-refresh checks now evaluate dual thresholds and can switch accounts before alerting when a better candidate exists.
- **Codex Quick Settings now expose dual-window controls for auto-switch and quota alerts**: added dedicated percentage inputs for `primary_window` and `secondary_window`, plus combined OR-condition hints and modal threshold display.
- **Codex quota refresh scheduling now includes a 60-second current-account refresh when auto-switch or quota alerts are enabled**: improves trigger timeliness without changing existing full-refresh interval behavior.
- **Default-instance launches triggered by switching now pass saved extra args for Antigravity and Codex**: switch flows and the default Codex instance start path now reuse configured `extra_args` instead of dropping them.
- **Codex refresh flows now always update current-account state after refresh**: manual and batch refresh paths now hydrate both account list and current account for consistent UI state.
- **Windows main window default width increased to 1250**: provides more horizontal space for account and quick-settings content.

---
## [0.15.0] - 2026-03-15

### Added
- **WorkBuddy platform full integration with account sync and instance management**: Added WorkBuddy backend/frontend modules, OAuth/Token/JSON/local import flows, account switching via local credential injection, dashboard/settings/quick-settings/tray integration, and bidirectional account sync with CodeBuddy CN.
- **Token-protected HTTP usage report service with optional HTML rendering**: Added configurable `/report` endpoint (`report_enabled` + port + token) that aggregates multi-platform quota summaries and supports raw Markdown/YAML output plus `render=true` HTML view for browser inspection.

### Changed
- **CodeBuddy, CodeBuddy CN, and WorkBuddy runtime flows are now structurally aligned**: Moved cross-platform sync/injection paths into WorkBuddy domain modules, unified command registration, and reduced duplicated maintenance paths.
- **Account injection/startup reliability and operator guidance are improved**: CodeBuddy/CodeBuddy CN/WorkBuddy instance injection now includes post-write verification and clearer “sign in manually first” guidance for keychain/state-db failure cases.
- **Rendered report readability and staleness metadata are enhanced**: Report pages now group rows more clearly, show human-readable local timestamps, and expose delayed-refresh/stale-data notes directly in report metadata.

### Contributors
- `PR #213` by `@lihongjing-2023`: WorkBuddy platform integration and account sync.
- `PR #212` by `@lovitus`: tokenized web report service and rendered report improvements.

---
## [0.14.5] - 2026-03-15

### Changed
- **Startup work after upgrade is now lighter and more staggered**: boot now renders immediately with built-in `en`/`zh-CN` resources instead of blocking first paint on async language loading, auto-refresh timer setup is deferred, dashboard platform prefetch is batched, and frontend vendor/update chunks are split more aggressively to reduce first-launch stalls after larger upgrades.

### Fixed
- **Codex account refresh now recovers from backend-invalidated auth tokens**: quota refresh and account-profile checks now detect `401 token_invalidated`, force one refresh-token exchange, persist the rotated tokens, and retry the official ChatGPT usage/account-check endpoints instead of surfacing a false “sign in again” failure while the same account can still be used in the official client.
- **Codex default instance launch on macOS no longer reuses another running isolated instance**: when a non-default Codex instance is already open, starting the default instance now forces a fresh LaunchServices app instance so the default profile opens instead of just focusing the existing isolated window.

---
## [0.14.4] - 2026-03-14

### Fixed
- **Cursor account list now self-heals from local account files when index is missing or corrupted**: listing now recovers accounts from `cursor_accounts/*.json`, rewrites `cursor_accounts.json`, and keeps accounts/tags visible instead of showing an empty list when only the index file is damaged.
- **Cursor account list now uses the same index lock as write operations**: `list_accounts` is serialized with import/delete/update paths to reduce race windows during concurrent index access.

---
## [0.14.3] - 2026-03-14

### Fixed
- **OAuth add-account dialogs now reliably re-open for repeated sign-ins across platforms**: after OAuth success, Codex and shared provider OAuth flows now clear pending-session/UI residue (auth URL, timeout/polling/manual-callback state) immediately and on modal close/tab change, preventing subsequent logins from stalling after `OAuth start`.

---
## [0.14.2] - 2026-03-14

### Fixed
- **GitHub Copilot switching now falls back to VS Code Insiders local storage automatically**: when the standard VS Code `Code` user-data path is missing, default-instance and token-injection flows now probe `Code - Insiders` for `state.vscdb`, Windows `Local State`, and VS Code safe-storage credentials, restoring switching for Insiders-only installs.

---
## [0.14.1] - 2026-03-14

### Added
- **CodeBuddy/CodeBuddy CN resource-package quota is now shown directly in app**: account cards and tables now render per-package quota amount, progress, and refresh/expiry time (including extra credits) without requiring web-only viewing.
- **CodeBuddy CN Token import now hydrates quota metadata immediately**: Token import now pulls dosage/payment/user-resource payloads and persists them into quota and usage fields during account creation.

### Changed
- **Quota refresh now uses IDE access tokens instead of Cookie binding**: backend refresh now calls `/v2/billing/meter/get-user-resource` with Bearer token and identity headers, and writes refresh errors into account state for UI visibility.
- **Legacy manual quota-binding flow is removed across backend and frontend**: removed cURL replay binding, binding-clear commands, and related service/type paths for both CodeBuddy and CodeBuddy CN.
- **Localization copy is aligned with the new quota model across all locales**: removed obsolete Cookie-binding flow text, updated network-scope wording to resource-package quota refresh, and added package-title keys for base/activity packages in all supported languages.
- **HTTP decoding compatibility for quota APIs is expanded**: `reqwest` now enables `brotli`/`deflate`/`zstd` features to handle compressed billing responses more reliably.

### Fixed
- **Quota summary and recommendation no longer depend on legacy binding state**: resource summary no longer returns `null` when `quota_binding` is absent, preventing fallback-only recommendation behavior after token refresh.

---
## [0.14.0] - 2026-03-13

### Added
- **CodeBuddy CN platform full integration**: Added CodeBuddy CN models, commands, modules, OAuth flow, account pages, services, stores, icons, navigation, dashboard/tray wiring, and multi-instance management support.
- **CodeBuddy CN account lifecycle support**: Added browser-based OAuth login, Token/JSON import, local client import, account switching with local credential injection, tag management, and account export.
- **Manual OAuth callback URL input**: OAuth flows that rely on a local callback port now support manual callback URL input when automatic callback capture is unavailable, improving authorization success in restricted network environments.

### Changed
- **CodeBuddy/CodeBuddy CN quota display simplified**: Quota information is now viewed on the web page; removed complex in-app quota query form for a cleaner account page experience.
- **Shared runtime surfaces now cover eleven platforms**: Dashboard, tray, settings, quick settings, auto-refresh scheduling, quota-alert preferences, navigation, and README/docs now include CodeBuddy CN consistently.

### Fixed
- **Qoder import now refreshes account list**: JSON and Token import on Qoder platform now correctly refresh account data after successful import, fixing display issues where imported accounts were not shown immediately.
- **Local import now refreshes tray summaries across multiple platforms**: Antigravity, Codex, Cursor, Kiro, Windsurf, Trae, and Qoder now update the tray menu immediately after successful local import, preventing shared-runtime summaries from staying stale after import.

---
## [0.13.0] - 2026-03-12

### Added
- **Qoder platform full integration across backend and frontend**: Added Qoder models, commands, modules, official CLI device-login flow, local/JSON import, account pages, services, stores, icons, navigation, dashboard/tray wiring, and raw-plan/quota presentation.
- **Qoder account switching and multi-instance management**: Added Qoder credential injection, default-instance binding, isolated multi-instance profiles, start/stop/open-window/close-all controls, and launch-path detection for macOS, Windows, and Linux.
- **Trae platform full integration across backend and frontend**: Added Trae models, commands, modules, OAuth flow, local/JSON import, account pages, services, stores, icons, navigation, dashboard/tray wiring, and plan/usage presentation.
- **Trae account switching and multi-instance management**: Added Trae local auth write-back using the client's actual on-disk rules, default-instance binding, isolated multi-instance profiles, start/stop/open-window/close-all controls, and launch-path detection for macOS, Windows, and Linux.

### Changed
- **Shared runtime surfaces now cover ten platforms**: Dashboard, tray, settings, quick settings, auto-refresh scheduling, quota-alert preferences, navigation, and README/docs now include Qoder and Trae consistently.
- **Settings now expose Qoder/Trae path and quota controls**: General settings now cover Qoder/Trae auto-refresh, launch paths, and quota alerts in one place.
- **Gemini platform wording is now aligned as Gemini Cli**: Shared navigation, settings, and account-management labels now consistently use `Gemini Cli`.

### Fixed
- **Pending OAuth sessions are now cancelled when dialogs or pages close**: Provider OAuth flows now cancel in-flight authorization sessions on modal close, tab switch, or page unload to avoid stale pending sessions.
- **Windows updater now keeps installer type consistent to avoid duplicate desktop shortcuts**: Windows update checks now pass an explicit updater target based on the current bundle type (`windows-*-nsis` / `windows-*-msi`), and merged `latest.json` now points the `windows-x86_64` fallback to NSIS to prevent installer-type drift from recreating desktop shortcuts during update.

---
## [0.12.3] - 2026-03-11

### Fixed
- **macOS permission prompts no longer attribute to Cockpit Tools**: All IDE launches (Codex, VS Code, CodeBuddy) on macOS now use `open -a` via LaunchServices instead of direct binary execution, so macOS TCC permission dialogs (e.g. Downloads folder access) correctly attribute to the launched IDE rather than Cockpit Tools. Multi-instance PID tracking is preserved through post-launch process polling.

---
## [0.12.2] - 2026-03-11

### Added
- **Linux package installs now support managed in-app updates**: Added `.deb`/`.rpm` runtime detection, signed package download, progress reporting, and privileged install flow so Linux package-manager installs can complete updates directly in Cockpit.
- **Antigravity accounts now support local account groups**: Added local folder-style account groups on the Antigravity accounts page, including create/rename/delete, batch add/remove, grouped browsing, and per-group quota refresh.

### Changed
- **Windsurf plan presentation now recognizes more official tiers**: Windsurf account cards, badges, and filters now resolve Trial, Teams, Teams Ultimate, and Pro Ultimate labels from remote plan data and teams-tier metadata.
- **Linux updater behavior now matches package-managed installs**: Background silent download is skipped for managed `.deb`/`.rpm` installs, and the sidebar/update dialog now shows authorization and installation progress states during one-click update.
- **Quota alert native notifications now follow the selected UI language**: Backend notification text now resolves from locale keys and covers Codex, GitHub Copilot, Windsurf, Kiro, Cursor, Gemini, and CodeBuddy consistently.

### Fixed
- **Wakeup task creation/test now checks runtime readiness first**: Opening “new task” and “test task” now stops early and reuses the existing runtime-path guidance when the wakeup runtime is not configured.
- **Settings and recovery dialogs now surface action failures inline**: Quick Settings path/config errors, file-corruption “open folder” failures, and global modal action failures are now shown in the UI instead of only logging to console.
- **macOS quota alerts no longer keep a click-wait notification loop alive**: Native quota notifications now use fire-and-forget delivery to avoid unnecessary background energy usage after notification delivery.

---
## [0.12.1] - 2026-03-10

### Added
- **Codex account profile hydration from official account-check endpoint**: Added a `refresh_codex_account_profile` backend/frontend flow to fetch and persist `account_name` and `account_structure`.
- **Automatic profile hydration for team-like Codex accounts**: Added store-level background hydration for accounts missing structure/name metadata, with in-flight de-duplication and a 5-minute retry interval.

### Changed
- **Codex account cards and tables now display account context**: account rows now show “Personal account” or hydrated team/workspace names based on structure, plan type, and workspace metadata.
- **Codex instance quota preview now follows Code Review visibility preference**: when Code Review quota is hidden in preferences, instance-page badges, search text, and quota preview now hide it consistently.

---
## [0.12.0] - 2026-03-10

### Added
- **CodeBuddy platform full integration across backend and frontend**: Added CodeBuddy models, commands, modules, OAuth flow, account pages, services, stores, icons, navigation, dashboard wiring, and shared platform metadata.
- **CodeBuddy account lifecycle support**: Added browser-based OAuth login, Token/JSON import, quota query and binding, cycle/resource/extra-credit presentation, tag editing, bulk actions, account export, and local credential injection for account switching.
- **CodeBuddy multi-instance management**: Added CodeBuddy instance store and commands with isolated user-data directories, account binding, instance create/update/delete, start/stop, open-window, and close-all controls.
- **CodeBuddy quota binding supports full cURL replay**: Added a full `Copy as cURL (bash)` workflow for `get-user-resource`, replaying the original request (method/headers/body) to improve binding accuracy and persist normalized quota binding parameters.

### Changed
- **CodeBuddy is now integrated into shared runtime surfaces**: Added CodeBuddy app-path detection, auto-refresh interval, quota-alert settings, Quick Settings, tray summaries, and global refresh scheduling.
- **Cursor switch now attempts to launch the default instance after injection**: switching a Cursor account now updates the default-instance binding and tries to start Cursor immediately, while still emitting unified path-missing guidance when the app path is unavailable.
- **Codex quota presentation is now consolidated into one flexible column**: the Accounts table now renders all quota windows in a single area, and Code Review quota visibility can be toggled from preferences.

### Fixed
- **Codex account switching now respects `CODEX_HOME`**: Codex auth file read/write now honors custom `CODEX_HOME` (including quoted env values), and auth write errors now include explicit target paths for troubleshooting.
- **Secondary windows no longer inherit main-window close interception**: non-main windows now close directly instead of being incorrectly blocked by the tray/minimize confirmation flow.
- **Windsurf safe-storage key lookup is now provider-specific**: macOS and Linux credential handling no longer falls back to generic VS Code safe-storage entries, reducing wrong-key reads during injection.

---
## [0.11.3] - 2026-03-10

### Fixed
- **Gemini OAuth app identity now matches official Gemini CLI**: Gemini authorization now uses the official Gemini CLI OAuth client credentials, so the consent page aligns with `Gemini Code Assist and Gemini CLI` instead of legacy app identity.
- **Gemini web OAuth callback flow now aligns with official behavior**: the browser auth URL uses the official parameter set (without extra `prompt=consent`), and callback handling now redirects to the official Gemini success/failure pages.

---
## [0.11.2] - 2026-03-08

### Fixed
- **Antigravity default-instance custom launch args now take effect**: launching the default Antigravity instance now parses and passes saved `extra_args` to the actual process start command.
- **Remote debugging launch flags can now be applied from Cockpit settings**: flags such as `--remote-debugging-port=9333` are no longer silently dropped in the default-instance start path.

---
## [0.11.1] - 2026-03-08

### Changed
- **Gemini import now validates token state immediately**: JSON import and local `~/.gemini` import now trigger a post-import token refresh, so account metadata is synchronized right after import.
- **Gemini refresh state is now persisted on every outcome**: refresh failures now write `status=error` plus `status_reason` to the account record, and successful refreshes clear the error status.

### Fixed
- **Gemini refresh failures no longer stay as log-only signals**: failed manual or batch refresh attempts are now persisted to account status fields for consistent UI visibility.

---
## [0.11.0] - 2026-03-08

### Added
- **Gemini platform full integration across backend and frontend**: Added Gemini models/commands/modules/OAuth on Tauri side, plus account pages, services, stores, icons, navigation, and platform metadata wiring on frontend.
- **Gemini account lifecycle support**: Added OAuth login, Access Token/JSON import, local `~/.gemini` import, quota refresh, tag management, account export, and local credential injection for account switching.
- **Gemini multi-instance management**: Added Gemini instance store/commands with default and custom profile directories, account binding/injection, launch command generation, and one-click terminal execution.
- **Gemini settings and runtime integration**: Added `gemini_auto_refresh_minutes`, Gemini quota-alert enable/threshold config, and integrated Gemini into Settings, Quick Settings, auto-refresh scheduler, dashboard, and tray/runtime surfaces.
- **Gemini docs and i18n coverage**: Updated README (EN/ZH) and locale keys for Gemini overview, instance workflows, switching, importing, and flow notices.

### Changed
- **Post-switch UX now supports provider-specific success actions**: `useProviderAccountsPage` now exposes an inject-success callback; Gemini overview uses it to open a launch-command modal immediately after switching.
- **Gemini launch semantics aligned with default-instance behavior**: Default-instance launch command now uses plain `gemini`; custom instances keep `GEMINI_CLI_HOME=... gemini`.
- **Gemini launch modal wording updated for generic use**: Launch dialog title now uses “Launch Instance” instead of a multi-instance-specific label.
- **Gemini instance UI simplified to match actual CLI behavior**: Removed runtime-state/PID/stop expectations in Gemini instance list and aligned default-instance edit behavior with real launch semantics.
- **Shared platform/presentation pipeline expanded for Gemini**: Added Gemini to shared platform typing/navigation/meta and unified Gemini account plan/quota presentation in reusable account view helpers.

---
## [0.10.1] - 2026-03-07

### Added
- **Cursor platform end-to-end integration**: Added full Cursor account and multi-instance support across backend commands/modules, frontend pages/stores/services, side navigation, tabs, dashboard cards, and tray integration.
- **Cursor account management capability set**: Added OAuth (PKCE), Token/JSON import, local `state.vscdb` import, account export, and account injection back to Cursor profile data for switching.
- **Cursor quota and subscription pipeline**: Added official refresh chain (`usage-summary`, `GetUserMeta`, Stripe profile endpoints), including Total/Auto/API/On-Demand metrics and team-limit parsing.
- **Cursor settings and automation wiring**: Added Cursor app path, auto-refresh interval, and quota-alert enable/threshold in both Settings and Quick Settings, and integrated Cursor into global auto-refresh.
- **Cross-platform existing-directory instance mode**: Added `existingDir` initialization mode for Antigravity/Codex/GitHub Copilot/Windsurf/Kiro/Cursor to register existing local directories as instances.
- **Fingerprint preview autofill support**: Added preview-current-profile autofill/writeback for missing fields and frontend field-level auto-generated indicators.

### Changed
- **App framework now includes Cursor globally**: added Cursor routing/page mounting, dashboard current/recommended account card actions, platform typing/navigation expansion, and platform metadata wiring.
- **System tray startup and rendering path was upgraded**: tray now boots with a lightweight skeleton menu first and asynchronously loads full account-driven menus; Cursor tray summaries and platform ordering are included.
- **Startup blocking work was reduced**: settings merge and log cleanup were moved to background threads; i18n startup preloads `en` resources and uses an explicit loading shell before app mount.
- **Settings/Quick Settings/config schema expanded**: added `cursor_auto_refresh_minutes`, `cursor_app_path`, `cursor_quota_alert_enabled`, and `cursor_quota_alert_threshold`, with backward-compatible config normalization.
- **Instance workflow enhancements across providers**: Antigravity/Codex/GitHub Copilot/Windsurf/Kiro/Cursor now validate and support `existingDir` creation mode in backend and frontend forms.
- **Codex account presentation expanded**: added auth metadata parsing (`Signed in with <provider>`, ID details) and a dedicated Code Review quota metric in cards/tables.
- **Plan/tier badge styling unified**: introduced shared `--plan-*` design tokens and switched account/instance pages to common badge color mapping.
- **Localization coverage was expanded for new Cursor flows**: updated locale keys across supported language packs for Cursor pages, OAuth/import flow, `existingDir` instance mode, quick settings, and quota display copy.

### Fixed
- **Provider account dedup correctness improved**: GitHub Copilot and Windsurf now deduplicate by `github_id`; Kiro avoids email-only merges when `user_id` presence conflicts.
- **Kiro account deduplication issue fixed**: Fixed the Kiro account merge path (`b045e1e2`) where different user identities could be incorrectly merged under the same email and cause account overwrite.
- **Fingerprint preview data consistency improved**: reading current profile now autofills missing fingerprint fields, returns generated-field markers, and attempts writeback to storage.
- **Path-missing guidance chain now covers Cursor fully**: `APP_PATH_NOT_FOUND:cursor` is handled by unified set/reset/detect/retry flow.

---
## [0.10.0] - 2026-03-07

### Added
- **Cursor platform end-to-end integration**: Added full Cursor account and multi-instance support across backend commands/modules, frontend pages/stores/services, side navigation, tabs, dashboard cards, and tray integration.
- **Cursor account management capability set**: Added OAuth (PKCE), Token/JSON import, local `state.vscdb` import, account export, and account injection back to Cursor profile data for switching.
- **Cursor quota and subscription pipeline**: Added official refresh chain (`usage-summary`, `GetUserMeta`, Stripe profile endpoints), including Total/Auto/API/On-Demand metrics and team-limit parsing.
- **Cursor settings and automation wiring**: Added Cursor app path, auto-refresh interval, and quota-alert enable/threshold in both Settings and Quick Settings, and integrated Cursor into global auto-refresh.
- **Cross-platform existing-directory instance mode**: Added `existingDir` initialization mode for Antigravity/Codex/GitHub Copilot/Windsurf/Kiro/Cursor to register existing local directories as instances.
- **Fingerprint preview autofill support**: Added preview-current-profile autofill/writeback for missing fields and frontend field-level auto-generated indicators.

### Changed
- **App framework now includes Cursor globally**: added Cursor routing/page mounting, dashboard current/recommended account card actions, platform typing/navigation expansion, and platform metadata wiring.
- **System tray startup and rendering path was upgraded**: tray now boots with a lightweight skeleton menu first and asynchronously loads full account-driven menus; Cursor tray summaries and platform ordering are included.
- **Startup blocking work was reduced**: settings merge and log cleanup were moved to background threads; i18n startup preloads `en` resources and uses an explicit loading shell before app mount.
- **Settings/Quick Settings/config schema expanded**: added `cursor_auto_refresh_minutes`, `cursor_app_path`, `cursor_quota_alert_enabled`, and `cursor_quota_alert_threshold`, with backward-compatible config normalization.
- **Instance workflow enhancements across providers**: Antigravity/Codex/GitHub Copilot/Windsurf/Kiro/Cursor now validate and support `existingDir` creation mode in backend and frontend forms.
- **Codex account presentation expanded**: added auth metadata parsing (`Signed in with <provider>`, ID details) and a dedicated Code Review quota metric in cards/tables.
- **Plan/tier badge styling unified**: introduced shared `--plan-*` design tokens and switched account/instance pages to common badge color mapping.
- **Localization coverage was expanded for new Cursor flows**: updated locale keys across supported language packs for Cursor pages, OAuth/import flow, `existingDir` instance mode, quick settings, and quota display copy.

### Fixed
- **Provider account dedup correctness improved**: GitHub Copilot and Windsurf now deduplicate by `github_id`; Kiro avoids email-only merges when `user_id` presence conflicts.
- **Fingerprint preview data consistency improved**: reading current profile now autofills missing fingerprint fields, returns generated-field markers, and attempts writeback to storage.
- **Path-missing guidance chain now covers Cursor fully**: `APP_PATH_NOT_FOUND:cursor` is handled by unified set/reset/detect/retry flow.

---
## [0.9.17] - 2026-03-06

### Changed
- **Windows Codex path reset detection is now Store-first and drive-aware**: Path reset now scans `C:\Program Files\WindowsApps\OpenAI.Codex_*\app\Codex.exe` and `<Drive>:\WindowsApps\OpenAI.Codex_*\app\Codex.exe` across drives, selects the highest package version, and falls back to Appx `InstallLocation\app\Codex.exe` when direct scan misses.
- **Startup auto app-path probing was removed**: The app no longer runs automatic app-path detection during startup; path detection now runs on explicit reset or launch-missing-path flows.
- **Announcement delivery remains non-intrusive**: New announcements continue to use unread badge indication and no longer force-open the detail modal.

### Fixed
- **Windows Codex default launch now works with configured path**: Added Windows default-instance launch flow for Codex so launch/switch-triggered start can execute when `codex_app_path` is configured.
- **Instance actions no longer stay disabled after stop**: After stopping an instance, row actions are re-enabled in-place without requiring page navigation refresh.
- **Restored macOS Codex multi-instance behavior after 0.9.16 regression**: Reverted the 0.9.16 Codex single-instance restriction impact on macOS, restoring multi-instance launch/control flow to the v0.9.15 behavior baseline.
- **Restored Codex PID recognition on macOS instance rows**: Brought back instance-home-based process matching so running Codex instances can be identified and displayed with PID correctly.

---
## [0.9.16] - 2026-03-05

### Added
- **Windows Codex desktop control management**: Added first-class Windows support for Codex desktop process control, including launch, stop, focus, and restart flow (close first, then reopen).
- **Windows Codex auto path detection for Store installs**: Added Appx-based path detection via `OpenAI.Codex` `InstallLocation\\app\\Codex.exe`, so Cockpit can resolve Codex executable path in Microsoft Store installation scenarios.

### Changed
- **Announcement delivery is now non-intrusive by default**: New announcements no longer force-open the detail modal; unread items are indicated by the red badge only and are opened manually from Announcement Center.
- **Codex account identity display is now compact and single-line**: Codex account cards/tables now show `Signed in with <provider> | Account ID: <id>` in one line, and workspace name is removed from default account identity display to reduce UI noise.
- **Codex code review quota label is fixed to English**: The code review quota metric now always uses `Code Review` as the display label.
- **Windows Codex control model aligned to official single-instance lock**: Codex multi-instance is now explicitly marked unsupported on Windows/macOS in Codex instance management, with clear UI/backend reason text, and operations are constrained to single-instance control semantics.

---
## [0.9.15] - 2026-03-04

### Changed
- **Release publication now waits for full pipeline completion**: The release workflow now creates draft releases first and only marks them as `latest` after matrix builds, merged updater `latest.json`, checksum upload, and Homebrew cask update all succeed. This prevents in-app update prompts from appearing before release artifacts are fully ready.

---
## [0.9.14] - 2026-03-04

### Added
- **Floating sidebar quick-update action**: Added a compact action above the sidebar that follows updater lifecycle states (`Update` / `Downloading %` / `Restart`), so users can continue update flow without reopening settings pages.

### Changed
- **Updater retry and failure handling hardened**: Added retry-with-backoff plus retryable/non-retryable error classification for update check/download, with retry status feedback and sanitized error details in UI/logs.
- **Update check baseline interval changed to 1 hour**: Default update-check interval is now 1 hour, and legacy 6h/24h interval values are migrated to 1 hour automatically when settings are loaded.
- **macOS process probe path for desktop clients was switched to `ps`-first matching**: Antigravity/VS Code/Codex/Kiro/Windsurf process discovery now prioritizes command-line probing and keeps app-root path comparison, reducing protected-directory touches while improving process match stability for instance operations.
- **Antigravity macOS multi-instance startup behavior was tightened**: Non-default instances now launch via `open -n` without `--reuse-window`, and startup includes a short PID resolve polling window (up to 6s) for the target `user-data-dir`.
- **Codex quota refresh now synchronizes plan metadata back to account index**: `plan_type` is now synced from refreshed `id_token` and quota usage response into account summary index, so subscription badges can update without re-import.

### Fixed
- **Reopened update dialog now preserves prepared-update restart state**: If the same version is already downloaded, reopening the update dialog now stays in `Ready to restart` state instead of falling back to `Update now`.
- **Manual dialog restart now reuses unified apply-update pipeline**: `Restart now` in the update dialog now follows the same install/relaunch path as silent updates, preventing state divergence between update entry points.
- **GitHub Copilot instance injection no longer fails on macOS due to wrong Safe Storage key priority**: VS Code/Copilot injection now prefers Code-family Keychain entries before Antigravity entries, preventing `AES-CBC decryption failed: Unpad Error` when decrypting existing `github.auth`.

---
## [0.9.13] - 2026-03-03

### Added
- **Pending update notes local cache for post-restart changelog**: Added persisted `pending_update_notes.json` storage so downloaded update notes can be shown after restart without requiring online changelog fetch.

### Changed
- **Update check source is now fully unified to Tauri Updater metadata**: Removed backend GitHub Releases API polling for version detection; update availability now comes from updater endpoint metadata (`latest.json`) only.
- **Manual/silent update note rendering now reads updater release body**: Update dialog and silent-update pre-cache now parse bilingual sections directly from updater `notes`, while keeping browser-download fallback only for updater failures.

---
## [0.9.12] - 2026-03-03

### Added
- **Background auto update mode (zero-intervention)**: Added a `Settings > General > Background Auto Update` option. When enabled, the app checks updates normally, downloads new packages silently in the background, and prompts restart when the update is ready.
- **Post-update changelog popup on version jump**: Added startup version-jump detection based on locally recorded `last_run_version`. After an upgrade, the app now shows a “What’s New” dialog for the current version.
- **Silent update ready toast with restart action**: Added a bottom-right update toast after background download, with `Later` and `Restart` actions.

### Changed
- **Desktop updater pipeline migrated to Tauri Updater**: Integrated updater/process plugins and enabled updater artifacts + release endpoint config, so in-app update flow uses signed updater metadata.
- **Manual update dialog now supports in-app download/install progress**: The update modal now performs in-app update with progress/status/error display and falls back to opening the GitHub release page when updater flow fails.
- **Update settings persistence behavior was hardened**: Auto-update preference loading/saving now avoids first-render overwrite and only writes when user change or explicit state change is confirmed.
- **Update-related i18n coverage expanded across locale packs**: Added update toggle/progress/restart/version-jump translation keys in all supported locales.

---
## [0.9.11] - 2026-03-03

### Fixed
- **Fixed Windows switch/start crashes on non-ASCII install paths**: Windows extended-path normalization now uses Unicode-safe prefix handling, preventing `byte index is not a char boundary` panics on non-ASCII paths.

### Changed
- **Verification default model selection now prioritizes Flash**: In “Run check now”, the default model now selects the first option whose display name contains `flash` (case-insensitive), and falls back to the first available model when no match exists.

---
## [0.9.10] - 2026-03-02

### Changed
- **Official-aligned wakeup execution stability**: Extended official LS startup wait to 60s, aligned client-gateway trajectory polling window to 60s, and switched `app_data_dir` to an official-style IDE-level directory (`antigravity`, overridable by `AG_WAKEUP_OFFICIAL_LS_APP_DATA_DIR`).
- **Wakeup gateway error-handling flow now mirrors long-running cascade behavior**: When trajectory status remains `RUNNING`, intermediate `errorMessage` steps are treated as transient and polling continues before final fail/success decision.
- **Antigravity plan badge rendering unified across account surfaces**: Centralized tier badge mapping via `getAntigravityTierBadge` and reused it in Accounts and verification detail surfaces.
- **Instance account selector ordering now follows Accounts sorting across all platforms**: Account dropdown ordering in multi-instance views now reuses each platform’s Accounts sort logic (Antigravity / Codex / GitHub Copilot / Windsurf / Kiro), avoiding cross-page ordering drift.
- **Accounts sort preferences are now persisted for all platforms**: Sort field and sort direction in all account pages now persist to local storage and are restored after restart.
- **Instances list sort preferences are now persisted per platform**: Instance list sort field (`createdAt` / `lastLaunchedAt`) and direction now persist by app type, so restart no longer resets instance list sorting.

### Fixed
- **Temporary upstream failures now self-retry once in wakeup path**: `temporary`/HTTP 5xx style payloads from `AG_WAKEUP_ERROR_JSON` now trigger a delayed one-time retry before returning failure.
- **Wakeup verification detail now shows backend user-facing error message**: Detail list now renders `lastMessage` (with truncation), so messages like `Agent execution terminated due to error.` are visible.
- **Wakeup tasks now respect privacy masking for account emails**: Masking is now applied in task cards, test selectors, history rows, and copied debug text.

---
## [0.9.9] - 2026-03-02

### Added
- **Built-in User Manual page**: Added a new `manual` page with scenario-based sections (quick start, dashboard, provider accounts, multi-instance, fingerprints, wakeup/verification, settings, and import/export + troubleshooting), keyword search, and expand/collapse controls.
- **One-click manual entry points across key pages**: Added manual shortcuts to dashboard/header areas and account empty states (Antigravity, Codex, GitHub Copilot, Windsurf, Kiro) to reduce first-run friction.

### Changed
- **Manual page now supports direct action shortcuts**: Each section can jump directly to related pages (Dashboard, Antigravity, Codex, GitHub Copilot, Windsurf, Kiro, Multi-Instance, Fingerprints, Wakeup Tasks, Verification, Settings), and can open Platform Layout from the guide.
- **Manual localization coverage expanded across locale packs**: Added `manual.*` keys and `nav.manual` labels across all supported locale files to keep guide/navigation copy consistent in multi-language environments.

### Fixed
- **Fixed permission-prompt attribution to Cockpit when launching third-party apps on macOS**: When launching Antigravity/Codex/GitHub Copilot/Windsurf/Kiro from Cockpit, protected-directory permission prompts are now significantly less likely to be attributed to Cockpit.

---
## [0.9.8] - 2026-03-01

### Changed
- **Refactored AccountsPages across 4 platforms (Codex/GitHub Copilot/Windsurf/Kiro)**: Introduced `useProviderAccountsPage` plus shared data extraction utilities to consolidate shared state/actions and reduce duplicated page logic.
- **Unified export UX across account pages**: Added `ExportJsonModal` + `useExportJsonModal`, aligned multi-account/single-account export flows, and added download-directory open capability permissions for the export modal flow.
- **Standardized OAuth copy and tab naming across locales**: Updated add-account OAuth labels/description copy to consistently use “OAuth Authorization”.
- **OAuth post-login now performs best-effort refresh**: Added post-login refresh passes for Antigravity quota and GitHub Copilot/Windsurf/Kiro token snapshots to reduce stale data right after authorization.
- **Path-missing guidance now carries retry context**: App-path guidance payload now supports `switchAccount` / `default` / `instance` retry intents so path save can continue the original user action.
- **Wakeup behavior switched to strict no-fallback mode**: Wakeup execution now requires explicit `project_id`; model fetch no longer falls back to hardcoded lists; scheduler no longer uses `fallback_times` outside the time window.
- **Instance window operation semantics tightened**: “Open instance window” now reports focus failures directly instead of auto-starting new processes.
- **Account identity matching is stricter**: Removed email-only merge fallback in Antigravity/Codex account matching paths; Codex-to-OpenCode auth payload now uses persisted `account_id` only.
- **Token parsing/refresh rules tightened for Windsurf/Kiro**: Windsurf token import accepts only API key or Firebase JWT formats; Kiro refresh now fails explicitly when refresh cannot be performed (no snapshot fallback).
- **Command trace pipeline added and made opt-in**: Added trace points for command EXEC/RESULT/SPAWN paths and kept it disabled by default unless `COCKPIT_COMMAND_TRACE=1`.
- **Quick settings quota-alert controls were componentized**: Extracted duplicated quota-alert UI logic into a shared rendering path in quick settings.

### Fixed
- **Launch-path validation now runs before switch/start execution**: When path is missing/invalid, backend returns `APP_PATH_NOT_FOUND:*` before stop/inject/restart actions.
- **Windows focus flow no longer hits `$PID` overwrite errors**: Focus scripts switched to a dedicated PID variable and retry loop for non-zero `MainWindowHandle` before calling focus APIs.
- **Windows executable-path matching reliability improved**: Added normalization for extended path prefixes (`\\?\`, `\\?\UNC\`), environment expansion, command-line exe extraction fallback, and sysinfo fallback diagnostics for path probe misses.
- **Path-missing guidance modal now matches settings visual style**: Reused quick-settings/settings shared styles for consistent title/path section/icon/typography/layout behavior.
- **Fixed Rust warnings in backend integration paths**: Cleaned warning points in token model and wakeup gateway reserved code paths so refactor branch warnings stay controlled.

---
## [0.9.7] - 2026-02-28

### Fixed
- **macOS repeated privacy permission prompts suppressed**: Replaced broad `sysinfo` process refresh (which fetched `cwd`/`environ`/`root` for all processes) with targeted `ProcessRefreshKind` requests that only retrieve `exe` and `cmd`. This prevents sysinfo from touching protected directories on other processes and eliminates the repeated Music/Photos/Documents permission dialogs on macOS.

### Changed
- **Kiro/Windsurf quota cycle reset time now shows relative + absolute format**: `formatKiroResetTime` rewritten to output `Xd Xh (MM/DD HH:mm)` style, consistent with other platform reset time displays. Sub-day granularity now shows hours/minutes instead of rounding to days.
- **Kiro/Windsurf cycle remaining time shows hours when under 24 hours**: Quota cycle remaining text now switches to `Resets in Xh` when less than one day remains, instead of showing `0 days`.
- **Kiro dashboard card quota display simplified**: Removed redundant used/total and left lines from the Kiro mini-card in Dashboard; now shows `resetText` or `cycleText` directly, consistent with Windsurf card layout.

---
## [0.9.6] - 2026-02-28

### Changed
- **Unified account presentation pipeline across five platforms and multiple entry pages**: Added a shared presentation layer for display name, plan label (raw value), quota metrics, reset text, and usage summaries, and reused it in Dashboard, Accounts, and Instances pages (Antigravity / Codex / GitHub Copilot / Windsurf / Kiro) to avoid multi-place divergence.
- **Token import UX now provides concrete input examples**: Updated token/JSON placeholder copy across locales and added token-format helper styling to improve readability in add/import modals.

### Fixed
- **Antigravity tray quota lines now follow group settings**: Tray submenu now aggregates by configured display groups (including model alias compatibility), so tray output matches grouped quota cards instead of raw per-model lines.
- **Tray refresh now reacts immediately to group-setting updates**: Saving/changing/deleting/reordering groups triggers tray menu refresh without requiring restart/manual cache actions.
- **Re-added accounts can reuse previous fingerprint binding after deletion**: Added deleted-account fingerprint binding persistence and lookup, so delete/re-add flows preserve original fingerprint association when available.
- **Antigravity plan badge display is now unified to normalized tiers**: Instance/account surfaces now consistently show `PRO/ULTRA/FREE/UNKNOWN` instead of mixed raw subscription-tier strings.
- **Antigravity token example helper copy now fully uses i18n keys**: Removed hardcoded Chinese labels in the token example panel so locale switching stays consistent.

## [0.9.5] - 2026-02-28

### Fixed
- **Windows wakeup no longer pops black terminal windows**: Added hidden-process flags for official Language Server startup and Windows CLI probes (`netstat`, `where.exe`) used by wakeup-related flows.
- **Local wakeup gateway intermittent transport failures now self-recover once**: Added local health-check preflight, transport error classification, and one-time gateway cache rebuild retry for recoverable local connection/TLS/timeout failures.
- **Local gateway requests now bypass system proxy and use a canonical loopback address**: Gateway/official-LS local clients now enforce `no_proxy`, and loopback base URLs are normalized to `127.0.0.1` to reduce proxy/interception-related failures.

### Changed
- **Verification copy and action labels switched from “Verify” to “Detect” across all locales**: Added/used `wakeup.verification.actions.runCheckNow`, updated run-hint wording, and aligned the verification-page primary CTA/title.
- **GitHub Copilot instances quota row now includes Premium requests**: Instance account quota summary now shows Inline, Chat, and Premium usage percentages together.

---
## [0.9.4] - 2026-02-27

### Fixed
- **Linux `.deb` blank/white window rendering on some environments**: Disabled transparent window by default (`transparent: false`) and added Linux WebKitGTK fallback (`WEBKIT_DISABLE_DMABUF_RENDERER=1` when unset) to improve render stability.
- **Windows account-switch flow could hang while probing Antigravity processes**: Added a 5-second timeout for PowerShell process probing and automatic fallback to `sysinfo` scanning to avoid blocking the switch path.
- **Switch-success but launch-failure now becomes user-visible**: If account data is switched but launching Antigravity fails, backend now returns an explicit error message so frontend can show a visible failure notice.
- **Official LS resolution now follows configured Antigravity app path on all desktop OSes**: Wakeup/verification now derive LS from `antigravity_app_path` on Windows/macOS/Linux (with platform-specific extension/bin path and filename priority), and return unified `APP_PATH_NOT_FOUND:antigravity` when missing so existing path-setup guidance is triggered before execution.

---
## [0.9.3] - 2026-02-27

### Fixed
- **AppImage blank-page rendering on Linux (including Arch) caused by absolute asset paths**: Vite build output now uses relative asset paths (`base: "./"`), so packaged AppImage can resolve frontend JS/CSS correctly.

### Changed
- **Release-process documentation aligned to current completion rule**: Updated `docs/release-process.md` to treat `remote branch + remote tag` as release completion, while GitHub Actions/asset publishing remains a post-release async step.

---
## [0.9.2] - 2026-02-27

### Changed
- **Windows wakeup/verification now prechecks runtime readiness before execution**: Added a frontend + backend preflight gate so wakeup test and batch verification validate official LS readiness first, instead of failing after request dispatch.
- **Official LS path resolution now derives from configured Antigravity app path on Windows**: Runtime now resolves LS from the configured `antigravity_app_path` (`resources/app/extensions/antigravity/bin`), with deterministic filename priority and fallback matching in the same bin directory.

### Fixed
- **Path-missing guidance now triggers before wakeup starts**: When Antigravity app path or LS binary is unavailable on Windows, the existing `app-path-missing` flow is triggered immediately, preventing late 500 errors from gateway startup.

---
## [0.9.1] - 2026-02-27

### Added
- **Announcement system (desktop)**: Added a full announcement pipeline with Tauri commands, frontend store/service/types, and announcement center UI (list/detail modal, unread badge, mark-read, refresh, popup, image preview, and action handling for tab/url/command).
- **Announcement source controls for dev testing**: Added local override support (`~/.antigravity_cockpit/announcements.local.json`) and debug workspace source (`announcements.json`) for `npm run tauri dev` testing, with persisted read-state/cache files.
- **Repository announcement seed file**: Added a repository-level `announcements.json` with a welcome announcement and feedback action for quick local debugging and remote source alignment.

### Changed
- **Remote-first announcement strategy for normal users**: Non-dev/runtime builds now skip local override files and use remote announcements (with cache/fallback) by default.
- **Dashboard header action area**: Replaced the dashboard date display with an inline `Announcement` action button; announcement entry is now shown in dashboard context instead of global full-page placement.
- **v0.9.0 announcement content is now fully localized**: Added/filled title, summary, body, and action copy for all 17 supported languages in `announcements.json`, so users see localized announcement content per language environment.
- **GitHub Copilot usage rendering alignment (dashboard + tray)**: Switched usage parsing to structured snapshot semantics (`completions` / `chat` / `premium_interactions`), added `Included` handling, and added a `Premium` metric line/dimension in both dashboard cards and tray summaries.
- **Locale and copy coverage for announcement/tray semantics**: Added `announcement.*` keys across all locale files and extended tray copy mapping with `Included` and GitHub Copilot metric labels (`Inline` / `Chat` / `Premium`).

---
## [0.9.0] - 2026-02-27

### Added
- **Dedicated Antigravity account verification workspace**: added model-based batch account verification with live progress, persisted verification history, per-batch detail view, and status filters (`All` / `Success` / `Verification required` / `Failed`).
- **Official-aligned wakeup/verification transport**: added a `local gateway + official Language Server protocol` flow using `StartCascade` / `SendUserCascadeMessage` / `GetCascadeTrajectory` / `DeleteCascadeTrajectory` for wakeup conversations and account verification runs.
- **403 verification quick actions**: verification-required results now expose validation URL and actions (`Verify now`, copy validation URL, copy debug info) for self-service verification.

### Changed
- **Unified model-list rule across wakeup surfaces**: wakeup task model picker, verification picker, and quota-related model display now all derive from official `agentModelSorts[].groups[].modelIds`; when unavailable, fallback is limited to the fixed 6 recommended models.
- **Antigravity model grouping reduced to 3 groups**: default display groups are now `Claude / Gemini Pro / Gemini Flash`; `Gemini Image` group and legacy mapping are removed to avoid duplicate group rendering.
- **Verification-page UX and privacy alignment**: added batch selection/deletion flow, closable notices, and privacy-toggle-linked email masking consistent with the Accounts page.
- **GitHub Copilot (VS Code semantics) display alignment**: `individual` plans are now normalized to `PRO`; usage is derived from `quota_snapshots.completions/chat/premium_interactions`; cards and tables now include a `Premium requests` dimension with `Included` display support.
- **Wakeup custom-time interaction refinement**: custom time keeps a `time picker + quick input` interaction; empty state no longer shows a default time value; custom time input is now applied to next-run preview and task save even if `Add` is not clicked.

---
## [0.8.13] - 2026-02-24

### Added
- **Independent Dock icon visibility setting (macOS only)**: Added a `Hide Dock icon` option in Settings > General so Dock icon visibility can be controlled separately from close/minimize behavior.
- **Localization coverage for macOS window-behavior options**: Added translation keys for `minimizeBehavior` and `hideDockIcon` settings across supported locales.

### Changed
- **macOS window-behavior config model split**: Added persistent `minimize_behavior` and `hide_dock_icon` fields in local config and wired them through Tauri system commands and WebSocket config updates; startup now applies the Dock activation policy from saved config.
- **Tag edit modal visual polish (especially dark theme)**: Improved dark-theme background, borders, chip/remove-button styling, and input/placeholder/disabled states.
- **OAuth auth URL parameter cleanup**: Removed `include_granted_scopes=true` from generated OAuth authorization URLs.

### Fixed
- **macOS Dock visibility now updates immediately after saving settings**: Changing the Dock icon visibility option now reapplies the macOS activation policy without requiring an app restart.
- **Language-switch config saves preserve new macOS window fields**: WebSocket language updates now keep `minimize_behavior` and `hide_dock_icon` when writing config, avoiding accidental resets.

---
## [0.8.12] - 2026-02-22

### Added
- **One-command GitHub Release + Homebrew Cask publisher**: Added `scripts/release/publish_github_release_and_cask.cjs` and `npm run release:github-and-cask` to build a `universal.dmg`, upload assets to GitHub Release, and update `Casks/cockpit-tools.rb` (with `--skip-build` / `--skip-gh` / `--skip-cask` / `--dry-run` support).

### Changed
- **Startup app-path detection strategy**: On startup, the app now loads local config first, probes only platforms without configured paths, and staggers detection calls with a small delay to reduce bursts of system path-detection commands.
- **Release-process docs expanded for Homebrew flow**: Updated `docs/release-process.md` with recommended `universal` build flow, checksum generation examples, GitHub CLI/Rust target prerequisites, and cask update ordering notes.
- **Release workflow restores automatic Homebrew Cask updates**: `release.yml` now restores the `update-homebrew-cask` job to compute `sha256` from the published `*_universal.dmg`, update `Casks/cockpit-tools.rb`, and open a cask PR after release assets are available.
- **Auto-merge is limited to generated cask PRs only**: The release workflow now enables auto-merge only for Homebrew cask PRs created on `automation/update-cask-v*` branches (squash + delete branch), without affecting normal PRs.

### Fixed
- **Windows black console flashes during startup**: Fixed unhidden `cmd /c reg query` calls in the VS Code registry fallback path detection flow. Background commands now run hidden, reducing startup black-window flashes for some Windows users.
- **Brand names and plan/tier labels incorrectly localized**: Restored original brand/product names and raw plan labels in non-English locales, including `Cockpit Tools`, `Antigravity`, `Codex`, `GitHub Copilot`, `Windsurf`, plus `accounts.tier.*`, `codex.plan.*`, and `kiro.plan.*`.
- **Locale-check false positives for brand names**: Added brand-name allowlist entries to the locale validation script so English brand strings are not flagged as missing localization.

---
## [0.8.11] - 2026-02-22

### Changed
- **Antigravity quota backend fetch flow aligned with Antigravity.app**: Unified Cloud Code base URL selection for `loadCodeAssist` / `onboardUser` / `fetchAvailableModels` (Antigravity-style routing), passed `cloudaicompanionProject` through backend requests, and switched `onboardUser` to operation polling (`POST` + `GET`, 500ms poll interval). Local quota API cache is still retained, while the pre-cache backend flow is aligned.

---
## [0.8.10] - 2026-02-22

### Added
- **Windsurf email/password account import**: Added an `Email & Password` tab in Windsurf Add Account modal and wired Firebase sign-in flow to create local Windsurf accounts.

### Changed
- **Windsurf credits semantics aligned with monthly quota**: `availablePromptCredits` / `availableFlexCredits` are now treated as monthly total quota, and remaining credits are computed as `total - used`.
- **Password handling in sign-in flow**: Email is still normalized with trim, while password now keeps the original input (no trim) to avoid altering valid credentials.

### Fixed
- **Windsurf password-login i18n coverage**: Added missing `windsurf.addModal.password` and `windsurf.password.*` translation keys across locale files to prevent fallback language leakage.
- **Password-login log privacy**: Removed plain email output from Windsurf password-login logs to reduce PII exposure.

---
## [0.8.9] - 2026-02-21

### Added
- **Account card tags are now visible across all five platforms**: Account tags now render directly on grid cards in Antigravity, Codex, GitHub Copilot, Windsurf, and Kiro for faster visual identification.

### Changed
- **Card tag display is unified**: Tag chips now follow a consistent compact rule across platforms (show up to 2 tags with `+N` overflow).

### Fixed
- **Release checksum upload workflow no longer depends on local git checkout**: Added explicit `GH_REPO` context for `gh release` calls in the checksum upload job to avoid `fatal: not a git repository` failures.

---
## [0.8.8] - 2026-02-21

### Changed
- **Codex quota windows now follow window presence**: Codex quota rendering is now driven by `primary_window` / `secondary_window` presence instead of always forcing two fixed lines.
- **Codex window labels now use Codex-style rules**: Window labels now use unified dynamic formatting (`5h`, `Weekly`, `Xd`, `Xh`, `Xm`) based on actual window minutes.
- **Multi-instance Codex account selector now shows plan badge**: Bound-account dropdown/list in Codex instances now shows subscription badges (`FREE/PLUS/PRO/TEAM/ENTERPRISE`) alongside account emails to reduce free-plan ambiguity.
- **Manual update check now always shows feedback**: Clicking `Check Updates` now shows loading state and explicit result feedback (`up to date` / `check failed`) instead of silent no-op when no new version is found.
- **Release workflow now auto-publishes checksums**: GitHub Release pipeline now automatically generates and uploads `SHA256SUMS.txt` from release assets, removing manual checksum upload.

### Refactored
- **Shared Codex quota-window helper introduced**: Codex account page, dashboard cards, and Codex instances now reuse the same window-label/window-visibility helper to keep display logic consistent.

---
## [0.8.7] - 2026-02-21

### Changed
- **Unknown-tier rendering and filtering added**: Accounts with missing subscription tier now resolve to `UNKNOWN` (instead of falling back to `FREE`) in cards/tables, and the account filter dropdown now supports `UNKNOWN` as a dedicated option.
- **Unknown badge now uses warning styling**: `UNKNOWN` tier badges are highlighted in red to visually distinguish tier-identification anomalies from normal `FREE` accounts.
- **Quota modal badge consistency**: Quota details modal now always shows a tier badge, including `UNKNOWN` when subscription tier is unavailable.

### Fixed
- **No stale tier carry-over after refresh**: Removed backend behavior that preserved previous `subscription_tier` when the new quota payload had no tier, preventing old `PRO/ULTRA` labels from persisting incorrectly.
- **Tier-identification diagnostics improved**: Subscription identification logs now emit explicit `UNKNOWN` failure reasons (including status/body snippets and loadCodeAssist context) to distinguish API errors from successful responses without tier data.

---
## [0.8.6] - 2026-02-21

### Changed
- **Model group auto-classification now ignores version suffixes**: Added prefix/pattern matching for model families so Claude and Gemini variants are grouped by family (Pro/Flash/Image) even when exact IDs are not pre-listed.
- **"Other Models" cleanup for Claude/Gemini variants**: Claude Sonnet/Opus variants and Gemini x Pro/Flash/Pro Image variants are now routed into their target default groups instead of falling into `Other Models`.
- **Default Gemini group labels renamed**: Group display names were updated from `G3-Pro`, `G3-Flash`, `G3-Image` to `Gemini Pro`, `Gemini Flash`, `Gemini Image` for version-agnostic naming.

### Fixed
- **Legacy group-name compatibility**: Existing saved group settings with legacy `G3-*` names are automatically migrated to the new Gemini labels on load.

---
## [0.8.5] - 2026-02-19

### Added
- **Kiro account ban detection**: Automatic detection of suspended/banned Kiro accounts. When the quota refresh API returns a ban signal (e.g. 403 FORBIDDEN), the account is automatically marked as `banned` with the reason stored.

### Changed
- **Banned account UI**: Account cards and table rows now show a 🔒 `forbidden` status badge and a greyed-out card style to visually distinguish banned accounts.
- **Banned account action restrictions**: The switch button is disabled for banned accounts; the dashboard recommendation algorithm and quota alert suggestions automatically exclude banned accounts.
- **Bulk refresh skips banned accounts**: Refresh-all now skips accounts already marked as banned, reducing unnecessary API calls, and logs the skipped count.
- **Quota alert excludes banned current account**: If the currently active account is banned, quota alert checks are skipped.

### Fixed
- **Error vs. ban state separation**: Refresh failures (`error`) and account bans (`banned`) are now recorded separately, preventing all refresh errors from being misclassified as generic errors.

---
## [0.8.4] - 2026-02-19

### Changed
- **Kiro JSON import now supports raw account snapshots**: The import pipeline now accepts Kiro-style raw JSON objects (and arrays) with fields like `accessToken`, `refreshToken`, `expiresAt`, `provider`, `profileArn`, and `usageData`, then maps them into normalized local accounts.
- **Kiro import parser is unified with OAuth snapshot mapping**: JSON import now reuses the same snapshot-to-payload extraction path as OAuth/local import, improving consistency of email/user/provider/plan/quota field parsing.

### Fixed
- **Slash datetime parsing for imported expiry**: Kiro token expiry values in `YYYY/MM/DD HH:mm:ss` format (e.g. `2026/02/19 02:01:47`) are now parsed correctly during import.
- **Bonus expiry fallback coverage**: `freeTrialExpiry` is now recognized as a fallback source when deriving Kiro add-on expiry days.

---
## [0.8.3] - 2026-02-18

### Changed
- **Tray platform matrix expanded with Kiro**: Added Kiro to tray platform ordering/display and account-count aggregation, and introduced Kiro account summary rendering in tray menus (plan + prompt/add-on remaining with reset time).
- **Legacy tray layout compatibility for Kiro rollout**: When loading old four-platform tray configs, Kiro is auto-appended only for legacy default layouts while preserving user-customized visibility/order.
- **Raw plan/tier labels enforced in account pages**: Antigravity/Codex/GitHub Copilot/Windsurf account cards, tables, and filter options now show original plan/tier values directly (no localized remapping).

### Fixed
- **Auto-switch threshold boundary**: Account auto-switch trigger now fires when remaining percentage is less than or equal to threshold (`<=`) to avoid missing boundary cases at exact threshold.

---
## [0.8.2] - 2026-02-18

### Changed
- **OAuth callback server hardening**: Rewrote the local OAuth callback server to loop over incoming requests, silently ignoring non-callback requests (e.g. favicon), and only processing the actual `/oauth-callback` path. Added CORS preflight (OPTIONS) support and an explicit 404 response for unmatched routes.
- **OAuth CSRF protection**: OAuth authorization URL now includes a `state` parameter generated per flow; the callback server validates the returned state to prevent cross-site request forgery.
- **OAuth flow timeout & cleanup**: Added a configurable timeout for the OAuth callback wait; on timeout or failure the flow state is automatically cleaned up, and a user-facing retry message is returned.
- **OAuth redirect host normalization**: Changed OAuth redirect URI from `127.0.0.1` to `localhost` for broader browser/OS redirection compatibility.
- **Account identity matching overhaul**: Replaced the previous email-only account matching with a strict multi-factor identity matcher (`session_id` → `refresh_token` → `email + project_id`), plus a legacy single-email fallback for backward compatibility during upsert.
- **Google user ID persistence**: OAuth `UserInfo` now parses and stores the Google `id` field, writing it into account data on login completion.

---
## [0.8.1] - 2026-02-17

### Changed
- **Plan/Tier labels now use raw values**: Account-card and table badges across Antigravity/Codex/GitHub Copilot/Windsurf/Kiro now display original backend/local plan values directly, while keeping existing style mapping.
- **Overview tabs use fixed default labels**: Platform overview tabs (`Account Overview` / `Multi-Instance`) now render default text directly to avoid cross-locale mismatch from platform-specific translation overrides.
- **Platform names are fixed to source labels**: Shared platform label rendering now always shows original platform names (`Antigravity`, `Codex`, `GitHub Copilot`, `Windsurf`, `Kiro`).
- **Codex switch behavior is configurable**: Added `codex_launch_on_switch` to backend/user config and wired it into Settings and Quick Settings so switching Codex can optionally skip auto launch/restart.

### Fixed
- **Dashboard privacy consistency**: Dashboard account emails are now masked by the same privacy toggle used in account/instance pages, with focus/visibility/storage sync to keep masking state consistent.
- **OpenCode switch-token sync reliability**: Fixed a regression where GPT account switching did not effectively replace OpenCode login credentials in runtime scenarios, causing the app session to stay on the previous account. (#51)
- **Dashboard card layout balance**: Fixed the Antigravity account card width behavior to avoid obvious right-side whitespace in dashboard layouts and improve visual balance. (#49)

---
## [0.8.0] - 2026-02-17

### Added
- **Fifth platform is live**: Kiro officially joins the supported platform lineup with unified management alongside Antigravity, Codex, GitHub Copilot, and Windsurf.
- **Core Kiro flows are now available**: OAuth/Token/JSON/local import, account switching, quota refresh, multi-instance lifecycle, and app path configuration are all included.
- **Platform-layer refactor**: Instance services, account stores, and overview tabs were unified into reusable platform abstractions to reduce future integration cost.
- **Key fixes in this release**: Hardened Kiro import ID validation against path traversal and filled missing locale keys to reduce mixed-language fallback in non-default locales.

---
## [0.7.3] - 2026-02-15

### Added
- **Tray platform layout persistence**: Added backend tray layout config storage (`tray_layout.json`) and command `save_tray_platform_layout` to save tray visibility, order, and sort mode.
- **Tray visibility control in layout modal**: Added `Show in tray` toggle in platform layout management and synchronized the related locale key across supported languages.
- **Expanded tray platform coverage**: Added GitHub Copilot and Windsurf tray submenus with account/quota summary and direct navigation targets.

### Changed
- **Tray menu architecture**: Refactored tray menu generation to dynamic multi-platform rendering, supporting auto/manual ordering and overflow grouping (`More platforms`).
- **Tray refresh trigger points**: GitHub Copilot/Windsurf refresh, OAuth completion, token import, and account switch flows now refresh tray content immediately; language changes also trigger tray rebuild.
- **Frontend tray event handling**: `tray:refresh_quota` now refreshes Antigravity, Codex, GitHub Copilot, and Windsurf in one flow; tray navigation now recognizes `github-copilot` and `windsurf`.
- **Platform layout sync strategy**: Added debounced frontend-to-backend tray layout sync on reorder/visibility changes and on initial app load.

### Fixed
- **Tray visibility filtering correctness**: Fixed tray platform filtering so disabled platforms remain hidden and the empty-state item appears when no tray platform is selected.
- **Log privacy hardening**: Logger now masks email addresses in log messages to reduce exposure of sensitive identifiers.

---
## [0.7.2] - 2026-02-14

### Added
- **Group management "Other Models" bucket**: Added an auto-collected `Other Models` group that lists non-default models discovered from account quotas.
- **Auth-mode model blacklist filtering**: Added blacklist filtering by model ID/display name in group management to exclude blocked Gemini 2.5/chat variants.
- **Claude Opus 4.6 mapping coverage**: Added `claude-opus-4-6-thinking` and `MODEL_PLACEHOLDER_M26` to default/recommended model mappings and wakeup recommendations.

### Changed
- **Group settings migration behavior**: Loading group settings now incrementally backfills missing default mappings/names/order while preserving user custom configuration.
- **Group modal data source**: Accounts page now passes live model IDs/display names into group management, improving model label display and "other model" classification accuracy.
- **Model display order alignment**: Account quota display order was aligned to include Claude Opus 4.6 under the Claude group.

### Fixed
- **Locale completeness for group settings**: Synchronized `group_settings.other_group` across all supported locales to avoid missing-key fallbacks.

---
## [0.7.1] - 2026-02-14

### Added
- **Cross-platform quota alert workflow**: Added quota alert calculations and event dispatch for Antigravity, Codex, GitHub Copilot, and Windsurf, with per-platform model/credit metric detection.
- **Quota alert settings surface**: Added quota alert enable/threshold controls in both Settings and Quick Settings, with synchronized i18n keys.
- **Global modal infrastructure**: Added reusable global modal store/hook/component (`useGlobalModal` + Zustand + `GlobalModal`) for cross-module prompts and alert actions.
- **Notification capability integration**: Integrated Tauri notification capability in app runtime/capabilities with macOS click-to-focus handling.

### Changed
- **Quota refresh behavior**: Refresh-all and refresh-current flows for Codex/GitHub Copilot/Windsurf now trigger quota-alert checks after successful quota/token refresh.
- **Alert payload model**: `quota:alert` payload now carries `platform`, and the frontend modal quick-switch action now routes to the correct platform switch flow/page.
- **Settings input interaction**: Refresh interval and threshold controls now use preset + inline numeric input mode with Enter/blur apply behavior.
- **Config model propagation**: `quota_alert_enabled` and `quota_alert_threshold` are now persisted through command save/get and websocket language-save paths.
- **Log retention policy**: Logger initialization now cleans up expired `app.log*` files older than 3 days.

### Fixed
- **Quota alert listener lifecycle**: Prevented duplicate `quota:alert` subscriptions caused by async unlisten timing in React effect cleanup.
- **Threshold consistency at 0%**: Runtime threshold normalization now honors `0%`, matching frontend options and user expectations.

---
## [0.7.0] - 2026-02-12

### Added
- **Full Windsurf platform integration**: Added Windsurf account system end-to-end, including OAuth/Token/Local import, account persistence, quota sync, switch/inject/start flow, and multi-instance commands.
- **Windsurf frontend modules**: Added Windsurf account page, instance page, service/store/type layers, and dedicated icon/navigation assets.
- **Dashboard support for Windsurf**: Added Windsurf statistics and overview cards with quick refresh/switch actions, aligned with existing platform cards.
- **Platform layout capability**: Added layout management modal and platform layout store for platform ordering/visibility management in navigation.

### Changed
- **Navigation structure expansion**: Side navigation and routing were extended to include Windsurf and platform-layout entry points.
- **Settings model extension**: General settings now include Windsurf auto-refresh and app-path controls, plus corresponding quick-settings behavior.
- **Windows path detection pipeline**: App detection was upgraded with stronger multi-source probing, PowerShell `-File` fallback, and VS Code registry probing.

### Fixed
- **Path detection reliability on Windows**: Improved handling for empty/error-prone command output and reduced false-miss cases during VS Code/Windsurf path discovery.
- **Quota refresh fallback behavior**: Failed refresh now preserves the last valid quota snapshot to avoid clearing displayed quota to zeros.
- **Switch/injection robustness**: Improved handling and diagnostics around account binding and startup path mismatch cases.

---
## [0.6.10] - 2026-02-10

### Added
- **Privacy mode for screenshots**: Added Eye/EyeOff toggle and masking for email-like identifiers in Antigravity/Codex/GitHub Copilot account overviews and instance pages.
- **GitHub Copilot one-click switching pipeline**: Added default-profile VS Code switching path with token injection and restart integration.
- **Cross-instance window focus/open support**: Added and localized `openWindow` action and improved focus behavior by PID for Antigravity/Codex/VS Code instances.
- **Quota/switch diagnostics**: Added richer runtime logs and metadata outputs for refresh/switch troubleshooting.
- **Codex multi-team identity support**: Added account matching based on `account_id`/`organization_id` to support multi-team scenarios.
- **macOS distribution postflight hook**: Added Cask postflight logic to auto-remove quarantine attributes.
- **Release process templates/scripts**: Added release checklist/docs and helper scripts for preflight validation and checksum generation.

### Changed
- **Unified switch flow (overview -> default instance)**: Antigravity/Codex/GitHub Copilot overview switching now follows default-instance startup logic (PID-targeted close -> inject -> start).
- **GitHub Copilot flow alignment**: Overview switching and multi-instance startup now share the same injection/start semantics.
- **Instance lifecycle alignment**: Unified start/stop/close behavior across Antigravity/Codex/VS Code with managed-directory matching and PID tracking.
- **Windows VS Code launch strategy**: Switched to `cmd /C code` for `.cmd` wrapper compatibility.
- **PID resolution semantics alignment**: VS Code PID resolving/focus now uses `Option<&str>` semantics (`None` => default instance), matching Antigravity behavior and reducing default-instance mismatch edge cases.
- **Docs and settings guidance**: Updated README/security/settings guidance for new switching and path behaviors.
- **Localization synchronization**: Updated locale keys across all supported languages for Copilot switching, open-window action, privacy mode, and related error messages.

### Fixed
- **Error compatibility and messaging**: Improved non-success status handling paths and user-facing error propagation for refresh/switch operations.
- **PR review follow-ups**: Improved error handling, added SQLite transaction safeguards in injection flow, and fixed branding inconsistencies.
- **Build hygiene**: Cleaned Windows-specific warnings and removed/quieted stale dead-code warnings.

### Removed
- **Deprecated Copilot injection entrypoint**: Removed unused legacy wrapper in favor of the unified instance-based switching pipeline.

---
## [0.6.0] - 2026-02-08

### Added
- **GitHub Copilot account management**: OAuth/Token/JSON import, quota status, plan badges, tags, batch actions, and account overview UI.
- **GitHub Copilot multi-instance**: Manage VS Code Copilot instances with isolated profiles, settings, and lifecycle actions.

### Changed
- **Dashboard & navigation**: Added GitHub Copilot entry and overview panel alongside Antigravity/Codex.
- **App-path behavior**: Rolled back the recent app-path re-detect changes to restore the previous detection flow.

### Fixed
- **Windows build warnings**: Tightened platform-specific process helpers and avoided moved environment values.

---
## [0.5.4] - 2026-02-07

### Added
- **Codex OAuth login session API**: Added command set `codex_oauth_login_start` / `codex_oauth_login_completed` / `codex_oauth_login_cancel` with `loginId + authUrl` response model.
- **OAuth timeout event contract**: Added backend timeout event payload (`loginId`, `callbackUrl`, `timeoutSeconds`) for frontend-driven retry UX.

### Changed
- **Codex OAuth flow alignment**: Switched from code-push completion to login-session completion (backend stores callback code by session, frontend completes by `loginId`).
- **UI authorization flow**: OAuth link is prepared and shown in modal first; browser open remains explicit user action.
- **Timeout retry UX**: On timeout, the main OAuth CTA switches to `Refresh authorization link`; after refresh succeeds, it switches back to `Open in Browser`.
- **Timeout behavior**: Timeout no longer triggers automatic authorization re-creation loops; retry is user-triggered.
- **OAuth observability**: Refined OAuth logs to concise operational checkpoints (session creation/start/timeout/cancel/complete), removing verbose full-payload noise.

### Removed
- **Legacy Codex OAuth commands**: Removed `prepare_codex_oauth_url`, `complete_codex_oauth`, `cancel_codex_oauth` and related frontend/service fallback paths.

### Fixed
- **Duplicate callback completion risk**: Hardened frontend callback handling with session and in-flight guards to reduce duplicate-complete races.
- **OAuth timeout UI duplication**: Resolved repeated timeout error presentation in modal by consolidating timeout-state rendering.

---
## [0.5.3] - 2026-02-06

### Added
- **Blank instance initialization mode**: Added a new initialization option when creating instances (`Copy source instance` / `Blank instance`) so users can create an empty directory without copying profile data.
- **Uninitialized-instance guide modal**: Clicking account binding on an uninitialized blank instance now opens a guide modal with a **Start now** action.
- **Instance sorting controls**: Added sort field selection (`Creation time` / `Launch time`) and ascending/descending toggle in the multi-instance toolbar.
- **In-app delete confirmation modal**: Instance deletion now uses an internal modal (with top-right close action) instead of relying on the system dialog.

### Changed
- **Instance status model**: Added `initialized` to Antigravity/Codex instance view payloads and wired it through frontend state.
- **Binding safety checks**: Binding is now blocked for uninitialized instances (disabled UI + backend validation with explicit error).
- **Instance list layout**: Status is shown in a dedicated column next to instance name; actions column is now sticky/opaque so it stays visible on narrow windows without content bleed-through.
- **Dropdown rendering split**: Inline list account dropdown renders via portal (outside container), while modal dropdown keeps in-container rendering to avoid clipping and style conflicts.
- **PID visibility rule**: PID is hidden when an instance is not running.
- **Post-start delayed refresh**: Added delayed refresh (~2s) after start to reduce stale `pending initialization` state after first boot.
- **i18n alignment**: Added and synchronized new instance-flow keys across all 17 locale files.

### Fixed
- **Delete-confirm freeze**: Fixed a scenario where delete confirmation actions could become unresponsive.

---
## [0.5.2] - 2026-02-06

### Changed
- **Account switch binding sync**: When switching Antigravity account, default instance binding now updates automatically to the selected account.
- **Codex account switch binding sync**: When switching Codex account, default Codex instance binding now updates automatically to the selected account.
- **Instance account dropdown interaction**: Inline account dropdown now uses unified open-state control so only one instance dropdown is open at a time.
- **Instances page UI polish**: Refined list/table layout, inline account selector readability, and dark mode/responsive presentation.

## [0.5.1] - 2026-02-05

### Added
- **Wakeup scheduler backend sync**: Added scheduler sync command and backend-side history load/clear APIs.
- **Download directory helper**: Exposed a system API to resolve the downloads directory.
- **App path management**: Added Codex app path to general settings and introduced app-path detect/set commands.

### Changed
- **Wakeup history storage**: Moved history persistence to backend storage with higher retention (up to 100 items).
- **macOS launch strategy**: Prefer direct executable launch (PID available), fallback to `open -a` for `.app` paths.
- **App path reset**: Reset now auto-detects and fills the path instead of clearing it.
- **Account switching**: Update default instance PID after launch; emit app-path-missing events when needed.
- **Documentation**: Added multi-instance sections and image placeholders for Antigravity/Codex.
- **i18n**: Added new app-path related keys and ensured locale consistency.

### Fixed
- **macOS app selection**: Improved `.app` selection/launch flow to reduce permission errors.

## [0.5.0] - 2026-02-04

### Added
- **Antigravity Latest Version Compatibility**: Enhanced account switching support for Antigravity 1.16.5+.
  - Support for new unified state sync format (`antigravityUnifiedStateSync.oauthToken`).
  - Backward compatible with legacy format for older versions.
- **Antigravity Multi-Instance Support**: Run multiple Antigravity IDE instances simultaneously.
  - Each instance runs with an isolated user profile and data directory.
  - Support for different accounts logged in to different instances concurrently.
  - Create, launch, restart, and delete instances with a dedicated management interface.
  - Auto-detect running instances and display their status in real-time.
- **Codex Desktop Multi-Instance Support**: Run multiple Codex desktop instances simultaneously on macOS.
  - Each instance runs with an isolated user profile and app data directory.
  - Support for different accounts logged in to different instances concurrently.
  - Create, launch, restart, and delete instances with a dedicated management interface.
  - Auto-detect running instances and display their status in real-time.
  - Smart restart strategy: choose between "Always Restart", "Never Restart", or "Ask Me" when switching accounts.

### Changed
- **Instance Management UI**: New dedicated instance management page with modern list-based interface.
- **Navigation**: Added "Instances" menu item to sidebar for quick access to instance management.

---
## [0.4.10] - 2026-01-31

### Changed
- **Single account quota refresh**: Single card refresh now always fetches from the real-time API, bypassing the 60-second cache.
- **Cache directory isolation**: Desktop quota cache moved to `quota_api_v1_desktop` to prevent sharing/overwriting with the extension.

## [0.4.9] - 2026-01-31

### Added
- **Quota error details**: Store the last quota error per account and show it in a dedicated error details modal (with link rendering).
- **Forbidden status UI**: Show 403 forbidden status with a lock badge and an in-place quota banner.

### Changed
- **Quota fetch results**: Return structured error info (code/message) and persist it into account state.
- **Account status hints**: Combine disabled/warning/forbidden hints in tooltips.
- **Account actions UI**: Tightened action button spacing and size for account cards.

### Fixed
- **i18n**: Filled missing translations for account error actions and error detail fields.

## [0.4.8] - 2026-01-30

### Added
- **OpenCode sync toggle**: Add a switch in Codex account management to control OpenCode sync/restart.

### Changed
- **OpenCode auth sync**: Sync OpenCode auth.json on account switch with full OAuth fields and platform-aware path.
- **OpenCode restart**: Start OpenCode when not running; restart when running.
- **AccountId alignment**: Align account_id extraction with the official extension (access_token only).
- **UI copy**: Settings OpenCode path hint now generic without a hardcoded default path.

### Fixed
- **i18n**: Filled missing translations and ensured locale keys are consistent across languages.

## [0.4.7] - 2026-01-30

### Added
- **Authorized API cache**: Cache raw authorized API responses in `cache/quota_api_v1`.
- **Cache source marker**: Store `customSource` in API cache records to identify the writer.
- **Cache hit logging**: Log API cache hits/expiry during quota refresh.

### Changed
- **Legacy cache reader**: Reads the new API cache payload to preserve fast startup behavior.

## [0.4.6] - 2026-01-29

### Added
- **Update Notification**: Update dialog now displays release notes with localized content (English/Chinese).

### Fixed
- **i18n**: Fixed missing translations in Codex add account modal (OAuth, Token, Import tabs).
- **Accessibility**: Improved FREE tier badge contrast for better readability in light mode.
- **i18n**: Fixed hardcoded Chinese strings in tag deletion confirmation dialog.

---
## [0.4.3] - 2026-01-29

### Added
- **Codex Tag Management**: Added global tag deletion for Codex accounts.
- **Account Filtering & Tagging**:
  - Support for managing account tags (add/remove).
  - Support for filtering accounts by tags.
- **Compact View**:
  - Added compact view mode for account list.
  - Added status icons for disabled or warning states in compact view.
  - Support customizable model grouping in compact view.

### Changed
- **Smart Recommendations**: Improved dashboard recommendation logic to exclude disabled, forbidden, or empty accounts.
- **UI Improvements**:
  - Refined compact view interactions.
  - Removed redundant tag rendering in list views.
  
## [0.4.2] - 2026-01-29

### Added
- **Update Modal**: Unified update check into a modal dialog, including the entry in Settings → About.
- **Refresh Frequency**: Added Codex auto refresh interval settings (default 10 minutes).
- **Account Warnings**: Show refresh warnings in the account list, including invalid-credential hints.

### Changed
- **Update UX**: Update prompt now uses a non-transparent modal consistent with existing dialogs.

## [0.4.1] - 2026-01-29

### Added
- **Close Confirmation**: New close dialog with minimize/quit actions and a “remember choice” option.
- **Close Behavior Setting**: Configure the default close action in Settings → General.
- **Tray Menu**: System tray menu with navigation shortcuts and quota refresh actions.
- **Sorting Enhancements**: Sort by reset time for Antigravity group quotas and Codex weekly/hourly quotas.

### Changed
- **i18n**: Updated translations for close dialog, close behavior, and reset-time sorting across all 17 languages.
- **UI Polish**: Refined styling to support the new close dialog and related layout updates.

## [0.4.0] - 2026-01-28

### Added
- **Visual Dashboard**: Brand new dashboard providing a one-stop overview of both Antigravity and Codex accounts status.
- **Codex Support**: Full support for Codex account management.
  - View Hourly (5H) and Weekly quotas.
  - Automatic Plan recognition (Basic, Plus, Team, Enterprise).
  - Independent account list and card view.
- **Rebranding**: Project officially renamed to **Cockpit Tools**.

### Changed
- **UI Overhaul**: Redesigned dashboard cards for extreme compactness and symmetry.
- **Typography**: switched default font to **Inter** for better readability.
- **Documentation**: Comprehensive update to README with fresh screenshots and structured feature overview.
- **i18n**: Updated translations for all 17 languages to cover new Dashboard and Codex features.

## [0.3.3] - 2026-01-24

### Added
- **Account Management**: Added sorting by creation time. Accounts are now sorted by creation time (descending) by default.
- **Database**: Added `created_at` field to the `accounts` table for precise account tracking.
- **i18n**: Added "Creation Time" related translations for all 17 supported languages.

## [0.3.2] - 2026-01-23

### Added
- **Engineering**: Added automatic version synchronization script. `package.json` version now automatically syncs to `tauri.conf.json` and `Cargo.toml`.
- **Engineering**: Added git pre-commit hook to strictly enforce Changelog updates when version changes.

## [0.3.1] - 2026-01-23

### Changed
- **Maintenance**: Routine version update and dependency maintenance.

## [0.3.0] - 2026-01-22

### Added
- **Model Grouping Management**: New grouping modal to customize model group display names.
  - Four fixed groups: Claude 4.5, G3-Pro, G3-Flash, G3-Image.
  - Custom group names are applied to account cards and sorting dropdowns.
  - Group settings are persisted locally and auto-initialized on first launch.
- **Account Sorting**: Added sorting options for account list.
  - Default sorting by overall quota.
  - Sort by specific group quota (e.g., by Claude 4.5 quota).
  - Secondary sorting by overall quota when group quotas are equal.
- **i18n**: Added sorting and group management translations for all 17 supported languages.

### Changed
- Model names on account cards now dynamically reflect custom group names.
- Removed "Other" group display to simplify the grouping model.
- Decoupled grouping configuration between desktop app and VS Code extension.

---

## [0.2.0] - 2026-01-21

### Added
- **Update Checker**: Implemented automatic update checking via GitHub Releases API.
  - On startup, the app checks for new versions (once every 24 hours by default).
  - A beautiful glassmorphism notification card appears in the top-right corner when an update is available.
  - Manual "Check for Updates" button added to **Settings → About** page with real-time status feedback.
  - Clicking the notification opens the GitHub release page for download.
- **i18n**: Added update notification translations for all 17 supported languages.

---

## [0.1.0] - 2025-01-21

### Added
- **Account Management**: Complete account management with OAuth authorization support.
  - Add accounts via Google OAuth authorization flow.
  - Import accounts from Antigravity Tools (`~/.antigravity_tools/`), local Antigravity client, or VS Code extension.
  - Export accounts to JSON for backup and migration.
  - Delete single or multiple accounts with confirmation.
  - Drag-and-drop reordering of account list.
- **Quota Monitoring**: Real-time monitoring of model quotas for all accounts.
  - Card view and list view display modes.
  - Filter accounts by subscription tier (PRO/ULTRA/FREE).
  - Auto-refresh with configurable intervals (2/5/10/15 minutes or disabled).
  - Quick switch between accounts with one click.
- **Device Fingerprints**: Comprehensive device fingerprint management.
  - Generate new fingerprints with customizable names.
  - Capture current device fingerprint.
  - Bind fingerprints to accounts for device simulation.
  - Import fingerprints from Antigravity Tools or JSON files.
  - Preview fingerprint profile details.
- **Wakeup Tasks**: Automated account wakeup scheduling system.
  - Create multiple wakeup tasks with independent controls.
  - Supports scheduled, Crontab, and quota-reset trigger modes.
  - Multi-model and multi-account selection.
  - Custom wakeup prompts and max token limits.
  - Trigger history with detailed logs.
  - Global wakeup toggle for quick enable/disable.
- **Antigravity Cockpit Integration**: Deep integration with the VS Code extension.
  - WebSocket server for bidirectional communication.
  - Remote account switching from the extension.
  - Account import/export synchronization.
- **Settings**: Comprehensive application settings.
  - Language selection (17 languages supported).
  - Theme switching (Light/Dark/System).
  - WebSocket service configuration with custom port support.
  - Data and fingerprint directory shortcuts.
- **i18n**: Full internationalization support for 17 languages.
  - 🇨🇳 简体中文, 🇹🇼 繁體中文, 🇺🇸 English
  - 🇯🇵 日本語, 🇰🇷 한국어, 🇻🇳 Tiếng Việt
  - 🇩🇪 Deutsch, 🇫🇷 Français, 🇪🇸 Español, 🇮🇹 Italiano, 🇵🇹 Português
  - 🇷🇺 Русский, 🇹🇷 Türkçe, 🇵🇱 Polski, 🇨🇿 Čeština, 🇸🇦 العربية
- **UI/UX**: Modern, polished user interface.
  - Glassmorphism design with smooth animations.
  - Responsive sidebar navigation.
  - Dark mode support with seamless theme transitions.
  - Native macOS window controls and drag region.

### Technical
- Built with Tauri 2.0 + React + TypeScript.
- SQLite database for local data persistence.
- Secure credential storage using system keychain.
- Cross-platform support (macOS primary, Windows/Linux planned).
