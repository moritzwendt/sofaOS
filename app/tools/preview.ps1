# Fensterlose Sichtprüfung (nur Debug-Build): rendert die Oberfläche in den Speicher und speichert ein PNG.
# Öffnet kein Fenster, startet keine Apps (DRY_RUN) und sperrt/beendet nichts.
#   .\tools\preview.ps1 start "ps,wait,right"     → target\preview\start.png
#   .\tools\preview.ps1 tafel "" -Desk            → Schreibtisch-Tafel (2560 × 1440)
#   .\tools\preview.ps1 oeffnen "ps,wait,right,a" -Frames 8:90
#       → Bildfolge: 8 Bilder im Abstand von 90 ms ab der letzten Taste (oeffnen_00.png …) und ein Übersichtsbild
#         oeffnen-folge.png (4 je Reihe, verkleinert). Die Zeit läuft dabei auf einer eigenen Uhr – genau, egal wie
#         langsam das Zeichnen ist.
# Tasten (Komma-getrennt): up down left right a b x y lb rb lt rt start select ls home, Kombis mit +,
#   ps (DualSense verbunden + Controller-Modus), pad (Controller-Modus), wait (2,8 s warten),
#   text:abc (tippen), games (Spiele-Ordner), switch (Umschalter), desk-settings, desk-cat:N,
#   design (Design-Menü), settings, bookmarks, look:N (Design N anzeigen, ohne zu speichern – 1 = Frutiger Aero)
#   apps (erfundene offene Fenster: 2× YouTube, 3× Brave), settle:N (Bild schon N ms nach der letzten Taste),
#   pause:N (N ms laufen lassen, z. B. "…,return,pause:150,right" = Taste mitten in der Rückkehr)
#   launch (App-Start aus der Leiste, YouTube), launch-end (Karte wird Bildschirm, SofaOS „weg“), return (zurück aus der App)
#   intro (Startanimation des angezeigten Designs, z. B. "look:2,ps,wait,intro" -Frames 16:280)
# -Sparsam: wie „Animationen: sparsam“ (ohne Seifenblasen u. Ä.)
# Vorsicht: Tastenfolgen, die etwas öffnen würden, sind dank DRY_RUN harmlos – trotzdem sparsam damit sein.
param([Parameter(Mandatory)][string]$Name, [string]$Keys = '', [switch]$Desk, [string]$Frames = '', [switch]$Sparsam)
$app = Split-Path -Parent $PSScriptRoot
$dir = Join-Path $app 'target\preview'
New-Item -ItemType Directory -Force $dir | Out-Null
$exe = Join-Path $app 'target\debug\SofaOS.exe'
if (-not (Test-Path $exe)) { "Kein Debug-Build – erst .\tools\build.ps1"; exit 1 }
$bmp = Join-Path $dir "$Name.bmp"; $png = Join-Path $dir "$Name.png"
Get-ChildItem $dir -Filter "$($Name)_*.png" -ErrorAction SilentlyContinue | Remove-Item
$env:SOFAOS_SNAPSHOT = $bmp
$env:SOFAOS_KEYS = $Keys
$env:SOFAOS_FRAMES = $Frames
# eigene Testdaten statt der echten Einstellungen
$env:SOFAOS_DATA = Join-Path $dir 'testdata'
if ($Desk) { $env:SOFAOS_DESK = '1' } else { Remove-Item Env:SOFAOS_DESK -ErrorAction SilentlyContinue }
if ($Sparsam) { $env:SOFAOS_SPARSAM = '1' } else { Remove-Item Env:SOFAOS_SPARSAM -ErrorAction SilentlyContinue }
$err = Join-Path $dir 'preview.err'
Start-Process -FilePath $exe -NoNewWindow -PassThru -Wait -RedirectStandardError $err | Out-Null
Remove-Item Env:SOFAOS_FRAMES -ErrorAction SilentlyContinue
Add-Type -AssemblyName System.Drawing

function Save-Png($from, $to) {
    $i = [System.Drawing.Image]::FromFile($from); $i.Save($to, [System.Drawing.Imaging.ImageFormat]::Png); $i.Dispose()
    Remove-Item $from
}

if ($Frames) {
    $list = @(Get-ChildItem $dir -Filter "$($Name)_*.bmp" | Sort-Object Name)
    if ($list.Count -eq 0) { 'keine Bilder'; Get-Content $err -Tail 15; exit 1 }
    # Übersicht: 4 je Reihe, je 480 × 270, mit Nummer
    $cols = 4; $w = 480; $h = 270
    $rows = [math]::Ceiling($list.Count / $cols)
    $sheet = New-Object System.Drawing.Bitmap ($cols * $w), ($rows * $h)
    $g = [System.Drawing.Graphics]::FromImage($sheet)
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $font = New-Object System.Drawing.Font 'Segoe UI', 14
    for ($k = 0; $k -lt $list.Count; $k++) {
        $i = [System.Drawing.Image]::FromFile($list[$k].FullName)
        $x = ($k % $cols) * $w; $y = [math]::Floor($k / $cols) * $h
        $g.DrawImage($i, $x, $y, $w, $h); $i.Dispose()
        $g.DrawString("$k", $font, [System.Drawing.Brushes]::Yellow, ($x + 6), ($y + 4))
        Save-Png $list[$k].FullName ($list[$k].FullName -replace '\.bmp$', '.png')
    }
    $g.Dispose()
    $out = Join-Path $dir "$Name-folge.png"
    $sheet.Save($out, [System.Drawing.Imaging.ImageFormat]::Png); $sheet.Dispose()
    "ok $out ($($list.Count) Bilder)"
} elseif (Test-Path $bmp) {
    Save-Png $bmp $png
    "ok $png"
} else {
    'kein Bild'; Get-Content $err -Tail 15
}
