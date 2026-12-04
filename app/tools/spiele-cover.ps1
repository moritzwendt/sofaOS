# Erzeugt spiele\<spiel>\cover.png aus index.html#cover – mit Brave bzw. Edge ohne Fenster (headless),
# eigenes Wegwerf-Profil unter target\. Das Spiel zeichnet sein Cover selbst (Funktion cover im spiel.js).
#   .\tools\spiele-cover.ps1             alle Spiele
#   .\tools\spiele-cover.ps1 schlange    nur eins
param([string]$Spiel = '')
$app = Split-Path -Parent $PSScriptRoot
$browser = @(
    "$env:ProgramFiles\BraveSoftware\Brave-Browser\Application\brave.exe",
    "${env:ProgramFiles(x86)}\BraveSoftware\Brave-Browser\Application\brave.exe",
    "$env:LOCALAPPDATA\BraveSoftware\Brave-Browser\Application\brave.exe",
    "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $browser) { 'Kein Browser gefunden (Brave oder Edge)'; exit 1 }
$profil = Join-Path $app 'target\cover-profil'
$spiele = Get-ChildItem (Join-Path $app 'spiele') -Directory |
    Where-Object { $_.Name -notlike '_*' -and (Test-Path (Join-Path $_.FullName 'index.html')) -and (-not $Spiel -or $_.Name -eq $Spiel) }
foreach ($d in $spiele) {
    $url = ([Uri](Join-Path $d.FullName 'index.html')).AbsoluteUri + '#cover'
    $out = Join-Path $d.FullName 'cover.png'
    if (Test-Path $out) { Remove-Item $out }
    # Kachel in SofaOS: 266 × 399 – doppelt so groß rendern, SofaOS verkleinert sauber
    $a = @('--headless=new', '--disable-gpu', '--hide-scrollbars', '--no-first-run', '--mute-audio',
        "--user-data-dir=$profil", '--window-size=532,798', '--force-device-scale-factor=1',
        "--screenshot=$out", $url)
    $p = Start-Process -FilePath $browser -ArgumentList $a -PassThru -WindowStyle Hidden
    # nicht ewig warten: hängt der Browser, nur die Prozesse mit dem Wegwerf-Profil beenden
    if (-not $p.WaitForExit(30000)) {
        Get-CimInstance Win32_Process -Filter "Name='$(Split-Path $browser -Leaf)'" | Where-Object { $_.CommandLine -like "*cover-profil*" } |
            ForEach-Object { Stop-Process -Id $_.ProcessId -ErrorAction SilentlyContinue }
    }
    if (Test-Path $out) { "ok  $($d.Name)" } else { "FEHLT  $($d.Name)" }
}
