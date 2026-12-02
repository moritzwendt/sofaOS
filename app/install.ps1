# SofaOS installieren (nur für den aktuellen Benutzer, ohne Admin-Rechte, ohne Autostart).
#   .\install.ps1            baut die Release-Version und installiert
#   .\install.ps1 -NoBuild   installiert die bereits gebaute Version
param([switch]$NoBuild)
$ErrorActionPreference = 'Stop'
$src = Split-Path -Parent $MyInvocation.MyCommand.Path
$dest = Join-Path $env:LOCALAPPDATA 'Programs\SofaOS'
$exe = Join-Path $dest 'SofaOS.exe'
$version = '0.1.0'

if (-not $NoBuild) {
  $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
  Push-Location $src
  cargo build --release
  if ($LASTEXITCODE -ne 0) { Pop-Location; throw 'Build fehlgeschlagen' }
  Pop-Location
}
$built = Join-Path $src 'target\release\SofaOS.exe'
if (-not (Test-Path $built)) { throw "Nicht gefunden: $built" }
if (Get-Process SofaOS -ErrorAction SilentlyContinue) { throw 'SofaOS läuft gerade – bitte erst beenden.' }

New-Item -ItemType Directory -Force $dest | Out-Null
Copy-Item $built $exe -Force
Copy-Item (Join-Path $src 'uninstall.ps1') (Join-Path $dest 'uninstall.ps1') -Force

# Verknüpfungen: Startmenü, Desktop, Notfall-Wiederherstellung der Bildschirme
$shell = New-Object -ComObject WScript.Shell
function New-Link($path, $arguments, $desc) {
  $l = $shell.CreateShortcut($path)
  $l.TargetPath = $exe; $l.Arguments = $arguments; $l.WorkingDirectory = $dest
  $l.IconLocation = "$exe,0"; $l.Description = $desc
  $l.Save()
}
$startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
New-Link (Join-Path $startMenu 'SofaOS.lnk') '' 'PC am Fernseher mit dem Controller bedienen'
New-Link (Join-Path $startMenu 'SofaOS – Bildschirme zurücksetzen.lnk') '--restore' 'Bildschirm-Einstellungen von vor SofaOS wiederherstellen'
New-Link (Join-Path ([Environment]::GetFolderPath('Desktop')) 'SofaOS.lnk') '' 'PC am Fernseher mit dem Controller bedienen'

# Eintrag unter „Installierte Apps“ (Deinstallieren)
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SofaOS'
New-Item -Path $key -Force | Out-Null
$size = [int]((Get-ChildItem $dest -Recurse | Measure-Object Length -Sum).Sum / 1KB)
$props = @{
  DisplayName = 'SofaOS'; DisplayVersion = $version; Publisher = 'SofaOS'; DisplayIcon = "$exe,0"
  InstallLocation = $dest; EstimatedSize = $size; NoModify = 1; NoRepair = 1
  UninstallString = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$dest\uninstall.ps1`""
}
foreach ($k in $props.Keys) {
  $type = if ($props[$k] -is [int]) { 'DWord' } else { 'String' }
  New-ItemProperty -Path $key -Name $k -Value $props[$k] -PropertyType $type -Force | Out-Null
}
"SofaOS $version installiert: $exe"
