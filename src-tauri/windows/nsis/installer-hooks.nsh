; Clean up historical desktop / start-menu shortcut names during manual installs.
; Tauri skips shortcut creation in /UPDATE mode, so updater runs must preserve
; every existing shortcut. The current product-name shortcut is managed by Tauri.

!define /ifndef ERROR_MORE_DATA 234

Var ShortcutRepairRequired

!macro NSIS_HOOK_PREINSTALL
  !define UniqueID ${__LINE__}

  StrCpy $ShortcutRepairRequired 0

  ; v1.3.15 removed both shortcuts during NSIS updater runs. Repair only that
  ; exact upgrade state so users who intentionally removed one are unaffected.
  ${If} $UpdateMode = 1
    Push $R9
    ReadRegStr $R9 SHCTX "${UNINSTKEY}" "DisplayVersion"
    ${If} $R9 == "1.3.15"
      ${IfNot} ${FileExists} "$DESKTOP\${PRODUCTNAME}.lnk"
        ${IfNot} ${FileExists} "$SMPROGRAMS\${PRODUCTNAME}.lnk"
          StrCpy $ShortcutRepairRequired 1
        ${EndIf}
      ${EndIf}
    ${EndIf}
    Pop $R9
  ${EndIf}

  ${If} $UpdateMode != 1
    ; Historical / alternate display names that may have left shortcuts behind
    Delete "$DESKTOP\Antigravity Cockpit Tools.lnk"
    Delete "$DESKTOP\Antigravity Cockpit.lnk"
    Delete "$SMPROGRAMS\Antigravity Cockpit Tools.lnk"
    Delete "$SMPROGRAMS\Antigravity Cockpit.lnk"
  ${EndIf}

  ; In /UPDATE mode, tauri-plugin-updater launches this installer and exits
  ; asynchronously. Tauri's CheckIfAppIsRunning runs a single-shot Restart
  ; Manager check immediately after this hook; if the exiting app, a transient
  ; worker process, or real-time scanning still holds the binary, RmGetList
  ; returns ERROR_MORE_DATA (and can report RmRebootReasonPermissionDenied
  ; during teardown), aborting the update. Poll with a fresh Restart Manager
  ; session per attempt (up to 80 retries at 250 ms sleep, ~20-30 s total
  ; including Restart Manager overhead) so Restart Manager does not return a
  ; cached snapshot and also catches shared-read handles missed by FileOpen.
  ${If} $UpdateMode = 1
  ${AndIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    Push $0
    Push $1
    Push $2
    Push $3
    Push $R8
    Push $R9
    StrCpy $R9 0
    cockpit_wait_for_exit_${UniqueID}:
      StrCpy $1 0
      !insertmacro RestartManager_StartSession $R8
      ${If} $R8 != ""
        !insertmacro RestartManager_RegisterFile $R8 "$INSTDIR\${MAINBINARYNAME}.exe"
        ${If} $0 = 0
          System::Call 'RSTRTMGR::RmGetList(i R8, *i .r2, *i .r3, p 0, *i .r0) i .r1'
        ${EndIf}
        !insertmacro RestartManager_EndSession $R8
      ${EndIf}
      ${If} $1 = ${ERROR_MORE_DATA}
      ${AndIf} $R9 < 80
        ${IfThen} $R9 = 0 ${|} DetailPrint "Waiting for ${PRODUCTNAME} to close..." ${|}
        Sleep 250
        IntOp $R9 $R9 + 1
        Goto cockpit_wait_for_exit_${UniqueID}
      ${EndIf}
    Pop $R9
    Pop $R8
    Pop $3
    Pop $2
    Pop $1
    Pop $0
  ${EndIf}

  !undef UniqueID
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $ShortcutRepairRequired = 1
    ; Reuse Tauri's shortcut creation functions to keep targets and AppUserModelId consistent.
    StrCpy $UpdateMode 0
    Call CreateOrUpdateStartMenuShortcut
    Call CreateOrUpdateDesktopShortcut
    StrCpy $UpdateMode 1
  ${EndIf}
!macroend
