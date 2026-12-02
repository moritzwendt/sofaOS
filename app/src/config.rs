//! Einstellungen von SofaOS, gespeichert als JSON unter %APPDATA%\SofaOS\settings.json.

use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("SOFAOS_DATA") {
        return PathBuf::from(d);
    }
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("SofaOS");
    // Einstellungen aus der Zeit vor der Umbenennung übernehmen
    let old = base.join("TvModus");
    if !dir.exists() && old.exists() {
        let _ = std::fs::rename(&old, &dir);
    }
    dir
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    /// 0 = Leiste (Standard), 1 = Rad
    pub home_style: i32,
    /// 0 = Raster (Standard), 1 = Rad
    pub kb_style: i32,
    pub suggestions: bool,
    /// Index in RESOLUTIONS
    pub resolution: i32,
    pub vibration: bool,
    pub return_after_steam: bool,
    /// Fernseher: "" = automatisch erkennen, "-" = nie, sonst Name des Bildschirms
    pub tv_name: String,
    /// Controller-Maus in Apps: 0 langsam, 1 mittel, 2 schnell
    pub mouse_speed: i32,
    pub recent_searches: Vec<String>,
    pub recent_web: Vec<String>,
}

pub const RESOLUTIONS: [(u32, u32, u32, &str); 4] = [
    (1920, 1080, 60, "1920 × 1080 · 60 Hz"),
    (1920, 1080, 50, "1920 × 1080 · 50 Hz"),
    (1280, 720, 60, "1280 × 720 · 60 Hz"),
    (3840, 2160, 60, "3840 × 2160 · 60 Hz"),
];

impl Default for Config {
    fn default() -> Self {
        Config {
            home_style: 0,
            kb_style: 0,
            suggestions: true,
            resolution: 0,
            vibration: true,
            return_after_steam: true,
            tv_name: String::new(),
            mouse_speed: 1,
            recent_searches: vec![],
            recent_web: vec![],
        }
    }
}

fn file() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn load() -> Config {
    fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save(c: &Config) {
    let _ = fs::create_dir_all(data_dir());
    if let Ok(s) = serde_json::to_string_pretty(c) {
        let _ = fs::write(file(), s);
    }
}

/// Suchbegriff vorne in den Verlauf schieben (ohne Dubletten, max. 30).
pub fn remember(list: &mut Vec<String>, q: &str) {
    let q = q.trim().to_string();
    if q.is_empty() {
        return;
    }
    list.retain(|s| !s.eq_ignore_ascii_case(&q));
    list.insert(0, q);
    list.truncate(30);
}
