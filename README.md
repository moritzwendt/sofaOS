<div align="center">

<img src="app/assets/icon-256.png" width="88" alt="SofaOS">

# SofaOS

**Der Windows-PC als Konsole – bedient vom Sofa, nur mit dem Controller.**

Eine Vollbild-Oberfläche für den PC am Fernseher: Steam, Spiele, YouTube, Web und Musik –<br>
mit PlayStation- oder Xbox-Controller, ohne ein einziges Mal zur Maus zu greifen.

<sub>A couch-first fullscreen shell for a Windows PC on the TV, controller only. The UI is German.</sub>

<br>

![Rust](https://img.shields.io/badge/Rust-Edition_2024-0e0f13?style=flat-square&logo=rust&logoColor=white)
![Slint](https://img.shields.io/badge/UI-Slint_1.19-0e0f13?style=flat-square)
![Windows](https://img.shields.io/badge/Windows-11-0e0f13?style=flat-square&logo=windows11&logoColor=white)
![Controller](https://img.shields.io/badge/DualSense_·_Xbox-ready-0e0f13?style=flat-square&logo=playstation&logoColor=white)

<br>

<img src=".github/bilder/start.webp" alt="Startanimation im Design Orient" width="100%">

<sub>Startanimation im Design „Orient“</sub>

</div>

<br>

## Die Idee

Big Picture ist super – bis man YouTube schauen, eine Seite öffnen oder Spotify weiterschalten will. Dann sitzt man
mit Tastatur auf dem Schoß vor dem Fernseher. SofaOS legt sich als eine ruhige Oberfläche über das alles: ein
Startbildschirm, ein Controller, und jede App ist zwei Tasten entfernt.

Die Auswahl steht dabei immer in der Bildmitte, der Inhalt gleitet unter ihr durch. Wenig Text, eine Schrift,
große Flächen – gemacht für drei Meter Abstand.

<br>

## Drei Designs

Jedes Design bringt eigene Farben, Icons, Bewegungen, Bedienungstöne und eine eigene Startanimation mit.
Gewechselt wird live im Design-Menü – beim Blättern ändert sich sofort der ganze Bildschirm.

<table>
  <tr>
    <td width="33%"><img src=".github/bilder/schlicht.webp" alt="Design Schlicht"></td>
    <td width="33%"><img src=".github/bilder/aero.webp" alt="Design Frutiger Aero"></td>
    <td width="33%"><img src=".github/bilder/orient.webp" alt="Design Orient"></td>
  </tr>
  <tr>
    <td><b>Schlicht</b><br><sub>Dunkel und ruhig. Die Kachel wächst zum Bildschirm, Töne wie Filz auf weichem Holz.</sub></td>
    <td><b>Frutiger Aero</b><br><sub>Himmel, Wiese, Glas und Seifenblasen. Federnde Bewegung, echte Marken-Logos.</sub></td>
    <td><b>Orient</b><br><sub>Goldene Sternmuster auf Nachtblau. Fließende Bewegung, gezupfte Oud als Klang.</sub></td>
  </tr>
</table>

<img src=".github/bilder/design.webp" alt="Design-Menü" width="100%">

<br>

## Was drin ist

<table>
  <tr>
    <td width="50%" valign="top">
      <img src=".github/bilder/umschalter.webp" alt="Umschalter"><br>
      <b>Mehrere Apps gleichzeitig</b><br>
      <sub>Die PS-Taste öffnet den Umschalter – Alt+Tab für den Controller. Spiel, YouTube, Brave und Spotify laufen
      nebeneinander weiter, jedes Fenster einzeln wählbar.</sub>
    </td>
    <td width="50%" valign="top">
      <img src=".github/bilder/spiele.webp" alt="Eigene Spiele"><br>
      <b>Spiele</b><br>
      <sub>Alle installierten Steam-Spiele mit Cover, die zuletzt gespielten zuerst. Dazu drei kleine eigene
      Controller-Spiele: Schlange, Funkenflug und Mauerbrecher.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src=".github/bilder/suche.webp" alt="Suche mit Controller-Tastatur"><br>
      <b>Suchen mit dem Controller</b><br>
      <sub>YouTube und Web mit Raster- oder Rad-Tastatur (L3 wechselt), Vorschläge aus dem Verlauf.
      Eine echte Tastatur geht natürlich auch.</sub>
    </td>
    <td width="50%" valign="top">
      <img src=".github/bilder/ruhe.webp" alt="Ruhebild"><br>
      <b>Ruhebild</b><br>
      <sub>Liegt der Controller still, erscheinen Uhr, Wetter und was gerade läuft – und wandern jede Minute ein
      Stück weiter, damit nichts einbrennt.</sub>
    </td>
  </tr>
</table>

<img src=".github/bilder/tafel.webp" alt="Schreibtisch-Tafel" width="100%">

<p align="center"><sub><b>Schreibtisch-Tafel</b> – auf dem PC-Monitor: Uhr, Wetter, Musik, Timer und Fenster, die man mit einem Klick
zwischen Fernseher und Schreibtisch hin- und herschiebt.</sub></p>

**Außerdem**

- **Fernseher wird Hauptbildschirm** – beim Start automatisch, beim Beenden (auch nach einem Absturz) kommt die alte
  Anordnung zurück. Bewegt jemand die Maus am Schreibtisch, wird der wieder Hauptbildschirm.
- **Läuft gerade** – Titel, Interpret und Cover aus Spotify und YouTube direkt in der Kachel, mit ⏮ ⏯ ⏭.
- **Controller in jeder App** – YouTube, Brave und Spotify verstehen keinen Controller; SofaOS übersetzt ihn dort in
  Tastatur und Maus.
- **Lautstärke und Tonausgabe** – L2/R2 regeln die Lautstärke, auch mitten im Spiel über die PS-Taste; das
  Ausgabegerät (Fernseher, Kopfhörer …) wechselt man in den Einstellungen.
- **Ausschalt-Timer** – fährt den PC nach 15 bis 120 Minuten wirklich herunter.
- **Startanimation** – je Design eine eigene, mit passendem Startton. Jede Taste überspringt sie.
- **Klänge und Hintergründe werden berechnet** – keine Audio- oder Bilddateien, alles in jeder Auflösung.
- **Leise im Hintergrund** – läuft ein Spiel, ist SofaOS ausgeblendet, gibt Speicher frei und fragt den Controller
  nur noch selten ab. Im Modus „Animationen: sparsam“ reichen rund 35 MB Arbeitsspeicher.

<br>

## Bedienung

| PlayStation | Xbox | Tastatur | |
|:---:|:---:|:---:|---|
| ✕ | A | Enter | Öffnen |
| ○ | B | Esc | Zurück |
| △ | Y | Leertaste | Suchen |
| L1 / R1 | LB / RB | Bild ↑ / ↓ | Ordner wechseln, Rad drehen |
| L2 / R2 | LT / RT | – | Lautstärke |
| L3 | Stick drücken | Tab | Leiste ↔ Rad |
| Options | ≡ | F10 | Energie-Menü |
| PS | Start + Ansicht halten | Pos1 | Umschalter · zurück zu SofaOS |

<br>

## Installieren

Voraussetzungen: Windows 11 und [Rust](https://rustup.rs) (samt den Visual-Studio-Build-Tools, die rustup vorschlägt).
Genutzt werden – falls installiert – Steam, Brave (YouTube, Web, eigene Spiele; sonst Edge) und Spotify.

```powershell
git clone https://github.com/moritzwendt/sofaOS.git
cd sofaOS\app
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

Das baut die Release-Version und installiert SofaOS für den aktuellen Benutzer nach
`%LOCALAPPDATA%\Programs\SofaOS` – ohne Admin-Rechte, ohne Autostart, mit Verknüpfung im Startmenü und auf dem Desktop.
Deinstalliert wird über *Einstellungen → Apps*.

> [!TIP]
> Erkannt wird ein Fernseher an seinem Namen (z. B. „SAMSUNG“ oder „… TV“). Klappt das nicht, lässt er sich unter
> *Einstellungen → Anzeige → Fernseher* fest wählen. Ohne Fernseher startet SofaOS einfach im Vollbild auf dem
> Hauptbildschirm. Falls doch einmal etwas hängt: Startmenü → *SofaOS – Bildschirme zurücksetzen*.

<br>

## Entwicklung

```powershell
cd app
cargo run -- --windowed            # im Fenster, ohne die Bildschirme umzuschalten
.\target\debug\SofaOS.exe --list-displays   # erkannte Bildschirme und Fernseher, ändert nichts
.\tools\preview.ps1 start "ps,wait,right"   # fensterlose Vorschau → target\preview\start.png
```

| Ordner | Inhalt |
|---|---|
| `app/src` | Rust: Ansichten, Controller (XInput + DualSense über HID), Bildschirme (Windows-CCD), Apps und Fenster, Klänge |
| `app/ui` | Slint-Oberfläche, Designs, Icon-Sätze |
| `app/spiele` | Eigene Spiele (HTML + JavaScript), den Controller reicht SofaOS durch |
| `app/tools` | Bauen, fensterlose Vorschau, Icons, Spiele-Cover |

Gebaut mit [Slint](https://slint.dev) (OpenGL über FemtoVG oder Software-Renderer) und
[windows-rs](https://github.com/microsoft/windows-rs).

<br>

## Daten

SofaOS bleibt auf dem PC. Die Steam-Bibliothek und Brave-Lesezeichen werden nur gelesen, Einstellungen liegen in
`%APPDATA%\SofaOS`. Einzige Ausnahme ist das Wetter: Ist ein Ort eingestellt, geht dessen Name an
[open-meteo.com](https://open-meteo.com) – ohne Ort keine Anfrage. Der Server für die eigenen Spiele lauscht nur auf
`127.0.0.1`.

<br>

<div align="center">
<sub>Ein kleines Nebenprojekt – gebaut für einen Fernseher, ein Sofa und einen Controller.</sub>
</div>
