; Custom NSIS for the uninstaller. The installer itself is untouched and stays one-click.
;
; Removing the app used to leave everything it had done behind: the mods still sitting in the
; game's language folder, the app's folder with its settings, caches and downloaded toolchain,
; and - if safe mode had been turned off - the game's own gameinfo_branchspecific.gi and
; dota.signatures still carrying our edit, with the one program that knows how to put them
; back being the one now deleted.
;
; None of that can be worked out from here: which files in the game folder are ours is in a
; manifest, and undoing the patch means restoring backups and checking them against Valve's
; own hash list. So the uninstaller asks the app. It runs it once with --uninstall, which puts
; up a window with the questions, does what was ticked, and answers with its exit code:
;
;   3  the person changed their mind - nothing at all is removed
;   4  done, and the app's own folder should go too
;   *  done (or never ran) - carry on with the plain uninstall
;
; The app deliberately does not delete its own folder: it is running out of it, with its log
; and Chromium's caches open, so it would leave a scatter of locked files. Down here it is a
; second later and nothing holds them.
;
; Anything unexpected - the exe missing, a crash, a machine where it will not start - carries
; on with the uninstall. Somebody removing a program that is already broken must not be
; stopped by the broken program.

; The same script is compiled twice, once for the installer and once for the uninstaller, and
; only the second pass inserts the macros below. Declaring the variable in both makes NSIS
; warn that it is never referenced, and electron-builder turns warnings into errors.
!ifdef BUILD_UNINSTALLER
  Var d2mmWipeData
!endif

!macro customUnInit
  StrCpy $d2mmWipeData "0"

  ; An update is an uninstall too, and it must ask nothing and remove nothing.
  ;
  ; electron-builder replaces a version by running the OLD uninstaller first:
  ;
  ;   old-uninstaller.exe /S /KEEP_APP_DATA --updated _?=<dir>
  ;
  ; (app-builder-lib/templates/nsis/include/installUtil.nsh, uninstallOldVersion). This macro
  ; runs in un.onInit for every uninstall, update included, and without this guard a routine
  ; update put the removal window on screen mid-install - with the boxes ticked. People
  ; updating were being asked whether to delete their mods.
  ;
  ; ${Silent} cannot be the test: the one-click uninstaller turns silent mode on itself right
  ; after the person confirms, so by the time this runs it is on either way. The flags above
  ; are what tell the two apart, and --updated is the one that means it.
  ; /S is in the list on its own account: it means "no interface", and a window asking
  ; questions is an interface. It also arrives with every update. Windows' own uninstall entry
  ; passes no arguments at all, which is exactly when the questions should be asked.
  ClearErrors
  ${GetParameters} $R8
  ${GetOptions} $R8 "--updated" $R9
  ${IfNot} ${Errors}
    Goto d2mmNothingToAsk
  ${EndIf}
  ClearErrors
  ${GetOptions} $R8 "/KEEP_APP_DATA" $R9
  ${IfNot} ${Errors}
    Goto d2mmNothingToAsk
  ${EndIf}
  ClearErrors
  ${GetOptions} $R8 "/S" $R9
  ${IfNot} ${Errors}
    Goto d2mmNothingToAsk
  ${EndIf}
  ClearErrors

  IfFileExists "$INSTDIR\${APP_EXECUTABLE_FILENAME}" 0 d2mmNothingToAsk
    ExecWait '"$INSTDIR\${APP_EXECUTABLE_FILENAME}" --uninstall' $0
    ${If} $0 == 3
      Quit
    ${EndIf}
    ${If} $0 == 4
      StrCpy $d2mmWipeData "1"
    ${EndIf}
  d2mmNothingToAsk:
!macroend

!macro customUnInstall
  ${If} $d2mmWipeData == "1"
    ; the same folders electron-builder's own deleteAppDataOnUninstall clears, and for the
    ; same reason: Electron writes under the product name and caches under the package name
    RMDir /r "$APPDATA\${APP_PACKAGE_NAME}"
    !ifdef APP_PRODUCT_FILENAME
      RMDir /r "$APPDATA\${APP_PRODUCT_FILENAME}"
    !endif
  ${EndIf}
!macroend

; ---------- the way over from the Rust build ----------
;
; 4.0 to 4.15 were a Tauri build, installed by its own NSIS template under the uninstall key
; "Dota 2 Mod Manager" (main's src-tauri/windows/installer.nsi UNINSTKEY): a fresh install in
; %LOCALAPPDATA%\Dota 2 Mod Manager, one that came over from 3.8 in 3.8's own folder. Its updater
; starts this installer as its next version (tools/tauri-release.mjs) with /P /UPDATE, which
; electron-builder ignores. Before this build goes in, that copy goes: its own uninstaller,
; told it is an update, asks nothing and keeps the app's data (%APPDATA%\Dota 2 Mod Manager, the
; folder both builds keep it in). What it leaves - its uninstall entry, its window's WebView2
; cache - goes after it, so Windows lists one program and not two.
!ifndef BUILD_UNINSTALLER
!macro customInit
  ReadRegStr $R0 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dota 2 Mod Manager" "InstallLocation"
  ${If} $R0 != ""
    ; written quoted
    StrCpy $R1 $R0 1
    ${If} $R1 == '"'
      StrCpy $R0 $R0 "" 1
      StrCpy $R0 $R0 -1
    ${EndIf}
    ReadRegStr $R2 HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dota 2 Mod Manager" "Publisher"
    ${If} ${FileExists} "$R0\uninstall.exe"
      ; _?= runs it in place, so this waits for it to finish
      ExecWait '"$R0\uninstall.exe" /S /UPDATE _?=$R0'
      Delete "$R0\uninstall.exe"
    ${EndIf}
    ; the Tauri build's resources (tauri.conf.json bundle.resources: app\...), then its folder if
    ; nothing else is in it; a 3.8 folder is this build's own folder again
    RMDir /r "$R0\app"
    RMDir "$R0"
    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Dota 2 Mod Manager"
    ${If} $R2 != ""
      DeleteRegKey HKCU "Software\$R2\Dota 2 Mod Manager"
      DeleteRegKey /ifempty HKCU "Software\$R2"
    ${EndIf}
    ; WebView2's profile, under the Tauri build's identifier: only a cache, and nothing reads it now
    RMDir /r "$LOCALAPPDATA\com.dota2modmanager.app"
  ${EndIf}
!macroend
!endif
