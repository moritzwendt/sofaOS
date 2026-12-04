# Erzeugt die Icon-Sätze: ui\icons (Linie: 24er-Raster, Kontur 1.8, runde Enden; Farbe setzt Slint per colorize)
# ui\icons\aero (Glas-Glyphen und Marken-Logos für „Frutiger Aero“) und ui\icons\orient (feine Linie für „Orient“).
# Neue Icons hier ergänzen und in ui\theme.slint (Icons.line, Icons.aero, Icons.orient) mit Nummer eintragen.
$dir = Join-Path (Split-Path -Parent $PSScriptRoot) 'ui\icons'
function P($deg, $r) { $a = $deg * [Math]::PI / 180; $x = 12 + $r * [Math]::Sin($a); $y = 12 - $r * [Math]::Cos($a); return ('{0:0.##} {1:0.##}' -f $x, $y).Replace(',', '.') }
$rin = 7.0; $rout = 9.3; $gear = ''
for ($k = 0; $k -lt 8; $k++) { $a = $k * 45
  if ($k -eq 0) { $gear += 'M' + (P ($a - 13) $rin) }
  $gear += ' L' + (P ($a - 7.5) $rout) + ' L' + (P ($a + 7.5) $rout) + ' L' + (P ($a + 13) $rin)
  $gear += " A$rin $rin 0 0 1 " + (P ($a + 45 - 13) $rin) }
$gear += 'Z'

# Alle Glyphen mit wählbarem Strich ($S) und Füllung ($F); kleine Punkte nutzen fill='#fff' (wird je Satz ersetzt)
function Get-Glyphs($S, $F) { [ordered]@{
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
  'arcade'    = "<path $S d='M5 15.5h14a2 2 0 0 1 2 2v.9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-.9a2 2 0 0 1 2-2z'/><path $S d='M12 15.5V10'/><circle $S cx='12' cy='6.9' r='3.1'/><circle cx='17.2' cy='14.2' r='1.2' fill='#fff'/>"
  'speaker'   = "<path $S d='M4 9.4h3.2L12 5.4v13.2l-4.8-4H4z'/><path $S d='M15.6 9a4.2 4.2 0 0 1 0 6M18.3 6.4a7.8 7.8 0 0 1 0 11.2'/>"
  'timer'     = "<circle $S cx='12' cy='13.2' r='7.6'/><path $S d='M12 13.2V9.2M9.6 2.8h4.8M18.4 6.6l1.4-1.4'/>"
  'headphones' = "<path $S d='M4 14.6v-2.3a8 8 0 0 1 16 0v2.3'/><rect $S x='3.2' y='13.6' width='4.6' height='6.6' rx='1.8'/><rect $S x='16.2' y='13.6' width='4.6' height='6.6' rx='1.8'/>"
  'screens'   = "<rect $S x='3' y='4' width='18' height='12' rx='2.2'/><path $S d='M9 20h6M12 16v4'/><path $S d='M8.4 10h7.2M12.9 7.3l2.7 2.7-2.7 2.7'/>"
  'sun'       = "<circle $S cx='12' cy='12' r='4'/><path $S d='M12 2.8V5M12 19v2.2M2.8 12H5M19 12h2.2M5.5 5.5l1.6 1.6M16.9 16.9l1.6 1.6M5.5 18.5l1.6-1.6M16.9 7.1l1.6-1.6'/>"
  'cloud'     = "<path $S d='M7 18.5h10.2a4 4 0 0 0 .6-8 5.6 5.6 0 0 0-10.9 1.4A3.3 3.3 0 0 0 7 18.5z'/>"
  'rain'      = "<path $S d='M7 15h10.2a3.6 3.6 0 0 0 .6-7.2 5.2 5.2 0 0 0-10.1 1.3A3 3 0 0 0 7 15z'/><path $S d='M8.6 18l-1 2.4M12.6 18l-1 2.4M16.6 18l-1 2.4'/>"
  'snow'      = "<path $S d='M7 15h10.2a3.6 3.6 0 0 0 .6-7.2 5.2 5.2 0 0 0-10.1 1.3A3 3 0 0 0 7 15z'/><circle cx='8' cy='19' r='1.1' fill='#fff'/><circle cx='12' cy='20.6' r='1.1' fill='#fff'/><circle cx='16' cy='19' r='1.1' fill='#fff'/>"
  'fog'       = "<path $S d='M4 8.5h16M6.5 12.5h11M4 16.5h16'/>"
  'storm'     = "<path $S d='M7 15h10.2a3.6 3.6 0 0 0 .6-7.2 5.2 5.2 0 0 0-10.1 1.3A3 3 0 0 0 7 15z'/><path $S d='M13 15.6l-2.4 3.2h3l-2.4 3.2'/>"
  'partly'    = "<path $S d='M9.2 3.6v1.5M3.4 9.6h1.5M5 5.4l1.1 1.1M13.4 5.4l-1.1 1.1'/><path $S d='M6.4 11.8a3.3 3.3 0 0 1 5.9-2.7'/><path $S d='M8.6 19.6h9.2a3.5 3.5 0 0 0 .5-7 4.9 4.9 0 0 0-9.5 1.2 2.9 2.9 0 0 0-.2 5.8z'/>"
  'palette'   = "<path $S d='M12 3.2a8.8 8.8 0 0 0 0 17.6c1.2 0 1.9-.8 1.9-1.8 0-.5-.2-.9-.5-1.3-.3-.4-.5-.8-.5-1.3 0-1 .8-1.8 1.8-1.8h2a4.1 4.1 0 0 0 4.1-4.1c0-4.1-3.9-7.3-8.8-7.3z'/><circle cx='7.4' cy='11.6' r='1.3' fill='#fff'/><circle cx='9.6' cy='7.4' r='1.3' fill='#fff'/><circle cx='14.4' cy='7.4' r='1.3' fill='#fff'/><circle cx='17' cy='11' r='1.3' fill='#fff'/>"
} }
function Write-Svg($path, $body) {
  $svg = "<svg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24'>" + $body + "</svg>"
  [IO.File]::WriteAllText($path, $svg, (New-Object Text.UTF8Encoding $false))
}

