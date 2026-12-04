# Laufendes SofaOS sauber schließen, neue Release-Version installieren und wieder starten.
# Nur auf ausdrücklichen Wunsch ausführen: Der Start schaltet den Fernseher zu und macht ihn zum Hauptbildschirm.
#   .\tools\reinstall.ps1            installiert target\release\SofaOS.exe (vorher .\tools\build.ps1 -Release)
#   .\tools\reinstall.ps1 -NoStart   nur beenden + installieren
#   -Force                           auch ohne erkannten Fernseher bzw. bei knappem Speicher starten
# Vor dem Start wird geprüft (Grafiktreiber, Speicher, Fernseher) – sonst lieber nicht starten. Am 2026-12-04 ist
# der Grafiktreiber beim sofortigen Neustart ausgefallen (Speicher war knapp, Bildschirme noch im Umbau): kein Bild
# bis zum Neustart des PCs.
param([switch]$NoStart, [switch]$Force)
$app = Split-Path -Parent $PSScriptRoot

# Sauber schließen = wie Alt+F4: SofaOS stellt dabei die Bildschirme wieder her (nie hart beenden)
if (Get-Process SofaOS -ErrorAction SilentlyContinue) {
    Add-Type -Namespace SofaTools -Name User32 -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindowW(string c, string t);
[DllImport("user32.dll")] public static extern bool PostMessageW(System.IntPtr h, uint m, System.IntPtr w, System.IntPtr l);
'@
    # [NullString]::Value statt $null – sonst kommt "" als Fensterklasse an und nichts wird gefunden
    $h = [SofaTools.User32]::FindWindowW([NullString]::Value, 'SofaOS')
    if ($h -ne [IntPtr]::Zero) { [SofaTools.User32]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
    $p = Get-Process SofaOS -ErrorAction SilentlyContinue
    if ($p -and -not $p.WaitForExit(15000)) { 'SofaOS reagiert nicht aufs Schließen – abgebrochen (nicht hart beenden).'; exit 1 }
    'SofaOS beendet'
    # SofaOS hat beim Beenden die Bildschirme zurückgestellt – Windows Zeit für den Umbau lassen
    Start-Sleep -Seconds 4
}

& (Join-Path $app 'install.ps1') -NoBuild
if ($LASTEXITCODE) { exit $LASTEXITCODE }
if ($NoStart) { exit 0 }

$dest = Join-Path $env:LOCALAPPDATA 'Programs\SofaOS'
$exe = Join-Path $dest 'SofaOS.exe'

# 1. Grafiktreiber gesund? (Code 31 o. Ä. → nur ein Neustart des PCs hilft; SofaOS würde es nur schlimmer machen)
$bad = @(Get-PnpDevice -Class Display -PresentOnly -ErrorAction SilentlyContinue | Where-Object { $_.Status -ne 'OK' })
if ($bad.Count) { 'Nicht gestartet – Grafiktreiber meldet einen Fehler: ' + ($bad.FriendlyName -join ', ') + ' (PC neu starten)'; exit 2 }

# 2. Genug Speicher? (frei zusagbarer Speicher; darunter wird es für Treiber und Programme eng)
$freeGB = (Get-CimInstance Win32_OperatingSystem).FreeVirtualMemory / 1MB
if ($freeGB -lt 2 -and -not $Force) { 'Nicht gestartet – zu wenig freier Speicher ({0:N1} GB)' -f $freeGB; exit 3 }

# 3. Bildschirme ansprechbar und Fernseher da? (--list-displays ändert nichts; ohne Fernseher würde SofaOS im
#    Vollbild auf dem Schreibtisch-Monitor starten)
$list = (& $exe --list-displays | Out-String).Trim()
if (-not $list) { 'Nicht gestartet – Bildschirme lassen sich nicht abfragen (Grafiktreiber?)'; exit 4 }
if ($list -notmatch 'Fernseher:' -and -not $Force) { "Nicht gestartet – kein Fernseher erkannt (aus?):`n$list"; exit 5 }

Start-Process -FilePath $exe -WorkingDirectory $dest
Start-Sleep -Seconds 6
Get-Content (Join-Path $env:APPDATA 'SofaOS\sofaos.log') -Tail 10 -Encoding UTF8
