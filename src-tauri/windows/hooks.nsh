!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Verifying Microsoft Visual C++ x64 prerequisite..."

  IfFileExists "$INSTDIR\runtime\prerequisites\install-vc-runtime.ps1" +3
    MessageBox MB_ICONSTOP "VC++ prerequisite helper is missing."
    Abort

  IfFileExists "$INSTDIR\runtime\prerequisites\vc_redist.x64.exe" +3
    MessageBox MB_ICONSTOP "Microsoft VC++ installer is missing."
    Abort

  ClearErrors
  ExecWait '"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\runtime\prerequisites\install-vc-runtime.ps1" "$INSTDIR\runtime\prerequisites\vc_redist.x64.exe"' $0

  IfErrors vc_prerequisite_failed
  StrCmp $0 0 vc_prerequisite_ready
  StrCmp $0 3010 vc_prerequisite_reboot
  Goto vc_prerequisite_failed

vc_prerequisite_reboot:
  MessageBox MB_ICONEXCLAMATION "Microsoft Visual C++ was installed. Please restart Windows before using Snow's Widgets."
  Goto vc_prerequisite_done

vc_prerequisite_failed:
  MessageBox MB_ICONSTOP "Microsoft Visual C++ prerequisite installation failed or was cancelled. Snow's Widgets setup cannot finish successfully. Install the Microsoft VC++ x64 Redistributable and retry setup."
  Abort

vc_prerequisite_ready:
  DetailPrint "Microsoft Visual C++ prerequisite verified."

vc_prerequisite_done:
!macroend