# Satz „Linie“: einfarbig weiß, Slint färbt per colorize
$line = Get-Glyphs 'fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"' 'fill="#fff" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"'
foreach ($k in $line.Keys) { Write-Svg (Join-Path $dir "$k.svg") $line[$k] }

# Satz „Aero“ (Design Frutiger Aero): Glas-Glyphe – Verlauf weiß → eisblau, darunter ein dunkler, leicht
# versetzter Schatten. Wird nicht eingefärbt. Keine SVG-Filter (Slints resvg ist ohne Filter gebaut).
$aero = Join-Path $dir 'aero'
New-Item -ItemType Directory -Force $aero | Out-Null
$ink = '#062F5C'
$shadow = Get-Glyphs "fill=`"none`" stroke=`"$ink`" stroke-width=`"3`" stroke-linecap=`"round`" stroke-linejoin=`"round`"" "fill=`"$ink`" stroke=`"$ink`" stroke-width=`"2.8`" stroke-linejoin=`"round`""
$glass = Get-Glyphs 'fill="none" stroke="url(#g)" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"' 'fill="url(#g)" stroke="url(#g)" stroke-width="1.6" stroke-linejoin="round"'
$defs = "<defs><linearGradient id='g' gradientUnits='userSpaceOnUse' x1='0' y1='3' x2='0' y2='21'><stop offset='0' stop-color='#ffffff'/><stop offset='.5' stop-color='#F2FBFF'/><stop offset='1' stop-color='#AEE3FF'/></linearGradient></defs>"
foreach ($k in $glass.Keys) {
  $sh = $shadow[$k].Replace("'#fff'", "'$ink'")
  $gl = $glass[$k].Replace("'#fff'", "'url(#g)'")
  Write-Svg (Join-Path $aero "$k.svg") ($defs + "<g transform='translate(0 .8)' opacity='.4'>$sh</g>" + $gl)
}

