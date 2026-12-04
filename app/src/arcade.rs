//! Eigene Spiele: kleine HTML-Spiele aus dem Ordner `spiele\` (je Spiel ein Unterordner mit `index.html`,
//! `spiel.json` und `cover.png`; `_lib` enthält das Gemeinsame). Gespielt wird in einem eigenen
//! Browser-Fenster (Brave/Edge im App-Modus, eigenes Profil, wie YouTube).
//!
//! SofaOS liefert die Dateien über einen kleinen Server auf 127.0.0.1 aus und reicht den Controller live
//! weiter. Der Browser muss den Controller also nicht selbst erkennen – ein DualSense per Bluetooth wäre für
//! ihn nach der Umschaltung auf die erweiterten Berichte (sony.rs) unsichtbar.
//!
//! Adressen:
//! - `/<spiel>/…`  Dateien aus dem Spiele-Ordner
//! - `/pad`        Controller-Zustand als Ereignis-Strom (Server-Sent Events), nur solange das Spiel vorne ist
//! - `/rekord?spiel=x` bzw. `…&punkte=n`  Rekord lesen bzw. melden (`%APPDATA%\SofaOS\rekorde.json`)
//! - `/ende`       Spiel schließen, SofaOS kommt zurück

use serde::Deserialize;
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::Duration;

/// Fester Port, damit Spielstände im Browser-Profil (gleiche Herkunft) erhalten bleiben; Ausweichports, falls belegt
const PORTS: [u16; 3] = [41720, 41721, 41722];
static PORT: AtomicU16 = AtomicU16::new(0);
/// Nur der Server läuft (Entwicklung, `--spiele-server`): `/ende` hat dann kein SofaOS, das zurückkommt
static STANDALONE: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug)]
pub struct OwnGame {
    pub id: String,
    pub name: String,
    pub info: String,
    order: i32,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Meta {
    name: String,
    info: String,
    reihenfolge: i32,
}

/// Spiele-Ordner: `SOFAOS_SPIELE`, neben der exe (installiert) oder im Projekt (Entwicklung: target\debug\ → ..\..\spiele)
pub fn dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("SOFAOS_SPIELE").map(PathBuf::from).filter(|p| p.is_dir()) { return Some(d); }
    let exe = std::env::current_exe().ok()?;
    let base = exe.parent()?;
    [base.join("spiele"), base.join(r"..\..\spiele")].into_iter().find(|p| p.is_dir())
}

/// Ordner- bzw. Spielname: nur Buchstaben, Ziffern, - und _ (Ordner mit _ am Anfang sind keine Spiele)
fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && !id.starts_with('_') && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Alle Spiele im Ordner, sortiert nach `reihenfolge` aus spiel.json
pub fn list() -> Vec<OwnGame> {
    let Some(root) = dir() else { return vec![] };
    let Ok(rd) = std::fs::read_dir(&root) else { return vec![] };
    let mut v: Vec<OwnGame> = rd.flatten().filter_map(|e| {
        let id = e.file_name().to_str()?.to_string();
        let p = e.path();
        if !valid_id(&id) || !p.join("index.html").is_file() { return None; }
        let m: Meta = std::fs::read_to_string(p.join("spiel.json")).ok()
            .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
            .unwrap_or_default();
        let name = if m.name.is_empty() { id.clone() } else { m.name };
        Some(OwnGame { id, name, info: m.info, order: m.reihenfolge })
    }).collect();
    v.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.name.cmp(&b.name)));
    v
}

pub fn cover_path(id: &str) -> Option<PathBuf> {
    let p = dir()?.join(id).join("cover.png");
    p.is_file().then_some(p)
}

// ---------- Rekorde ----------

static RECORDS: Mutex<()> = Mutex::new(());

fn records_file() -> PathBuf { crate::config::data_dir().join("rekorde.json") }

pub fn records() -> HashMap<String, u64> {
    std::fs::read_to_string(records_file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Rekord lesen; mit `score` melden (gespeichert, wenn höher). Gibt den aktuellen Rekord zurück.
fn record(id: &str, score: Option<u64>) -> u64 {
    let _lock = RECORDS.lock();
    let mut all = records();
    let cur = all.get(id).copied().unwrap_or(0);
    match score {
        Some(s) if s > cur => {
            all.insert(id.to_string(), s);
            let _ = std::fs::create_dir_all(crate::config::data_dir());
            if let Ok(j) = serde_json::to_string_pretty(&all) { let _ = std::fs::write(records_file(), j); }
            s
        }
        _ => cur,
    }
}

/// 12400 → „12.400“
pub fn points(n: u64) -> String {
    let d = n.to_string();
    let mut out = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i) % 3 == 0 { out.push('.'); }
        out.push(c);
    }
    out
}

// ---------- Controller-Zustand ----------

struct Pad { seq: u64, line: String }
static PAD: Mutex<Pad> = Mutex::new(Pad { seq: 0, line: String::new() });
static PAD_CHANGED: Condvar = Condvar::new();
const NO_PAD: &str = r#"{"c":0,"ps":0,"b":0,"a":[0,0,0,0]}"#;

/// Neuer Controller-Zustand (aus dem Controller-Thread, JSON-Zeile). Nur Änderungen werden weitergereicht.
pub fn publish(line: &str) {
    if PORT.load(Ordering::Relaxed) == 0 { return; }
    let Ok(mut p) = PAD.lock() else { return };
    if p.line == line { return; }
    p.line.clear();
    p.line.push_str(line);
    p.seq += 1;
    drop(p);
    PAD_CHANGED.notify_all();
}

// ---------- Server ----------

