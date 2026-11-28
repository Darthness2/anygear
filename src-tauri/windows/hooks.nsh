; AnyGear's Windows installer hooks (Tauri inserts these into its NSIS script).
;
; The background service, anygeard.exe, keeps its program file open while it runs. Stop it
; before files are copied or removed, or Windows refuses to overwrite it ("Error opening file
; for writing"). The app starts the service again the next time it needs it.

!macro NSIS_HOOK_PREINSTALL
  nsExec::Exec 'taskkill /F /IM anygeard.exe'
  Pop $0
  Sleep 400
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::Exec 'taskkill /F /IM anygeard.exe'
  Pop $0
  Sleep 400
!macroend
