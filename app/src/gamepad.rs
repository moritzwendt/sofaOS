//! Controller-Eingabe: Xbox über XInput, PlayStation (DualSense/DualShock 4) über HID (sony.rs).
//! Eigener Thread; was der Controller tut, hängt vom Fenster vorne ab:
//! - SofaOS vorne: 60 Auswertungen/s, Tastenwiederholung, Stick-Winkel für die Räder
//! - Steam/Spiel/Schreibtisch-Programm vorne: 20 Abfragen/s, nur PS-Taste bzw. Kombi (das Spiel liest selbst)
//! - App auf dem Fernseher (YouTube, Brave, Spotify): Controller wird zu Tastatur + Maus
//! - eigenes Spiel vorne: 60 Abfragen/s, Zustand geht an den Spiele-Server (arcade.rs)

use crate::launch::{self, Fg};
use crate::sony::{self, Sony};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::XboxController::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Btn { Up, Down, Left, Right, A, B, X, Y, LB, RB, LT, RT, Start, Select, LS, RS, Home }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Src { Pad, Stick, Keyboard }

#[derive(Clone, Copy, Debug)]
pub enum Ev {
    Press(Btn, Src, bool), // Taste, Quelle, Wiederholung
    Release(Btn, Src),
    Stick(f32),            // Winkel in Grad, 0 = oben, im Uhrzeigersinn
    StickCenter,
    Connected(Option<&'static str>), // Some(Name) = verbunden, None = getrennt
    Battery(Option<u8>),   // Some(0..=3) Akkustand, Some(255) = Kabel, None = unbekannt
    Summon,
}

/// Profil für Apps ohne Controller-Unterstützung: 0 YouTube (○/B = Esc), 1 Brave (○/B = Alt+←), 2 Spotify
pub const PROFILE_YOUTUBE: u8 = 0;
pub const PROFILE_BRAVE: u8 = 1;
pub const PROFILE_SPOTIFY: u8 = 2;

static PAD: AtomicU32 = AtomicU32::new(u32::MAX);
/// Controller richtet sich nach dem Fenster vorne (aus bei --pad-test: dann gilt alles als SofaOS)
static FOCUS_CHECK: AtomicBool = AtomicBool::new(false);
/// Mausgeschwindigkeit im App-Modus: 0 langsam, 1 mittel, 2 schnell
static MOUSE_SPEED: AtomicU8 = AtomicU8::new(1);

pub fn set_focus_check(on: bool) { FOCUS_CHECK.store(on, Ordering::Relaxed); }

/// Umschalter offen: der Controller gehört SofaOS, auch wenn sich Steam kurz nach vorn drängt
static OVERLAY: AtomicBool = AtomicBool::new(false);
pub fn set_overlay(on: bool) { OVERLAY.store(on, Ordering::Relaxed); }
pub fn set_mouse_speed(i: i32) { MOUSE_SPEED.store(i.clamp(0, 2) as u8, Ordering::Relaxed); }

/// Liegt der Mauszeiger außerhalb des Fernsehers, kommt er in dessen Mitte (erste Bewegung mit dem
/// rechten Stick: man findet ihn sofort). Gibt `true` zurück, wenn er versetzt wurde.
fn cursor_to_tv() -> bool {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos};
    let Some((x, y, w, h)) = crate::display::tv_rect() else { return false };
    let mut p = POINT::default();
    if unsafe { GetCursorPos(&mut p) }.is_err() { return false; }
    if p.x >= x && p.x < x + w as i32 && p.y >= y && p.y < y + h as i32 { return false; }
    unsafe { let _ = SetCursorPos(x + w as i32 / 2, y + h as i32 / 2); }
    true
}

const ALL: [Btn; 17] = [Btn::Up, Btn::Down, Btn::Left, Btn::Right, Btn::A, Btn::B, Btn::X, Btn::Y,
    Btn::LB, Btn::RB, Btn::LT, Btn::RT, Btn::Start, Btn::Select, Btn::LS, Btn::RS, Btn::Home];
const XMAP: [(u16, Btn); 14] = [
    (0x0001, Btn::Up), (0x0002, Btn::Down), (0x0004, Btn::Left), (0x0008, Btn::Right),
    (0x0010, Btn::Start), (0x0020, Btn::Select), (0x0040, Btn::LS), (0x0080, Btn::RS),
    (0x0100, Btn::LB), (0x0200, Btn::RB), (0x1000, Btn::A), (0x2000, Btn::B), (0x4000, Btn::X), (0x8000, Btn::Y),
];

