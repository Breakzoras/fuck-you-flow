; Extra steps for the Tauri NSIS installer (bundle.windows.nsis.installerHooks).

; Sets $2 to the file's name when it exists and cannot be written yet.
!macro FYF_CHECK_HELD file
  ${If} $2 == ""
  ${AndIf} ${FileExists} "$INSTDIR\${file}"
    ClearErrors
    FileOpen $0 "$INSTDIR\${file}" a
    ${If} ${Errors}
      StrCpy $2 "${file}"
    ${Else}
      FileClose $0
    ${EndIf}
  ${EndIf}
!macroend

; Builds from before 10 September 2026 run as lalia.exe. The installer's own
; "is the app running" check looks only for fuckyouflow.exe, so an old lalia.exe
; kept running, held the shared single-instance lock, and the freshly installed
; program exited the moment it started: the user stayed on the old version
; without being told (audit, 11 September 2026). Its speech engine sits in a
; kill-on-close job and goes with it.
;
; An old copy started "as administrator" cannot be closed from here (Windows
; answers Access is denied; seen on 11 September 2026). Then the user is asked
; to quit it from the tray and press Retry, and always learns why the old
; version is still there.
;
; A killed process takes a moment to leave the process list, so the list is
; read again for three seconds before anyone is asked anything. Asking at once
; showed the dialog for a copy that was already on its way out, and a silent
; install took that as Cancel (pre-release review, 11 September 2026).
!macro NSIS_HOOK_PREINSTALL
  Push $0
  Push $1
  nsExec::Exec 'taskkill /IM lalia.exe /F'
  Pop $0
  StrCpy $1 0
  fyf_check_old:
    nsExec::Exec 'cmd /c tasklist /FI "IMAGENAME eq lalia.exe" /NH | find /I "lalia.exe"'
    Pop $0
    StrCmp $0 "0" 0 fyf_old_gone
    IntCmp $1 6 fyf_ask 0 fyf_ask
    IntOp $1 $1 + 1
    Sleep 500
    Goto fyf_check_old
  fyf_ask:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "An older Fuck You Flow is still running and Windows will not let the installer close it.$\r$\n$\r$\nRight-click its icon next to the clock, choose Quit, then press Retry." /SD IDCANCEL IDRETRY fyf_retry
    Abort
  fyf_retry:
    StrCpy $1 0
    Goto fyf_check_old
  fyf_old_gone:

  ; The template closes the running program, sleeps half a second and writes.
  ; On a busy machine Windows still held the old file then: a silent install
  ; skipped it, said it had worked, and left the old version in place
  ; (24 December 2026). So the program is closed here, by the template's own
  ; macro and with its own question, and nothing is written until the files
  ; that were running are free. The template's check afterwards finds nothing.
  Push $2
  !insertmacro CheckIfAppIsRunning "${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  StrCpy $1 0
  ${Do}
    StrCpy $2 ""
    !insertmacro FYF_CHECK_HELD "${MAINBINARYNAME}.exe"
    !insertmacro FYF_CHECK_HELD "bundled\engine-vulkan\whisper-server.exe"
    !insertmacro FYF_CHECK_HELD "bundled\engine-vulkan\whisper.dll"
    !insertmacro FYF_CHECK_HELD "bundled\engine-vulkan\ggml-vulkan.dll"
    ${If} $2 == ""
      ${ExitDo}
    ${EndIf}
    ${If} $1 >= 300
      ; Thirty seconds. Stop before anything is written: a whole old version
      ; is better than half of each. A silent install ends with an error code.
      StrCpy $0 "Windows is still using a file of the old version, so it cannot be replaced yet:$\r$\n$2$\r$\n$\r$\nPress Retry in a moment. Cancel keeps the old version as it is."
      ${If} $LANGUAGE == 1032
        StrCpy $0 "Τα Windows χρησιμοποιούν ακόμα ένα αρχείο της παλιάς έκδοσης και δεν μπορεί να αλλάξει:$\r$\n$2$\r$\n$\r$\nΠάτησε Επανάληψη σε λίγο. Με Άκυρο μένει η παλιά έκδοση όπως είναι."
      ${EndIf}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$0" /SD IDCANCEL IDRETRY +2
      Abort
      StrCpy $1 0
    ${EndIf}
    IntOp $1 $1 + 1
    Sleep 100
  ${Loop}
  Pop $2
  Pop $1
  Pop $0
!macroend

; The Windows startup entry can still name lalia.exe, a file this installer
; has just replaced. When the entry exists, point it at the new program.
!macro NSIS_HOOK_POSTINSTALL
  ReadRegStr $0 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Fuck You Flow"
  StrCmp $0 "" +2 0
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Fuck You Flow" '"$INSTDIR\fuckyouflow.exe" --autostart'
!macroend

; Uninstalling leaves no startup entry pointing at a deleted program.
!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Fuck You Flow"
!macroend
