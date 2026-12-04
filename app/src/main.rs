// Release-Build ohne Konsolenfenster; Debug-Build mit Konsole für Diagnose.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod arcade;
mod audio;
mod backdrop;
mod config;
mod data;
mod design;
mod desk;
mod display;
mod games;
mod gamepad;
#[cfg(debug_assertions)]
mod headless;
mod intro;
mod launch;
mod log;
mod media;
mod motion;
mod rest;
mod search;
mod settings;
mod sony;
mod sound;
mod switcher;
mod synth;
mod system;
mod timer;
mod weather;

slint::include_modules!();

use slint::{ComponentHandle, Timer, TimerMode};
use std::sync::Mutex;
use std::time::Duration;

/// Gesicherte Bildschirm-Konfiguration vor dem Umschalten auf den Fernseher.
static SAVED: Mutex<Option<display::Saved>> = Mutex::new(None);

/// Ursprüngliche Bildschirme wiederherstellen (beim Beenden, Herunterfahren, Absturz, Strg+C).
pub fn restore_displays() {
    let saved = SAVED.lock().ok().and_then(|mut s| s.take());
    if let Some(s) = saved {
        log::line("Stelle Bildschirme wieder her");
        display::restore(&s);
        display::forget_backup();
    }
}

unsafe extern "system" fn on_console_ctrl(_: u32) -> windows::core::BOOL {
    restore_displays();
    false.into()
}

/// Marke „SofaOS startet gerade mit der Grafikkarte“. Liegt sie beim nächsten Start noch da, ist der letzte
/// GPU-Start in den ersten Sekunden abgestürzt → dieses Mal (und künftig) sparsam mit dem Software-Renderer.
fn gpu_marker() -> std::path::PathBuf { config::data_dir().join("gpu-start") }