fn bit(b: Btn) -> u32 { 1 << (ALL.iter().position(|x| *x == b).unwrap_or(0) as u32) }
fn is_dir(b: Btn) -> bool { matches!(b, Btn::Up | Btn::Down | Btn::Left | Btn::Right) }
/// Gehalten wiederholen: Richtungen und L2/R2 (Lautstärke)
fn repeats(b: Btn) -> bool { is_dir(b) || matches!(b, Btn::LT | Btn::RT) }

/// Kurzes Vibrieren (nur Xbox-Controller)
pub fn rumble(ms: u64) {
    let i = PAD.load(Ordering::Relaxed);
    if i >= 4 { return; }
    thread::spawn(move || unsafe {
        XInputSetState(i, &XINPUT_VIBRATION { wLeftMotorSpeed: 22000, wRightMotorSpeed: 22000 });
        thread::sleep(Duration::from_millis(ms));
        XInputSetState(i, &XINPUT_VIBRATION::default());
    });
}

/// Einheitlicher Zustand: Tasten (Bits nach ALL), linker/rechter Stick (y nach unten positiv)
struct Frame { buttons: u32, x: f32, y: f32, rx: f32, ry: f32 }

fn xinput_frame(g: &XINPUT_GAMEPAD) -> Frame {
    let mut b = 0u32;
    for (m, btn) in XMAP { if g.wButtons.0 & m != 0 { b |= bit(btn); } }
    if g.bLeftTrigger > 100 { b |= bit(Btn::LT); }
    if g.bRightTrigger > 100 { b |= bit(Btn::RT); }
    Frame {
        buttons: b,
        x: g.sThumbLX as f32 / 32767.0, y: -(g.sThumbLY as f32) / 32767.0,
        rx: g.sThumbRX as f32 / 32767.0, ry: -(g.sThumbRY as f32) / 32767.0,
    }
}

fn sony_frame(s: &sony::Snap) -> Frame {
    let mut b = 0u32;
    let hat = s.b0 & 0x0F;
    if matches!(hat, 7 | 0 | 1) { b |= bit(Btn::Up); }
    if matches!(hat, 1..=3) { b |= bit(Btn::Right); }
    if matches!(hat, 3..=5) { b |= bit(Btn::Down); }
    if matches!(hat, 5..=7) { b |= bit(Btn::Left); }
    // ✕ = A, ○ = B, □ = X, △ = Y (gleiche Position wie beim Xbox-Controller)
    for (m, btn) in [(0x10, Btn::X), (0x20, Btn::A), (0x40, Btn::B), (0x80, Btn::Y)] { if s.b0 & m != 0 { b |= bit(btn); } }
    for (m, btn) in [(0x01, Btn::LB), (0x02, Btn::RB), (0x04, Btn::LT), (0x08, Btn::RT), (0x10, Btn::Select), (0x20, Btn::Start), (0x40, Btn::LS), (0x80, Btn::RS)] {
        if s.b1 & m != 0 { b |= bit(btn); }
    }
    if s.b2 & 0x01 != 0 { b |= bit(Btn::Home); }
    let n = |v: u8| (v as f32 - 128.0) / 127.5;
    Frame { buttons: b, x: n(s.lx), y: n(s.ly), rx: n(s.rx), ry: n(s.ry) }
}

/// Linker Stick als virtuelle Richtungstaste (für Listen bzw. Pfeiltasten)
fn stick_dir(x: f32, y: f32, prev: u32) -> u32 {
    let mag = (x * x + y * y).sqrt();
    if mag > 0.55 {
        let d = if x.abs() > y.abs() { if x > 0.0 { Btn::Right } else { Btn::Left } } else if y > 0.0 { Btn::Down } else { Btn::Up };
        bit(d)
    } else if mag < 0.35 { 0 } else { prev }
}

// ---------------- SofaOS-Modus: Ereignisse an die Oberfläche ----------------

#[derive(Default)]
struct Engine {
    prev: u32,
    prev_stick: u32,
    repeat_at: [Option<Instant>; 17],
    stick_angle: Option<f32>,
}

