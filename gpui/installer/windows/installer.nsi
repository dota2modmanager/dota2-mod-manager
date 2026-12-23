; The Windows installer of the GPUI build: plain NSIS 3 and of its plugins only System, compiled
; by gpui/tools/package-win.mjs, which passes the defines.
;
; It stands in the place of the one electron-builder made for 3.x and 5.x, so it keeps that one's
; contract: the same registry keys (Windows lists one program, and a 5.x Setup.exe run later finds
; this build and replaces it), the same folder, the same command line from electron-updater. It
; also takes over from the Tauri build, 4.0 to 4.15.
;
; The order of the work is what keeps a failure harmless: every new file is first written next to
; the install folder, and only then is the old version touched.

Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetCompressorDictSize 32

!define PRODUCT "Dota 2 Mod Manager"
!define APP_EXE "Dota 2 Mod Manager.exe"
; mm-core tells an installed copy from a portable one by this name (app/portable_update.rs)
!define UNINSTALLER "uninstall.exe"
!define APP_ID "com.thefleece.dota2modmanager"
; electron-builder's uuid v5 of APP_ID
!define APP_GUID "c6184bef-ce59-56eb-9f33-76c285700bc8"
!define INSTALL_KEY "Software\${APP_GUID}"
!define LIST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall"
!define UNINSTALL_KEY "${LIST_KEY}\${APP_GUID}"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define RUN_APPROVED_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"
; gpui/crates/mm-core/src/app/tray.rs: LOGIN_ITEM_NAME and BACKGROUND_ARG
!define LOGIN_ITEM_NAME "Dota 2 Mod Manager"
!define BACKGROUND_ARG "--background"
; the ProgID electron-builder gave .d2mm in 3.x and 5.x: the association's name
!define PROG_ID "Dota 2 Mod Manager preset"
!define ELECTRON_UNINSTALLER "Uninstall Dota 2 Mod Manager.exe"
!define TAURI_KEY "${LIST_KEY}\Dota 2 Mod Manager"

!include MUI2.nsh
!include LogicLib.nsh
!include FileFunc.nsh
!include x64.nsh

Name "${PRODUCT}"
OutFile "${OUT_FILE}"
BrandingText "${PRODUCT} ${VERSION}"
ShowInstDetails nevershow
ShowUninstDetails nevershow
AutoCloseWindow true

; ---------- state ----------

Var AppExe         ; $INSTDIR\${APP_EXE}
Var IsUpdate       ; 1: started by an updater, or by an installer replacing this version
Var ForceRun       ; 1: start the app even after a silent install
Var StartHidden    ; 1: an update nobody asked for: the app comes back in the tray
Var NoDesktopLink
Var HadBefore      ; 1: some version is already here, so a missing shortcut was deleted by a person
Var TauriDir       ; the 4.x copy's folder, "" when there is none
Var FromTauri
Var HadElectron
Var Strangers      ; 1: the install folder holds something Electron did not put there
Var Stage          ; the folder the new files wait in
Var Failed
Var LinkPath
Var ProcPath       ; CloseApp and CountRunning: whose processes, how long to wait, end them or not
Var ProcWait
Var ProcEnd
Var ProcCount
Var ProcTry
Var KeepLinks      ; the uninstaller's
Var KeepAppData
Var WipeData

; ---------- pages and languages ----------

!define MUI_ICON "${ROOT}\build\icon.ico"
!define MUI_UNICON "${ROOT}\build\icon.ico"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Russian"
; with a solid archive .onInit would otherwise unpack everything that lies before the plugin
ReserveFile /plugin System.dll

LangString needsWindows ${LANG_ENGLISH} "${PRODUCT} needs 64-bit Windows 10 (1703) or newer."
LangString needsWindows ${LANG_RUSSIAN} "Для ${PRODUCT} нужна 64-битная Windows 10 (1703) или новее."
LangString appRunning ${LANG_ENGLISH} "${PRODUCT} is running.$\r$\nClick OK to close it and continue."
LangString appRunning ${LANG_RUSSIAN} "${PRODUCT} сейчас запущен.$\r$\nНажмите «ОК», чтобы закрыть его и продолжить."
LangString installFailed ${LANG_ENGLISH} "${PRODUCT} could not be installed: its files cannot be written to$\r$\n$INSTDIR$\r$\n$\r$\nClose the program and run the installer again. Your settings and mods are untouched."
LangString installFailed ${LANG_RUSSIAN} "Не удалось установить ${PRODUCT}: не получается записать файлы в папку$\r$\n$INSTDIR$\r$\n$\r$\nЗакройте программу и запустите установщик ещё раз. Настройки и моды не тронуты."
LangString sureToUninstall ${LANG_ENGLISH} "Are you sure you want to uninstall ${PRODUCT}?"
LangString sureToUninstall ${LANG_RUSSIAN} "Удалить ${PRODUCT}?"

VIProductVersion "${VERSION4}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "ProductName" "${PRODUCT}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileDescription" "${PRODUCT}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "LegalCopyright" "Copyright © ${PUBLISHER}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "CompanyName" "${PUBLISHER}"

