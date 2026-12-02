# Schonend bauen: niedrigste Priorität, nur 2 Kerne – ein laufendes Spiel soll nichts merken.
# Bricht ab, wenn gerade ein Spiel läuft (ein Build hat schon einmal den RAM erschöpft und ein Spiel abstürzen lassen).
#   .\tools\build.ps1            Debug-Build (für die fensterlose Prüfung)
#   .\tools\build.ps1 -Release   Release-Build (zum Installieren)
#   -Force                       trotz laufendem Spiel bauen (nur wenn der User es ausdrücklich will)
param([switch]$Release, [switch]$Force)
$app = Split-Path -Parent $PSScriptRoot
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"

# Läuft ein Spiel? (alles aus …\steamapps\common\, außer Werkzeugen wie Wallpaper Engine, das bei ihm dauerhaft läuft)
$games = Get-Process | Where-Object {
    ($_.Path -match '\\steamapps\\common\\' -and $_.Path -notmatch '\\(wallpaper_engine|blender|crosshair x|crosshair v2)\\') -or $_.Name -eq 'cs2'
}
if ($games -and -not $Force) { "Abgebrochen – es läuft ein Spiel: " + (($games.Name | Sort-Object -Unique) -join ', '); exit 1 }

$out = Join-Path $app 'target'
New-Item -ItemType Directory -Force $out | Out-Null
$log = Join-Path $out 'build.log'
$a = @('build', '-j', '2')
if ($Release) { $a += '--release' }
$p = Start-Process -FilePath 'cargo' -ArgumentList $a -WorkingDirectory $app -NoNewWindow -PassThru -RedirectStandardError $log
$null = $p.Handle   # sonst liefert ExitCode später nichts
try { $p.PriorityClass = 'Idle' } catch {}
$p.WaitForExit()
Get-Content $log | Select-String -Pattern '^(error|warning)|Finished' -Context 0, 8 | Select-Object -First 15 | ForEach-Object { $_.ToString() }
"Exitcode: " + $p.ExitCode
exit $p.ExitCode
