<#
  The installer run for real, on a machine that is thrown away afterwards (a CI runner): it installs,
  updates and removes the app of whoever starts it.

  rehearse.ps1 -Setup <our Setup.exe> -Version <x.y.z> -Previous <older Setup.exe>   the update
  rehearse.ps1 -Setup <our Setup.exe> -Version <x.y.z> -Fresh                        a first install, with /D=
  rehearse.ps1 -Setup <our Setup.exe> -Version <x.y.z> -Back <5.x Setup.exe>         going back to 5.x

  -Previous takes a 5.x installer or a 4.x (Tauri) one, and starts ours the way that version's
  updater does. Dota-2-Mod-Manager-Portable.exe beside our Setup.exe, when it is there, is what the
  installed exe is compared with.
#>
[CmdletBinding(DefaultParameterSetName = 'Fresh')]
param(
  [Parameter(Mandatory)][string]$Setup,
  [Parameter(Mandatory)][string]$Version,
  [Parameter(Mandatory, ParameterSetName = 'Update')][string]$Previous,
  [Parameter(Mandatory, ParameterSetName = 'Fresh')][switch]$Fresh,
  [Parameter(Mandatory, ParameterSetName = 'Back')][string]$Back
)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This installs and removes the real app. It runs only on a throwaway CI machine (CI is not set).' }

$product = 'Dota 2 Mod Manager'
$exeName = "$product.exe"
$guid = 'c6184bef-ce59-56eb-9f33-76c285700bc8'
$list = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
$installKey = "HKCU:\Software\$guid"
$classes = 'HKCU:\Software\Classes'
$tauriKey = "$list\$product"
$usual = Join-Path $env:LOCALAPPDATA 'Programs\dota2-mod-manager'
$desktopLink = Join-Path ([Environment]::GetFolderPath('Desktop')) "$product.lnk"
$menuLink = Join-Path ([Environment]::GetFolderPath('Programs')) "$product.lnk"
$mark = Join-Path $env:APPDATA "$product\rehearsal.txt"
$portable = Join-Path (Split-Path (Resolve-Path $Setup)) 'Dota-2-Mod-Manager-Portable.exe'

