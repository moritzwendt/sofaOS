//! Nur im Debug-Build: unsichtbare Sichtprüfung. Die Oberfläche wird ohne Fenster direkt in den
//! Speicher gerendert (Slint-Software-Renderer mit eigener Plattform) – kein Fenster, kein Fokuswechsel.
//! SOFAOS_KEYS="right,down,a,…" wird abgespielt, das Ergebnis als BMP nach SOFAOS_SNAPSHOT geschrieben.
//! Mit SOFAOS_DESK=1 wird stattdessen die Schreibtisch-Tafel (2560 × 1440) gerendert.

use crate::gamepad::{Btn, Ev, Src};
use crate::{app, config, AppWindow, DeskWindow};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, PhysicalSize, PlatformError, Rgb8Pixel};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

thread_local! { static WINDOWS: RefCell<Vec<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(vec![]) }; }

struct Headless;

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let w = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        w.set_size(PhysicalSize::new(1920, 1080));
        WINDOWS.with(|v| v.borrow_mut().push(w.clone()));
        Ok(w)
    }
}

/// Timer und Animationen eine Weile laufen lassen (ohne Event-Loop)
fn pump(ms: u64) {
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(ms) {
        slint::platform::update_timers_and_animations();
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
    for k in keys.split(',').filter(|k| !k.is_empty()) {
        if let Some(t) = k.strip_prefix("text:") { app::with(|a| a.type_text(t)); continue; }
        if k == "pad" { app::with(|a| a.set_pad_mode(true)); continue; }
        if k == "ps" { app::with(|a| { a.on_pad(Ev::Connected(Some("DualSense"))); a.set_pad_mode(true); }); continue; }
        if k == "desk-settings" { app::with(|a| a.desk_toggle_settings()); continue; }
        if k == "wait" { pump(2800); continue; }
        if k == "games" { app::with(|a| a.go(app::View::Games)); continue; }
        if k == "switch" { app::with(|a| a.open_switcher(crate::switcher::Spot::Game)); continue; }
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
    pump(1300); // Animationen ausklingen lassen

    let window = WINDOWS.with(|v| if desk_mode { v.borrow().last().cloned() } else { v.borrow().first().cloned() }).unwrap();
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
