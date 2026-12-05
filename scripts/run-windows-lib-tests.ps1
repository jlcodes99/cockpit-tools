# Runs Rust lib tests on Windows hosts.
#
# Why this script exists: the test harness executable links the Tauri
# runtime, whose comctl32 v6 imports (e.g. TaskDialogIndirect) only resolve
# when the binary carries a Common-Controls v6 manifest. Plain `cargo test`
# produces manifest-less test executables that abort at load time with
# STATUS_ENTRYPOINT_NOT_FOUND (exit 0xc0000139). This script embeds the
# manifest into the freshly linked test binary, then executes it.
#
# Usage (from repo root):  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/run-windows-lib-tests.ps1 [test filter...]
# Example:                 powershell ... -File scripts/run-windows-lib-tests.ps1 codebuddy_terminal_follow

$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath (Join-Path $PSScriptRoot '..\src-tauri')

$manifestContent = @'
<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>
'@

# Build (or reuse) the lib test binary without running it.
cargo test --locked --package cockpit-tools --lib --no-run
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$testExe = Get-ChildItem '..\target\debug\deps\antigravity_cockpit_tools_lib-*.exe' |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $testExe) { Write-Error 'lib test executable not found' }

$mt = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\*\x64\mt.exe' |
    Sort-Object FullName -Descending | Select-Object -First 1
if ($mt) {
    $manifestPath = Join-Path $env:TEMP 'cockpit-test-comctl6.manifest'
    Set-Content -LiteralPath $manifestPath -Value $manifestContent -Encoding UTF8
    & $mt.FullName -nologo -manifest $manifestPath -outputresource:"$($testExe.FullName);#1"
    if ($LASTEXITCODE -ne 0) { Write-Error 'mt.exe manifest embedding failed' }
    Write-Host "Embedded Common-Controls v6 manifest into $($testExe.Name)"
} else {
    Write-Warning 'mt.exe (Windows SDK) not found; trying external manifest next to the test binary'
    Set-Content -LiteralPath "$($testExe.FullName).manifest" -Value $manifestContent -Encoding UTF8
}

# Invoke the harness directly with any positional test filters (cargo would
# re-link and discard the embedded manifest; the binary is already built).
& $testExe.FullName @args --test-threads=1
exit $LASTEXITCODE
