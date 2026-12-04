# Schonend bauen: niedrigste Priorität, nur 2 Kerne – ein laufendes Spiel soll nichts merken.
# Bricht ab, wenn gerade ein Spiel läuft (ein Build hat schon einmal den RAM erschöpft und ein Spiel abstürzen lassen).
#   .\tools\build.ps1            Debug-Build (für die fensterlose Prüfung)
#   .\tools\build.ps1 -Release   Release-Build (zum Installieren)
#   -Force                       trotz laufendem Spiel bzw. knappem Speicher bauen (nur wenn der User es ausdrücklich will)
# Speicher: vorher müssen genug GB frei sein, und wird es während des Builds knapp (unter 1,5 GB), bricht er ab –
# auch mit -Force. Am 2026-12-04 war der Speicher schon erschöpft (andere Programme stürzten ab),
# der Release-Build lief trotzdem, kurz danach fiel beim Neustart von SofaOS der Grafiktreiber aus.
param([switch]$Release, [switch]$Force)
$app = Split-Path -Parent $PSScriptRoot
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"

# Läuft ein Spiel? (alles aus …\steamapps\common\, außer Werkzeugen wie Wallpaper Engine, das bei ihm dauerhaft läuft)
$games = Get-Process | Where-Object {
    ($_.Path -match '\\steamapps\\common\\' -and $_.Path -notmatch '\\(wallpaper_engine|blender|crosshair x|crosshair v2)\\') -or $_.Name -eq 'cs2'
}
if ($games -and -not $Force) { "Abgebrochen – es läuft ein Spiel: " + (($games.Name | Sort-Object -Unique) -join ', '); exit 1 }

# Frei zusagbarer Speicher in GB (Arbeitsspeicher + Auslagerungsdatei, was Windows noch vergeben kann)
function Get-FreeGB { (Get-CimInstance Win32_OperatingSystem).FreeVirtualMemory / 1MB }
$need = if ($Release) { 4 } else { 3 }   # Release: LTO mit einer Codegen-Einheit braucht zeitweise mehrere GB
$free = Get-FreeGB
if ($free -lt $need -and -not $Force) { "Abgebrochen – zu wenig freier Speicher ({0:N1} GB frei, nötig etwa {1} GB)" -f $free, $need; exit 1 }

$out = Join-Path $app 'target'
New-Item -ItemType Directory -Force $out | Out-Null
$log = Join-Path $out 'build.log'
$a = @('build', '-j', '2')
if ($Release) { $a += '--release' }
$p = Start-Process -FilePath 'cargo' -ArgumentList $a -WorkingDirectory $app -NoNewWindow -PassThru -RedirectStandardError $log
$null = $p.Handle   # sonst liefert ExitCode später nichts
try { $p.PriorityClass = 'Idle' } catch {}
# Während des Builds wachen: lieber den Build abbrechen als andere Programme oder den Grafiktreiber
$low = $false
while (-not $p.WaitForExit(2000)) {
    if ((Get-FreeGB) -lt 1.5) { & taskkill.exe /T /F /PID $p.Id | Out-Null; $low = $true; break }
}
$p.WaitForExit()
if ($low) { 'Abgebrochen – der Speicher wurde knapp (unter 1,5 GB frei)'; exit 1 }
Get-Content $log | Select-String -Pattern '^(error|warning)|Finished' -Context 0, 8 | Select-Object -First 15 | ForEach-Object { $_.ToString() }
"Exitcode: " + $p.ExitCode
exit $p.ExitCode
