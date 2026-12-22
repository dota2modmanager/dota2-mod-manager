# The Windows installer

`installer.nsi` is plain NSIS 3, of whose plugins it uses only System. It installs the GPUI build for
the current user, in one click, and takes the place of the installer electron-builder made: the same
registry keys, folder and command line. So the installed copies move over by themselves: 5.x
through electron-updater, 4.x (Tauri) through its own updater. A 5.x installer run later replaces
this build the same way.

## Building it

```
node gpui/tools/package-win.mjs --exe gpui/target/release/mm-gpui.exe [--version x.y.z] [--out dist] [--makensis <path>]
```

It writes `Dota-2-Mod-Manager-Setup.exe`, `Dota-2-Mod-Manager-Portable.exe` (the exe itself),
`portable.yml` and `latest.yml`. The version is package.json's unless one is named. It refuses an exe
that needs a DLL a clean Windows 10 (1703) does not have. A makensis warning fails the build.

## What it does

1. Waits for the running app to quit, then ends it, found by the exe's full path.
2. Writes the new files into `<install folder>.d2mm-new`. Until this is done nothing old is touched.
3. Removes the old version: a 4.x copy with its own uninstaller; a 5.x one with its own, unless the
   folder holds files that are not Electron's, because that uninstaller deletes the whole folder.
4. Renames the new files into place. If that fails, the old exe is put back and the exit code is 2.
5. Deletes what is left of Electron by name, then writes the registry, `.d2mm` files, `d2mm://` links
   and the shortcuts. An update does not bring back a shortcut that a person deleted.

Where: the folder of the installed copy, else `/D=`, else `%LOCALAPPDATA%\Programs\dota2-mod-manager`.

| Installer flag | Meaning |
| --- | --- |
| `/S` | no window; the app is not started afterwards |
| `--force-run`, `/R` | start the app even after `/S` |
| `--updated`, `/UPDATE` | started by an updater: the app is given time to quit, nothing is asked, and it is started with `--updated` |
| `--background` | the app is started in the tray, its window hidden: an update that installed itself while nobody was looking |
| `--no-desktop-shortcut` | no desktop shortcut on a first install |
| `/D=<folder>` | where to install; last on the line, without quotes |

`/P` and `/ARGS` from the 4.x updater are ignored. Exit codes: 0 done, 1 the person cancelled, 2 failed
or another installer is running.

`uninstall.exe` runs the app once with `--uninstall`, which asks what else to remove and answers with 3
(cancelled) or 4 (delete the app's data too). `/S`, `/KEEP_APP_DATA`, `--updated` and `/UPDATE` ask
nothing. An update also keeps the shortcuts, the file types and the sign-in line. A portable copy has
no `uninstall.exe` beside it, which is how the app knows it is one.

## Trying it

`rehearse.ps1` runs the installer for real and checks the result. It works only where `CI` is set:

```
rehearse.ps1 -Setup dist\Dota-2-Mod-Manager-Setup.exe -Version 6.0.0 -Previous old\Setup.exe   # from 5.x or 4.x
rehearse.ps1 -Setup dist\Dota-2-Mod-Manager-Setup.exe -Version 6.0.0 -Fresh
rehearse.ps1 -Setup dist\Dota-2-Mod-Manager-Setup.exe -Version 6.0.0 -Back old\Setup.exe       # back to 5.x
```
