//! Echte Inhalte: Brave-Lesezeichen, installierte Steam-Spiele mit Covern, Suchvorschläge.

use serde_json::Value;
use std::collections::HashMap;
use std::{fs, path::PathBuf};

pub struct Folder {
    pub name: String,
    pub items: Vec<(String, String)>, // (Titel, URL)
}

/// Lesezeichen aus Brave: Lesezeichenleiste (oberste Ebene) = „Favoriten“, jeder Ordner = eigener Reiter.
pub fn brave_bookmarks() -> Vec<Folder> {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else { return vec![] };
    let p = PathBuf::from(local).join(r"BraveSoftware\Brave-Browser\User Data\Default\Bookmarks");
    let Some(v) = fs::read_to_string(p).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { return vec![] };
    let mut out = vec![];
    let mut favs = Folder { name: "Favoriten".into(), items: vec![] };
    let roots = &v["roots"];
    for (root, label) in [("bookmark_bar", None), ("other", Some("Weitere")), ("synced", Some("Mobil"))] {
        let Some(children) = roots[root]["children"].as_array() else { continue };
        let mut loose = Folder { name: label.unwrap_or("").into(), items: vec![] };
        for c in children {
            match c["type"].as_str() {
                Some("url") => {
                    let item = (c["name"].as_str().unwrap_or("").to_string(), c["url"].as_str().unwrap_or("").to_string());
                    if label.is_none() { favs.items.push(item) } else { loose.items.push(item) }
                }
                Some("folder") => {
                    let mut f = Folder { name: c["name"].as_str().unwrap_or("Ordner").to_string(), items: vec![] };
                    collect(c, &mut f.items);
                    if !f.items.is_empty() { out.push(f); }
                }
                _ => {}
            }
        }
        if label.is_some() && !loose.items.is_empty() {
            out.push(loose);
        }
    }
    if !favs.items.is_empty() {
        out.insert(0, favs);
    }
    for f in &mut out {
        f.items.truncate(64);
        for (t, u) in &mut f.items {
            if t.trim().is_empty() { *t = domain(u); }
        }
    }
    out
}

fn collect(node: &Value, out: &mut Vec<(String, String)>) {
    for c in node["children"].as_array().into_iter().flatten() {
        match c["type"].as_str() {
            Some("url") => out.push((c["name"].as_str().unwrap_or("").into(), c["url"].as_str().unwrap_or("").into())),
            Some("folder") => collect(c, out),
            _ => {}
        }
    }
}

pub fn domain(url: &str) -> String {
    let s = url.split("://").nth(1).unwrap_or(url);
    let s = s.split('/').next().unwrap_or(s);
    s.trim_start_matches("www.").to_string()
}

/// Kürzel für den Kreis: „ARD Mediathek“ → ARD, „Prime Video“ → PV, „Netflix“ → N
pub fn mono(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let Some(first) = words.first() else { return "?".into() };
    let clean: String = first.chars().filter(|c| c.is_alphanumeric() || *c == '+').collect();
    if (2..=4).contains(&clean.chars().count()) && clean.chars().all(|c| !c.is_lowercase()) {
        return clean;
    }
    let mut m: String = clean.chars().take(1).collect::<String>().to_uppercase();
    if let Some(second) = words.get(1) {
        if let Some(c) = second.chars().next() {
            if c.is_uppercase() || c.is_ascii_digit() {
                m.push(c);
            }
        }
    }
    if m.is_empty() { "?".into() } else { m }
}

// ---------------- Steam ----------------

#[derive(Clone)]
pub struct Game {
    pub id: u32,
    pub name: String,
    /// zuletzt gespielt (Unix-Zeit, 0 = nie)
    pub last: u64,
}

fn steam_path() -> Option<PathBuf> {
    crate::system::reg_string(r"Software\Valve\Steam", "SteamPath").map(PathBuf::from)
}

