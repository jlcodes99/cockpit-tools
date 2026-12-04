# Maintainer reproduction notes

These instructions generalize the reviewed local Windows runner and its actual compiler/test arguments. They are **maintainer instructions, not a newly executed validation result**. See the validation summary for the historical results: the original complete-library binary ran 128 selected tests with 127 passes and one fixture-budget failure; the corrected final affected selection passed 16 tests. The final 16-test run used a separate source copy with unrelated test entries disabled. The instructions below instead compile the **complete proposed repository**, without those diagnostic markers.

## Prerequisites and isolation

Use a dedicated checkout and a new, explicitly chosen reproduction directory. Do not use an installed Cockpit directory, a real Cockpit/Codex profile, or a checkout containing a running debug application. Keep the reproduction directory outside the source tree whose hashes are being checked. Do not add `cfg(any())` diagnostic markers to the proposed source.

The reviewed setup used Windows x64, PowerShell 7, the stable Rust MSVC toolchain, an x64 MSVC linker and Windows SDK, Node/npm, the repository's locked dependencies and its local Tauri CLI. The recorded application build used Node 24.22.0, MSVC 14.44.35207, Windows SDK 10.0.26100.0 and Tauri CLI 2.12.6. These identify that build; this document does not claim a new compatibility test with other tool versions. WebView2 is required for the subsequent real-window smoke check.

Prepare dedicated, credential-free Cargo/npm caches and the checkout's `node_modules` from its lockfiles before using the offline commands below. An empty cache cannot satisfy `--offline`. Do not copy Cargo credentials, npm authentication, provider tokens, application settings or personal profiles into the reproduction directory. Inspect any applicable Cargo configuration rather than allowing an unexpected ancestor configuration to change the build.

For **each child invocation**, create a fresh run directory containing `profile`, `profile/AppData/Roaming`, `profile/AppData/Local`, `temp`, `codex-home` and `data`. The fixture's temporary account directory alone is insufficient: shared model/settings initialization also needs process-level profile isolation.

Start the compiler, test executable and Tauri build as independent child processes using `System.Diagnostics.ProcessStartInfo`:

1. Set an explicit executable and checkout working directory, `UseShellExecute=false`, `CreateNoWindow=true`, and redirect stdout/stderr.
2. Call `Environment.Clear()` before adding the allowlisted environment below. Do not pass the parent's environment wholesale or change the parent process's environment.
3. Add every argument separately through `ArgumentList`. Capture stdout and stderr concurrently, wait for the child, and record the exit code. This avoids shell quoting and pipe deadlocks.
4. Record the exact source commit, source-file hashes and binary SHA256 before execution; verify source and binary identity again afterwards. Do not edit the source or share a writable Cargo target with another active build.

The following table lists the reviewed environment contract. All paths are values chosen or resolved on the maintainer's machine, not paths from the original user's computer.

| Child environment key | Value |
| --- | --- |
| `SystemRoot`, `WINDIR` | Windows directory resolved from the OS |
| `ComSpec`, `SystemDrive` | System command interpreter and Windows drive |
| `USERPROFILE` | Fresh run's `profile` directory |
| `APPDATA`, `LOCALAPPDATA` | Fresh run's respective `profile/AppData` directories |
| `TEMP`, `TMP`, `TMPDIR` | Fresh run's `temp` directory |
| `CODEX_HOME` | Fresh run's `codex-home` directory |
| `COCKPIT_TOOLS_TEST_DATA_DIR`, `COCKPIT_TEST_DATA_DIR`, `COCKPIT_TOOLS_DATA_DIR` | Fresh run's `data` directory; the reviewed runner set all three, without assuming every key is consumed |
| `NO_PROXY` | `*` |
| Test execution `PATH` | Windows system directories only; do not inherit proxy or provider credentials |
| Build `CARGO_HOME` | Dedicated prepared credential-free Cargo cache |
| Build `CARGO_TARGET_DIR` | Dedicated output directory, used by one build at a time |
| Build `CARGO_NET_OFFLINE`, `CARGO_TERM_COLOR`, `CARGO_BUILD_JOBS` | `true`, `never`, `1` |
| Build `RUSTC`, `RUSTDOC` | Explicit executables from the selected Rust toolchain |
| Build `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER` | Explicit x64 MSVC `link.exe` |
| Build `INCLUDE`, `LIB` | Selected MSVC and Windows SDK include/library directories |
| Build `VSCMD_ARG_HOST_ARCH`, `VSCMD_ARG_TGT_ARCH` | `x64`, `x64` |
| Build `VCToolsInstallDir`, `WindowsSdkDir`, `WindowsSDKVersion` | Matching selected toolchain directories/version |
| Build `PATH` | Only the selected Rust/MSVC/SDK tools and Windows system directories; include Node/npm and Windows PowerShell for the Tauri build |