impl Engine {
    fn step(&mut self, f: &Frame, send: &impl Fn(Ev)) {
        let mag = (f.x * f.x + f.y * f.y).sqrt();
        if mag > 0.55 {
            let ang = f.x.atan2(-f.y).to_degrees().rem_euclid(360.0);
            let diff = self.stick_angle.map(|a| { let d = (a - ang).abs() % 360.0; d.min(360.0 - d) }).unwrap_or(999.0);
            if diff > 4.0 { self.stick_angle = Some(ang); send(Ev::Stick(ang)); }
        } else if mag < 0.35 && self.stick_angle.take().is_some() {
            send(Ev::StickCenter);
        }
        let stick = stick_dir(f.x, f.y, self.prev_stick);
        let now = Instant::now();
        for (k, b) in ALL.iter().enumerate() {
            let m = 1u32 << k;
            for (src, was, is) in [(Src::Pad, self.prev & m != 0, f.buttons & m != 0), (Src::Stick, self.prev_stick & m != 0, stick & m != 0)] {
                if is && !was {
                    send(Ev::Press(*b, src, false));
                    if repeats(*b) { self.repeat_at[k] = Some(now + Duration::from_millis(380)); }
                } else if is && was && repeats(*b) {
                    if let Some(t) = self.repeat_at[k] {
                        if now >= t { send(Ev::Press(*b, src, true)); self.repeat_at[k] = Some(now + Duration::from_millis(110)); }
                    }
                } else if !is && was {
                    send(Ev::Release(*b, src));
                }
            }
        }
        self.prev = f.buttons;
        self.prev_stick = stick;
    }

    fn release_all(&mut self, send: &impl Fn(Ev)) {
        for (k, b) in ALL.iter().enumerate() {
            if self.prev & (1 << k) != 0 { send(Ev::Release(*b, Src::Pad)); }
            if self.prev_stick & (1 << k) != 0 { send(Ev::Release(*b, Src::Stick)); }
        }
        *self = Engine::default();
    }

    /// Was gerade gehalten wird, gilt als „schon gedrückt“ – löst also nichts aus
    fn sync(&mut self, f: &Frame) {
        self.prev = f.buttons;
        self.prev_stick = stick_dir(f.x, f.y, 0);
        self.repeat_at = [None; 17];
    }
}

// ---------------- App-Modus: Controller → Tastatur + Maus ----------------

fn key_input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let ext = matches!(vk, VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT);
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up { flags |= KEYEVENTF_KEYUP; }
    if ext { flags |= KEYEVENTF_EXTENDEDKEY; }
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn mouse_input(dx: i32, dy: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

fn send_inputs(v: &[INPUT]) {
    if !v.is_empty() { unsafe { SendInput(v, std::mem::size_of::<INPUT>() as i32); } }
}

/// Tastenkürzel je Controller-Taste (gedrückt halten = Taste(n) halten)
fn keys_for(b: Btn, profile: u8) -> &'static [VIRTUAL_KEY] {
    match b {
        Btn::Up => &[VK_UP],
        Btn::Down => &[VK_DOWN],
        Btn::Left => &[VK_LEFT],
        Btn::Right => &[VK_RIGHT],
        Btn::A => &[VK_RETURN],
        Btn::B if profile == PROFILE_BRAVE => &[VK_MENU, VK_LEFT],   // Browser: zurück
        Btn::B => &[VK_ESCAPE],
        Btn::X => &[VK_BACK],
        Btn::Y => &[VK_SPACE],
        Btn::LB => &[VK_SHIFT, VK_TAB],
        Btn::RB => &[VK_TAB],
        _ => &[],
    }
}

#[derive(Default)]
struct Emu {
    prev: u32,
    repeat_at: [Option<Instant>; 17],
    frac: (f32, f32),
}