; ---------- shared by the installer and the uninstaller ----------

; ${VAR} = 1 when the command line has the word FLAG, else 0
!macro ReadFlag UN FLAG VAR
  Push "${FLAG}"
  Call ${UN}HasFlag
  Pop ${VAR}
!macroend

!macro SharedFunctions UN

; ${GetOptions} matches a prefix: asked for /P it takes /PACKAGE, and it finds a flag inside a
; path. So a flag here is a whole word between spaces, in the case it is written in.
; NSIS cuts /D= and _?= off $CMDLINE before any of this runs.
Function ${UN}HasFlag
  Exch $0
  Push $1
  Push $2
  Push $3
  Push $4
  ${GetParameters} $1
  StrCpy $1 " $1 "
  StrCpy $0 " $0 "
  StrLen $2 $0
  StrCpy $3 0
  ${Do}
    StrCpy $4 $1 $2 $3
    ${If} $4 S== $0
      StrCpy $0 1
      ${ExitDo}
    ${EndIf}
    ${If} $4 == ""
      StrCpy $0 0
      ${ExitDo}
    ${EndIf}
    IntOp $3 $3 + 1
  ${Loop}
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Exch $0
FunctionEnd

; $ProcCount: how many processes run from the file $ProcPath, each ended first when $ProcEnd is 1.
; By the full path, never by the name: a portable copy or a build of somebody's own has the same one.
Function ${UN}CountRunning
  Push $0
  Push $1
  Push $2
  Push $3
  Push $4
  Push $5
  Push $6
  StrCpy $ProcCount 0
  System::Alloc 16384
  Pop $0
  System::Call 'kernel32::K32EnumProcesses(p r0, i 16384, *i .r1) i .r2'
  ${If} $2 <> 0
    IntOp $1 $1 / 4
    StrCpy $2 0
    ${DoWhile} $2 < $1
      IntOp $3 $2 * 4
      IntOp $3 $0 + $3
      System::Call '*$3(i .r4)'
      ; SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE
      System::Call 'kernel32::OpenProcess(i 0x101001, i 0, i r4) p .r5'
      ${If} $5 <> 0
        StrCpy $6 ""
        System::Call 'kernel32::QueryFullProcessImageNameW(p r5, i 0, w .r6, *i ${NSIS_MAX_STRLEN}) i .r3'
        ${If} $3 <> 0
        ${AndIf} $6 == $ProcPath
          IntOp $ProcCount $ProcCount + 1
          ${If} $ProcEnd = 1
            System::Call 'kernel32::TerminateProcess(p r5, i 1) i .r3'
            System::Call 'kernel32::WaitForSingleObject(p r5, i 3000) i .r3'
          ${EndIf}
        ${EndIf}
        System::Call 'kernel32::CloseHandle(p r5) i .r3'
      ${EndIf}
      IntOp $2 $2 + 1
    ${Loop}
  ${EndIf}
  System::Free $0
  Pop $6
  Pop $5
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

; Nothing runs from $ProcPath any more: waited for up to $ProcWait half-seconds (an updater starts
; this while the app is still quitting), then asked about, then ended. One that cannot be ended
; (started as administrator) is left: Windows lets the file of a running program be renamed, and
; that is all the installer needs.
Function ${UN}CloseApp
  Push $0
  Push $1
  ${IfNot} ${FileExists} "$ProcPath"
    Goto closed
  ${EndIf}
  ; Windows answers with long names, and a folder may have been given as C:\PROGRA~1
  StrCpy $0 $ProcPath
  System::Call 'kernel32::GetLongPathNameW(w r0, w .r1, i ${NSIS_MAX_STRLEN}) i .r0'
  ${If} $0 <> 0
    StrCpy $ProcPath $1
  ${EndIf}

  StrCpy $ProcEnd 0
  StrCpy $ProcTry 0
  ${Do}
    Call ${UN}CountRunning
    ${If} $ProcCount = 0
      Goto closed
    ${EndIf}
    ${If} $ProcTry >= $ProcWait
      ${ExitDo}
    ${EndIf}
    IntOp $ProcTry $ProcTry + 1
    Sleep 500
  ${Loop}

  ${If} $IsUpdate = 0
    MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "$(appRunning)" /SD IDOK IDOK end
    SetErrorLevel 1
    Quit
  ${EndIf}
  end:
  StrCpy $ProcEnd 1
  StrCpy $ProcTry 0
  ${Do}
    Call ${UN}CountRunning
    IntOp $ProcTry $ProcTry + 1
    ${If} $ProcCount = 0
    ${OrIf} $ProcTry >= 5
      ${ExitDo}
    ${EndIf}
    Sleep 300
  ${Loop}
  closed:
  Pop $1
  Pop $0
FunctionEnd

!macroend
!insertmacro SharedFunctions ""
!insertmacro SharedFunctions "un."

; Explorer reads icons and associations again
!macro RefreshShell
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

