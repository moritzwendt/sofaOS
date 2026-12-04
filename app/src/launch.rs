//! Apps starten, im Hintergrund beobachten, zwischen ihnen umschalten.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PWSTR, w};

/// Woran erkennt man, dass die gestartete App wieder geschlossen wurde?
pub enum Watch {
    /// Steam Big Picture: Fenster mit „Big Picture“ im Titel verschwindet
    BigPicture,
    /// Ein Steam-Spiel: Registry-Wert RunningAppID fällt auf 0
    SteamGame,
    /// Sichtbare Fenster eines Programms (z. B. spotify.exe) verschwinden
    WindowsOf(&'static str),
    /// Brave mit dem normalen Profil: Fenster auf dem Fernseher und – in den ersten Sekunden – neu
    /// aufgegangene Fenster. Ein schon offenes Brave auf dem Schreibtisch bleibt, wo es ist.
    Brave,
    /// Eigene Browser-Instanz (YouTube, eigenes Spiel), erkannt am Profil-Ordner – frisch gestartet
    /// (der gestartete Prozess gibt den Aufruf evtl. nur an eine laufende Instanz weiter) oder übernommen
    Inst(Inst, Option<std::process::Child>),
}

/// Eigene Browser-Instanzen von SofaOS: eigener Profil-Ordner unter %APPDATA%\SofaOS
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Inst { YouTube, Arcade }

impl Inst {
    pub fn dir(self) -> PathBuf {
        crate::config::data_dir().join(match self { Inst::YouTube => "youtube-profil", Inst::Arcade => "spiele-profil" })
    }
    /// zuletzt gefundener Browser-Prozess der Instanz (für die schnelle Einordnung des Vordergrunds)
    pub fn pid(self) -> &'static AtomicU32 { match self { Inst::YouTube => &YOUTUBE_PID, Inst::Arcade => &ARCADE_PID } }
}

/// Fensterlose Sichtprüfung: nie wirklich etwas starten
pub static DRY_RUN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn dry() -> bool { DRY_RUN.load(std::sync::atomic::Ordering::Relaxed) }

pub fn shell_open(target: &str) -> bool {
    if dry() { return false; }
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(target), None, None, SW_SHOWNORMAL) };
    r.0 as isize > 32
}

fn first_existing(cands: &[PathBuf]) -> Option<PathBuf> {
    cands.iter().find(|p| p.exists()).cloned()
}

fn env_path(var: &str, rest: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(var).unwrap_or_default()).join(rest)
}