# Aero: Marken-Logos statt Glyphen für YouTube, Web (Glas-Globus), Musik (Spotify) und Steam – bunt, glänzend
# (Glanzlicht oben, dunkler Schatten darunter), werden nicht eingefärbt. In Kacheln größer (Icons.logo in theme.slint).
$gloss = "<linearGradient id='gl' gradientUnits='userSpaceOnUse' x1='0' y1='2.4' x2='0' y2='12.2'><stop offset='0' stop-color='#fff' stop-opacity='.82'/><stop offset='1' stop-color='#fff' stop-opacity='.05'/></linearGradient>"
$dome = "<ellipse cx='12' cy='7.1' rx='6.9' ry='4.4' fill='url(#gl)'/>"
$logos = [ordered]@{
  'video' = "<defs>$gloss<linearGradient id='r' gradientUnits='userSpaceOnUse' x1='0' y1='4.6' x2='0' y2='19.2'><stop offset='0' stop-color='#FF6B5E'/><stop offset='.45' stop-color='#F2190F'/><stop offset='1' stop-color='#B50905'/></linearGradient><linearGradient id='w' gradientUnits='userSpaceOnUse' x1='0' y1='8.6' x2='0' y2='15.8'><stop offset='0' stop-color='#fff'/><stop offset='1' stop-color='#E6ECF2'/></linearGradient></defs>" +
    "<rect x='1.6' y='5.4' width='20.8' height='14.6' rx='4.6' fill='#3A0402' opacity='.35'/>" +
    "<rect x='1.6' y='4.6' width='20.8' height='14.6' rx='4.6' fill='url(#r)' stroke='#8C0703' stroke-width='.4'/>" +
    "<path d='M6 5.1h12a3.9 3.9 0 0 1 3.9 3.9v1.3c-3 1.5-6.2 2-9.9 2s-6.9-.5-9.9-2V9A3.9 3.9 0 0 1 6 5.1z' fill='url(#gl)'/>" +
    "<path d='M9.9 8.7v7l6-3.5z' fill='url(#w)' stroke='url(#w)' stroke-width='.7' stroke-linejoin='round'/>"
  'globe' = "<defs>$gloss<radialGradient id='s' gradientUnits='userSpaceOnUse' cx='9.2' cy='8.2' r='12.5'><stop offset='0' stop-color='#A8EBFF'/><stop offset='.45' stop-color='#2C9BEA'/><stop offset='1' stop-color='#0A3C90'/></radialGradient><linearGradient id='l' gradientUnits='userSpaceOnUse' x1='0' y1='4' x2='0' y2='20'><stop offset='0' stop-color='#A6EE62'/><stop offset='1' stop-color='#2B962B'/></linearGradient></defs>" +
    "<circle cx='12' cy='12.8' r='9.6' fill='#021838' opacity='.35'/>" +
    "<circle cx='12' cy='12' r='9.6' fill='url(#s)' stroke='#0A3A80' stroke-width='.4'/>" +
    "<path d='M6.1 6.2c1.3-.9 2.9-1.3 4.2-1 .5.8-.3 1.6.4 2.3.8.7 2.1.2 2.4 1.3.3 1-.9 1.5-1.7 2.1-.7.5-.5 1.7-1.3 2.1-.9.4-1.5-.6-2.1-1.3-.6-.8-1.8-.6-2.4-1.5-.6-1-.3-2.6.5-4z' fill='url(#l)'/>" +
    "<path d='M13.4 12.6c.9-.5 2.1-.3 2.8.4.8.8 1.9.6 2.6 1.4.6.8.1 2-.6 2.7-.8.8-1.4 1.9-2.4 2.3-.9.3-1.5-.6-1.6-1.5-.1-.9-.8-1.5-1.1-2.4-.3-1 .1-2.3.3-2.9z' fill='url(#l)'/>" +
    "<path d='M15.2 5.4c.9.1 1.9.6 2.6 1.3-.5.4-1.3.3-1.8.8-.4.4-.9.2-1.1-.3-.2-.6-.1-1.3.3-1.8z' fill='url(#l)'/>" +
    "<ellipse cx='12' cy='12' rx='4.2' ry='9.6' fill='none' stroke='#fff' stroke-opacity='.3' stroke-width='.5'/><path d='M2.4 12h19.2' stroke='#fff' stroke-opacity='.3' stroke-width='.5'/>" +
    $dome + "<path d='M5.4 17.6a9 9 0 0 0 13.2 0' fill='none' stroke='#C4F4FF' stroke-opacity='.65' stroke-width='.8' stroke-linecap='round'/>"
  'note'  = "<defs>$gloss<linearGradient id='g2' gradientUnits='userSpaceOnUse' x1='0' y1='2.4' x2='0' y2='21.6'><stop offset='0' stop-color='#62F294'/><stop offset='.5' stop-color='#1ED760'/><stop offset='1' stop-color='#10933E'/></linearGradient></defs>" +
    "<circle cx='12' cy='12.8' r='9.6' fill='#03230F' opacity='.35'/>" +
    "<circle cx='12' cy='12' r='9.6' fill='url(#g2)' stroke='#0E7A33' stroke-width='.4'/>" +
    "<g fill='none' stroke='#0B110D' stroke-linecap='round'><path stroke-width='1.9' d='M6.3 9.3c3.7-1.1 8.4-.8 11.6 1.1'/><path stroke-width='1.6' d='M6.9 12.5c3.1-.8 6.9-.5 9.6 1.1'/><path stroke-width='1.3' d='M7.5 15.5c2.5-.6 5.3-.4 7.5.9'/></g>" +
    "<ellipse cx='12' cy='6.9' rx='6.6' ry='4' fill='url(#gl)' opacity='.75'/>"
  'steam' = "<defs>$gloss<linearGradient id='b' gradientUnits='userSpaceOnUse' x1='0' y1='2.4' x2='0' y2='21.6'><stop offset='0' stop-color='#4A80AE'/><stop offset='.5' stop-color='#1C3D62'/><stop offset='1' stop-color='#0D192A'/></linearGradient></defs>" +
    "<circle cx='12' cy='12.8' r='9.6' fill='#020A14' opacity='.35'/>" +
    "<circle cx='12' cy='12' r='9.6' fill='url(#b)' stroke='#0A1626' stroke-width='.4'/>" +
    "<g fill='none' stroke='#fff' stroke-linecap='round'><path stroke-width='1.6' d='M2.9 13.5l4.1 1.7'/><circle stroke-width='1.3' cx='9' cy='15.7' r='2.3'/><path stroke-width='2.1' d='M10.6 14.1l2.5-2.4'/><circle stroke-width='1.5' cx='15.1' cy='9.6' r='3.5'/></g>" +
    "<circle cx='15.1' cy='9.6' r='1.8' fill='#fff'/>" + $dome
}
foreach ($k in $logos.Keys) { Write-Svg (Join-Path $aero "$k.svg") $logos[$k] }

# Satz „Orient“: feinere Linie (1.5), Slint färbt (Gold bzw. dunkel auf der goldenen Fokus-Fläche);
# SofaOS als achtzackiger Stern wie im Muster des Hintergrunds
$orient = Join-Path $dir 'orient'
New-Item -ItemType Directory -Force $orient | Out-Null
$fine = Get-Glyphs 'fill="none" stroke="#fff" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"' 'fill="#fff" stroke="#fff" stroke-width="1.3" stroke-linejoin="round"'
$fine['home'] = "<path fill='none' stroke='#fff' stroke-width='1.5' stroke-linejoin='round' d='M6.4 6.4h11.2v11.2H6.4z M12 4.1l7.9 7.9-7.9 7.9-7.9-7.9z'/><circle cx='12' cy='12' r='1.7' fill='#fff'/>"
foreach ($k in $fine.Keys) { Write-Svg (Join-Path $orient "$k.svg") $fine[$k] }
"geschrieben: " + $line.Count + " Linie, " + $glass.Count + " Aero (davon " + $logos.Count + " Logos), " + $fine.Count + " Orient"