; ---------- the installer ----------

Function .onInit
  ${If} ${RunningX64}
    SetRegView 64
  ${EndIf}
  ; ICU, which the exe links to, came with this build
  ReadRegStr $0 HKLM "SOFTWARE\Microsoft\Windows NT\CurrentVersion" "CurrentBuildNumber"
  ${IfNot} ${RunningX64}
  ${OrIf} $0 < 15063
    MessageBox MB_OK|MB_ICONSTOP "$(needsWindows)" /SD IDOK
    SetErrorLevel 2
    Quit
  ${EndIf}

  ; one installer at a time, 5.x's own included: its mutex has this name too
  System::Call 'kernel32::CreateMutexW(p 0, i 1, w "${APP_GUID}") p .r1 ?e'
  Pop $0
  ${If} $0 = 183 ; ERROR_ALREADY_EXISTS
    SetErrorLevel 2
    Quit
  ${EndIf}

  ; electron-updater: --updated [/S] [--force-run] [/D=dir]. The 4.x updater: /P /R /UPDATE /ARGS...
  !insertmacro ReadFlag "" "--updated" $IsUpdate
  ${If} $IsUpdate = 0
    !insertmacro ReadFlag "" "/UPDATE" $IsUpdate
  ${EndIf}
  !insertmacro ReadFlag "" "--force-run" $ForceRun
  ${If} $ForceRun = 0
    !insertmacro ReadFlag "" "/R" $ForceRun
  ${EndIf}
  !insertmacro ReadFlag "" "${BACKGROUND_ARG}" $StartHidden
  !insertmacro ReadFlag "" "--no-desktop-shortcut" $NoDesktopLink

  ; Where: over the copy that is here, wherever a person put it; else /D= (NSIS has put it into
  ; $INSTDIR already); else the folder electron-builder used
  ReadRegStr $0 HKCU "${INSTALL_KEY}" "InstallLocation"
  ${If} $0 != ""
  ${AndIf} ${FileExists} "$0\*.*"
    StrCpy $INSTDIR $0
  ${ElseIf} $INSTDIR == ""
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\dota2-mod-manager"
  ${EndIf}
  StrCpy $AppExe "$INSTDIR\${APP_EXE}"

  StrCpy $HadBefore 0
  ${If} ${FileExists} "$AppExe"
    StrCpy $HadBefore 1
  ${EndIf}

  StrCpy $FromTauri 0
  ReadRegStr $TauriDir HKCU "${TAURI_KEY}" "InstallLocation"
  ${If} $TauriDir != ""
    ; written quoted
    StrCpy $0 $TauriDir 1
    ${If} $0 == '"'
      StrCpy $TauriDir $TauriDir "" 1
      StrCpy $TauriDir $TauriDir -1
    ${EndIf}
    ${If} ${FileExists} "$TauriDir\${APP_EXE}"
      StrCpy $FromTauri 1
      StrCpy $HadBefore 1
    ${EndIf}
  ${EndIf}
FunctionEnd

Section "install"
  InitPluginsDir
  ; an updater starts this with the app's folder as the current one, which would pin that folder
  SetOutPath $PLUGINSDIR

  StrCpy $ProcWait 0
  ${If} $IsUpdate = 1
    StrCpy $ProcWait 20
  ${EndIf}
  StrCpy $ProcPath $AppExe
  Call CloseApp
  ${If} $FromTauri = 1
    StrCpy $ProcPath "$TauriDir\${APP_EXE}"
    Call CloseApp
  ${EndIf}

  Call StageFiles
  Call RemoveTauri
  Call RemoveElectron
  Call PutInPlace
  ${If} $HadElectron = 1
    Call SweepElectron
  ${EndIf}
  Call Register
  Call AddShortcuts
  !insertmacro RefreshShell
  Call StartApp
SectionEnd

; the archive could not be unpacked (a full disk): NSIS stops the section by itself, exit code 2
Function .onInstFailed
  Call ClearStage
FunctionEnd

Function Fail
  Call ClearStage
  MessageBox MB_OK|MB_ICONSTOP "$(installFailed)" /SD IDOK
  SetErrorLevel 2
  Quit
FunctionEnd

; ---------- new files, beside the old ones ----------

; Beside the install folder and not in it: Electron's uninstaller empties that folder. On the same
; drive, so that putting a file in place is a rename and not a copy that can stop half way.
Function StageFiles
  StrCpy $0 $INSTDIR "" -1
  ${If} $0 == "\"
    StrCpy $Stage "$INSTDIR\d2mm-new"
  ${Else}
    StrCpy $Stage "$INSTDIR.d2mm-new"
  ${EndIf}
  Call ClearStage
  Call WriteStage
  ${If} $Failed = 1
    ; the folder above may be read-only to this person while the install folder is not
    Call ClearStage
    StrCpy $Stage "$PLUGINSDIR\d2mm-new"
    Call WriteStage
    ${If} $Failed = 1
      Call Fail
    ${EndIf}
  ${EndIf}
FunctionEnd