pub fn brave() -> Option<PathBuf> {
    first_existing(&[
        env_path("ProgramFiles", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
        env_path("ProgramFiles(x86)", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
        env_path("LOCALAPPDATA", r"BraveSoftware\Brave-Browser\Application\brave.exe"),
    ])
}

fn edge() -> Option<PathBuf> {
    first_existing(&[
        env_path("ProgramFiles(x86)", r"Microsoft\Edge\Application\msedge.exe"),
        env_path("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
    ])
}

/// Brave im Vollbild öffnen (optional mit Adresse)
pub fn open_brave(url: Option<&str>) -> bool {
    if dry() { return false; }
    let Some(exe) = brave() else { return url.map(shell_open).unwrap_or(false) };
    let mut c = std::process::Command::new(exe);
    c.args(["--new-window", "--start-fullscreen"]);
    c.args(tv_args());
    if let Some(u) = url { c.arg(u); }
    c.spawn().is_ok()
}

/// Chromium-Startparameter, damit das Fenster direkt auf dem Fernseher aufgeht
/// (greift, wenn der Browser-Prozess neu startet; sonst holt `watch` das Fenster nach)
fn tv_args() -> Vec<String> {
    match crate::display::tv_rect() {
        Some((x, y, w, h)) => vec![format!("--window-position={x},{y}"), format!("--window-size={w},{h}")],
        None => vec![],
    }
}

/// YouTube in der Fernsehansicht: eigener Browser-Prozess mit eigenem Profil und TV-Kennung,
/// damit Flags greifen und wir ihn beim Zurückkehren sauber schließen können.
pub fn open_youtube(query: Option<&str>) -> Option<std::process::Child> {
    if dry() { return None; }
    let exe = brave().or_else(edge)?;
    let profile = crate::config::data_dir().join("youtube-profil");
    let url = match query {
        Some(q) => format!("https://www.youtube.com/tv#/search?q={}", encode(q)),
        None => "https://www.youtube.com/tv".into(),
    };
    std::process::Command::new(exe)
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--app={url}"))
        .arg("--start-fullscreen")
        .args(tv_args())
        .arg("--no-first-run")
        .arg("--user-agent=Mozilla/5.0 (SMART-TV; Linux; Tizen 6.5) AppleWebKit/537.36 (KHTML, like Gecko) 85.0.4183.93/6.5 TV Safari/537.36")
        .creation_flags(0)
        .spawn()
        .ok()
}

/// Eigenes Spiel (arcade.rs): eigener Browser-Prozess im App-Modus mit eigenem Profil, Ton ohne Klick
pub fn open_arcade(url: &str) -> Option<std::process::Child> {
    if dry() { return None; }
    let exe = brave().or_else(edge)?;
    let profile = crate::config::data_dir().join("spiele-profil");
    std::process::Command::new(exe)
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--app={url}"))
        .arg("--start-fullscreen")
        .args(tv_args())
        .arg("--no-first-run")
        .arg("--autoplay-policy=no-user-gesture-required")
        .arg("--overscroll-history-navigation=0")
        .spawn()
        .ok()
}

fn encode(q: &str) -> String {
    q.bytes().map(|b| match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
        b' ' => "+".into(),
        _ => format!("%{b:02X}"),
    }).collect()
}

pub fn open_spotify() -> bool {
    if dry() { return false; }
    let exe = env_path("APPDATA", r"Spotify\Spotify.exe");
    if exe.exists() && std::process::Command::new(exe).spawn().is_ok() {
        return true;
    }
    shell_open("spotify:")
}

// ---------- Fenster ----------

/// Vollständiger Programmpfad eines Prozesses (klein geschrieben), leer falls nicht lesbar
fn path_of_pid(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !ok { return String::new(); }
        String::from_utf16_lossy(&buf[..len as usize]).to_lowercase()
    }
}

fn file_name(path: &str) -> &str { path.rsplit('\\').next().unwrap_or("") }

/// Befehlszeile eines Prozesses (klein geschrieben), leer falls nicht lesbar
fn cmdline_of(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut out = String::new();
        let mut len = 0u32;
        let _ = NtQueryInformationProcess(h, ProcessCommandLineInformation, std::ptr::null_mut(), 0, &mut len);
        if len > 0 && len < 1 << 20 {
            // als u64 anlegen: der Puffer beginnt mit einem UNICODE_STRING (braucht 8-Byte-Ausrichtung)
            let mut buf = vec![0u64; (len as usize).div_ceil(8)];
            if NtQueryInformationProcess(h, ProcessCommandLineInformation, buf.as_mut_ptr().cast(), len, &mut len).is_ok() {
                let us = &*(buf.as_ptr() as *const UNICODE_STRING);
                let n = us.Length as usize / 2;
                let p = us.Buffer.0 as *const u16;
                let (lo, hi) = (buf.as_ptr() as usize, buf.as_ptr() as usize + buf.len() * 8);
                // der Text liegt im selben Puffer – sonst lieber nichts lesen
                if !p.is_null() && p as usize >= lo && p as usize + n * 2 <= hi {
                    out = String::from_utf16_lossy(std::slice::from_raw_parts(p, n)).to_lowercase();
                }
            }
        }
        let _ = CloseHandle(h);
        out
    }
}

