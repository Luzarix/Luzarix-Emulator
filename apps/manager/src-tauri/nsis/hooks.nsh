; Copyright 2026 The Luzarix Authors
; SPDX-License-Identifier: Apache-2.0
; Steps of the Manager's installer around Tauri's own (bundle.windows.nsis.installerHooks).

; `luzctl service stop` answers this while devices run or an image is being prepared.
!define SERVICE_BUSY 9
!define DEVICES_RUN "Devices are running or an image is being prepared."

; Ends the setup before it changed anything.
!macro GIVE_UP message
  ${If} ${Silent}
    !insertmacro WriteErrorToConsole "${message}$\n"
  ${EndIf}
  Abort "${message}"
!macroend

; Stops the service. Running devices are shut down only when the user agrees; a silent setup ends instead.
!macro STOP_SERVICE
  ${If} ${FileExists} "$INSTDIR\luzctl.exe"
    nsExec::Exec '"$INSTDIR\luzctl.exe" service stop'
    Pop $0
    ${If} $0 = ${SERVICE_BUSY}
      ${If} ${Cmd} `MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "${DEVICES_RUN}$\n$\nOK shuts them down and goes on." /SD IDCANCEL IDOK`
        DetailPrint "Shutting down the devices..."
        nsExec::Exec '"$INSTDIR\luzctl.exe" service stop --stop-devices'
        Pop $0
      ${Else}
        !insertmacro GIVE_UP "${DEVICES_RUN} Nothing was changed."
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

; Waits up to 15 s until Windows lets go of a program that has just ended: a silent setup would leave out a file in
; use and end as if all was well.
!macro WAIT_FOR_PROGRAM name
  StrCpy $1 0
  ${DoWhile} ${FileExists} "$INSTDIR\${name}"
    ClearErrors
    FileOpen $0 "$INSTDIR\${name}" a
    ${IfNot} ${Errors}
      FileClose $0
      ${ExitDo}
    ${EndIf}
    IntOp $1 $1 + 1
    ${If} $1 > 60
      !insertmacro GIVE_UP "${name} is still in use. Close the programs that use the emulator and try again."
    ${EndIf}
    Sleep 250
  ${Loop}
!macroend

; The service and its programs must not run while their files are replaced or removed. The question about running
; devices comes while the Manager is still open. An open Manager starts a stopped service again within seconds, so it
; is closed next and the service stopped once more.
!macro CLOSE_PROGRAMS
  !insertmacro STOP_SERVICE
  !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  !insertmacro STOP_SERVICE
  !insertmacro WAIT_FOR_PROGRAM "luzvm.exe"
  !insertmacro WAIT_FOR_PROGRAM "luzd.exe"
  !insertmacro WAIT_FOR_PROGRAM "luzctl.exe"
!macroend

; The Manager has no window without Microsoft's WebView2 runtime. Windows 11 has it. Tauri's own step for it is switched
; off (`webviewInstallMode`): it downloads without encryption and runs the file unchecked. The Manager downloads it over
; HTTPS and checks Microsoft's signature; for that it runs from the setup's temporary folder, as nothing is installed yet.
!define WEBVIEW2_KEY "Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!macro NEED_WEBVIEW2
  ReadRegStr $0 HKLM "SOFTWARE\WOW6432Node\${WEBVIEW2_KEY}" "pv"
  ${If} $0 == ""
    ReadRegStr $0 HKCU "SOFTWARE\${WEBVIEW2_KEY}" "pv"
  ${EndIf}
  ${If} $0 == ""
    DetailPrint "Installing Microsoft's WebView2 runtime..."
    InitPluginsDir
    File "/oname=$PLUGINSDIR\${MAINBINARYNAME}.exe" "${MAINBINARYSRCPATH}"
    ClearErrors
    ExecWait '"$PLUGINSDIR\${MAINBINARYNAME}.exe" --install-webview2' $0
    ${If} ${Errors}
    ${OrIf} $0 <> 0
      !insertmacro GIVE_UP "Microsoft's WebView2 runtime is missing on this computer and could not be downloaded or installed. Check the internet connection and start the setup again."
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro NEED_WEBVIEW2
  !insertmacro CLOSE_PROGRAMS
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro CLOSE_PROGRAMS
!macroend

; The programs need Microsoft's Visual C++ runtime (x64), which is not part of this installer (ADR 0026). The
; Manager does the check and, with the user's consent, the installation: it links the runtime statically, and it
; runs Microsoft's installer only after checking Microsoft's signature. A silent installation asks nothing and
; installs nothing; the Manager asks at its first start.
!macro NSIS_HOOK_POSTINSTALL
  ClearErrors
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --check-vc-runtime' $0
  ${IfNot} ${Errors}
  ${AndIf} $0 = 1
    MessageBox MB_YESNO|MB_ICONQUESTION "The emulator needs Microsoft's Visual C++ runtime (x64), which is missing or too old on this computer.$\n$\nDownload and install it now?$\n$\nDownloads: https://aka.ms/vc14/vc_redist.x64.exe$\nRuns: vc_redist.x64.exe /install /passive /norestart$\n$\nIt is Microsoft's own installer; Windows asks for administrator permission." /SD IDNO IDNO vc_runtime_done
    DetailPrint "Installing Microsoft's Visual C++ runtime..."
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --install-vc-runtime' $0
    ${If} $0 = 3010
      SetRebootFlag true
    ${ElseIf} $0 <> 0
      MessageBox MB_OK|MB_ICONEXCLAMATION "The Visual C++ runtime was not installed. Luzarix Emulator offers it again when it starts." /SD IDOK
    ${EndIf}
    vc_runtime_done:
  ${EndIf}
!macroend