impl Emu {
    fn step(&mut self, f: &Frame, profile: u8) {
        let cur = f.buttons | stick_dir(f.x, f.y, self.prev & 0x0F);
        let now = Instant::now();
        let mut out: Vec<INPUT> = vec![];
        // YouTube: L2/R2 = leiser/lauter (Windows-Lautstärke, gehalten wiederholt) – Maus dort nur mit R3
        let yt = profile == PROFILE_YOUTUBE;
        for (k, b) in ALL.iter().enumerate() {
            let m = 1u32 << k;
            let (was, is) = (self.prev & m != 0, cur & m != 0);
            match b {
                Btn::LT | Btn::RT if yt => {
                    let fire = if is && !was {
                        self.repeat_at[k] = Some(now + Duration::from_millis(380));
                        true
                    } else if is && self.repeat_at[k].is_some_and(|t| now >= t) {
                        self.repeat_at[k] = Some(now + Duration::from_millis(110));
                        true
                    } else { false };
                    if fire {
                        let vk = if *b == Btn::LT { VK_VOLUME_DOWN } else { VK_VOLUME_UP };
                        out.extend([key_input(vk, false), key_input(vk, true)]);
                    }
                }
                // Maustasten: weiter unten
                Btn::RT | Btn::LT | Btn::RS => {}
                _ => {
                    let keys = keys_for(*b, profile);
                    if is && !was {
                        out.extend(keys.iter().map(|k| key_input(*k, false)));
                        if is_dir(*b) { self.repeat_at[k] = Some(now + Duration::from_millis(380)); }
                    } else if is && was && is_dir(*b) {
                        if let Some(t) = self.repeat_at[k] {
                            if now >= t { out.extend(keys.iter().map(|k| key_input(*k, false))); self.repeat_at[k] = Some(now + Duration::from_millis(90)); }
                        }
                    } else if !is && was {
                        out.extend(keys.iter().rev().map(|k| key_input(*k, true)));
                    }
                }
            }
        }
        // R2 oder R3 (rechten Stick drücken) = Linksklick, L2 = Rechtsklick (YouTube: nur R3)
        for (mask, down, up) in [(left_mask(profile), MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP), (right_mask(profile), MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)] {
            let (was, is) = (self.prev & mask != 0, cur & mask != 0);
            if is && !was { out.push(mouse_input(0, 0, down)); }
            if !is && was { out.push(mouse_input(0, 0, up)); }
        }
        send_inputs(&out);
        self.prev = cur;
        self.move_cursor(f);
    }

    /// Rechter Stick = Mauszeiger. Kubische Kurve: leicht ausgelenkt sehr fein, am Anschlag zügig.
    /// Bewegt den Zeiger direkt (unabhängig von der Windows-Zeigerbeschleunigung) und hält ihn auf dem Fernseher.
    fn move_cursor(&mut self, f: &Frame) {
        const DEAD: f32 = 0.18;
        let mag = (f.rx * f.rx + f.ry * f.ry).sqrt();
        if mag <= DEAD { self.frac = (0.0, 0.0); return; }
        // Zeiger liegt noch auf dem Schreibtisch: erst in die Mitte des Fernsehers holen
        if cursor_to_tv() { self.frac = (0.0, 0.0); return; }
        let s = ((mag - DEAD) / (1.0 - DEAD)).min(1.0);
        let mult = match MOUSE_SPEED.load(Ordering::Relaxed) { 0 => 0.55, 2 => 1.7, _ => 1.0 };
        let speed = (0.25 + 12.0 * s * s * s) * mult; // Pixel pro 16 ms → mittel max. ≈ 770 px/s
        self.frac.0 += f.rx / mag * speed;
        self.frac.1 += f.ry / mag * speed;
        let (dx, dy) = (self.frac.0.trunc() as i32, self.frac.1.trunc() as i32);
        self.frac = (self.frac.0.fract(), self.frac.1.fract());
        if dx == 0 && dy == 0 { return; }
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos};
        let mut p = POINT::default();
        if unsafe { GetCursorPos(&mut p) }.is_err() { return; }
        let (mut x, mut y) = (p.x + dx, p.y + dy);
        // auf dem Fernseher halten – Lage wird laufend aktualisiert (Windows ordnet manchmal neu an)
        if let Some((l, t, w, h)) = crate::display::tv_rect() {
            x = x.clamp(l, l + w as i32 - 1);
            y = y.clamp(t, t + h as i32 - 1);
        }
        unsafe { let _ = SetCursorPos(x, y); }
    }

    fn sync(&mut self, f: &Frame) {
        self.prev = f.buttons | stick_dir(f.x, f.y, 0);
        self.repeat_at = [None; 17];
        self.frac = (0.0, 0.0);
    }

    /// Beim Verlassen alle gedrückten Tasten loslassen
    fn release_all(&mut self, profile: u8) {
        let mut out = vec![];
        if self.prev & left_mask(profile) != 0 { out.push(mouse_input(0, 0, MOUSEEVENTF_LEFTUP)); }
        if self.prev & right_mask(profile) != 0 { out.push(mouse_input(0, 0, MOUSEEVENTF_RIGHTUP)); }
        for (k, b) in ALL.iter().enumerate() {
            if self.prev & (1 << k) == 0 || matches!(b, Btn::RT | Btn::LT | Btn::RS) { continue; }
            out.extend(keys_for(*b, profile).iter().rev().map(|k| key_input(*k, true)));
        }
        send_inputs(&out);
        *self = Emu::default();
    }
}