Function WriteStage
  StrCpy $Failed 0
  SetOverwrite try ; an error to look at, not a box to answer
  ClearErrors
  SetOutPath $Stage
  File "/oname=${APP_EXE}" "${APP_SOURCE}"
  File "/oname=LICENSE" "${ROOT}\LICENSE"
  File "/oname=NOTICE" "${ROOT}\NOTICE"
  File "/oname=THIRD-PARTY-LICENSES.txt" "${LICENCES}"
  WriteUninstaller "$Stage\${UNINSTALLER}"
  ${If} ${Errors}
  ${OrIfNot} ${FileExists} "$Stage\${APP_EXE}"
  ${OrIfNot} ${FileExists} "$Stage\${UNINSTALLER}"
    StrCpy $Failed 1
  ${EndIf}
  SetOutPath $PLUGINSDIR
FunctionEnd

Function ClearStage
  ${If} $Stage != ""
    Delete "$Stage\${APP_EXE}"
    Delete "$Stage\LICENSE"
    Delete "$Stage\NOTICE"
    Delete "$Stage\THIRD-PARTY-LICENSES.txt"
    Delete "$Stage\${UNINSTALLER}"
    RMDir $Stage
  ${EndIf}
FunctionEnd

; The staged files take their places. The old exe is only renamed until all of them are in, and it
; comes back if one cannot be: whatever goes wrong here, a program that starts is left behind.
; Tried for ten seconds, since an antivirus can hold a file for a moment.
Function PutInPlace
  StrCpy $0 0
  again:
    ClearErrors
    CreateDirectory $INSTDIR
    Delete "$AppExe.old"
    ClearErrors
    ${If} ${FileExists} "$AppExe"
      Rename "$AppExe" "$AppExe.old"
    ${EndIf}
    ${IfNot} ${Errors}
      Rename "$Stage\${APP_EXE}" "$AppExe"
      ${IfNot} ${Errors}
        ; an exe without its uninstaller beside it would take itself for a portable copy
        Delete "$INSTDIR\${UNINSTALLER}.old"
        ClearErrors
        ${If} ${FileExists} "$INSTDIR\${UNINSTALLER}"
          Rename "$INSTDIR\${UNINSTALLER}" "$INSTDIR\${UNINSTALLER}.old"
        ${EndIf}
        ${IfNot} ${Errors}
          Rename "$Stage\${UNINSTALLER}" "$INSTDIR\${UNINSTALLER}"
          ${IfNot} ${Errors}
            Goto placed
          ${EndIf}
          ${If} ${FileExists} "$INSTDIR\${UNINSTALLER}.old"
            Rename "$INSTDIR\${UNINSTALLER}.old" "$INSTDIR\${UNINSTALLER}"
          ${EndIf}
        ${EndIf}
        Rename "$AppExe" "$Stage\${APP_EXE}"
      ${EndIf}
      ${If} ${FileExists} "$AppExe.old"
        Rename "$AppExe.old" "$AppExe"
      ${EndIf}
    ${EndIf}
    IntOp $0 $0 + 1
    ${If} $0 < 20
      Sleep 500
      Goto again
    ${EndIf}
    Call Fail
  placed:
  Delete "$INSTDIR\LICENSE"
  Rename "$Stage\LICENSE" "$INSTDIR\LICENSE"
  Delete "$INSTDIR\NOTICE"
  Rename "$Stage\NOTICE" "$INSTDIR\NOTICE"
  Delete "$INSTDIR\THIRD-PARTY-LICENSES.txt"
  Rename "$Stage\THIRD-PARTY-LICENSES.txt" "$INSTDIR\THIRD-PARTY-LICENSES.txt"
  ; one still held goes with the next update, or with the uninstaller
  Delete "$AppExe.old"
  Delete "$INSTDIR\${UNINSTALLER}.old"
  Call ClearStage
  ClearErrors
FunctionEnd

; ---------- the way over from the Electron build (3.x, 5.x) ----------

; What electron-builder put into the folder, by name. resources\ and locales\ are apart: they are
; folders.
!macro ElectronFiles DO
  !insertmacro ${DO} "chrome_100_percent.pak"
  !insertmacro ${DO} "chrome_200_percent.pak"
  !insertmacro ${DO} "d3dcompiler_47.dll"
  !insertmacro ${DO} "dxcompiler.dll"
  !insertmacro ${DO} "dxil.dll"
  !insertmacro ${DO} "electron_wer.dll"
  !insertmacro ${DO} "ffmpeg.dll"
  !insertmacro ${DO} "icudtl.dat"
  !insertmacro ${DO} "libEGL.dll"
  !insertmacro ${DO} "libGLESv2.dll"
  !insertmacro ${DO} "LICENSE.electron.txt"
  !insertmacro ${DO} "LICENSES.chromium.html"
  !insertmacro ${DO} "resources.pak"
  !insertmacro ${DO} "snapshot_blob.bin"
  !insertmacro ${DO} "v8_context_snapshot.bin"
  !insertmacro ${DO} "vk_swiftshader.dll"
  !insertmacro ${DO} "vk_swiftshader_icd.json"
  !insertmacro ${DO} "vulkan-1.dll"
  !insertmacro ${DO} "uninstallerIcon.ico"
  !insertmacro ${DO} "${ELECTRON_UNINSTALLER}"
