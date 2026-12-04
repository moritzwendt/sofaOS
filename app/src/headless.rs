//! Nur im Debug-Build: unsichtbare Sichtprüfung. Die Oberfläche wird ohne Fenster direkt in den
//! Speicher gerendert (Slint-Software-Renderer mit eigener Plattform) – kein Fenster, kein Fokuswechsel.
//! SOFAOS_KEYS="right,down,a,…" wird abgespielt, das Ergebnis als BMP nach SOFAOS_SNAPSHOT geschrieben.
//! Mit SOFAOS_DESK=1 wird stattdessen die Schreibtisch-Tafel (2560 × 1440) gerendert.
//! Slint läuft auf einer eigenen Uhr (`CLOCK`), die nur `pump` vorstellt: Bildfolgen (SOFAOS_FRAMES="N:ms")
//! zeigen Übergänge damit genau zu den angegebenen Zeitpunkten, egal wie langsam das Zeichnen ist.
//! SOFAOS_SPARSAM=1 zeigt „Animationen: sparsam“ (keine Seifenblasen u. Ä.).

use crate::gamepad::{Btn, Ev, Src};
use crate::{app, config, AppWindow, DeskWindow};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, PhysicalSize, PlatformError, Rgb8Pixel};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

thread_local! { static WINDOWS: RefCell<Vec<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(vec![]) }; }
thread_local! { static CLOCK: Cell<Duration> = const { Cell::new(Duration::ZERO) }; }

struct Headless;

impl Platform for Headless {
    fn duration_since_start(&self) -> Duration { CLOCK.with(|c| c.get()) }
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let w = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        w.set_size(PhysicalSize::new(1920, 1080));
        WINDOWS.with(|v| v.borrow_mut().push(w.clone()));
        Ok(w)
    }
}

/// Timer und Animationen `ms` lang (Slint-Uhr) laufen lassen, ohne Event-Loop. Zeichnet dabei etwa alle 100 ms
/// wie die echte App, sonst entstehen neu geöffnete Ansichten (und ihre Öffnen-Animation) erst im letzten Bild.
/// Schläft je Schritt echte 16 ms, damit Zeitsperren im Rust-Code (std::time::Instant) nicht vorauslaufen.
fn pump(ms: u64) {
    let mut buf: Vec<Rgb8Pixel> = vec![];
    let steps = ms.div_ceil(16);
    for i in 0..steps {
        CLOCK.with(|c| c.set(c.get() + Duration::from_millis(16)));
        slint::platform::update_timers_and_animations();
        if i % 6 == 5 || i + 1 == steps {
            WINDOWS.with(|v| for w in v.borrow().iter() {
                let s = w.size();
                buf.resize((s.width * s.height) as usize, Rgb8Pixel::default());
                w.draw_if_needed(|r| { r.render(&mut buf, s.width as usize); });
            });
        }
        std::thread::sleep(Duration::from_millis(16));
    }
}

