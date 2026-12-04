//! Wetter für Ruhebild und Schreibtisch-Tafel: Open-Meteo (kostenlos, ohne Konto/Schlüssel). Gesendet wird nur der
//! in den Einstellungen eingetragene Ort (bzw. seine Koordinaten) – ohne Ort fragt SofaOS nichts ab.
//! Eigener Thread: alle 30 Minuten, sofort nach einer Änderung des Orts; Fehler → einfach später noch einmal.

use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    /// Ortsname, wie Open-Meteo ihn kennt
    pub place: String,
    pub temp: i32,
    pub min: i32,
    pub max: i32,
    /// WMO-Wettercode (0 klar … 99 Gewitter mit Hagel)
    pub code: i32,
    pub day: bool,
}

/// Icon (ui/theme.slint) und kurze Beschreibung zu einem WMO-Code
pub fn look(code: i32, day: bool) -> (i32, &'static str) {
    match code {
        0 => (if day { 35 } else { 41 }, "klar"),
        1 | 2 => (41, "heiter"),
        3 => (36, "bewölkt"),
        45 | 48 => (39, "Nebel"),
        51..=57 => (37, "Niesel"),
        61..=67 | 80..=82 => (37, "Regen"),
        71..=77 | 85 | 86 => (38, "Schnee"),
        95..=99 => (40, "Gewitter"),
        _ => (36, "bewölkt"),
    }
}

static TX: OnceLock<Mutex<Sender<String>>> = OnceLock::new();

/// Neuer Ort (leer = kein Wetter)
pub fn set_place(place: &str) {
    if let Some(tx) = TX.get() && let Ok(tx) = tx.lock() { let _ = tx.send(place.trim().to_string()); }
}

/// URL-Teil: alles außer Buchstaben/Ziffern als %XX (UTF-8)
fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn get(url: &str) -> Option<serde_json::Value> {
    use windows::core::HSTRING;
    use windows::Foundation::Uri;
    use windows::Web::Http::HttpClient;
    let client = HttpClient::new().ok()?;
    let uri = Uri::CreateUri(&HSTRING::from(url)).ok()?;
    let text = client.GetStringAsync(&uri).ok()?.join().ok()?;
    serde_json::from_str(&text.to_string_lossy()).ok()
}

/// Ort → (Name, Breite, Länge)
fn locate(place: &str) -> Option<(String, f64, f64)> {
    let v = get(&format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=de&format=json", enc(place)))?;
    let r = v.get("results")?.get(0)?;
    Some((r.get("name")?.as_str()?.to_string(), r.get("latitude")?.as_f64()?, r.get("longitude")?.as_f64()?))
}

fn fetch(name: &str, lat: f64, lon: f64) -> Option<Now> {
    let v = get(&format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.3}&longitude={lon:.3}&current=temperature_2m,weather_code,is_day&daily=temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=1"
    ))?;
    let c = v.get("current")?;
    let d = v.get("daily")?;
    let first = |k: &str| d.get(k)?.get(0)?.as_f64();
    Some(Now {
        place: name.to_string(),
        temp: c.get("temperature_2m")?.as_f64()?.round() as i32,
        code: c.get("weather_code")?.as_i64()? as i32,
        day: c.get("is_day").and_then(|x| x.as_i64()).unwrap_or(1) == 1,
        max: first("temperature_2m_max")?.round() as i32,
        min: first("temperature_2m_min")?.round() as i32,
    })
}

/// Wetter-Thread starten; `publish` bekommt jeden neuen Stand (`None` = kein Ort / Ort unbekannt)
pub fn start(place: String, publish: impl Fn(Option<Now>) + Send + 'static) {
    let (tx, rx) = channel::<String>();
    let _ = TX.set(Mutex::new(tx));
    std::thread::spawn(move || {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let mut place = place;
        let mut spot: Option<(String, f64, f64)> = None;
        loop {
            let mut wait = Duration::from_secs(30 * 60);
            if place.is_empty() {
                publish(None);
            } else {
                if spot.is_none() {
                    spot = locate(&place);
                    if spot.is_none() { crate::log::line(&format!("Wetter: Ort „{place}“ nicht gefunden (oder kein Netz)")); }
                }
                match &spot {
                    // Ort unbekannt (oder kein Netz beim Suchen): nichts zeigen, später noch einmal suchen
                    None => { publish(None); wait = Duration::from_secs(5 * 60); }
                    Some((n, la, lo)) => match fetch(n, *la, *lo) {
                        Some(now) => publish(Some(now)),
                        // kein Netz o. Ä.: letzten Stand behalten, in 5 Minuten noch einmal
                        None => wait = Duration::from_secs(5 * 60),
                    },
                }
            }
            match rx.recv_timeout(wait) {
                Ok(p) => { if p != place { place = p; spot = None; } }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
}

// ---------------- In SofaOS ----------------

use crate::app::App;

impl App {
    /// Neuer Stand vom Wetter-Thread
    pub fn set_weather(&mut self, w: Option<Now>) {
        self.weather = w;
        self.sync_weather();
    }

    pub fn sync_weather(&self) {
        let w = match &self.weather {
            Some(n) => {
                let (icon, text) = look(n.code, n.day);
                crate::Weather {
                    shown: true, icon, temp: format!("{}°", n.temp).into(), text: text.into(),
                    range: format!("{}° / {}°", n.min, n.max).into(), place: n.place.as_str().into(),
                }
            }
            None => crate::Weather::default(),
        };
        self.ui.set_weather(w.clone());
        for d in &self.desks { d.set_weather(w.clone()); }
    }

    /// Ort ändern (Einstellungen → System → Wetter-Ort, am Fernseher über die Tastatur, auf der Tafel per Eingabefeld)
    pub fn set_place(&mut self, place: &str) {
        let p = place.trim().to_string();
        if p == self.cfg.weather_place { return; }
        self.cfg.weather_place = p.clone();
        crate::config::save(&self.cfg);
        set_place(&p);
        if p.is_empty() {
            self.weather = None;
            self.sync_weather();
            self.toast("Kein Wetter mehr");
        } else {
            self.toast(&format!("Wetter für „{p}“"));
        }
    }
}
