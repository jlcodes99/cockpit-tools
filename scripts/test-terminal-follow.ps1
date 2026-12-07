# End-to-end regression for the Cockpit CodeBuddy terminal-follow PowerShell hook.
# Runs entirely on fixtures: fake account ids, a stub "Cockpit" executable and a
# stub "codebuddy" CLI. No real credentials or accounts are read or printed.
#
# Red/green matrix:
#   1. pointer present + no args  -> hook launches the Cockpit entry point with
#      an encoded launch request referencing the pointer's account.
#   2. pointer present + args     -> hook falls back (explicit args keep standard semantics).
#   3. pointer missing + no args  -> hook falls back to the real codebuddy CLI.
#   4. corrupt pointer + no args  -> hook falls back, no crash, no follow.
#
# Usage: powershell -NoProfile -ExecutionPolicy Bypass -File scripts/test-terminal-follow.ps1

$ErrorActionPreference = 'Stop'
$repo = Resolve-Path (Join-Path $PSScriptRoot '..')
$tmp = Join-Path $env:TEMP ("cockpit-hook-test-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    # 1. Stub executables that record their invocation (real cmd.exe syntax;
    #    the encoded launch request is ~200 chars, safe for %*).
    $stubLog = Join-Path $tmp 'stub-log.tsv'
    $stubBody = @'
@echo off
if "%HOOK_STUB_LOG%"=="" exit /b 1
>> "%HOOK_STUB_LOG%" echo %HOOK_STUB_TAG% %*
exit /b 0
'@
    $cockpitStub = Join-Path $tmp 'cockpit-stub.cmd'
    $cliStub = Join-Path $tmp 'codebuddy.cmd'
    Set-Content -LiteralPath $cockpitStub -Value $stubBody -Encoding ASCII
    Set-Content -LiteralPath $cliStub -Value $stubBody -Encoding ASCII

    # 2. Fixture pointer (references the cockpit stub, fake account).
    $dataDir = Join-Path $tmp 'data'
    $pointer = Join-Path $dataDir 'codebuddy_terminal_current.json'
    New-Item -ItemType Directory -Path $dataDir | Out-Null
    $pointerJson = [ordered]@{
        version = 1
        region = 'international'
        accountId = 'fixture-account-1'
        dataDir = $dataDir
        executable = $cockpitStub
        language = 'en'
    }
    Set-Content -LiteralPath $pointer -Value (ConvertTo-Json -InputObject $pointerJson) -Encoding UTF8

    # 3. Export the exact hook block that the install command writes, with the
    #    pointer path baked in the same way the install command does.
    # NOTE: cargo's stderr must be redirected by cmd /c - PowerShell 5.1's
    # native stderr redirection deadlocks cargo.exe in -File contexts.
    $blockFile = Join-Path $tmp 'hook-block.ps1'
    $env:COCKPIT_HOOK_BLOCK_OUT = $blockFile
    $env:COCKPIT_HOOK_POINTER_IN = $pointer
    $srcTauri = Join-Path $repo 'src-tauri'
    $filter = 'modules::codebuddy_terminal_follow::terminal_follow_tests::hook_fixture_smoke'
    cmd /c "cd /d `"$srcTauri`" && cargo test --quiet --lib `"$filter`" -- --exact 2>nul"
    $cargoExit = $LASTEXITCODE
    Remove-Item Env:COCKPIT_HOOK_BLOCK_OUT
    Remove-Item Env:COCKPIT_HOOK_POINTER_IN -ErrorAction SilentlyContinue
    if ($cargoExit -ne 0 -or -not (Test-Path $blockFile)) {
        Write-Error "hook block export failed (cargo exit $cargoExit) - refusing to invoke codebuddy"
    }

    # 4. Fresh PowerShell child process with the hook loaded.
    function Invoke-Hook([string]$tag, [string[]]$cliArgs) {
        Remove-Item -LiteralPath $stubLog -ErrorAction SilentlyContinue
        # Children inherit these; the stub uses them to record invocations.
        $env:HOOK_STUB_LOG = $stubLog
        $env:HOOK_STUB_TAG = $tag
        $previousPath = $env:PATH
        $env:PATH = "$tmp;$previousPath"
        $exitLine = 'exit ' + '$LASTEXITCODE'
        $command = ". '$blockFile'; codebuddy $cliArgs; $exitLine"
        $childOut = Join-Path $tmp "child-$tag.log"
        $proc = Start-Process -FilePath 'powershell' -ArgumentList @('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-Command',$command) -NoNewWindow -Wait -PassThru -RedirectStandardOutput $childOut -RedirectStandardError "$childOut.err"
        $errText = Get-Content "$childOut.err" -Raw -ErrorAction SilentlyContinue
        if ($errText) { Write-Host "note[$tag] child stderr: $($errText.Substring(0, [Math]::Min(300, $errText.Length)))" }
        $env:PATH = $previousPath
        $env:HOOK_STUB_LOG = $null
        $env:HOOK_STUB_TAG = $null
        if ($proc.ExitCode -ne 0) { Write-Host "note: child exit code $($proc.ExitCode) for tag $tag" }
        return (Get-Content -LiteralPath $stubLog -Raw -ErrorAction SilentlyContinue)
    }

    Write-Host 'phase2: running hook cases'
    $failures = @()

    # Case 1: follow the pointer.
    Write-Host 'case1: pointer present, bare invocation'
    $log1 = Invoke-Hook -tag 'follow' -cliArgs ''
    if (-not $log1) {
        $failures += 'case1: no stub invocation recorded'
    } elseif ($log1 -notmatch '--cockpit-codebuddy-cli') {
        $failures += "case1: unexpected stub args: $log1"
    }

    # Case 2: pointer present but explicit args -> must NOT follow.
    Write-Host 'case2: explicit args passthrough'
    $log2 = Invoke-Hook -tag 'args-passthrough' -cliArgs 'login'
    if (-not $log2) { $failures += 'case2: no stub invocation recorded' }
    elseif ($log2 -match '--cockpit-codebuddy-cli') {
        $failures += "case2: explicit args wrongly followed the account: $log2"
    }

    # Case 3: pointer missing -> bare invocation falls back to the real CLI.
    Write-Host 'case3: pointer missing, bare invocation'
    Rename-Item -LiteralPath $pointer -NewName 'pointer.hidden' -ErrorAction Stop
    $log3 = Invoke-Hook -tag 'no-pointer' -cliArgs ''
    Rename-Item -LiteralPath (Join-Path $dataDir 'pointer.hidden') -NewName 'codebuddy_terminal_current.json' -ErrorAction Stop
    if (-not $log3) { $failures += 'case3: no stub invocation recorded' }
    elseif ($log3 -match '--cockpit-codebuddy-cli') {
        $failures += "case3: missing pointer did not fall back: $log3"
    }

    # Case 4: corrupt pointer -> fallback must still work (no crash, no follow).
    Write-Host 'case4: corrupt pointer, bare invocation'
    Set-Content -LiteralPath $pointer -Value '{ this is not json' -Encoding UTF8
    $log4 = Invoke-Hook -tag 'corrupt-pointer' -cliArgs ''
    if (-not $log4) { $failures += 'case4: no stub invocation recorded' }
    elseif ($log4 -match '--cockpit-codebuddy-cli') {
        $failures += "case4: corrupt pointer did not fall back: $log4"
    }

    if ($failures.Count -gt 0) {
        $failures | ForEach-Object { Write-Host "RED: $_" }
        exit 1
    }
    Write-Host 'GREEN: all terminal-follow hook cases passed'
    exit 0
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