!macroend
!macro DeleteOne NAME
  Delete "$INSTDIR\${NAME}"
!macroend
!macro IsKnown NAME
  StrCmp $1 "${NAME}" known
!macroend

; Electron's uninstaller ends with RMDir /r on the whole folder, and /D= may have pointed that at a
; folder with other things in it. $Strangers is 1 when there is anything there that is not ours.
Function LookForStrangers
  StrCpy $Strangers 0
  FindFirst $0 $1 "$INSTDIR\*.*"
  next:
    StrCmp $1 "" done
    !insertmacro IsKnown "."
    !insertmacro IsKnown ".."
    !insertmacro IsKnown "${APP_EXE}"
    !insertmacro IsKnown "${APP_EXE}.old"
    !insertmacro IsKnown "${UNINSTALLER}"
    !insertmacro IsKnown "resources"
    !insertmacro IsKnown "locales"
    !insertmacro ElectronFiles IsKnown
    StrCpy $Strangers 1
    Goto done
  known:
    FindNext $0 $1
    Goto next
  done:
  FindClose $0
FunctionEnd

; The old version's own uninstaller, told it is an update: it asks nothing and leaves the shortcuts
; and the app's data. Run from a copy, as electron-builder's installer does, since it deletes the
; folder it lies in. When it is missing, broken or not safe to run, SweepElectron does the work.
Function RemoveElectron
  StrCpy $HadElectron 0
  ${If} ${FileExists} "$INSTDIR\${ELECTRON_UNINSTALLER}"
  ${OrIf} ${FileExists} "$INSTDIR\resources\app.asar"
    StrCpy $HadElectron 1
  ${EndIf}
  ${IfNot} ${FileExists} "$INSTDIR\${ELECTRON_UNINSTALLER}"
    Return
  ${EndIf}
  Call LookForStrangers
  ${If} $Strangers = 1
    Return
  ${EndIf}

  CopyFiles /SILENT "$INSTDIR\${ELECTRON_UNINSTALLER}" "$PLUGINSDIR\old-uninstaller.exe"
  StrCpy $1 0
  ${Do}
    ClearErrors
    ExecWait '"$PLUGINSDIR\old-uninstaller.exe" /S /KEEP_APP_DATA /currentuser --keep-shortcuts --updated _?=$INSTDIR' $0
    ${If} ${Errors}
      ; a policy can forbid programs in the temp folder
      ClearErrors
      ExecWait '"$INSTDIR\${ELECTRON_UNINSTALLER}" /S /KEEP_APP_DATA /currentuser --keep-shortcuts --updated _?=$INSTDIR' $0
      ${If} ${Errors}
        ${ExitDo}
      ${EndIf}
    ${EndIf}
    IntOp $1 $1 + 1
    ; anything but 0: a file was held, and it put everything back
    ${If} $0 = 0
    ${OrIf} $1 >= 3
      ${ExitDo}
    ${EndIf}
    Sleep 1000
  ${Loop}
  ClearErrors
FunctionEnd

; Whatever of Electron is still there. By name, and no RMDir /r on a folder a person may keep
; things in: app.asar.unpacked is the only name nobody else uses. Runs after the new exe is in
; place, so an old version that could not be replaced is never left without its files.
Function SweepElectron
  StrCpy $0 0
  ${Do}
    !insertmacro ElectronFiles DeleteOne
    Delete "$INSTDIR\resources\app.asar"
    Delete "$INSTDIR\resources\app-update.yml"
    Delete "$INSTDIR\resources\elevate.exe"
    RMDir /r "$INSTDIR\resources\app.asar.unpacked"
    RMDir "$INSTDIR\resources"
    Delete "$INSTDIR\locales\*.pak"
    RMDir "$INSTDIR\locales"
    IntOp $0 $0 + 1
    ${IfNot} ${FileExists} "$INSTDIR\resources\app.asar"
    ${OrIf} $0 >= 20
      ${ExitDo}
    ${EndIf}
    Sleep 500
  ${Loop}
  ClearErrors
FunctionEnd

; ---------- the way over from the Tauri build (4.0 to 4.15) ----------