/// Werkzeuge und Zubehör, die in Steam als „App“ installiert sind, aber keine Spiele sind
pub const NOT_GAMES: [u32; 6] = [228980, 431960, 365670, 1366800, 2250040, 1070560];
const NOT_GAME_WORDS: [&str; 8] = ["Redistributable", "Bonus Content", "Soundtrack", "Dedicated Server", " SDK", "Services", "Proton", "Runtime"];

/// „Zuletzt gespielt“ je AppID aus der neuesten localconfig.vdf
fn last_played(root: &PathBuf) -> HashMap<u32, u64> {
    let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;
    for e in fs::read_dir(root.join("userdata")).into_iter().flatten().flatten() {
        let p = e.path().join(r"config\localconfig.vdf");
        if let Ok(m) = fs::metadata(&p).and_then(|m| m.modified()) {
            if newest.as_ref().is_none_or(|(t, _)| m > *t) {
                newest = Some((m, p));
            }
        }
    }
    let mut out = HashMap::new();
    let Some((_, cfg)) = newest else { return out };
    let Ok(text) = fs::read_to_string(cfg) else { return out };
    // einfache VDF-Auswertung: zuletzt geöffneter Schlüssel = AppID, darin "LastPlayed"
    let mut stack: Vec<String> = vec![];
    let mut pending: Option<String> = None;
    for line in text.lines() {
        let t = line.trim();
        if t == "{" {
            stack.push(pending.take().unwrap_or_default());
        } else if t == "}" {
            stack.pop();
        } else {
            let parts: Vec<&str> = t.split('"').filter(|s| !s.trim().is_empty()).collect();
            if parts.len() == 1 {
                pending = Some(parts[0].to_string());
            } else if parts.len() >= 2 && parts[0].eq_ignore_ascii_case("LastPlayed") {
                let in_apps = stack.len() >= 2 && stack[stack.len() - 2].eq_ignore_ascii_case("apps");
                if let (true, Some(id), Ok(ts)) = (in_apps, stack.last().and_then(|s| s.parse::<u32>().ok()), parts[1].parse::<u64>()) {
                    out.insert(id, ts);
                }
            }
        }
    }
    out
}

/// Alle installierten Spiele aus allen Steam-Bibliotheken, zuletzt gespielte zuerst, dann nach Name.
pub fn steam_library() -> Vec<Game> {
    let Some(root) = steam_path() else { return vec![] };
    let last = last_played(&root);
    let mut out: Vec<Game> = vec![];
    for lib in steam_libraries(&root) {
        for e in fs::read_dir(&lib).into_iter().flatten().flatten() {
            let f = e.file_name().to_string_lossy().to_string();
            let Some(id) = f.strip_prefix("appmanifest_").and_then(|r| r.strip_suffix(".acf")).and_then(|n| n.parse::<u32>().ok()) else { continue };
            if NOT_GAMES.contains(&id) || out.iter().any(|g| g.id == id) { continue; }
            let Some(name) = manifest_name(&lib, id) else { continue };
            if NOT_GAME_WORDS.iter().any(|w| name.contains(w)) { continue; }
            out.push(Game { id, name, last: last.get(&id).copied().unwrap_or(0) });
        }
    }
    out.sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

/// Zuletzt gespielte Spiele (für den Schnellstart)
pub fn steam_recent(max: usize) -> Vec<Game> {
    steam_library().into_iter().filter(|g| g.last > 0).take(max).collect()
}

/// Name eines installierten Spiels
pub fn game_name(id: u32) -> Option<String> {
    let root = steam_path()?;
    steam_libraries(&root).iter().find_map(|l| manifest_name(l, id))
}

/// Hochkant-Cover (600 × 900) aus dem Steam-Bildzwischenspeicher – direkt im Ordner der AppID oder
/// (neueres Steam) in einem Unterordner; Name auch mit Sprachzusatz (z. B. library_capsule_german.jpg)
pub fn cover_path(id: u32) -> Option<PathBuf> {
    let dir = steam_path()?.join(r"appcache\librarycache").join(id.to_string());
    let direct = dir.join("library_600x900.jpg");
    if direct.exists() { return Some(direct); }
    let is_cover = |p: &PathBuf| {
        let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        (n.starts_with("library_600x900") || n.starts_with("library_capsule")) && (n.ends_with(".jpg") || n.ends_with(".png"))
    };
    let mut found: Vec<PathBuf> = vec![];
    for e in fs::read_dir(&dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            for f in fs::read_dir(&p).into_iter().flatten().flatten() { if is_cover(&f.path()) { found.push(f.path()); } }
        } else if is_cover(&p) {
            found.push(p);
        }
    }
    // deutsche Fassung bevorzugen, sonst die erste
    found.iter().find(|p| p.to_string_lossy().to_lowercase().contains("german")).or(found.first()).cloned()
}

