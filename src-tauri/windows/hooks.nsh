; AnyGear's Windows installer hooks (Tauri inserts these into its NSIS script).
;
; Tauri's installer overwrites the installed programs in place. If an antivirus then takes the new
; ones away, the person is left with no AnyGear at all. So before anything installed is touched, the
; new programs are unpacked to a temporary folder and opened, which is when an antivirus checks them.
; If they don't survive that, setup stops and the installed version stays. If they are taken away
; only once installed, the previous ones are put back.

!define ANYGEAR_SERVICE "anygeard.exe"
!define ANYGEAR_NEW "$PLUGINSDIR\new"
!define ANYGEAR_OLD "$PLUGINSDIR\previous"

; $0 is "1" if the file is there and can be read, "0" if not. Uses $1.
!macro ANYGEAR_READABLE file
  StrCpy $0 "0"
  ClearErrors
  FileOpen $1 "${file}" r
  ${IfNot} ${Errors}
    FileReadByte $1 $0
    ${IfNot} ${Errors}
      StrCpy $0 "1"
    ${Else}
      StrCpy $0 "0"
    ${EndIf}
    FileClose $1
  ${EndIf}
  ClearErrors
!macroend

; $0 is "1" if both programs in the folder can be read.
!macro ANYGEAR_BOTH_READABLE folder
  !insertmacro ANYGEAR_READABLE "${folder}\${MAINBINARYNAME}.exe"
  ${If} $0 == "1"
    !insertmacro ANYGEAR_READABLE "${folder}\${ANYGEAR_SERVICE}"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; The same files as below, so they add nothing to the installer's size. "try" skips a file that
  ; can't be written instead of asking about it.
  InitPluginsDir
  SetOverwrite try
  SetOutPath "${ANYGEAR_NEW}"
  File "${MAINBINARYSRCPATH}"
  File "/oname=${ANYGEAR_SERVICE}" "${TAURIDIR}\binaries\anygeard-x86_64-pc-windows-msvc.exe"
  SetOverwrite on
  SetOutPath $INSTDIR

  ; The first read has the antivirus check the files; it may take them away a moment later.
  !insertmacro ANYGEAR_BOTH_READABLE "${ANYGEAR_NEW}"
  ${If} $0 == "1"
    Sleep 2000
    !insertmacro ANYGEAR_BOTH_READABLE "${ANYGEAR_NEW}"
  ${EndIf}
  ${If} $0 != "1"
    ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
      MessageBox MB_OK|MB_ICONEXCLAMATION "Your antivirus blocked AnyGear ${VERSION}, so it wasn't installed.$\r$\n$\r$\nThe version you have is unchanged and still works." /SD IDOK
      ; The app closed itself for the update: open it again.
      ${If} $PassiveMode = 1
        Exec '"$INSTDIR\${MAINBINARYNAME}.exe"'
      ${EndIf}
    ${Else}
      MessageBox MB_OK|MB_ICONEXCLAMATION "Your antivirus blocked AnyGear ${VERSION}, so it wasn't installed." /SD IDOK
    ${EndIf}
    SetErrorLevel 2
    Quit
  ${EndIf}
  RMDir /r "${ANYGEAR_NEW}"

  ; The background service keeps its program file open while it runs. Stop it before files are
  ; copied, or Windows refuses to overwrite it ("Error opening file for writing"). An open app
  ; starts it again within moments, so the app has to close first. Tauri's own check for that
  ; comes after this hook, which is too late.
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  nsExec::Exec 'taskkill /F /IM ${ANYGEAR_SERVICE}'
  Pop $0
  Sleep 400

  CreateDirectory "${ANYGEAR_OLD}"
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    CopyFiles /SILENT "$INSTDIR\${MAINBINARYNAME}.exe" "${ANYGEAR_OLD}"
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\${ANYGEAR_SERVICE}"
    CopyFiles /SILENT "$INSTDIR\${ANYGEAR_SERVICE}" "${ANYGEAR_OLD}"
  ${EndIf}
  ClearErrors
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro ANYGEAR_BOTH_READABLE "$INSTDIR"
  ${If} $0 == "1"
    Sleep 2000
    !insertmacro ANYGEAR_BOTH_READABLE "$INSTDIR"
  ${EndIf}
  ${If} $0 != "1"
    !insertmacro ANYGEAR_BOTH_READABLE "${ANYGEAR_OLD}"
    ${If} $0 == "1"
      ; Both, so the app and its service stay the same version.
      CopyFiles /SILENT "${ANYGEAR_OLD}\*.exe" "$INSTDIR"
      !insertmacro ANYGEAR_BOTH_READABLE "$INSTDIR"
    ${EndIf}
    ${If} $0 == "1"
      MessageBox MB_OK|MB_ICONEXCLAMATION "Your antivirus blocked AnyGear ${VERSION}. The version you had has been put back." /SD IDOK
    ${Else}
      MessageBox MB_OK|MB_ICONEXCLAMATION "Your antivirus blocked AnyGear ${VERSION} and removed it.$\r$\n$\r$\nYour settings are still there. You can get another version at ${HOMEPAGE}/download." /SD IDOK
      SetErrorLevel 2
      Quit
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::Exec 'taskkill /F /IM ${ANYGEAR_SERVICE}'
  Pop $0
  Sleep 400
!macroend