The test runtime does not need to invoke Cargo or the linker. The reviewed runner retained its explicit build-tool variables but reduced runtime `PATH` to Windows directories. No inherited HTTP/SOCKS proxy, API key or authentication variable was passed. The HTTP fixtures direct transport to loopback and set `no_proxy` on their clients. This is environment isolation, **not an OS sandbox or a network-denial guarantee**.

## Compile the complete application library

In the dedicated checkout, run the selected toolchain's Cargo executable as the isolated build child with these arguments:

```text
test --locked --offline --release -p cockpit-tools --lib --no-run --jobs 1
--config profile.release.package.cockpit-tools.codegen-units=256
--config profile.release.package.cockpit-tools.opt-level=0
--message-format=json
```

This is one argument list, split across lines for readability. `--no-run` compiles the complete library's registered tests; it does not execute all tests. The package-level options reproduce the memory tradeoff used locally. They do not modify dependency release defaults or establish performance equivalence to the normal optimized application build.

Require exit code zero and unchanged source. In Cargo's JSON stdout, select the `compiler-artifact` with target name `antigravity_cockpit_tools_lib`, `profile.test=true` and a non-null `executable`; require exactly one matching artifact. Resolve and hash that exact executable, rather than guessing a stale filename in `target/release/deps`.

For each test invocation below, copy that verified executable to the new run directory as `isolated-tests.exe`, and verify its hash after copying. The reviewed Windows runner placed this Common Controls sidecar next to it as `isolated-tests.exe.manifest`:

```xml
<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="amd64" name="Cockpit.IsolatedTests" type="win32"/>
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="amd64" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
</assembly>
```

## Run the affected tests

Run the copied binary in **four separate, fresh-profile child processes**. Give each child the isolation contract above. Each argument list is a filter followed by `--nocapture --test-threads=1`:

```text
modules::codex_local_access::native_owner_quota_tests:: --nocapture --test-threads=1

modules::codex_local_access::native_pool_exhaustion_has_terminal_quota_type_and_known_reset_time --nocapture --test-threads=1

modules::codex_local_access::native_cooldown_hints_only_schedule_waits_within_the_retry_budget --nocapture --test-threads=1

modules::codex_native_api::websocket::retry_tests::quota_gate_tests::websocket_candidate_with_no_upstream_send_has_no_failure_or_attempt_budget --nocapture --test-threads=1
```

At the proposed patch these select **13 + 1 + 1 + 1 = 16 unique tests**. Use the executable's `--list` in another isolated child to confirm names if rebasing onto a later tree changes inventory. Reject unexpected selection counts or failures; do not quietly substitute a broader filter. Filtered-out counts will differ from the archived final run because this reproduction compiles the complete library. In particular, the archived `modules::codex_local_access::native_` filter selected only 15 entries in its narrowed copy and should not be used to claim the same scope on a complete tree.

The owner suite contains eleven native-route tests and two real loopback HTTP tests using synthetic accounts. It checks known/unknown reset handling, memory-backoff provenance, quota changes while queued and permit release, preserved rebuild/short-reset/cooling/reserve/static-denial behavior, and real HTTP owner-binding/rebuild serialization. This does not consume real provider quota or prove every production history shape.

