# CodeBuddy terminal account following

## Scope and use

In the CodeBuddy or CodeBuddy CN launch dialog, choose CLI mode and enable **Terminal account following**. This is opt-in: opening the dialog only reads status. Enabling installs a managed function into the current user's shell profiles (`WindowsPowerShell/profile.ps1` and `PowerShell/profile.ps1` on Windows; `~/.zshrc` and existing `~/.bashrc` / `~/.bash_profile` on macOS; `~/.bashrc` and existing `~/.zshrc` on Linux). Open a new terminal session after enabling it.

- `codebuddy` without arguments follows the account most recently selected explicitly in Cockpit, across the international and China regions.
- Calls with arguments, such as `codebuddy --version` or `codebuddy login`, continue to use the original CLI entry point. That CLI reads the same default account written by the switch, so it resolves the same identity and region; the managed function is not involved.
- Missing or malformed pointer files fall back to the original CLI.
- Existing CLI sessions retain the account they started with; only new invocations follow subsequent selections.
- Disable terminal following in the same dialog to remove the managed profile block. Windows `cmd.exe` integration is not included.

## Native launch consistency

An explicit account switch also writes the selected account into the native CLI's global auth file, `<CodeBuddyExtension>/Data/Public/auth/Tencent-Cloud.coding-copilot.info`. The official CLI fixes that path; it is independent of `CODEBUDDY_CONFIG_DIR`. The CLI resolves its region by matching `auth.domain` against the domains in its bundled product configuration, so this file is what bare `codebuddy`, `codebuddy <arguments>`, the native binary directly, and ACP hosts that launch `codebuddy --acp` (for example Orca) read at startup.

The switch writes the account's explicit domain when it has one. Otherwise it writes a region-correct fallback: `www.codebuddy.ai` for international and `www.codebuddy.cn` for China. The write merges into the existing payload, preserves CLI-private fields, and refuses to overwrite an existing payload it cannot parse; in that case the switch still completes and returns a warning instead of destroying unknown login data.

Selection publication and global auth writes share a process-local mutex. The token keeper checks both the latest attempted selection in this process and the terminal-follow pointer under that same mutex before writing. An old account's refresh therefore cannot overwrite a newer selection between its eligibility check and write. If pointer publication fails, auth synchronization returns a warning without writing auth, and the remembered selection blocks refreshes authorized by the stale pointer until the next explicit selection or application restart. The PowerShell hook remains necessary only for bare, no-argument PowerShell calls: it passes the credential explicitly and isolates the CLI profile per invocation. Other entry points do not need the hook.

Explicit configuration keeps higher priority than the auth file. Token precedence is `CODEBUDDY_AUTH_TOKEN`, then `apiKeyHelper`, then `CODEBUDDY_API_KEY`. `CODEBUDDY_CONFIG_DIR` only relocates configuration and data storage. `CODEBUDDY_INTERNET_ENVIRONMENT` (`internal` for China, `ioa` for enterprise) overrides auth-domain inference; if it is set machine-wide, native launches keep that explicit region instead of following the switch. Cockpit's own launch path sets the token, config directory, and region per process, so it is not affected by the global file. Cockpit's CLI launch dialog also keeps a per-account `CODEBUDDY_CONFIG_DIR`, so conversations and settings remain separate per account while the global file supplies the default identity everywhere else.

A switch affects new processes only. Running CLI or ACP sessions cached their identity when they started and are not hot-switched; restart them to pick up a new selection. Cockpit does not terminate existing sessions.

## Implementation and safety

Cockpit publishes `codebuddy_terminal_current.json` under its selected data root. The pointer contains the region, an opaque account reference, data directory, executable path, language, and schema version. It contains no access tokens or contact information. The managed PowerShell function builds an encoded launch request; Cockpit resolves the credential through its existing launch path.

An explicit switch publishes its selection and synchronizes native CLI auth after Cockpit persists the authoritative current account selection (so an aborted switch never leaves the CLI pointing at an uncommitted account). Read-only page and tray queries never rewrite it. Removing an account clears the pointer only when both its region and account reference match. Installing the hook preserves a valid pointer. With no valid pointer, installation restores a selection only when exactly one region has a recorded current account; ambiguous two-region state waits for an explicit switch.

The hook uses `Start-Process -NoNewWindow -Wait -PassThru` because a GUI-subsystem executable invoked directly from PowerShell can return before its interactive child finishes. The hook waits and propagates the child exit code through `$LASTEXITCODE`.

Profile changes are confined to the `cockpit-codebuddy-follow` marker block. UTF-8 and BOM-marked UTF-16LE/BE profiles retain their encoding. Read/decode errors and unterminated blocks fail closed instead of overwriting unknown content. Writes use the existing atomic-write helper.

The pointer records the executable that published the last selection, and the hook follows it only while that path still exists; otherwise bare invocations fall back to the original CLI. After moving the application or switching from a debug build to an installed build, an explicit account switch in the desired build republishes the path. Reinstalling the hook block is not needed while the data root is unchanged.

## Regression checks

Run from the repository root on Windows with the Rust toolchain and Windows SDK installed:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/run-windows-lib-tests.ps1 codebuddy_terminal_follow
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test-terminal-follow.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test-gui-wait.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test-native-cli-region.ps1
npm test
npm run release:preflight
```

The Rust test runner embeds the Common-Controls v6 manifest needed by the desktop library harness on affected Windows hosts. The end-to-end scripts use temporary fixture profiles, fake account references, and stub executables: they do not install a hook into the real profile or inspect real account state. The GUI fixture checks synchronous waiting, success and nonzero exit propagation, request delivery, and surrounding profile text preservation. The native-region script redirects the home and config directories, writes synthetic auth files for `www.codebuddy.ai` and `www.codebuddy.cn`, and asserts the CLI's own startup log resolves `external` and `internal` respectively; it also asserts that an explicit `CODEBUDDY_INTERNET_ENVIRONMENT` overrides the auth domain. It reads no real credentials and performs no model request.

For a local, unsigned NSIS test package, use the normal Tauri build entry point with an explicit local configuration override disabling updater artifacts. Do not use upstream signing secrets or publish a local test package as an official release.