/// Server starten (einmalig, nur auf 127.0.0.1); gibt den Port zurück
pub fn server() -> Option<u16> {
    if crate::launch::DRY_RUN.load(Ordering::Relaxed) { return None; }
    let p = PORT.load(Ordering::Relaxed);
    if p != 0 { return Some(p); }
    let (listener, port) = PORTS.iter().find_map(|p| TcpListener::bind(("127.0.0.1", *p)).ok().map(|l| (l, *p)))?;
    PORT.store(port, Ordering::Relaxed);
    crate::log::line(&format!("Spiele-Server auf 127.0.0.1:{port}"));
    thread::spawn(move || {
        for s in listener.incoming().flatten() {
            thread::spawn(move || { let _ = serve(s); });
        }
    });
    Some(port)
}

/// Nur den Server laufen lassen (Entwicklung: Spiele im Browser testen, ohne SofaOS zu starten)
#[cfg(debug_assertions)]
pub fn run_standalone() {
    STANDALONE.store(true, Ordering::Relaxed);
    match server() {
        Some(port) => {
            println!("Spiele-Server: http://127.0.0.1:{port}/<spiel>/  (Ordner: {})", dir().map(|d| d.display().to_string()).unwrap_or_default());
            loop { thread::sleep(Duration::from_secs(3600)); }
        }
        None => println!("Kein freier Port"),
    }
}

fn serve(mut s: TcpStream) -> io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    s.set_write_timeout(Some(Duration::from_secs(5)))?;
    s.set_nodelay(true)?;
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = s.read(&mut chunk)?;
        if n == 0 || buf.len() > 16 * 1024 { return Ok(()); }
        buf.extend_from_slice(&chunk[..n]);
    }
    let head = String::from_utf8_lossy(&buf).into_owned();
    let mut lines = head.lines();
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or("/"));
    // Aufrufe von fremden Webseiten abweisen (Browser schicken Sec-Fetch-Site mit)
    let foreign = lines.any(|l| {
        let l = l.to_ascii_lowercase();
        l.starts_with("sec-fetch-site:") && !matches!(l[15..].trim(), "same-origin" | "none")
    });
    if method != "GET" && method != "HEAD" { return reply(&mut s, "405 Method Not Allowed", "text/plain", b"", false); }
    if foreign { return reply(&mut s, "403 Forbidden", "text/plain", b"", false); }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let arg = |k: &str| query.split('&').find_map(|kv| kv.split_once('=').filter(|(a, _)| *a == k).map(|(_, v)| v.to_string()));
    match path {
        "/pad" => stream_pad(s),
        "/rekord" => {
            let id = arg("spiel").unwrap_or_default();
            if !valid_id(&id) { return reply(&mut s, "404 Not Found", "text/plain", b"", false); }
            let r = record(&id, arg("punkte").and_then(|v| v.parse().ok()));
            reply(&mut s, "200 OK", "text/plain; charset=utf-8", r.to_string().as_bytes(), method == "HEAD")
        }
        "/ende" => {
            if !STANDALONE.load(Ordering::Relaxed) {
                let _ = slint::invoke_from_event_loop(|| { crate::app::with(|a| a.arcade_quit()); });
            }
            reply(&mut s, "200 OK", "text/plain", b"ok", false)
        }
        _ => file(&mut s, path, method == "HEAD"),
    }
}

/// Controller-Zustand als Ereignis-Strom; alle 2 s ein Lebenszeichen (so endet der Faden, wenn das Spiel zu ist)
fn stream_pad(mut s: TcpStream) -> io::Result<()> {
    s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: keep-alive\r\n\r\n")?;
    let mut seen = u64::MAX;
    loop {
        let line = {
            let g = PAD.lock().map_err(|_| io::Error::other("Sperre"))?;
            let (g, _) = PAD_CHANGED.wait_timeout_while(g, Duration::from_secs(2), |p| p.seq == seen)
                .map_err(|_| io::Error::other("Sperre"))?;
            if g.seq == seen { None } else {
                seen = g.seq;
                Some(if g.line.is_empty() { NO_PAD.to_string() } else { g.line.clone() })
            }
        };
        match line {
            Some(l) => write!(s, "data: {l}\n\n")?,
            None => s.write_all(b": \n\n")?,
        }
        s.flush()?;
    }
}

fn file(s: &mut TcpStream, path: &str, head: bool) -> io::Result<()> {
    let nf = |s: &mut TcpStream| reply(s, "404 Not Found", "text/plain", b"", false);
    let Some(root) = dir() else { return nf(s) };
    let rel = path.trim_start_matches('/');
    // nur einfache Namen, nie „..“ oder versteckte Dateien
    let ok = rel.split('/').all(|seg| seg.is_empty() || (!seg.starts_with('.') && seg.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))));
    if !ok || rel.is_empty() { return nf(s); }
    let mut p = root;
    for seg in rel.split('/').filter(|x| !x.is_empty()) { p.push(seg); }
    if p.is_dir() {
        if !path.ends_with('/') {
            // relative Adressen im Spiel brauchen den Schrägstrich am Ende
            let r = format!("HTTP/1.1 301 Moved Permanently\r\nLocation: {path}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return s.write_all(r.as_bytes());
        }
        p.push("index.html");
    }
    let Ok(body) = std::fs::read(&p) else { return nf(s) };
    let ty = match p.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    };
    reply(s, "200 OK", ty, &body, head)
}

fn reply(s: &mut TcpStream, status: &str, ty: &str, body: &[u8], head: bool) -> io::Result<()> {
    let h = format!("HTTP/1.1 {status}\r\nContent-Type: {ty}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
    s.write_all(h.as_bytes())?;
    if !head { s.write_all(body)?; }
    s.flush()
}
