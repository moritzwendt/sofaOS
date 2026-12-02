# Fensterlose Sichtprüfung (nur Debug-Build): rendert die Oberfläche in den Speicher und speichert ein PNG.
# Öffnet kein Fenster, startet keine Apps (DRY_RUN) und sperrt/beendet nichts.
#   .\tools\preview.ps1 start "ps,wait,right"     → target\preview\start.png
#   .\tools\preview.ps1 tafel "" -Desk            → Schreibtisch-Tafel (2560 × 1440)
# Tasten (Komma-getrennt): up down left right a b x y lb rb lt rt start select ls home, Kombis mit +,
#   ps (DualSense verbunden + Controller-Modus), pad (Controller-Modus), wait (2,8 s warten),
#   text:abc (tippen), games (Spiele-Ordner), switch (Umschalter), desk-settings, desk-cat:N
# Vorsicht: Tastenfolgen, die etwas öffnen würden, sind dank DRY_RUN harmlos – trotzdem sparsam damit sein.
param([Parameter(Mandatory)][string]$Name, [string]$Keys = '', [switch]$Desk)
$app = Split-Path -Parent $PSScriptRoot
$dir = Join-Path $app 'target\preview'
New-Item -ItemType Directory -Force $dir | Out-Null
$exe = Join-Path $app 'target\debug\SofaOS.exe'
if (-not (Test-Path $exe)) { "Kein Debug-Build – erst .\tools\build.ps1"; exit 1 }
$bmp = Join-Path $dir "$Name.bmp"; $png = Join-Path $dir "$Name.png"
$env:SOFAOS_SNAPSHOT = $bmp
$env:SOFAOS_KEYS = $Keys
# eigene Testdaten statt der echten Einstellungen
$env:SOFAOS_DATA = Join-Path $dir 'testdata'
if ($Desk) { $env:SOFAOS_DESK = '1' } else { Remove-Item Env:SOFAOS_DESK -ErrorAction SilentlyContinue }
$err = Join-Path $dir 'preview.err'
Start-Process -FilePath $exe -NoNewWindow -PassThru -Wait -RedirectStandardError $err | Out-Null
Add-Type -AssemblyName System.Drawing
if (Test-Path $bmp) {
    $i = [System.Drawing.Image]::FromFile($bmp); $i.Save($png, [System.Drawing.Imaging.ImageFormat]::Png); $i.Dispose()
    Remove-Item $bmp
    "ok $png"
} else {
    'kein Bild'; Get-Content $err -Tail 15
}
