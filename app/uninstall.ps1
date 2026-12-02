# SofaOS deinstallieren. Einstellungen und Suchverlauf (%APPDATA%\SofaOS) bleiben erhalten,
# außer mit -RemoveData.
param([switch]$RemoveData)
$dest = Join-Path $env:LOCALAPPDATA 'Programs\SofaOS'

Get-Process SofaOS -ErrorAction SilentlyContinue | ForEach-Object { $_.CloseMainWindow() | Out-Null; Start-Sleep -Seconds 2; if (-not $_.HasExited) { Stop-Process -Id $_.Id -Force } }

$startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
Remove-Item (Join-Path $startMenu 'SofaOS.lnk'), (Join-Path $startMenu 'SofaOS – Bildschirme zurücksetzen.lnk'), `
  (Join-Path ([Environment]::GetFolderPath('Desktop')) 'SofaOS.lnk') -ErrorAction SilentlyContinue
Remove-Item 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SofaOS' -Recurse -ErrorAction SilentlyContinue
if ($RemoveData) { Remove-Item (Join-Path $env:APPDATA 'SofaOS') -Recurse -Force -ErrorAction SilentlyContinue }

# Programmordner löschen, sobald dieses Skript beendet ist
Start-Process cmd.exe -ArgumentList "/c timeout /t 2 /nobreak >nul & rmdir /s /q `"$dest`"" -WindowStyle Hidden
'SofaOS wurde deinstalliert.'