fn left_mask(profile: u8) -> u32 { if profile == PROFILE_YOUTUBE { bit(Btn::RS) } else { bit(Btn::RT) | bit(Btn::RS) } }
fn right_mask(profile: u8) -> u32 { if profile == PROFILE_YOUTUBE { 0 } else { bit(Btn::LT) } }

// ---------------- Zurück-Kombi (Spiel- und App-Modus) ----------------

#[derive(Default)]
struct Combo { since: Option<Instant>, fired: bool, home_prev: bool }

impl Combo {
    /// PS-Taste oder Start + Ansicht 0,6 s halten → SofaOS bzw. Umschalter
    fn step(&mut self, f: &Frame, send: &impl Fn(Ev)) -> bool {
        let home = f.buttons & bit(Btn::Home) != 0;
        let home_edge = home && !self.home_prev;
        self.home_prev = home;
        if home_edge { send(Ev::Summon); return true; }
        let combo = bit(Btn::Start) | bit(Btn::Select);
        match (f.buttons & combo == combo, self.since) {
            (true, None) => { self.since = Some(Instant::now()); self.fired = false; }
            (true, Some(t)) if !self.fired && t.elapsed() >= Duration::from_millis(600) => { self.fired = true; send(Ev::Summon); return true; }
            (false, _) => self.since = None,
            _ => {}
        }
        false
    }

    fn sync(&mut self, f: &Frame) {
        // eine noch gehaltene Kombi löst erst nach dem Loslassen wieder aus
        let combo = bit(Btn::Start) | bit(Btn::Select);
        *self = Combo { since: (f.buttons & combo == combo).then(Instant::now), fired: true, home_prev: f.buttons & bit(Btn::Home) != 0 };
    }
}

fn level(pct: u8) -> u8 { match pct { 70.. => 3, 40..=69 => 2, 15..=39 => 1, _ => 0 } }

// ---------------- Eigene Spiele: Zustand an den Spiele-Server ----------------