; Installed under the uninstall key "Dota 2 Mod Manager": a fresh one in %LOCALAPPDATA%\Dota 2 Mod
; Manager, one that came over from 3.8 in 3.8's own folder, which is this build's folder too. Its
; uninstaller, told it is an update, asks nothing and keeps the shortcuts and the data. What it
; leaves goes after it: its line in Windows' list and its window's WebView2 cache.
Function RemoveTauri
  ${If} $TauriDir == ""
    Return
  ${EndIf}
  ReadRegStr $1 HKCU "${TAURI_KEY}" "Publisher"
  ; its resources; looked at before its uninstaller takes most of them away
  StrCpy $2 0
  ${If} ${FileExists} "$TauriDir\app\CHANGELOG.md"
  ${AndIf} ${FileExists} "$TauriDir\app\package.json"
    StrCpy $2 1
  ${EndIf}
  ${If} ${FileExists} "$TauriDir\uninstall.exe"
    ; _?= runs it in place, so this waits for it to finish
    ExecWait '"$TauriDir\uninstall.exe" /S /UPDATE _?=$TauriDir'
    Delete "$TauriDir\uninstall.exe"
  ${EndIf}
  ${If} $2 = 1
    RMDir /r "$TauriDir\app"
  ${EndIf}
  RMDir $TauriDir
  DeleteRegKey HKCU "${TAURI_KEY}"
  ${If} $1 != ""
    DeleteRegKey HKCU "Software\$1\Dota 2 Mod Manager"
    DeleteRegKey /ifempty HKCU "Software\$1"
  ${EndIf}
  ; the profile under the Tauri build's identifier: only a cache, and nothing reads it now
  RMDir /r "$LOCALAPPDATA\com.dota2modmanager.app"

  ; the sign-in line names the folder that just went; the app would only mend it once started
  ReadRegStr $1 HKCU "${RUN_KEY}" "${LOGIN_ITEM_NAME}"
  ${If} $1 != ""
    WriteRegStr HKCU "${RUN_KEY}" "${LOGIN_ITEM_NAME}" '"$AppExe" ${BACKGROUND_ARG}'
  ${EndIf}
  ClearErrors
FunctionEnd

; ---------- registry ----------