/// Die Grafikkarte ließ sich nicht benutzen: sparsam speichern, alles zurückstellen und SofaOS neu starten.
fn restart_sparsam(why: &str, single: windows::Win32::Foundation::HANDLE) {
    log::line(&format!("Grafikkarte nicht nutzbar ({why}) – starte neu mit „Animationen: sparsam“"));
    let mut cfg = config::load();
    cfg.anim = 1;
    config::save(&cfg);
    let _ = std::fs::remove_file(gpu_marker());
    app::with(|a| { for d in &a.desks { let _ = d.hide(); } });
    restore_displays();
    unsafe {
        let _ = windows::Win32::System::Threading::ReleaseMutex(single);
        let _ = windows::Win32::Foundation::CloseHandle(single);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Ok(exe) = std::env::current_exe() {
        let r = std::process::Command::new(exe).args(args).env_remove("SLINT_BACKEND").env_remove("SLINT_SCALE_FACTOR").env("SOFAOS_GPU_FAILED", "1").spawn();
        if let Err(e) = r { log::line(&format!("Neustart fehlgeschlagen: {e}")); }
    }
}

fn primary_size() -> (u32, u32) {
    use windows::Win32::Graphics::Gdi::*;
    let mut dm = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe {
        if EnumDisplaySettingsW(windows::core::PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut dm).as_bool() {
            return (dm.dmPelsWidth, dm.dmPelsHeight);
        }
    }
    (1920, 1080)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let has = |a: &str| args.iter().any(|x| x == a);

    // Nur Debug: unsichtbare Sichtprüfung – rendert in den Speicher, öffnet kein Fenster
    #[cfg(debug_assertions)]
    if let Ok(p) = std::env::var("SOFAOS_SNAPSHOT") { headless::run(&p); return; }
    // Nur Debug: nur den Spiele-Server starten (eigene Spiele im Browser testen, ändert nichts an den Bildschirmen)
    #[cfg(debug_assertions)]
    if has("--spiele-server") { arcade::run_standalone(); return; }
    // Nur Debug: alle Bedienungstöne als WAV nach target\klaenge schreiben (spielt nichts ab)
    #[cfg(debug_assertions)]
    if has("--klaenge") { sound::export(std::path::Path::new("target/klaenge")); return; }
    // Nur Debug: Audio-Ausgabe still prüfen (öffnet das Gerät, schreibt nur Stille)
    #[cfg(debug_assertions)]
    if has("--klang-test") { sound::probe(); return; }

    // SofaOS.exe --restore: Notfall-Wiederherstellung nach einem Absturz
    if has("--restore") {
        if let Some(s) = display::load_backup() { display::restore(&s); display::forget_backup(); }
        return;
    }
    // SofaOS.exe --list-displays: nur anzeigen, was erkannt wird (ändert nichts)
    if has("--list-displays") {
        let cfg = config::load();
        let all = display::targets();
        for t in &all {
            println!("{:<32} HDMI={:<5} intern={:<5} aktiv={}", t.name, t.hdmi, t.internal, t.active);
        }
        match display::find_tv(&all, &cfg.tv_name) {
            Some(t) => println!("→ Fernseher: {}", t.name),
            None => println!("→ Kein Fernseher erkannt (normaler Start auf dem Hauptbildschirm)"),
        }
        return;
    }
    // SofaOS.exe --list-apps: offene Fenster, die SofaOS übernehmen würde (ändert nichts)
    if has("--list-apps") {
        let show = |name: &str, wins: Vec<isize>| {
            println!("{name}: {} Fenster", wins.len());
            for h in wins { println!("    {}", launch::title_of(h)); }
        };
        show("YouTube (eigenes Profil)", launch::inst_windows(launch::Inst::YouTube));
        show("Eigenes Spiel (eigenes Profil)", launch::inst_windows(launch::Inst::Arcade));
        show("Brave (alle Fenster des normalen Profils)", launch::brave_windows());
        return;
    }
    // Nur eine Instanz: ein zweiter Start würde sonst den Fernseher-Zustand als „Original“ sichern.
    let _single = unsafe { windows::Win32::System::Threading::CreateMutexW(None, true, windows::core::w!("Local\\SofaOS-Instanz")) };
    if unsafe { windows::Win32::Foundation::GetLastError() } == windows::Win32::Foundation::ERROR_ALREADY_EXISTS {
        launch::show_self();
        return;
    }
    // SofaOS.exe --pad-test: Controller suchen und 10 s lang Eingaben anzeigen (Diagnose)
    if has("--pad-test") {
        println!("Suche Controller … (10 Sekunden, Tasten drücken zum Testen)");
        gamepad::start(|ev| println!("{ev:?}"));
        std::thread::sleep(Duration::from_secs(10));
        return;
    }
    let windowed = has("--windowed");
    let no_switch = windowed || has("--no-display-switch");

    // Reste eines Absturzes in derselben Sitzung zuerst aufräumen
    if let Some(s) = display::load_backup() {
        log::line("Sicherung aus einem früheren Lauf gefunden – stelle wieder her");
        display::restore(&s);
        display::forget_backup();
    }

    let mut cfg = config::load();
    // Renderer: „Animationen: voll“ = Grafikkarte (OpenGL/FemtoVG: Zoom, Drehung, flüssige Übergänge),
    // „sparsam“ = Software-Renderer (~35–50 MB statt ~150 MB, kein Zoom). SLINT_BACKEND überschreibt beides.
    let forced = std::env::var("SLINT_BACKEND").ok();
    let mut gpu_note = None;
    // neu gestartet, weil sich mit der Grafikkarte kein Fenster zeigen ließ (restart_sparsam)
    if std::env::var_os("SOFAOS_GPU_FAILED").is_some() {
        unsafe { std::env::remove_var("SOFAOS_GPU_FAILED"); }
        gpu_note = Some("Animationen auf sparsam gestellt – die Grafikkarte machte Probleme");
    }
    if forced.is_none() && cfg.anim == 0 && gpu_marker().exists() {
        log::line("Der letzte Start mit der Grafikkarte ist abgestürzt – Animationen jetzt sparsam");
        cfg.anim = 1;
        config::save(&cfg);
        gpu_note = Some("Animationen auf sparsam gestellt – die Grafikkarte machte Probleme");
    }
    let _ = std::fs::remove_file(gpu_marker());
    let gpu = match &forced {
        Some(b) => !b.contains("software"),
        None => cfg.anim == 0,
    };
    // Bildschirme abfragen. Direkt nach einem Umbau (Wiederherstellen beim Beenden, Neustart des Grafiktreibers,
    // Fernseher eingeschaltet) liefert Windows kurz Unfertiges oder gar nichts – erst warten, bis es stabil ist.
    // Antwortet die Abfrage gar nicht, steckt der Grafiktreiber fest: dann nichts umschalten und (nur dieses Mal)
    // ohne Grafikkarte zeichnen. Am 2026-12-04 brauchte ein OpenGL-Fenster in dieser Lage 76 s, danach war der
    // Treiber ganz weg (Code 31, kein Bild bis zum Neustart des PCs).
    display::settle(Duration::from_secs(4));
    let mut targets = display::targets();
    for _ in 0..10 {
        if !targets.is_empty() { break; }
        std::thread::sleep(Duration::from_secs(1));
        targets = display::targets();
    }
    let blind = targets.is_empty();
    if blind {
        log::line("Bildschirme lassen sich nicht abfragen (Grafiktreiber?) – kein Umschalten, diesmal ohne Grafikkarte");
    }
    let gpu = gpu && !blind;
    if blind && forced.is_none() { gpu_note = Some("Grafiktreiber antwortet nicht – diesmal ohne Grafikkarte"); }
    for t in &targets {
        log::line(&format!("Bildschirm: {} (HDMI={}, aktiv={})", t.name, t.hdmi, t.active));
    }
    let tv = display::find_tv(&targets, &cfg.tv_name);
    let how = if cfg.tv_name.is_empty() { "erkannt" } else { "fest gewählt in den Einstellungen" };
    log::line(&format!("Fernseher: {} ({how})", tv.as_ref().map(|t| t.name.as_str()).unwrap_or("keiner")));
    let before = display::screens();
    let orig_primary = before.iter().find(|s| s.x == 0 && s.y == 0).cloned();
    let mut tv_active = false;

    if let (Some(t), false) = (&tv, no_switch) {
        if let Some(saved) = display::backup() {
            *SAVED.lock().unwrap() = Some(saved);
            match display::setup_tv(t) {
                Ok(()) => {
                    tv_active = true;
                    let (w, h, hz, _) = config::RESOLUTIONS[cfg.resolution.clamp(0, 3) as usize];
                    display::set_mode(t, w, h, hz);
                    std::thread::sleep(Duration::from_millis(600));
                }
                Err(e) => {
                    log::line(&format!("Umschalten abgebrochen: {e}"));
                    restore_displays();
                }
            }
        }
    }

    // Bei Absturz oder Strg+C trotzdem zurückschalten
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| { restore_displays(); prev(info); }));
    unsafe { let _ = windows::Win32::System::Console::SetConsoleCtrlHandler(Some(on_console_ctrl), true); }

    // Fernseher-Fenster: Bühne immer 1920 × 1080 logische Pixel, Skalierung aus der echten Auflösung
    let screens = display::screens();
    let tv_screen = match (&tv, tv_active) {
        (Some(t), true) => screens.iter().find(|s| s.is(t)).cloned(),
        _ => None,
    };
    let (pos, (pw, ph)) = match &tv_screen {
        Some(s) => ((s.x, s.y), (s.w, s.h)),
        None => ((0, 0), primary_size()),
    };
    let scale = if windowed {
        std::env::var("SOFAOS_SCALE").ok().and_then(|s| s.parse().ok()).unwrap_or(0.5)
    } else {
        (pw as f32 / 1920.0).min(ph as f32 / 1080.0)
    };
    unsafe { std::env::set_var("SLINT_SCALE_FACTOR", format!("{scale}")); }
    if forced.is_none() {
        unsafe { std::env::set_var("SLINT_BACKEND", if gpu { "winit-femtovg" } else { "winit-software" }); }
        if gpu {
            let _ = std::fs::create_dir_all(config::data_dir());
            let _ = std::fs::write(gpu_marker(), b"");
        }
    }
    log::line(&format!("Renderer: {}", if gpu { "Grafikkarte (Animationen voll)" } else { "Software (Animationen sparsam)" }));
    let single = _single.as_ref().ok().copied().unwrap_or_default();
    // Fehlt OpenGL, scheitert erst das Zeigen eines Fensters – dann sparsam neu starten statt abzustürzen
    let can_retry = gpu && forced.is_none();

    let t0 = std::time::Instant::now();
    let ui = match AppWindow::new() {
        Ok(ui) => ui,
        Err(e) if can_retry => { restart_sparsam(&e.to_string(), single); return; }
        Err(e) => panic!("Fenster konnte nicht erstellt werden: {e}"),
    };
    // normal unter einer Sekunde; viel länger heißt: der Grafiktreiber hakt (fürs Protokoll)
    if t0.elapsed() > Duration::from_secs(5) {
        log::line(&format!("Fenster erstellen dauerte {} s – Grafiktreiber?", t0.elapsed().as_secs()));
    }
    ui.window().set_position(slint::PhysicalPosition::new(pos.0, pos.1));
    if !windowed { ui.window().set_fullscreen(true); }

    ui.on_key(|text, pressed, repeat| { app::with(|a| a.key(&text, pressed, repeat)); });
    // Alt+F4 o. Ä.: sauber beenden (danach wird wiederhergestellt)
    ui.window().on_close_requested(|| {
        let _ = slint::quit_event_loop();
        slint::CloseRequestResponse::HideWindow
    });
    ui.global::<Appearance>().set_gpu(gpu);
    app::install(app::App::new(ui.clone_strong(), cfg, tv, tv_active));
    app::with(|a| { a.gpu = gpu; a.sync_lively(); });
    // Lage des Fernsehers: Ziel für Fenster-Verschieben und Grenze der Controller-Maus (wird laufend aktualisiert)
    display::set_tv_rect(tv_screen.as_ref().map(|s| (s.x, s.y, s.w, s.h)));
    app::with(|a| {
        a.init_ui();
        gamepad::set_mouse_speed(a.cfg.mouse_speed);
    });
    // Startanimation: Abdeckung liegt schon, bevor das Fenster erscheint (sonst blitzt der Startbildschirm auf)
    let intro = app::with(|a| a.intro_ready()).unwrap_or(false);
    // SofaOS nur bedienen, wenn es vorne ist
    gamepad::set_focus_check(true);

    // Schwarze Tafeln auf allen anderen Bildschirmen; Bedienelemente auf dem bisherigen Hauptbildschirm
    let mut desks = vec![];
    let mut desk_on = vec![];
    if let Some(tvs) = tv_screen.as_ref().filter(|_| !windowed) {
        let others: Vec<&display::Screen> = screens.iter().filter(|s| !s.same(tvs)).collect();
        let main_idx = orig_primary.as_ref().and_then(|o| others.iter().position(|s| s.same(o))).unwrap_or(0);
        for (i, s) in others.iter().enumerate() {
            let Ok(d) = DeskWindow::new() else { continue };
            d.set_main(i == main_idx);
            d.window().set_position(slint::PhysicalPosition::new(s.x, s.y));
            d.window().set_fullscreen(true);
            d.on_quit(|| { let _ = slint::quit_event_loop(); });
            d.on_toggle_settings(|| { app::with(|a| a.desk_toggle_settings()); });
            d.on_select_cat(|i| { app::with(|a| a.desk_category(i.max(0) as usize)); });
            d.on_row_step(|r, dir| { app::with(|a| a.desk_row(r.max(0) as usize, dir)); });
            d.on_set_text(|r, t| { app::with(|a| a.desk_text(r.max(0) as usize, &t)); });
            d.on_media(|k| { app::with(|a| a.desk_media(k)); });
            d.on_bring(|i| { app::with(|a| a.desk_bring(i.max(0) as usize)); });
            d.on_send(|i| { app::with(|a| a.desk_send(i.max(0) as usize)); });
            d.on_cancel_timer(|| { app::with(|a| { a.off_set(0); a.toast("Ausschalt-Timer aus"); }); });
            let dw = d.as_weak();
            d.on_hide_panel(move || { if let Some(d) = dw.upgrade() { d.window().set_minimized(true); } });
            d.window().on_close_requested(|| {
                let _ = slint::quit_event_loop();
                slint::CloseRequestResponse::HideWindow
            });
            if let Err(e) = d.show() {
                if can_retry { restart_sparsam(&e.to_string(), single); return; }
                log::line(&format!("Tafel auf {} nicht zeigbar: {e}", s.name));
                continue;
            }
            log::line(&format!("Tafel auf {} ({}×{} bei {},{})", s.name, s.w, s.h, s.x, s.y));
            desks.push(d);
            desk_on.push((*s).clone());
        }
    }
    // bisheriger Hauptbildschirm am Schreibtisch: wird im Schreibtisch-Modus wieder Hauptbildschirm
    let desk_primary = orig_primary.filter(|o| tv_screen.as_ref().is_some_and(|t| !t.same(o)));
    app::with(|a| { a.set_desks(desks); a.desk_on = desk_on; a.desk_primary = desk_primary; });

    // Läuft gerade (Windows-Mediensitzungen) und Wetter: eigene Threads, Ergebnisse auf den UI-Thread
    media::start(|tracks| {
        let _ = slint::invoke_from_event_loop(move || { app::with(|a| a.set_media(tracks)); });
    });
    let place = app::with(|a| a.cfg.weather_place.clone()).unwrap_or_default();
    weather::start(place, |w| {
        let _ = slint::invoke_from_event_loop(move || { app::with(|a| a.set_weather(w)); });
    });
    gamepad::start(|ev| {
        let _ = slint::invoke_from_event_loop(move || { app::with(|a| a.on_pad(ev)); });
    });
    let clock = Timer::default();
    clock.start(TimerMode::Repeated, Duration::from_secs(5), || { app::with(|a| a.tick()); });
    // Maus am Schreibtisch bewegt? → Schreibtisch-Modus (nur mit Fernseher)
    let desk_watch = Timer::default();
    if tv_active && !windowed {
        desk_watch.start(TimerMode::Repeated, Duration::from_millis(300), || { app::with(|a| a.desk_poll()); });
    }

    // Fernseher-Fenster zuletzt zeigen, damit es den Fokus hat
    if let Err(e) = ui.show() {
        if can_retry { restart_sparsam(&e.to_string(), single); return; }
        panic!("Fenster konnte nicht angezeigt werden: {e}");
    }
    // Läuft die Grafikkarte ein paar Sekunden, gilt der Start als gelungen
    let gpu_ok = Timer::default();
    if gpu && forced.is_none() {
        gpu_ok.start(TimerMode::SingleShot, Duration::from_secs(5), || { let _ = std::fs::remove_file(gpu_marker()); });
    }
    // Startanimation erst, wenn das Fenster steht und der Fernseher nach dem Umschalten Bild hat; sonst nur der Startton
    let intro_go = Timer::default();
    if intro {
        let wait = if tv_active { 700 } else { 300 };
        intro_go.start(TimerMode::SingleShot, Duration::from_millis(wait), || { app::with(|a| a.intro_play()); });
    } else {
        sound::play(sound::Sfx::Summon);
    }
    if let Some(n) = gpu_note { app::with(|a| a.toast(n)); }
    let _ = slint::run_event_loop_until_quit();
    let _ = std::fs::remove_file(gpu_marker());
    log::line("Beenden");
    app::with(|a| { for d in &a.desks { let _ = d.hide(); } });
    let _ = ui.hide();
    restore_displays();
}