/// JSON-Zeile für ein eigenes Spiel (arcade.rs): Tasten als Bits in der Reihenfolge von ALL (ohne PS-Taste,
/// die holt SofaOS), Sticks in Hundertsteln (y nach unten positiv), PlayStation oder Xbox.
/// Ohne Frame: alles losgelassen (Spiel nicht vorne).
fn pad_line(f: Option<&Frame>, connected: bool, ps: bool) -> String {
    let q = |v: f32| (v.clamp(-1.0, 1.0) * 100.0).round() as i32;
    match f.filter(|_| connected) {
        Some(f) => format!(r#"{{"c":1,"ps":{},"b":{},"a":[{},{},{},{}]}}"#,
            ps as u8, f.buttons & !bit(Btn::Home), q(f.x), q(f.y), q(f.rx), q(f.ry)),
        None => format!(r#"{{"c":{},"ps":{},"b":0,"a":[0,0,0,0]}}"#, connected as u8, ps as u8),
    }
}

pub fn start(send: impl Fn(Ev) + Send + 'static) {
    thread::spawn(move || {
        let mut engine = Engine::default();
        let mut emu = Emu::default();
        let mut combo = Combo::default();
        let mut xidx: Option<u32> = None;
        let mut sony: Option<Sony> = None;
        let mut last_x_scan = Instant::now() - Duration::from_secs(10);
        let mut last_s_scan = Instant::now() - Duration::from_secs(10);
        let mut last_battery = Instant::now() - Duration::from_secs(60);
        // nach Wechsel des Fensters vorne: gehaltene Tasten nicht als neue Drücke werten
        let mut resync = true;
        // Vordergrund-Fenster, seine Einordnung und wann sie geprüft wurde
        let mut fg: (isize, Fg, Instant) = (0, Fg::Ours, Instant::now());
        let mut owner = Fg::Ours;

        loop {
            // Steam/Spiel oder fremdes Programm vorne: es reichen 20 Abfragen pro Sekunde (PS-Taste, Kombi)
            let tick = Duration::from_millis(if matches!(owner, Fg::Ours | Fg::App(_) | Fg::Arcade) { 16 } else { 50 });

            // Zustand des aktuellen Controllers holen
            let frame = if let Some(i) = xidx {
                let mut st = XINPUT_STATE::default();
                if unsafe { XInputGetState(i, &mut st) } != 0 {
                    xidx = None;
                    PAD.store(u32::MAX, Ordering::Relaxed);
                    engine.release_all(&send);
                    if let Fg::App(p) = owner { emu.release_all(p); }
                    crate::arcade::publish(&pad_line(None, false, false));
                    send(Ev::Connected(None));
                    continue;
                }
                if last_battery.elapsed() >= Duration::from_secs(30) {
                    last_battery = Instant::now();
                    let mut b = XINPUT_BATTERY_INFORMATION::default();
                    if unsafe { XInputGetBatteryInformation(i, BATTERY_DEVTYPE_GAMEPAD, &mut b) } == 0 {
                        send(Ev::Battery(Some(if b.BatteryType == BATTERY_TYPE_WIRED { 255 } else { b.BatteryLevel.0 })));
                    }
                }
                Some(xinput_frame(&st.Gamepad))
            } else if let Some(s) = &sony {
                if !s.alive.load(Ordering::SeqCst) {
                    sony = None;
                    engine.release_all(&send);
                    if let Fg::App(p) = owner { emu.release_all(p); }
                    crate::arcade::publish(&pad_line(None, false, true));
                    send(Ev::Connected(None));
                    continue;
                }
                let snap = s.state.lock().ok().and_then(|g| *g);
                if let Some(snap) = &snap {
                    if last_battery.elapsed() >= Duration::from_secs(30) {
                        last_battery = Instant::now();
                        if let Some(p) = snap.battery { send(Ev::Battery(Some(level(p)))); }
                    }
                }
                snap.as_ref().map(sony_frame)
            } else {
                // Suchen: XInput jede Sekunde, HID alle 3 Sekunden
                if last_x_scan.elapsed() >= Duration::from_secs(1) {
                    last_x_scan = Instant::now();
                    for n in 0..4 {
                        let mut st = XINPUT_STATE::default();
                        if unsafe { XInputGetState(n, &mut st) } == 0 {
                            xidx = Some(n);
                            PAD.store(n, Ordering::Relaxed);
                            last_battery = Instant::now() - Duration::from_secs(60);
                            send(Ev::Connected(Some("Xbox-Controller")));
                            resync = true;
                            break;
                        }
                    }
                }
                if xidx.is_none() && last_s_scan.elapsed() >= Duration::from_secs(3) {
                    last_s_scan = Instant::now();
                    if let Some(s) = sony::find() {
                        send(Ev::Connected(Some(s.name)));
                        resync = true;
                        last_battery = Instant::now() - Duration::from_secs(25);
                        sony = Some(s);
                        continue;
                    }
                }
                thread::sleep(Duration::from_millis(250));
                continue;
            };

            if let Some(f) = frame {
                // Wem gehört das Fenster vorne? SofaOS → bedienen; App auf dem Fernseher → Tastatur + Maus;
                // Steam/Spiel/sonstiges → nur PS-Taste bzw. Kombi (holt SofaOS bzw. den Umschalter).
                let now = if OVERLAY.load(Ordering::Relaxed) {
                    Fg::Ours
                } else if FOCUS_CHECK.load(Ordering::Relaxed) {
                    let (h, pid) = launch::foreground();
                    if h != 0 && (h != fg.0 || fg.2.elapsed() >= Duration::from_millis(800)) {
                        fg = (h, launch::classify(h, pid), Instant::now());
                    }
                    fg.1
                } else {
                    Fg::Ours
                };
                let ps = sony.is_some();
                if now != owner {
                    if owner == Fg::Ours { engine.release_all(&send); }
                    if let Fg::App(p) = owner { emu.release_all(p); }
                    // Spiel nicht mehr vorne: dort ist dann nichts mehr gedrückt
                    if owner == Fg::Arcade { crate::arcade::publish(&pad_line(None, true, ps)); }
                    owner = now;
                    resync = true;
                }
                if resync {
                    resync = false;
                    engine.sync(&f);
                    emu.sync(&f);
                    combo.sync(&f);
                } else {
                    match owner {
                        Fg::Ours => engine.step(&f, &send),
                        Fg::App(p) => { if combo.step(&f, &send) { emu.release_all(p); } else { emu.step(&f, p); } }
                        // eigenes Spiel: Zustand weiterreichen; PS-Taste bzw. Kombi holt wie sonst SofaOS
                        Fg::Arcade => {
                            let summoned = combo.step(&f, &send);
                            crate::arcade::publish(&pad_line((!summoned).then_some(&f), true, ps));
                        }
                        _ => { combo.step(&f, &send); }
                    }
                }
            }
            thread::sleep(tick);
        }
    });
}