pub fn run(path: &str) {
    // Sichtprüfung darf nie echte Apps starten oder den PC sperren/ausschalten
    crate::launch::DRY_RUN.store(true, std::sync::atomic::Ordering::Relaxed);
    slint::platform::set_platform(Box::new(Headless)).expect("Plattform");
    let desk_mode = std::env::var_os("SOFAOS_DESK").is_some();

    let ui = AppWindow::new().expect("Oberfläche");
    app::install(app::App::new(ui.clone_strong(), config::load(), None, false));
    // Vorschau zeichnet immer mit dem Software-Renderer, zeigt aber sonst alles wie „Animationen: voll“
    let sparsam = std::env::var_os("SOFAOS_SPARSAM").is_some();
    app::with(|a| { a.gpu = !sparsam; if sparsam { a.cfg.anim = 1; } a.sync_lively(); });
    app::with(|a| a.init_ui());
    let _ = ui.show();

    if desk_mode {
        let d = DeskWindow::new().expect("Tafel");
        WINDOWS.with(|v| v.borrow().last().unwrap().set_size(PhysicalSize::new(2560, 1440)));
        let _ = d.show();
        app::with(|a| a.set_desks(vec![d]));
        app::with(|a| a.desks[0].set_tv_name("SAMSUNG".into()));
    }
    pump(100);

    let keys = std::env::var("SOFAOS_KEYS").unwrap_or_default();
    let mut settle = 1300u64; // Animationen ausklingen lassen; settle:N = Bild schon nach N ms (Animation mittendrin)
    for k in keys.split(',').filter(|k| !k.is_empty()) {
        if let Some(t) = k.strip_prefix("text:") { app::with(|a| a.type_text(t)); continue; }
        if k == "pad" { app::with(|a| a.set_pad_mode(true)); continue; }
        if k == "ps" { app::with(|a| { a.on_pad(Ev::Connected(Some("DualSense"))); a.set_pad_mode(true); }); continue; }
        if k == "desk-settings" { app::with(|a| a.desk_toggle_settings()); continue; }
        if k == "wait" { pump(2800); continue; }
        if k == "games" { app::with(|a| a.go(app::View::Games)); continue; }
        if k == "design" { app::with(|a| a.go(app::View::Design)); continue; }
        if k == "settings" { app::with(|a| a.go(app::View::Settings)); continue; }
        if k == "bookmarks" { app::with(|a| a.go(app::View::Bookmarks)); continue; }
        if let Some(n) = k.strip_prefix("look:") { app::with(|a| a.show_look(n.parse().unwrap_or(0))); continue; }
        if k == "switch" { app::with(|a| a.open_switcher(crate::switcher::Target::app(crate::switcher::Spot::Game))); continue; }
        if k == "apps" { app::with(fake_apps); continue; }
        // Läuft gerade (Spotify mit Cover + Video im Browser), Wetter, Ruhebild, Ausschalt-Timer (Minuten)
        if k == "music" { app::with(|a| a.set_media(crate::media::fake())); continue; }
        if k == "weather" { app::with(|a| a.set_weather(Some(crate::weather::Now { place: "Berlin".into(), temp: 6, min: 2, max: 8, code: 3, day: true }))); continue; }
        if k == "rest" { app::with(|a| a.rest_show()); continue; }
        if k == "desk-look" { app::with(|a| { a.cfg.desk_look = true; a.sync_desk_look(); }); continue; }
        if let Some(n) = k.strip_prefix("timer:") { app::with(|a| a.off_set(n.parse().unwrap_or(0))); continue; }
        // App-Start wie aus der fokussierten Kachel (YouTube), sein Ende (Karte wird Bildschirm, SofaOS weg), Rückkehr
        if k == "launch" { app::with(|a| { a.from = Some(crate::motion::RAIL_FOCUS); a.show_launch_with(1, "YouTube", "Wird geöffnet …", None); }); continue; }
        if k == "launch-end" { app::with(|a| a.launch_done(crate::switcher::Spot::YouTube)); continue; }
        if k == "return" { app::with(|a| a.come_back()); continue; }
        // Startanimation des angezeigten Designs (wie beim Start; landet in der fokussierten Kachel)
        if k == "intro" { app::with(|a| a.intro_play()); continue; }
        if let Some(n) = k.strip_prefix("settle:") { settle = n.parse().unwrap_or(1300); continue; }
        // pause:N = N ms laufen lassen (z. B. eine Taste mitten in einen Übergang drücken)
        if let Some(n) = k.strip_prefix("pause:") { pump(n.parse().unwrap_or(0)); continue; }
        if let Some(n) = k.strip_prefix("desk-cat:") { app::with(|a| a.desk_category(n.parse().unwrap_or(0))); continue; }
        let btn = |n: &str| Some(match n {
            "up" => Btn::Up, "down" => Btn::Down, "left" => Btn::Left, "right" => Btn::Right,
            "a" => Btn::A, "b" => Btn::B, "x" => Btn::X, "y" => Btn::Y, "lb" => Btn::LB, "rb" => Btn::RB,
            "lt" => Btn::LT, "rt" => Btn::RT, "start" => Btn::Start, "select" => Btn::Select, "ls" => Btn::LS, "home" => Btn::Home,
            _ => return None,
        });
        let bs: Vec<Btn> = k.split('+').filter_map(btn).collect();
        app::with(|a| {
            for b in &bs { a.on_pad(Ev::Press(*b, Src::Pad, false)); }
            for b in &bs { a.on_pad(Ev::Release(*b, Src::Pad)); }
        });
        pump(30);
    }
    let window = WINDOWS.with(|v| if desk_mode { v.borrow().last().cloned() } else { v.borrow().first().cloned() }).unwrap();
    // SOFAOS_FRAMES="N:ms": N Bilder im Abstand von ms (Slint-Uhr) ab der letzten Taste → name_00.bmp, name_01.bmp …
    let frames = std::env::var("SOFAOS_FRAMES").ok().and_then(|f| {
        let (n, ms) = f.split_once(':')?;
        Some((n.parse::<usize>().ok()?, ms.parse::<u64>().ok()?))
    });
    match frames {
        Some((n, ms)) => {
            let stem = path.strip_suffix(".bmp").unwrap_or(path);
            for i in 0..n {
                if i > 0 { pump(ms); }
                snap(&window, &format!("{stem}_{i:02}.bmp"));
            }
        }
        None => { pump(settle); snap(&window, path); }
    }
}

/// Fenster in eine BMP-Datei zeichnen
fn snap(window: &MinimalSoftwareWindow, path: &str) {
    let size = window.size();
    let (w, h) = (size.width as usize, size.height as usize);
    let mut buf = vec![Rgb8Pixel::default(); w * h];
    window.request_redraw();
    window.draw_if_needed(|r| { r.render(&mut buf, w); });

    let mut out = Vec::with_capacity(54 + w * h * 4);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + w * h * 4) as u32).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(-(h as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0; 24]);
    for p in &buf { out.extend_from_slice(&[p.b, p.g, p.r, 255]); }
    let _ = std::fs::write(path, out);
}

/// Vorschau: zwei YouTube- und drei Brave-Fenster „offen“ (erfundene Fenster, es startet nichts)
fn fake_apps(a: &mut app::App) {
    use crate::launch::{Handle, FAKE_TITLES};
    use crate::switcher::{Session, Spot};
    use std::sync::{atomic::AtomicU8, Arc, Mutex};
    let apps: [(Spot, &[(isize, &str)]); 2] = [
        (Spot::YouTube, &[(101, "YouTube"), (102, "YouTube")]),
        (Spot::Brave, &[(201, "Rust-Dokumentation - Brave"), (202, "Wetter Berlin - Brave"), (203, "Nachrichten - Brave")]),
    ];
    for (spot, wins) in apps {
        if let Ok(mut t) = FAKE_TITLES.lock() { t.extend(wins.iter().map(|(h, s)| (*h, s.to_string()))); }
        let h = Handle { ctl: Arc::new(AtomicU8::new(0)), wins: Arc::new(Mutex::new(wins.iter().map(|w| w.0).collect())) };
        a.sessions.push(Session { id: 900 + a.sessions.len() as u32, spot, h });
        a.running.push(spot);
    }
    a.sync_home();
}