function Check([bool]$ok, [string]$what) {
  if (-not $ok) { throw "FAILED: $what" }
  Write-Host "  ok  $what"
}
function Wait-For([scriptblock]$ready, [int]$seconds) {
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) {
    if (& $ready) { return $true }
    Start-Sleep -Milliseconds 500
  }
  return [bool](& $ready)
}
function Read-Value([string]$key, [string]$name) {
  if (-not (Test-Path -LiteralPath $key)) { return $null }
  return (Get-Item -LiteralPath $key).GetValue($name)
}
function Install([string]$file, [string]$arguments) {
  Write-Host "`n> $(Split-Path $file -Leaf) $arguments"
  # not Start-Process -Wait: that waits for the app the installer starts as well
  $p = Start-Process -FilePath (Resolve-Path $file).Path -ArgumentList $arguments -PassThru
  $null = $p.Handle
  if (-not $p.WaitForExit(300000)) { throw "FAILED: $file is still running after 5 minutes" }
  Check ($p.ExitCode -eq 0) "exit code 0 (got $($p.ExitCode))"
}
function Get-App([string]$dir) {
  $path = Join-Path $dir $exeName
  return @(Get-Process | Where-Object { $_.Path -eq $path })
}
function Start-App([string]$dir) {
  Start-Process -FilePath (Join-Path $dir $exeName) -WorkingDirectory $dir
  Check (Wait-For { (Get-App $dir).Count -gt 0 } 20) 'the app is running before the update'
  Start-Sleep -Seconds 5
}
function Stop-App([string]$dir) {
  Get-App $dir | Stop-Process -Force -ErrorAction SilentlyContinue
  $null = Wait-For { (Get-App $dir).Count -eq 0 } 10
}
function Test-Alive([string]$dir) {
  Check (Wait-For { (Get-App $dir).Count -gt 0 } 20) 'the installer started the app'
  Start-Sleep -Seconds 10
  Check ((Get-App $dir).Count -gt 0) 'the app is alive after 10 seconds'
}
function Test-OneEntry([string]$version) {
  $roots = $list, 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall'
  $found = @($roots | Where-Object { Test-Path $_ } | Get-ChildItem | Where-Object { "$($_.GetValue('DisplayName'))" -like "$product*" })
  Check ($found.Count -eq 1) "one program in Windows' list (found $($found.Count))"
  if ($version) { Check ($found[0].GetValue('DisplayVersion') -eq $version) "it is version $version" }
}
function Test-Data {
  Check ((Test-Path -LiteralPath $mark) -and (Get-Content -LiteralPath $mark -Raw).Trim() -eq 'kept') "the app's data is untouched"
}
function Get-LinkAppId([string]$link) {
  $folder = (New-Object -ComObject Shell.Application).Namespace((Split-Path $link))
  return $folder.ParseName((Split-Path $link -Leaf)).ExtendedProperty('System.AppUserModel.ID')
}
function Test-Link([string]$link, [string]$dir) {
  Check (Test-Path -LiteralPath $link) "shortcut $link"
  $target = (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath
  Check ($target -eq (Join-Path $dir $exeName)) "it opens the installed exe ($target)"
  $id = Get-LinkAppId $link
  Check ($id -eq 'com.thefleece.dota2modmanager') "its AppUserModelID ($id)"
}
function Test-Installed([string]$dir) {
  $exe = Join-Path $dir $exeName
  Check (Test-Path -LiteralPath $exe) "exe in $dir"
  if (Test-Path -LiteralPath $portable) {
    Check ((Get-FileHash -LiteralPath $exe).Hash -eq (Get-FileHash -LiteralPath $portable).Hash) 'it is the exe of this build'
  }
  foreach ($name in 'uninstall.exe', 'LICENSE', 'NOTICE', 'THIRD-PARTY-LICENSES.txt') { Check (Test-Path -LiteralPath (Join-Path $dir $name)) $name }
  foreach ($name in "Uninstall $product.exe", 'resources', 'locales', 'icudtl.dat', 'app', "$exeName.old", 'uninstall.exe.old') {
    Check (-not (Test-Path -LiteralPath (Join-Path $dir $name))) "no $name"
  }
  Check (-not (Test-Path -LiteralPath "$dir.d2mm-new")) 'no folder left from the unpacking'
  Check ((Read-Value $installKey 'InstallLocation') -eq $dir) 'InstallLocation'
  Test-OneEntry $Version
  $open = "`"$exe`" `"%1`""
  Check ((Read-Value "$classes\d2mm\shell\open\command" '') -eq $open) 'd2mm:// opens this exe'
  Check ((Read-Value "$classes\.d2mm" '') -eq "$product preset") '.d2mm has its type'
  Check ((Read-Value "$classes\$product preset\shell\open\command" '') -eq $open) '.d2mm files open with this exe'
}
function Uninstall([string]$dir) {
  Write-Host "`n> uninstall.exe /S"
  # it goes on from a copy in the temp folder, so its own exit says nothing: the key goes last
  Start-Process -FilePath (Join-Path $dir 'uninstall.exe') -ArgumentList '/S'
  Check (Wait-For { -not (Test-Path -LiteralPath $installKey) } 60) 'the uninstaller finished'
  Check (-not (Test-Path -LiteralPath "$list\$guid")) "gone from Windows' list"
  foreach ($name in $exeName, "$exeName.old", 'uninstall.exe', 'LICENSE', 'NOTICE', 'THIRD-PARTY-LICENSES.txt') {
    Check (-not (Test-Path -LiteralPath (Join-Path $dir $name))) "no $name"
  }
  foreach ($link in $desktopLink, $menuLink) { Check (-not (Test-Path -LiteralPath $link)) "no $link" }
  foreach ($key in 'd2mm', '.d2mm', "$product preset") {
    # what kept the key, for the log
    if (Test-Path -LiteralPath "$classes\$key") { Get-Item -LiteralPath "$classes\$key" | Format-List | Out-String | Write-Host }
    Check (-not (Test-Path -LiteralPath "$classes\$key")) "no $key in the registry"
  }
  Check ($null -eq (Read-Value 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' $product)) 'no sign-in line'
  Test-Data
}

$null = New-Item -ItemType Directory -Force (Split-Path $mark)
Set-Content -LiteralPath $mark -Value 'kept'

switch ($PSCmdlet.ParameterSetName) {
  'Update' {
    Install $Previous '/S'
    $fromTauri = Test-Path -LiteralPath $tauriKey
    $old = if ($fromTauri) { (Read-Value $tauriKey 'InstallLocation').Trim('"') } else { Read-Value $installKey 'InstallLocation' }
    Check (Test-Path -LiteralPath (Join-Path $old $exeName)) "the previous version is in $old"
    Start-App $old

    # a press on "Restart and update" in that version
    Install $Setup $(if ($fromTauri) { '/P /R /UPDATE /ARGS' } else { '--updated --force-run' })
    Test-Installed $usual
    Test-Link $desktopLink $usual
    Test-Link $menuLink $usual
    Test-Data
    Test-Alive $usual
    if ($fromTauri) {
      Check (-not (Test-Path -LiteralPath $tauriKey)) "the 4.x copy is out of Windows' list"
      Check (($old -eq $usual) -or -not (Test-Path -LiteralPath $old)) 'its folder is gone'
    }

    # ours over ours while it runs, as an update installed on quit; a shortcut the person deleted stays deleted
    Remove-Item -LiteralPath $desktopLink
    Install $Setup '--updated /S'
    Test-Installed $usual
    Test-Link $menuLink $usual
    Check (-not (Test-Path -LiteralPath $desktopLink)) 'the deleted desktop shortcut did not come back'
    Test-Data
    Start-Sleep -Seconds 3
    Check ((Get-App $usual).Count -eq 0) 'a silent update does not start the app'

    # an update that installed itself while the app waited in the tray: it comes back there
    Install $Setup '--updated /S --force-run --background'
    Test-Installed $usual
    Test-Alive $usual
    $lines = @(Get-App $usual | ForEach-Object { (Get-CimInstance Win32_Process -Filter "ProcessId = $($_.Id)").CommandLine })
    Check (@($lines | Where-Object { $_ -match ' --background( |$)' }).Count -gt 0) "it was told to stay in the tray ($($lines -join '; '))"
    Stop-App $usual

    Uninstall $usual
    Check (-not (Test-Path -LiteralPath $usual)) 'the folder is gone'
  }
  'Fresh' {
    # a folder with a space in its name and somebody's file in it
    $dir = Join-Path $env:RUNNER_TEMP 'mod manager here'
    $null = New-Item -ItemType Directory -Force $dir
    Set-Content -LiteralPath (Join-Path $dir 'mine.txt') -Value 'not yours'
    Install $Setup "/S /D=$dir"
    Test-Installed $dir
    Test-Link $desktopLink $dir
    Test-Link $menuLink $dir
    Check ((Get-App $dir).Count -eq 0) 'a silent install does not start the app'
    # a second one finds the first without being told where it is
    Install $Setup '/S --force-run'
    Test-Installed $dir
    Test-Alive $dir
    Uninstall $dir
    Check ((@(Get-ChildItem -LiteralPath $dir -Force).Name -join ', ') -eq 'mine.txt') "somebody's file is still there, and nothing else"
  }
  'Back' {
    Install $Setup '/S'
    Test-Installed $usual
    Install $Back '/S'
    Check (Test-Path -LiteralPath (Join-Path $usual 'resources\app.asar')) 'Electron is back'
    Check (Test-Path -LiteralPath (Join-Path $usual "Uninstall $product.exe")) 'with its uninstaller'
    Check (-not (Test-Path -LiteralPath (Join-Path $usual 'uninstall.exe'))) 'and without ours'
    Test-OneEntry ''
    # by the uninstaller and not by the version: until the next release both are the same one
    Check ("$(Read-Value "$list\$guid" 'UninstallString')" -like "*Uninstall $product.exe*") 'the list holds the old version'
    foreach ($link in $desktopLink, $menuLink) { Check (Test-Path -LiteralPath $link) "shortcut $link" }
    Test-Data
  }
}
Stop-App $usual
Write-Host "`nAll checks passed."