/// Gehört der Prozess zu einer eigenen Instanz (Brave/Edge mit SofaOS-Profil)?
pub fn inst_of(pid: u32) -> Option<Inst> {
    if pid == 0 { return None; }
    let all = [Inst::YouTube, Inst::Arcade];
    if let Some(i) = all.into_iter().find(|i| i.pid().load(Ordering::Relaxed) == pid) { return Some(i); }
    let f = path_of_pid(pid);
    if !matches!(file_name(&f), "brave.exe" | "msedge.exe") { return None; }
    let c = cmdline_of(pid);
    all.into_iter().find(|i| c.contains(&i.dir().to_string_lossy().to_lowercase()))
}

fn pid_of_window(h: isize) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(HWND(h as *mut _), Some(&mut pid)); }
    pid
}

/// Titel eines Fensters
/// nur fensterlose Vorschau (DRY_RUN): erfundene Fenster mit Titel (headless.rs, Taste „apps“)
pub static FAKE_TITLES: Mutex<Vec<(isize, String)>> = Mutex::new(Vec::new());

pub fn title_of(h: isize) -> String {
    if dry() { return FAKE_TITLES.lock().ok().and_then(|v| v.iter().find(|x| x.0 == h).map(|x| x.1.clone())).unwrap_or_default(); }
    let mut buf = [0u16; 256];
    let n = unsafe { GetWindowTextW(HWND(h as *mut _), &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Liegt das Programm in einer Steam-Bibliothek? (…\steamapps\common\Spiel\…)
fn is_steam_game(path: &str) -> bool {
    // Werkzeuge aus der Steam-Bibliothek (Wallpaper Engine läuft dauerhaft) zählen nicht als Spiel
    const TOOLS: [&str; 5] = ["\\wallpaper_engine\\", "\\blender\\", "\\crosshair x\\", "\\crosshair v2\\", "\\steamworks shared\\"];
    path.contains("\\steamapps\\common\\") && !TOOLS.iter().any(|t| path.contains(t))
}

/// Steam-Big-Picture-Fenster – Titel je nach Sprache „Big Picture“, „Big-Picture-Modus“ …
fn is_big_picture(title: &str) -> bool {
    let n: String = title.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    n.contains("bigpicture")
}

/// Welche Fenster suchen wir?
enum Want { Exe(String), BigPicture, SteamGames, Inst(Inst), Brave }

struct Scan { want: Want, found: Vec<isize> }

unsafe extern "system" fn scan_cb(h: HWND, l: LPARAM) -> BOOL {
    unsafe {
        let s = &mut *(l.0 as *mut Scan);
        if !IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 {
            return true.into();
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let hit = match &s.want {
            Want::Exe(exe) => file_name(&path_of_pid(pid)) == exe,
            Want::Inst(i) => inst_of(pid) == Some(*i),
            // normales Brave: ohne die eigenen Instanzen (YouTube, eigene Spiele laufen auch in brave.exe)
            Want::Brave => file_name(&path_of_pid(pid)) == "brave.exe" && inst_of(pid).is_none(),
            Want::BigPicture => {
                let mut buf = [0u16; 256];
                let n = GetWindowTextW(h, &mut buf);
                is_big_picture(&String::from_utf16_lossy(&buf[..n.max(0) as usize]))
            }
            Want::SteamGames => pid != std::process::id() && is_steam_game(&path_of_pid(pid)),
        };
        if hit { s.found.push(h.0 as isize); }
        true.into()
    }
}

/// Sichtbare Fenster mit Titel, auf die `want` passt
fn scan(want: Want) -> Vec<isize> {
    let mut s = Scan { want, found: vec![] };
    unsafe { let _ = EnumWindows(Some(scan_cb), LPARAM(&mut s as *mut Scan as isize)); }
    s.found
}

fn exe(e: &str) -> Want { Want::Exe(e.to_lowercase()) }

/// Fenster auf den Fernseher holen, falls es woanders liegt (Vollbild bleibt Vollbild, sonst maximiert).
/// Gibt `true` zurück, wenn verschoben wurde.
fn move_to(h: HWND, tv: (i32, i32, u32, u32)) -> bool {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    unsafe {
        let mut wr = RECT::default();
        if GetWindowRect(h, &mut wr).is_err() { return false; }
        // winzige Hilfsfenster in Ruhe lassen
        if wr.right - wr.left < 200 || wr.bottom - wr.top < 150 { return false; }
        let (cx, cy) = ((wr.left + wr.right) / 2, (wr.top + wr.bottom) / 2);
        let (tx, ty, tw, th) = (tv.0, tv.1, tv.2 as i32, tv.3 as i32);
        if cx >= tx && cx < tx + tw && cy >= ty && cy < ty + th {
            return false; // liegt schon auf dem Fernseher
        }
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let full = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() && wr == mi.rcMonitor;
        if full {
            let _ = SetWindowPos(h, None, tx, ty, tw, th, SWP_NOZORDER | SWP_NOACTIVATE);
        } else {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetWindowPos(h, None, tx + 60, ty + 60, (tw - 120).max(400), (th - 120).max(300), SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = ShowWindow(h, SW_MAXIMIZE);
        }
        crate::log::line(&format!("Fenster von {},{} nach {tx},{ty} verschoben ({})", wr.left, wr.top, if full { "Vollbild" } else { "maximiert" }));
        true
    }
}

/// Fenster auf einen Bildschirm (x, y, Breite, Höhe) verschieben – Schreibtisch-Tafel „Hierher holen“
pub fn move_window(h: isize, rect: (i32, i32, u32, u32)) -> bool {
    if dry() || h == 0 { return false; }
    move_to(HWND(h as *mut _), rect)
}

/// Ein normales Programmfenster (Fensterlisten der Schreibtisch-Tafel)
pub struct Win { pub h: isize, pub title: String, pub app: String, pub center: (i32, i32) }

unsafe extern "system" fn app_cb(h: HWND, l: LPARAM) -> BOOL {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    unsafe {
        let out = &mut *(l.0 as *mut Vec<Win>);
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || GetWindowTextLengthW(h) == 0 { return true.into(); }
        // nur Hauptfenster wie in der Taskleiste: keine Unter-, Werkzeug- und Hilfsfenster
        if let Ok(o) = GetWindow(h, GW_OWNER) && !o.is_invalid() { return true.into(); }
        if (GetWindowLongW(h, GWL_EXSTYLE) as u32) & WS_EX_TOOLWINDOW.0 != 0 { return true.into(); }
        // von Windows versteckt (Fenster anderer virtueller Desktops, schlafende Store-Apps)
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4);
        if cloaked != 0 { return true.into(); }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == std::process::id() { return true.into(); }
        let mut cls = [0u16; 64];
        let n = GetClassNameW(h, &mut cls);
        let cls = String::from_utf16_lossy(&cls[..n.max(0) as usize]);
        if matches!(cls.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") { return true.into(); }
        let mut r = RECT::default();
        if GetWindowRect(h, &mut r).is_err() || r.right - r.left < 200 || r.bottom - r.top < 150 { return true.into(); }
        let exe = file_name(&path_of_pid(pid)).to_lowercase();
        // Wallpaper Engine läuft dauernd mit – kein Fenster zum Verschieben
        if exe.starts_with("wallpaper") { return true.into(); }
        let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
        let mut app: String = stem.chars().take(1).flat_map(|c| c.to_uppercase()).collect();
        app.extend(stem.chars().skip(1));
        out.push(Win { h: h.0 as isize, title: title_of(h.0 as isize), app, center: ((r.left + r.right) / 2, (r.top + r.bottom) / 2) });
        true.into()
    }
}

/// Normale Programmfenster (nicht minimiert, ohne SofaOS selbst), vorderstes zuerst
pub fn app_windows() -> Vec<Win> {
    let mut v: Vec<Win> = vec![];
    unsafe { let _ = EnumWindows(Some(app_cb), LPARAM(&mut v as *mut Vec<Win> as isize)); }
    v
}


// ---------- Wem gehört das Vordergrundfenster? ----------

/// Bestimmt, was der Controller gerade tut.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fg {
    /// SofaOS selbst
    Ours,
    /// Steam, Big Picture oder ein Steam-Spiel: der Controller gehört Steam bzw. dem Spiel
    Steam,
    /// App ohne Controller-Unterstützung auf dem Fernseher (YouTube, Brave, Spotify) → Tastatur + Maus mit Profil
    App(u8),
    /// eigenes Spiel (arcade.rs): SofaOS reicht den Controller über seinen Spiele-Server weiter
    Arcade,
    /// alles andere (z. B. Programme auf dem Schreibtisch): nur die PS-Taste zählt
    Other,
}

/// Prozess der eigenen YouTube-Instanz (für das passende Controller-Profil)
pub static YOUTUBE_PID: AtomicU32 = AtomicU32::new(0);
/// Prozess des Browser-Fensters mit einem eigenen Spiel
pub static ARCADE_PID: AtomicU32 = AtomicU32::new(0);

/// Vordergrundfenster und sein Prozess (0, 0 wenn gerade keins)
pub fn foreground() -> (isize, u32) {
    unsafe {
        let h = GetForegroundWindow();
        let mut pid = 0u32;
        if !h.is_invalid() { GetWindowThreadProcessId(h, Some(&mut pid)); }
        (h.0 as isize, pid)
    }
}

/// Liegt das Fenster (Mittelpunkt) auf dem Fernseher? Ohne Fernseher zählt jedes Fenster.
pub fn on_tv(h: isize) -> bool {
    let Some((x, y, w, hh)) = crate::display::tv_rect() else { return true };
    let mut r = RECT::default();
    if unsafe { GetWindowRect(HWND(h as *mut _), &mut r) }.is_err() { return false; }
    let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    cx >= x && cx < x + w as i32 && cy >= y && cy < y + hh as i32
}

pub fn classify(h: isize, pid: u32) -> Fg {
    use crate::gamepad::{PROFILE_BRAVE, PROFILE_SPOTIFY, PROFILE_YOUTUBE};
    if pid == std::process::id() { return Fg::Ours; }
    let inst = inst_of(pid);
    if inst == Some(Inst::Arcade) { return Fg::Arcade; }
    let p = path_of_pid(pid);
    let f = file_name(&p);
    if f == "steam.exe" || f == "steamwebhelper.exe" || is_steam_game(&p) { return Fg::Steam; }
    let profile = if inst == Some(Inst::YouTube) { Some(PROFILE_YOUTUBE) }
        else if f == "spotify.exe" { Some(PROFILE_SPOTIFY) }
        else if f == "brave.exe" || f == "msedge.exe" { Some(PROFILE_BRAVE) }
        else { None };
    // Tastatur + Maus nur für Apps auf dem Fernseher – nie für ein Brave auf dem Schreibtisch
    match profile { Some(pr) if on_tv(h) => Fg::App(pr), _ => Fg::Other }
}

// ---------- Steam ----------

/// Läuft der Steam-Client?
pub fn steam_running() -> bool {
    let pid = crate::system::reg_dword(r"Software\Valve\Steam\ActiveProcess", "pid").unwrap_or(0);
    pid != 0 && file_name(&path_of_pid(pid)) == "steam.exe"
}

/// AppID des laufenden Steam-Spiels (0 = keins)
pub fn running_game() -> u32 {
    let id = crate::system::reg_dword(r"Software\Valve\Steam", "RunningAppID").unwrap_or(0);
    if crate::data::NOT_GAMES.contains(&id) { 0 } else { id }
}

fn largest(v: Vec<isize>) -> Option<isize> {
    v.into_iter().max_by_key(|h| {
        let mut r = RECT::default();
        if unsafe { GetWindowRect(HWND(*h as *mut _), &mut r) }.is_err() { return 0; }
        ((r.right - r.left).max(0) as i64) * ((r.bottom - r.top).max(0) as i64)
    })
}

pub fn big_picture_window() -> Option<isize> { largest(scan(Want::BigPicture)) }
pub fn game_window() -> Option<isize> { largest(scan(Want::SteamGames)) }
pub fn windows_of(exe_name: &str) -> Vec<isize> { scan(exe(exe_name)) }
/// Fenster einer eigenen Instanz (vorderstes zuerst)
pub fn inst_windows(i: Inst) -> Vec<isize> { scan(Want::Inst(i)) }
/// Fenster des normalen Brave (ohne die eigenen Instanzen), vorderstes zuerst
pub fn brave_windows() -> Vec<isize> { scan(Want::Brave) }
/// Fenster des normalen Brave auf dem Fernseher (vorderstes zuerst)
pub fn brave_on_tv() -> Vec<isize> { scan(Want::Brave).into_iter().filter(|h| on_tv(*h)).collect() }

/// Eigene Instanz schließen: Fenster höflich schließen, nach kurzer Zeit den Browser-Prozess beenden
/// (gibt Speicher frei; Schließen klappt so immer). Blockiert bis zu ~3 s – nur im Hintergrund aufrufen.
pub fn close_inst(i: Inst) {
    if dry() { return; }
    let wins = inst_windows(i);
    let pid = wins.first().map(|h| pid_of_window(*h)).unwrap_or_else(|| i.pid().load(Ordering::Relaxed));
    for h in &wins { close(*h); }
    for _ in 0..25 {
        if inst_windows(i).is_empty() { break; }
        thread::sleep(Duration::from_millis(100));
    }
    // nur, wenn der Prozess wirklich zu dieser Instanz gehört (nie einen fremden Prozess beenden)
    if pid != 0 && matches!(file_name(&path_of_pid(pid)), "brave.exe" | "msedge.exe")
        && cmdline_of(pid).contains(&i.dir().to_string_lossy().to_lowercase()) {
        kill_pid(pid);
    }
    let _ = i.pid().compare_exchange(pid, 0, Ordering::Relaxed, Ordering::Relaxed);
}

/// Gibt es das Fenster noch (und ist es sichtbar)?
pub fn alive(h: isize) -> bool {
    let h = HWND(h as *mut _);
    unsafe { IsWindow(Some(h)).as_bool() && IsWindowVisible(h).as_bool() }
}

/// Alt-Taste kurz drücken: erlaubt danach SetForegroundWindow (Fokus-Sperre von Windows)
fn alt_tap() {
    let alt = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VK_MENU, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    unsafe { SendInput(&[alt(KEYBD_EVENT_FLAGS(0)), alt(KEYEVENTF_KEYUP)], std::mem::size_of::<INPUT>() as i32); }
}

/// Fenster nach vorn holen (auch wenn es minimiert ist)
pub fn activate(h: isize) -> bool {
    if dry() || h == 0 { return false; }
    let hw = HWND(h as *mut _);
    unsafe {
        if !IsWindow(Some(hw)).as_bool() { return false; }
        if IsIconic(hw).as_bool() { let _ = ShowWindow(hw, SW_RESTORE); }
        alt_tap();
        let ok = SetForegroundWindow(hw).as_bool();
        let _ = BringWindowToTop(hw);
        ok
    }
}

/// Fenster höflich schließen (wie das X oben rechts)
pub fn close(h: isize) {
    if dry() || h == 0 { return; }
    unsafe { let _ = PostMessageW(Some(HWND(h as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)); }
}

/// Fenster auf den Fernseher holen, falls es woanders liegt
pub fn bring_to_tv(h: isize) {
    if dry() || h == 0 { return; }
    if let Some(tv) = crate::display::tv_rect() { move_to(HWND(h as *mut _), tv); }
}

/// Eigenen Prozess (YouTube-Instanz) beenden und kurz warten, bis er weg ist
pub fn kill_pid(pid: u32) {
    if dry() || pid == 0 { return; }
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, pid) else { return };
        let _ = TerminateProcess(h, 0);
        let _ = WaitForSingleObject(h, 2000);
        let _ = CloseHandle(h);
    }
}

// ---------- Beobachtung ----------

/// Steuerung einer laufenden Beobachtung
pub const RUN: u8 = 0;
/// Beobachtung still beenden (App läuft weiter, `done` wird nicht aufgerufen)
pub const STOP: u8 = 1;
/// eigenen Prozess (YouTube) beenden; `done` folgt, sobald er weg ist
pub const KILL: u8 = 2;

/// Griff auf eine laufende App: Steuerung + ihre aktuellen Fenster (für den Umschalter)
#[derive(Clone)]
pub struct Handle {
    pub ctl: Arc<AtomicU8>,
    pub wins: Arc<Mutex<Vec<isize>>>,
}

impl Handle {
    /// größtes noch vorhandenes Fenster der App
    pub fn window(&self) -> Option<isize> { largest(self.windows()) }

    /// noch vorhandene Fenster der App, vorderstes zuerst
    pub fn windows(&self) -> Vec<isize> {
        let v: Vec<isize> = self.wins.lock().map(|w| w.clone()).unwrap_or_default();
        v.into_iter().filter(|h| dry() || alive(*h)).collect()
    }
}

/// Aktuelle Fenster einer beobachteten App (vorderstes zuerst)
fn current(w: &mut Watch, before: &[isize], start: Instant) -> Vec<isize> {
    match w {
        Watch::BigPicture => scan(Want::BigPicture),
        Watch::SteamGame => { let v = scan(Want::SteamGames); if v.is_empty() { scan(Want::BigPicture) } else { v } }
        Watch::WindowsOf(e) => scan(exe(e)),
        Watch::Brave => {
            let fresh = start.elapsed() < Duration::from_secs(20);
            scan(Want::Brave).into_iter().filter(|h| on_tv(*h) || (fresh && !before.contains(h))).collect()
        }
        Watch::Inst(i, child) => {
            // gestarteten Prozess aufräumen, sobald er fertig ist (bei Übergabe an eine laufende Instanz sofort)
            if child.as_mut().is_some_and(|c| !matches!(c.try_wait(), Ok(None))) { *child = None; }
            let v = scan(Want::Inst(*i));
            if let Some(&h) = v.first() { i.pid().store(pid_of_window(h), Ordering::Relaxed); }
            v
        }
    }
}

/// Beobachtet eine App in einem Hintergrund-Thread (1 Abfrage pro Sekunde). Ist sie weg, wird `done`
/// aufgerufen. `to_tv`: Fenster, die woanders aufgehen, auf den Fernseher holen (Apps in den ersten
/// Sekunden, Spiele und Big Picture die ganze Zeit; je Fenster höchstens 3-mal). Die Lage des Fernsehers
/// wird jedes Mal frisch gelesen.
pub fn watch(w: Watch, to_tv: bool, done: impl FnOnce() + Send + 'static) -> Handle {
    let handle = Handle { ctl: Arc::new(AtomicU8::new(RUN)), wins: Arc::new(Mutex::new(vec![])) };
    let h2 = handle.clone();
    // Brave-Fenster, die schon vor dem Start da waren: zählen nur, solange sie auf dem Fernseher liegen
    let before: Vec<isize> = match &w { Watch::Brave => scan(Want::Brave), _ => vec![] };
    // Steam startet evtl. erst noch; Spiele brauchen beim ersten Start manchmal lange (Updates, Shader)
    let patience = Duration::from_secs(match w { Watch::SteamGame => 180, Watch::BigPicture => 120, _ => 45 });
    let game = matches!(w, Watch::BigPicture | Watch::SteamGame);
    let start = Instant::now();
    let mut w = w;
    // gleich einmal nachsehen: übernommene Apps haben ihre Fenster sofort (Umschalter, Startbildschirm)
    if !dry() && let Ok(mut g) = handle.wins.lock() { *g = current(&mut w, &before, start); }
    thread::spawn(move || {
        let mut seen = false;
        let mut seen_at: Option<Instant> = None;
        let mut tries: Vec<(isize, u8)> = vec![];
        loop {
            thread::sleep(Duration::from_millis(1000));
            match h2.ctl.load(Ordering::SeqCst) {
                STOP => return,
                KILL => {
                    h2.ctl.store(RUN, Ordering::SeqCst);
                    if let Watch::Inst(i, child) = &mut w {
                        close_inst(*i);
                        if let Some(c) = child { let _ = c.kill(); let _ = c.wait(); }
                    }
                }
                _ => {}
            }
            let cur = current(&mut w, &before, start);
            let p = match &w {
                Watch::SteamGame => running_game() != 0,
                _ => !cur.is_empty(),
            };
            if let Ok(mut g) = h2.wins.lock() { *g = cur.clone(); }
            if p { seen = true; seen_at.get_or_insert_with(Instant::now); }
            if let Some(tv) = crate::display::tv_rect().filter(|_| to_tv) {
                let early = p && seen_at.is_some_and(|t| t.elapsed() < Duration::from_secs(8));
                let found = if game { let mut v = scan(Want::BigPicture); v.extend(scan(Want::SteamGames)); v }
                    else if early { cur.clone() } else { vec![] };
                for h in found {
                    let i = match tries.iter().position(|t| t.0 == h) { Some(i) => i, None => { tries.push((h, 0)); tries.len() - 1 } };
                    if tries[i].1 < 3 && move_to(HWND(h as *mut _), tv) { tries[i].1 += 1; }
                }
            }
            // Startet die App nicht rechtzeitig oder ist sie geschlossen: fertig
            if (seen && !p) || (!seen && start.elapsed() > patience) {
                crate::log::line(if seen { "App beendet" } else { "App nicht erschienen" });
                break;
            }
        }
        if let Watch::Inst(i, _) = &w { i.pid().store(0, Ordering::Relaxed); }
        done();
    });
    handle
}

// ---------- eigenes Fenster ----------

pub fn own_window() -> Option<HWND> {
    if dry() { return None; }
    unsafe { FindWindowW(None, w!("SofaOS")).ok() }
}

pub fn hide_self() {
    if let Some(h) = own_window() {
        unsafe { let _ = ShowWindow(h, SW_HIDE); }
    }
}

/// Fenster zeigen und in den Vordergrund holen (Alt-Trick gegen die Fokus-Sperre von Windows).
pub fn show_self() {
    let Some(h) = own_window() else { return };
    unsafe {
        let _ = ShowWindow(h, SW_SHOW);
        alt_tap();
        let _ = SetForegroundWindow(h);
        let _ = BringWindowToTop(h);
    }
}

/// Fenster zeigen, ohne den Fokus zu nehmen (wenn gerade jemand am Schreibtisch arbeitet)
pub fn show_self_quietly() {
    if let Some(h) = own_window() {
        unsafe { let _ = ShowWindow(h, SW_SHOWNOACTIVATE); }
    }
}

/// Umschalter über allem halten (auch über Big Picture, das sich nach der PS-Taste gern nach vorn drängt)
pub fn set_topmost(on: bool) {
    if let Some(h) = own_window() {
        let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
        unsafe { let _ = SetWindowPos(h, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
    }
}
