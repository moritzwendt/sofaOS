// Release-Build ohne Konsolenfenster; Debug-Build mit Konsole für Diagnose.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod data;
mod desk;
mod display;
mod games;
mod gamepad;
#[cfg(debug_assertions)]
mod headless;
mod launch;
mod log;
mod search;
mod settings;
mod sony;
mod switcher;
mod system;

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

    let cfg = config::load();
    let targets = display::targets();
    for t in &targets {
        log::line(&format!("Bildschirm: {} (HDMI={}, aktiv={})", t.name, t.hdmi, t.active));
    }
    let tv = display::find_tv(&targets, &cfg.tv_name);
    log::line(&format!("Fernseher: {}", tv.as_ref().map(|t| t.name.as_str()).unwrap_or("keiner")));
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
    // Software-Renderer als Standard: ~33 MB statt ~150 MB RAM (kein OpenGL-Treiber),
    // zeichnet nur geänderte Bereiche, im Leerlauf 0 % CPU. Überschreibbar per SLINT_BACKEND.
    if std::env::var_os("SLINT_BACKEND").is_none() {
        unsafe { std::env::set_var("SLINT_BACKEND", "winit-software"); }
    }

    let ui = AppWindow::new().expect("Fenster konnte nicht erstellt werden");
    ui.window().set_position(slint::PhysicalPosition::new(pos.0, pos.1));
    if !windowed { ui.window().set_fullscreen(true); }

    ui.on_key(|text, pressed, repeat| { app::with(|a| a.key(&text, pressed, repeat)); });
    // Alt+F4 o. Ä.: sauber beenden (danach wird wiederhergestellt)
    ui.window().on_close_requested(|| {
        let _ = slint::quit_event_loop();
        slint::CloseRequestResponse::HideWindow
    });
    app::install(app::App::new(ui.clone_strong(), cfg, tv, tv_active));
    // Lage des Fernsehers: Ziel für Fenster-Verschieben und Grenze der Controller-Maus (wird laufend aktualisiert)
    display::set_tv_rect(tv_screen.as_ref().map(|s| (s.x, s.y, s.w, s.h)));
    app::with(|a| {
        a.init_ui();
        gamepad::set_mouse_speed(a.cfg.mouse_speed);
    });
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
            d.window().on_close_requested(|| {
                let _ = slint::quit_event_loop();
                slint::CloseRequestResponse::HideWindow
            });
            let _ = d.show();
            log::line(&format!("Tafel auf {} ({}×{} bei {},{})", s.name, s.w, s.h, s.x, s.y));
            desks.push(d);
            desk_on.push((*s).clone());
        }
    }
    // bisheriger Hauptbildschirm am Schreibtisch: wird im Schreibtisch-Modus wieder Hauptbildschirm
    let desk_primary = orig_primary.filter(|o| tv_screen.as_ref().is_some_and(|t| !t.same(o)));
    app::with(|a| { a.set_desks(desks); a.desk_on = desk_on; a.desk_primary = desk_primary; });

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
    ui.show().expect("Fenster konnte nicht angezeigt werden");
    let _ = slint::run_event_loop_until_quit();
    log::line("Beenden");
    app::with(|a| { for d in &a.desks { let _ = d.hide(); } });
    let _ = ui.hide();
    restore_displays();
}
