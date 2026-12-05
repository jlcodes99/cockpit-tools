# Verifies the terminal-follow hook's GUI launch semantics end-to-end with a
# no-credential GUI-subsystem fixture exe (standing in for Cockpit's
# cockpit.exe): exports the ACTUAL generated hook block via the
# hook_fixture_smoke fixture export (once per case, with the case's pointer
# path baked in), installs it in a temp profile, and asserts from a fresh
# PowerShell child that
#   1. the call returns AFTER the GUI child completed (synchronous wait),
#   2. the exit code is obtainable ($LASTEXITCODE set from the GUI session),
#   3. the encoded request is delivered correctly,
#   4. success (exit 0) and non-zero (exit 9) both propagate.
# Never touches real profiles, real accounts, or credentials.
$ErrorActionPreference = 'Stop'
$srcTauri = Join-Path $PSScriptRoot '..\src-tauri'
$tmp = Join-Path $env:TEMP ("cockpit-gui-wait-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    Write-Host 'phase1: compiling GUI-subsystem stub with rustc'
    $exe = Join-Path $tmp 'gui_wait_stub.exe'
    rustc --edition 2021 -C debuginfo=0 -o $exe (Join-Path $PSScriptRoot 'fixtures\gui_wait_stub.rs') 2> ($tmp + '\rustc-err.txt')
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $exe)) {
        Get-Content ($tmp + '\rustc-err.txt') | Select-Object -First 10
        Write-Error 'gui stub compile failed'
    }

    function Make-Pointer($name, $marker) {
        $pointer = Join-Path $tmp "$name.json"
        @{
            version = 1; region = 'international'; accountId = 'fixture-intl-1'
            dataDir = (Join-Path $tmp $marker); executable = $exe; language = 'en'
        } | ConvertTo-Json | Set-Content -Path $pointer -Encoding UTF8
        return $pointer
    }
    $ptrOk = Make-Pointer 'ptr-ok' 'data-ok'
    $ptrFail = Make-Pointer 'ptr-fail' 'data-fail-me'

    function Export-Hook($pointer) {
        $blockFile = Join-Path $tmp ("hook-" + [Guid]::NewGuid().ToString('N') + ".txt")
        $env:COCKPIT_HOOK_BLOCK_OUT = $blockFile
        $env:COCKPIT_HOOK_POINTER_IN = $pointer
        $filter = 'modules::codebuddy_terminal_follow::terminal_follow_tests::hook_fixture_smoke'
        cmd /c "cd /d `"$srcTauri`" && cargo test --quiet --lib `"$filter`" -- --exact 2>nul >nul"
        if ($LASTEXITCODE -ne 0 -or -not (Test-Path $blockFile)) { Write-Error 'hook export failed'; exit 1 }
        Remove-Item Env:COCKPIT_HOOK_BLOCK_OUT
        Remove-Item Env:COCKPIT_HOOK_POINTER_IN
        return Get-Content $blockFile -Raw
    }

    function Invoke-HookCase($block, $log, $outFile) {
        $errFile = Join-Path $tmp ("child-err-" + [Guid]::NewGuid().ToString('N') + ".txt")
        $profilePath = Join-Path $tmp ("profile-" + [Guid]::NewGuid().ToString('N') + ".ps1")
        "# user preamble`r`n$block`n# user postamble`r`n" | Set-Content -Path $profilePath -NoNewline -Encoding UTF8
        $env:COCKPIT_GUI_STUB_LOG = $log
        $sw = [Diagnostics.Stopwatch]::StartNew()
        $p = Start-Process -FilePath 'powershell' `
            -ArgumentList @('-NoProfile','-NonInteractive','-Command',". '$profilePath'; codebuddy; `$code=`$LASTEXITCODE; exit `$code") `
            -NoNewWindow -Wait -PassThru -RedirectStandardOutput $outFile -RedirectStandardError $errFile
        $sw.Stop()
        Remove-Item Env:COCKPIT_GUI_STUB_LOG
        return @{ exit = $p.ExitCode; elapsed = $sw.ElapsedMilliseconds; profile = $profilePath; err = (Get-Content $errFile -Raw -ErrorAction SilentlyContinue) }
    }

    Write-Host 'phase2: success case - sync wait, exit 0, payload delivered'
    $r1 = Invoke-HookCase (Export-Hook $ptrOk) (Join-Path $tmp 'log-ok.txt') (Join-Path $tmp 'out-ok.txt')
    Write-Host ("  child exit={0} elapsed_ms={1}" -f $r1.exit, $r1.elapsed)
    if ($r1.elapsed -lt 1100) { Write-Error "child returned in $($r1.elapsed) ms - GUI exe was NOT awaited synchronously"; exit 1 }
    if ($r1.exit -ne 0) { Write-Error "expected exit 0, got $($r1.exit)"; exit 1 }
    $logged = Get-Content (Join-Path $tmp 'log-ok.txt') -Raw -ErrorAction SilentlyContinue
    if ($logged -notmatch 'failed=False') { Write-Error "payload misdecoded: $logged"; exit 1 }
    if ($logged -notmatch [regex]::Escape('--cockpit-codebuddy-cli')) { Write-Error "request flag not delivered: $logged"; exit 1 }

    Write-Host 'phase3: non-zero case - exit 9 propagates via $LASTEXITCODE'
    $r2 = Invoke-HookCase (Export-Hook $ptrFail) (Join-Path $tmp 'log-fail.txt') (Join-Path $tmp 'out-fail.txt')
    Write-Host ("  child exit={0} elapsed_ms={1}" -f $r2.exit, $r2.elapsed)
    if ($r2.elapsed -lt 1100) { Write-Error "child returned in $($r2.elapsed) ms - GUI exe was NOT awaited synchronously"; exit 1 }
    if ($r2.exit -ne 9) { Write-Error "expected exit 9 (fail-me marker), got $($r2.exit)"; exit 1 }
    $logged2 = Get-Content (Join-Path $tmp 'log-fail.txt') -Raw -ErrorAction SilentlyContinue
    if ($logged2 -notmatch 'failed=True') { Write-Error "fail-me marker not detected: $logged2"; exit 1 }

    # User preamble/postamble must survive untouched (block-only install).
    $final = Get-Content $r2.profile -Raw
    if ($final.StartsWith('# user preamble') -and $final.Contains('# user postamble')) {
        Write-Host '  user preamble/postamble intact'
    } else { Write-Error 'profile content damaged'; exit 1 }

    Write-Host 'GREEN: generated hook synchronously waits for GUI exe, exit codes propagate (0 and 9), payload delivered, profile intact'
    exit 0
} finally {
    Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
