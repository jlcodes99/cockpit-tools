# CodeBuddy terminal account following

## Scope and use

In the CodeBuddy or CodeBuddy CN launch dialog, choose CLI mode and enable **Terminal account following**. This is opt-in: opening the dialog only reads status. Enabling installs a managed function into the current user's all-hosts profiles for Windows PowerShell and PowerShell. Open a new PowerShell session after enabling it.

- `codebuddy` without arguments follows the account most recently selected explicitly in Cockpit, across the international and China regions.
- Calls with arguments, such as `codebuddy --version` or `codebuddy login`, continue to use the original CLI.
- Missing or malformed pointer files fall back to the original CLI.
- Existing CLI sessions retain the account they started with; only new invocations follow subsequent selections.
- Disable terminal following in the same dialog to remove the managed profile block. CMD integration is not included. Runtime verification is Windows-only; macOS and Linux behavior has not been validated.

## Implementation and safety

Cockpit publishes `codebuddy_terminal_current.json` under its selected data root. The pointer contains the region, an opaque account reference, data directory, executable path, language, and schema version. It contains no access tokens or contact information. The managed PowerShell function builds an encoded launch request; Cockpit resolves the credential through its existing launch path.

Only successful explicit account switches publish a new selection. Read-only page and tray queries never rewrite it. Removing an account clears the pointer only when both its region and account reference match. Installing the hook preserves a valid pointer. With no valid pointer, installation restores a selection only when exactly one region has a recorded current account; ambiguous two-region state waits for an explicit switch.

The hook uses `Start-Process -NoNewWindow -Wait -PassThru` because a GUI-subsystem executable invoked directly from PowerShell can return before its interactive child finishes. The hook waits and propagates the child exit code through `$LASTEXITCODE`.

Profile changes are confined to the `cockpit-codebuddy-follow` marker block. UTF-8 and BOM-marked UTF-16LE/BE profiles retain their encoding. Read/decode errors and unterminated blocks fail closed instead of overwriting unknown content. Writes use the existing atomic-write helper.

The pointer records the executable that published the last selection, and the hook follows it only while that path still exists; otherwise bare invocations fall back to the original CLI. After moving the application or switching from a debug build to an installed build, an explicit account switch in the desired build republishes the path. Reinstalling the hook block is not needed while the data root is unchanged.

## Regression checks

Run from the repository root on Windows with the Rust toolchain and Windows SDK installed:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/run-windows-lib-tests.ps1 codebuddy_terminal_follow
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test-terminal-follow.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test-gui-wait.ps1
npm test
npm run release:preflight
```

The Rust test runner embeds the Common-Controls v6 manifest needed by the desktop library harness on affected Windows hosts. The end-to-end scripts use temporary fixture profiles, fake account references, and stub executables: they do not install a hook into the real profile or inspect real account state. The GUI fixture checks synchronous waiting, success and nonzero exit propagation, request delivery, and surrounding profile text preservation.

For a local, unsigned NSIS test package, use the normal Tauri build entry point with an explicit local configuration override disabling updater artifacts. Do not use upstream signing secrets or publish a local test package as an official release.