; The names and the values are electron-builder's (templates/nsis/include/installer.nsh,
; registryAddInstallInfo). A 5.x installer going back reads UninstallString, InstallLocation and
; KeepShortcuts to take this version out.
Function Register
  WriteRegStr HKCU "${INSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${INSTALL_KEY}" "KeepShortcuts" "true"
  WriteRegStr HKCU "${INSTALL_KEY}" "ShortcutName" "${PRODUCT}"

  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${PRODUCT} ${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\${UNINSTALLER}" /currentuser'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\${UNINSTALLER}" /currentuser /S'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$AppExe,0"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Comments" "${DESCRIPTION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "HelpLink" "${HOMEPAGE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "${HOMEPAGE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLUpdateInfo" "${HOMEPAGE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Readme" "${HOMEPAGE}"
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" ${ESTIMATED_KB}

  ; .d2mm files (FileAssociation.nsh, APP_ASSOCIATE)
  WriteRegStr HKCU "Software\Classes\.d2mm" "" "${PROG_ID}"
  WriteRegStr HKCU "Software\Classes\.d2mm\OpenWithProgids" "${PROG_ID}" ""
  WriteRegStr HKCU "Software\Classes\${PROG_ID}" "" "${PROG_ID}"
  WriteRegStr HKCU "Software\Classes\${PROG_ID}\DefaultIcon" "" "$AppExe,0"
  WriteRegStr HKCU "Software\Classes\${PROG_ID}\shell" "" "open"
  WriteRegStr HKCU "Software\Classes\${PROG_ID}\shell\open" "" "Open with ${PRODUCT}"
  WriteRegStr HKCU "Software\Classes\${PROG_ID}\shell\open\command" "" '"$AppExe" "%1"'

  ; d2mm:// links, as Electron's setAsDefaultProtocolClient writes them
  WriteRegStr HKCU "Software\Classes\d2mm" "" "URL:d2mm"
  WriteRegStr HKCU "Software\Classes\d2mm" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\d2mm\shell\open\command" "" '"$AppExe" "%1"'
FunctionEnd

; ---------- shortcuts ----------

; A first install makes both. Over a version that is already here a missing one was deleted by a
; person and stays deleted, and one that is there already names this exe; only the 4.x copy's are
; written again, because they name its folder and its AppUserModelID.
Function AddShortcuts
  ; CreateShortCut takes the shortcut's working folder from here
  SetOutPath $INSTDIR
  StrCpy $LinkPath "$SMPROGRAMS\${PRODUCT}.lnk"
  ${If} $HadBefore = 0
    Call WriteLink
  ${ElseIf} $FromTauri = 1
  ${AndIf} ${FileExists} "$LinkPath"
    Call WriteLink
  ${EndIf}
  StrCpy $LinkPath "$DESKTOP\${PRODUCT}.lnk"
  ${If} $HadBefore = 0
  ${AndIf} $NoDesktopLink = 0
    Call WriteLink
  ${ElseIf} $FromTauri = 1
  ${AndIf} ${FileExists} "$LinkPath"
    Call WriteLink
  ${EndIf}
FunctionEnd

Function WriteLink
  CreateShortCut "$LinkPath" "$AppExe" "" "$AppExe" 0 "" "" "${PRODUCT}"
  Call SetLinkAppId
  ClearErrors
FunctionEnd

; The AppUserModelID of the shortcut $LinkPath, which electron-builder set with its WinShell plugin:
; IShellLink -> IPersistFile::Load -> IPropertyStore::SetValue(PKEY_AppUserModel_ID) -> Save. NSIS
; has COM ready by now. A step that fails leaves an ordinary working shortcut.
Function SetLinkAppId
  System::Call 'ole32::CoCreateInstance(g "{00021401-0000-0000-C000-000000000046}", p 0, i 1, g "{000214F9-0000-0000-C000-000000000046}", *p .r0) i .r9'
  ${If} $9 = 0
    ; IUnknown::QueryInterface is 0 and Release 2 in every table below
    System::Call '$0->0(g "{0000010B-0000-0000-C000-000000000046}", *p .r1) i .r9'
    ${If} $9 = 0
      StrCpy $8 $LinkPath
      System::Call '$1->5(w r8, i 2) i .r9' ; Load, STGM_READWRITE
      ${If} $9 = 0
        System::Call '$0->0(g "{886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99}", *p .r2) i .r9'
        ${If} $9 = 0
          ; PROPERTYKEY {9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}, 5, the GUID as it lies in memory
          System::Call '*(i 0x9F4C2855, i 0x4B399F79, i 0xD4E1D0A8, i 0xF3D5E12D, i 5) p .r3'
          System::Alloc 256
          Pop $4
          System::Call 'kernel32::lstrcpyW(p r4, w "${APP_ID}") p .r9'
          ; PROPVARIANT: VT_LPWSTR (31) and the pointer
          System::Call '*(i 31, i 0, p r4, i 0) p .r5'
          System::Call '$2->6(p r3, p r5) i .r9' ; SetValue
          ${If} $9 = 0
            System::Call '$2->7() i .r9' ; Commit
            System::Call '$1->6(w r8, i 1) i .r9' ; Save
          ${EndIf}
          System::Free $5
          System::Free $4
          System::Free $3
          System::Call '$2->2()'
        ${EndIf}
      ${EndIf}
      System::Call '$1->2()'
    ${EndIf}
    System::Call '$0->2()'
  ${EndIf}
FunctionEnd

; ---------- starting the app ----------

; After an install with a window, always: a person pressed it, or an updater that shows one. After
; a silent one only when asked, because an update installed on quit must not bring the app back.
Function StartApp
  ${If} ${Silent}
  ${AndIf} $ForceRun = 0
    Return
  ${EndIf}
  HideWindow
  SetOutPath $INSTDIR
  ; Run as administrator, this would start the app as administrator too, and Explorer's drops stop
  ; reaching such a window. TokenElevationType 2 is that case and only that: with UAC off there is
  ; one token. Explorer then starts the app as the person, without arguments.
  StrCpy $2 0
  System::Call 'advapi32::OpenProcessToken(p -1, i 8, *p .r1) i .r0'
  ${If} $0 <> 0
    System::Call 'advapi32::GetTokenInformation(p r1, i 18, *i .r2, i 4, *i .r3) i .r0'
    System::Call 'kernel32::CloseHandle(p r1) i .r0'
  ${EndIf}
  ${If} $2 = 2
    Exec '"$WINDIR\explorer.exe" "$AppExe"'
  ${ElseIf} $StartHidden = 1
    Exec '"$AppExe" --updated ${BACKGROUND_ARG}'
  ${ElseIf} $IsUpdate = 1
    Exec '"$AppExe" --updated'
  ${Else}
    Exec '"$AppExe"'
  ${EndIf}
FunctionEnd

; ---------- the uninstaller ----------

; Which files in the game's folder are ours, and how to undo the patch, only the app knows. So it
; runs once with --uninstall: its window asks what goes along with the program, does what was
; ticked, and answers with the exit code (gpui/crates/mm-core/src/install/uninstall.rs):
;
;   3  the person changed their mind - nothing at all is removed
;   4  done, and the app's own folder should go too
;   *  done (or never ran) - carry on: somebody removing a broken program must not be stopped by it
;
; An update is an uninstall too, and asks nothing: a 5.x installer going back runs this as
;   <a copy> /S /KEEP_APP_DATA /currentuser [--keep-shortcuts] --updated _?=<dir>
; and takes any exit code but 0 for a failure.
Function un.onInit
  ${If} ${RunningX64}
    SetRegView 64
  ${EndIf}
  StrCpy $AppExe "$INSTDIR\${APP_EXE}"
  !insertmacro ReadFlag "un." "--updated" $IsUpdate
  ${If} $IsUpdate = 0
    !insertmacro ReadFlag "un." "/UPDATE" $IsUpdate
  ${EndIf}
  !insertmacro ReadFlag "un." "--keep-shortcuts" $KeepLinks
  !insertmacro ReadFlag "un." "/KEEP_APP_DATA" $KeepAppData
  ; a 5.x installer started with this passes it on in place of --updated
  !insertmacro ReadFlag "un." "--delete-app-data" $WipeData
  ${If} $IsUpdate = 1
    StrCpy $KeepLinks 1
    StrCpy $WipeData 0
  ${EndIf}

  StrCpy $ProcPath $AppExe
  StrCpy $ProcWait 0
  ${If} $IsUpdate = 1
    StrCpy $ProcWait 6
  ${EndIf}

  ${If} ${Silent}
  ${OrIf} $IsUpdate = 1
  ${OrIf} $KeepAppData = 1
    SetSilent silent
    Call un.CloseApp
    Return
  ${EndIf}

  MessageBox MB_OKCANCEL|MB_ICONQUESTION "$(sureToUninstall)" IDOK sure
  SetErrorLevel 1
  Quit
  sure:
  ; a copy still running (in the tray, say) would take the --uninstall start as a second instance
  ; and end it at once, unasked
  Call un.CloseApp
  ${If} ${FileExists} "$AppExe"
    ClearErrors
    ExecWait '"$AppExe" --uninstall' $0
    ${IfNot} ${Errors}
      ${If} $0 = 3
        SetErrorLevel 1
        Quit
      ${EndIf}
      ${If} $0 = 4
        StrCpy $WipeData 1
      ${EndIf}
    ${EndIf}
  ${EndIf}
  ; the questions have been asked: the rest is a second of work with nothing to show
  SetSilent silent
FunctionEnd

Section "Uninstall"
  SetOutPath $TEMP

  ; The exe first, by renaming it. If even that cannot be done nothing else is touched: the program
  ; still works, still stands in Windows' list, and an installer waiting for this sees the failure.
  StrCpy $0 0
  ${DoWhile} ${FileExists} "$AppExe"
    Delete "$AppExe.old"
    ClearErrors
    Rename "$AppExe" "$AppExe.old"
    IntOp $0 $0 + 1
    ${If} ${Errors}
      ${If} $0 >= 20
        SetErrorLevel 2
        Quit
      ${EndIf}
      Sleep 500
    ${EndIf}
  ${Loop}

  ; by name, and the folder only when that leaves it empty: it may be one a person shares
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\NOTICE"
  Delete "$INSTDIR\THIRD-PARTY-LICENSES.txt"
  Delete "$INSTDIR\${UNINSTALLER}.old"
  StrCpy $0 0
  ${Do}
    Delete "$AppExe.old"
    Delete "$INSTDIR\${UNINSTALLER}"
    IntOp $0 $0 + 1
    ${IfNot} ${FileExists} "$AppExe.old"
    ${AndIfNot} ${FileExists} "$INSTDIR\${UNINSTALLER}"
      ${ExitDo}
    ${EndIf}
    ${If} $0 >= 10
      ${ExitDo}
    ${EndIf}
    Sleep 300
  ${Loop}
  RMDir $INSTDIR

  ${If} $KeepLinks = 0
    Delete "$DESKTOP\${PRODUCT}.lnk"
    Delete "$SMPROGRAMS\${PRODUCT}.lnk"
  ${EndIf}

  ; the version that comes next writes these over; another program's are not ours to take
  ${If} $IsUpdate = 0
    ReadRegStr $0 HKCU "Software\Classes\${PROG_ID}\shell\open\command" ""
    ${If} $0 == '"$AppExe" "%1"'
      DeleteRegKey HKCU "Software\Classes\${PROG_ID}"
      DeleteRegValue HKCU "Software\Classes\.d2mm\OpenWithProgids" "${PROG_ID}"
      DeleteRegKey /ifempty HKCU "Software\Classes\.d2mm\OpenWithProgids"
      ReadRegStr $0 HKCU "Software\Classes\.d2mm" ""
      ${If} $0 == "${PROG_ID}"
        DeleteRegValue HKCU "Software\Classes\.d2mm" ""
      ${EndIf}
      ; the 4.x installer kept what the type was before it under this name
      DeleteRegValue HKCU "Software\Classes\.d2mm" "${PROG_ID}_backup"
      DeleteRegKey /ifempty HKCU "Software\Classes\.d2mm"
    ${EndIf}
    ReadRegStr $0 HKCU "Software\Classes\d2mm\shell\open\command" ""
    ${If} $0 == '"$AppExe" "%1"'
      DeleteRegKey HKCU "Software\Classes\d2mm"
    ${EndIf}
    DeleteRegValue HKCU "${RUN_KEY}" "${LOGIN_ITEM_NAME}"
    DeleteRegValue HKCU "${RUN_APPROVED_KEY}" "${LOGIN_ITEM_NAME}"
  ${EndIf}

  ; The app does not delete its own folder: it runs out of it with its log open. Here nothing holds
  ; it. The second name is Electron's cache, the third this build's pictures.
  ${If} $WipeData = 1
    RMDir /r "$APPDATA\Dota 2 Mod Manager"
    RMDir /r "$APPDATA\dota2-mod-manager"
    RMDir /r "$LOCALAPPDATA\dota2-mod-manager-gpui"
  ${EndIf}

  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${INSTALL_KEY}"
  !insertmacro RefreshShell
  SetErrorLevel 0
SectionEnd
