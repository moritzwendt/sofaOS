# Erzeugt das Icon-Set in ui\icons: 24er-Raster, Kontur 1.8, runde Enden. Farbe setzt Slint per colorize.
# Neue Icons hier ergänzen und in ui\theme.slint (Icons.list) mit Nummer eintragen.
$dir = Join-Path (Split-Path -Parent $PSScriptRoot) 'ui\icons'
function P($deg, $r) { $a = $deg * [Math]::PI / 180; $x = 12 + $r * [Math]::Sin($a); $y = 12 - $r * [Math]::Cos($a); return ('{0:0.##} {1:0.##}' -f $x, $y).Replace(',', '.') }
$rin = 7.0; $rout = 9.3; $gear = ''
for ($k = 0; $k -lt 8; $k++) { $a = $k * 45
  if ($k -eq 0) { $gear += 'M' + (P ($a - 13) $rin) }
  $gear += ' L' + (P ($a - 7.5) $rout) + ' L' + (P ($a + 7.5) $rout) + ' L' + (P ($a + 13) $rin)
  $gear += " A$rin $rin 0 0 1 " + (P ($a + 45 - 13) $rin) }
$gear += 'Z'

$S = 'fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"'
$F = 'fill="#fff" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"'
$icons = [ordered]@{
  'pad'       = "<path $S d='M7.2 6.5h9.6A5.2 5.2 0 0 1 22 11.7v1.9c0 2.4-1.7 4.1-3.8 4.1-1.4 0-2.3-.7-3-1.7l-.9-1.4H9.7l-.9 1.4c-.7 1-1.6 1.7-3 1.7C3.7 17.7 2 16 2 13.6v-1.9a5.2 5.2 0 0 1 5.2-5.2z'/><path $S d='M7.5 9.6v3.6M5.7 11.4h3.6'/><circle cx='16' cy='10.4' r='1.05' fill='#fff'/><circle cx='18' cy='12.6' r='1.05' fill='#fff'/>"
  'video'     = "<rect $S x='2.5' y='5' width='19' height='14' rx='4.2'/><path $F d='M10.2 9.3v5.4l4.6-2.7z'/>"
  'globe'     = "<circle $S cx='12' cy='12' r='9'/><path $S d='M3.3 12h17.4M12 3c2.4 2.5 3.7 5.5 3.7 9s-1.3 6.5-3.7 9c-2.4-2.5-3.7-5.5-3.7-9S9.6 5.5 12 3z'/>"
  'note'      = "<path $S d='M9 17.5V6l11-2.2v11.4'/><circle $S cx='6.3' cy='17.6' r='2.7'/><circle $S cx='17.3' cy='15.3' r='2.7'/>"
  'gear'      = "<path $S d='$gear'/><circle $S cx='12' cy='12' r='2.9'/>"
  'power'     = "<path $S d='M12 3.2v8'/><path $S d='M6.6 6.4a7.9 7.9 0 1 0 10.8 0'/>"
  'bookmark'  = "<path $S d='M7 3.5h10a1.5 1.5 0 0 1 1.5 1.5v15.6l-6.5-4.4-6.5 4.4V5A1.5 1.5 0 0 1 7 3.5z'/>"
  'search'    = "<circle $S cx='10.6' cy='10.6' r='6.6'/><path $S d='M15.4 15.4l5.1 5.1'/>"
  'play'      = "<path $F d='M8 5.2v13.6L18.8 12z'/>"
  'pause'     = "<rect $F x='6.4' y='5.2' width='3.6' height='13.6' rx='.8'/><rect $F x='14' y='5.2' width='3.6' height='13.6' rx='.8'/>"
  'next'      = "<path $F d='M5.5 6.2v11.6l8.6-5.8z'/><path $S d='M18 6v12'/>"
  'prev'      = "<path $F d='M18.5 6.2v11.6l-8.6-5.8z'/><path $S d='M6 6v12'/>"
  'lock'      = "<rect $S x='4.8' y='10.5' width='14.4' height='10' rx='2.6'/><path $S d='M8.2 10.5V7.6a3.8 3.8 0 0 1 7.6 0v2.9'/>"
  'moon'      = "<path $S d='M20 14.6A8.4 8.4 0 0 1 9.4 4a8.4 8.4 0 1 0 10.6 10.6z'/>"
  'restart'   = "<path $S d='M20 12a8 8 0 1 1-2.5-5.8'/><path $S d='M20.2 3.8v4.8h-4.8'/>"
  'exit'      = "<path $S d='M10 4H6.5A2.5 2.5 0 0 0 4 6.5v11A2.5 2.5 0 0 0 6.5 20H10'/><path $S d='M15.5 8l4 4-4 4M19.5 12H9.5'/>"
  'lan'       = "<rect $S x='9' y='3' width='6' height='5' rx='1.2'/><rect $S x='3' y='16' width='6' height='5' rx='1.2'/><rect $S x='15' y='16' width='6' height='5' rx='1.2'/><path $S d='M12 8v4M6 16v-1.6A2.4 2.4 0 0 1 8.4 12h7.2a2.4 2.4 0 0 1 2.4 2.4V16'/>"
  'shift'     = "<path $S d='M12 3.8l8 8.2h-4.4v7.2H8.4V12H4z'/>"
  'backspace' = "<path $S d='M8.6 5h11A1.9 1.9 0 0 1 21.5 6.9v10.2a1.9 1.9 0 0 1-1.9 1.9h-11L2.8 12z'/><path $S d='M12.2 9.3l5.4 5.4M17.6 9.3l-5.4 5.4'/>"
  'space'     = "<path $S d='M3.5 9.5v4.5h17V9.5'/>"
  'ps-cross'  = "<path $S d='M6.5 6.5l11 11M17.5 6.5l-11 11'/>"
  'ps-circle' = "<circle $S cx='12' cy='12' r='6.8'/>"
  'ps-square' = "<rect $S x='5.6' y='5.6' width='12.8' height='12.8' rx='1.2'/>"
  'ps-triangle' = "<path $S d='M12 4.8l7.4 12.8H4.6z'/>"
  'ps-face'   = "<circle $S cx='12' cy='5.2' r='2.4'/><circle $S cx='18.8' cy='12' r='2.4'/><circle $S cx='12' cy='18.8' r='2.4'/><circle $S cx='5.2' cy='12' r='2.4'/>"
  'home'      = "<circle $S cx='12' cy='12' r='8.2'/><circle cx='12' cy='12' r='3.4' fill='#fff'/>"
  'library'   = "<rect $S x='3.5' y='3.5' width='7.2' height='7.2' rx='2'/><rect $S x='13.3' y='3.5' width='7.2' height='7.2' rx='2'/><rect $S x='3.5' y='13.3' width='7.2' height='7.2' rx='2'/><rect $S x='13.3' y='13.3' width='7.2' height='7.2' rx='2'/>"
  'steam'     = "<rect $S x='3' y='4' width='18' height='12.5' rx='2.4'/><path $S d='M8.5 20h7M12 16.5V20'/><path $F d='M10.4 7.8v4.9l4.2-2.45z'/>"
  'close'     = "<path $S d='M6.5 6.5l11 11M17.5 6.5l-11 11'/>"
}
foreach ($k in $icons.Keys) {
  $svg = "<svg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24'>" + $icons[$k] + "</svg>"
  [IO.File]::WriteAllText((Join-Path $dir "$k.svg"), $svg, (New-Object Text.UTF8Encoding $false))
}
"geschrieben: " + $icons.Count