fn steam_libraries(root: &PathBuf) -> Vec<PathBuf> {
    let mut libs = vec![root.join("steamapps")];
    if let Ok(t) = fs::read_to_string(root.join(r"steamapps\libraryfolders.vdf")) {
        for line in t.lines() {
            let parts: Vec<&str> = line.trim().split('"').filter(|s| !s.trim().is_empty()).collect();
            if parts.len() >= 2 && parts[0] == "path" {
                libs.push(PathBuf::from(parts[1].replace("\\\\", "\\")).join("steamapps"));
            }
        }
    }
    // gleiche Bibliothek nicht doppelt (Groß-/Kleinschreibung, / vs \)
    let mut seen: Vec<String> = vec![];
    libs.retain(|l| {
        let k = l.to_string_lossy().to_lowercase().replace('/', "\\");
        if seen.contains(&k) { false } else { seen.push(k); true }
    });
    libs
}

fn manifest_name(lib: &PathBuf, id: u32) -> Option<String> {
    let t = fs::read_to_string(lib.join(format!("appmanifest_{id}.acf"))).ok()?;
    t.lines().find_map(|l| {
        let parts: Vec<&str> = l.trim().split('"').filter(|s| !s.trim().is_empty()).collect();
        (parts.len() >= 2 && parts[0] == "name").then(|| parts[1].to_string())
    })
}

/// „vor 3 Tagen“ usw. aus einem Unix-Zeitstempel
pub fn ago(ts: u64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let d = now.saturating_sub(ts);
    match d {
        0..=3599 => "gerade eben".into(),
        3600..=86_399 => "heute".into(),
        86_400..=172_799 => "gestern".into(),
        _ if d < 7 * 86_400 => format!("vor {} Tagen", d / 86_400),
        _ if d < 14 * 86_400 => "letzte Woche".into(),
        _ => format!("vor {} Wochen", d / (7 * 86_400)),
    }
}

// ---------------- Vorschläge ----------------

/// Vorschläge aus Verlauf (und bei Web aus den Lesezeichen). Lokal, ohne Netzwerk.
pub fn suggest(q: &str, history: &[String], bookmarks: &[Folder], web: bool, n: usize) -> Vec<String> {
    let q = q.trim().to_lowercase();
    let mut pool: Vec<String> = history.to_vec();
    if web {
        for f in bookmarks {
            for (_, u) in &f.items {
                pool.push(domain(u));
            }
        }
    }
    let mut out: Vec<String> = vec![];
    let add = |s: &String, out: &mut Vec<String>| {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(s)) && !s.eq_ignore_ascii_case(&q) {
            out.push(s.clone());
        }
    };
    if q.is_empty() {
        for s in pool.iter().take(n) { add(s, &mut out); }
        return out;
    }
    for s in pool.iter().filter(|s| s.to_lowercase().starts_with(&q)) { add(s, &mut out); }
    for s in pool.iter().filter(|s| s.to_lowercase().contains(&q)) { add(s, &mut out); }
    out.truncate(n);
    out
}