The WebSocket test retains its original success, attempt-accounting and failure-hook assertions. Only its fixture budget/terminal-read handling changed: total budget 10 seconds, bounded terminal wait 12 seconds. The original 2-second policy was observed to return `504 upstream_total_timeout` at 2,019 ms on the investigated Windows host; the corrected baseline control passed in 2.12 seconds. This is not a production timeout increase or a cross-machine latency guarantee.

## Build the complete Tauri application

Use the complete checkout and its local Tauri CLI; do not use the test executable as the application or a diagnostic source copy as the release source. The reviewed successful application build launched the selected Node executable with this argument list:

```text
node_modules/@tauri-apps/cli/tauri.js build --no-bundle --no-sign
--config src-tauri/tauri.ci.conf.json
--features tauri/custom-protocol --ci --
--locked --offline --jobs 1
--config profile.release.package.cockpit-tools.codegen-units=256
--config profile.release.package.cockpit-tools.opt-level=0
```

Run that as the same kind of isolated build child. Additionally provide a dedicated `npm_config_cache`, `npm_config_offline=true`, `npm_config_update_notifier=false`, `CI=true`, `ELECTRON_SKIP_BINARY_DOWNLOAD=1`, and explicit empty files for `npm_config_userconfig` and `npm_config_globalconfig`. The checkout's dependencies must already be prepared. This exact invocation builds an unsigned application without a distributable installer; it does not install anything.

The official `beforeBuildCommand` remains `node scripts/prepare-tauri.cjs && npm run build`. Keep it enabled, keep the custom protocol enabled, and confirm `frontendDist: "../dist"` resolves from `src-tauri` to **this checkout's** `dist`. Before starting, ensure no debug application is running from this checkout: the official preparation hook can stop its exact checkout-local stale debug executable. A dedicated build checkout avoids touching a user's running application.

After a successful build, require unchanged product source, `dist/index.html`, nonempty `dist/assets`, the actual release executable and every resource named by `tauri.conf.json`. The archived v1.5.6 artifact contained one EXE plus 24 configured resources; derive the inventory from the checked-out configuration if a later release changes it. Create a path/size/SHA256 manifest of those exact files. Do not recursively copy unrelated runtime files from a previous output directory.

A successful frontend build, executable size or embedded-string match alone does not prove the window renders. Run the repository's `scripts/release/verify-embedded-frontend.ps1` against the **same hashed final EXE**, with a distinct WebView data directory and without production handlers/accounts. Launch PowerShell 7 as a fresh-profile isolated child with these arguments (replace the three angle-bracket values with explicit absolute paths or the actual hash):

```text
-NoProfile -File <checkout>/scripts/release/verify-embedded-frontend.ps1
-Executable <absolute-final-exe-path> -ExpectedSha256 <final-exe-sha256>
-EvidenceRoot <absolute-existing-new-evidence-directory> -TimeoutSeconds 60
```

For this child use only the Windows system fields, fresh `USERPROFILE`/`APPDATA`/`LOCALAPPDATA`/`TEMP`/`TMP`, a `PATH` containing PowerShell and Windows system directories, and OS-resolved `ProgramFiles`, `ProgramFiles(x86)` and `ProgramData`. Do not inherit `WEBVIEW2_*` overrides. The verifier creates a unique child evidence directory and invokes the application's isolated frontend-smoke mode. Require its actual DOM/resource/error and exit evidence before installing; independently confirm the observed WebView data directory belongs to this run and observed owned child processes exit. Then treat normal production startup validation as a separate step. The historical same-EXE WebView result and subsequent local-install result are recorded separately in the accompanying evidence; this document does not claim these instructions were executed again.

Do not change optimization flags merely to make a failed test disappear. The local opt-level 0 application was a disclosed build-memory compromise after guarded opt-level 1 attempts stopped; application performance was not benchmarked. Maintainers may use their normal release profile and CI, but its results must be reported as a separate build/test run with its own source and artifact identity.
