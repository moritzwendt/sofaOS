# Laufendes SofaOS sauber schließen, neue Release-Version installieren und wieder starten.
# Nur auf ausdrücklichen Wunsch ausführen: Der Start schaltet den Fernseher zu und macht ihn zum Hauptbildschirm.
#   .\tools\reinstall.ps1            installiert target\release\SofaOS.exe (vorher .\tools\build.ps1 -Release)
#   .\tools\reinstall.ps1 -NoStart   nur beenden + installieren
param([switch]$NoStart)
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
}

& (Join-Path $app 'install.ps1') -NoBuild
if ($LASTEXITCODE) { exit $LASTEXITCODE }

if (-not $NoStart) {
    $dest = Join-Path $env:LOCALAPPDATA 'Programs\SofaOS'
    Start-Process -FilePath (Join-Path $dest 'SofaOS.exe') -WorkingDirectory $dest
    Start-Sleep -Seconds 5
    Get-Content (Join-Path $env:APPDATA 'SofaOS\sofaos.log') -Tail 8
}
