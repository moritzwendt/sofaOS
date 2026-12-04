//! Bildschirme über die Windows-CCD-API (QueryDisplayConfig/SetDisplayConfig).
//! Strategie: nichts wird abgeschaltet. Der Fernseher wird (falls nötig) zugeschaltet und
//! vorübergehend Hauptbildschirm, damit Steam, Brave & Co. dort aufgehen. Vorher wird die aktive
//! Konfiguration gesichert (Speicher + Datei) und beim Beenden genau so zurückgespielt.

use crate::log;
use std::{fs, mem::size_of, path::PathBuf, thread, time::Duration};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::core::PCWSTR;

#[derive(Clone, Debug)]
pub struct Target {
    pub name: String,
    pub adapter: LUID,
    pub id: u32,
    pub hdmi: bool,
    pub internal: bool,
    pub active: bool,
}

/// Aktiver Bildschirm mit Desktop-Rechteck (physische Pixel)
#[derive(Clone, Debug)]
pub struct Screen {
    pub name: String,
    pub adapter: LUID,
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Screen {
    pub fn is(&self, t: &Target) -> bool { same(self.adapter, t.adapter) && self.id == t.id }
    pub fn same(&self, o: &Screen) -> bool { same(self.adapter, o.adapter) && self.id == o.id }
}

#[derive(Clone)]
pub struct Saved {
    paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    modes: Vec<DISPLAYCONFIG_MODE_INFO>,
}

/// Wo liegt der Fernseher gerade (x, y, Breite, Höhe)? Wird laufend aktualisiert, denn Windows
/// setzt die Anordnung z. B. nach einem HDMI-Neuaufbau des Fernsehers eigenmächtig zurück.
static TV_RECT: std::sync::Mutex<Option<(i32, i32, u32, u32)>> = std::sync::Mutex::new(None);

pub fn tv_rect() -> Option<(i32, i32, u32, u32)> {
    TV_RECT.lock().ok().and_then(|r| *r)
}

pub fn set_tv_rect(r: Option<(i32, i32, u32, u32)>) {
    if let Ok(mut g) = TV_RECT.lock() { *g = r; }
}

fn same(a: LUID, b: LUID) -> bool {
    a.LowPart == b.LowPart && a.HighPart == b.HighPart
}

fn utf16(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

fn query(flags: QUERY_DISPLAY_CONFIG_FLAGS) -> Option<(Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>)> {
    unsafe {
        for _ in 0..3 {
            let (mut np, mut nm) = (0u32, 0u32);
            if GetDisplayConfigBufferSizes(flags, &mut np, &mut nm) != ERROR_SUCCESS {
                return None;
            }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
            let r = QueryDisplayConfig(flags, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), None);
            if r == ERROR_SUCCESS {
                paths.truncate(np as usize);
                modes.truncate(nm as usize);
                return Some((paths, modes));
            }
            if r != ERROR_INSUFFICIENT_BUFFER {
                return None;
            }
        }
        None
    }
}

fn target_name(adapter: LUID, id: u32) -> (String, DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY) {
    let mut n = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
    n.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
    n.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
    n.header.adapterId = adapter;
    n.header.id = id;
    if unsafe { DisplayConfigGetDeviceInfo(&mut n.header) } == 0 {
        let name = utf16(&n.monitorFriendlyDeviceName);
        (if name.is_empty() { "Unbekannter Bildschirm".into() } else { name }, n.outputTechnology)
    } else {
        ("Unbekannter Bildschirm".into(), DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY(-1))
    }
}

fn source_gdi_name(adapter: LUID, id: u32) -> Option<Vec<u16>> {
    let mut n = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
    n.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
    n.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
    n.header.adapterId = adapter;
    n.header.id = id;
    if unsafe { DisplayConfigGetDeviceInfo(&mut n.header) } != 0 {
        return None;
    }
    let len = n.viewGdiDeviceName.iter().position(|&c| c == 0).unwrap_or(32);
    let mut v = n.viewGdiDeviceName[..len].to_vec();
    v.push(0);
    Some(v)
}

/// Alle angeschlossenen Bildschirme (aktiv oder nicht).
pub fn targets() -> Vec<Target> {
    let Some((paths, _)) = query(QDC_ALL_PATHS) else { return vec![] };
    let mut out: Vec<Target> = vec![];
    for p in &paths {
        let t = &p.targetInfo;
        if !t.targetAvailable.as_bool() {
            continue;
        }
        let active = p.flags & DISPLAYCONFIG_PATH_ACTIVE != 0;
        if let Some(e) = out.iter_mut().find(|e| same(e.adapter, t.adapterId) && e.id == t.id) {
            e.active |= active;
            continue;
        }
        let (name, tech) = target_name(t.adapterId, t.id);
        out.push(Target {
            name,
            adapter: t.adapterId,
            id: t.id,
            hdmi: tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI,
            internal: tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
            active,
        });
    }
    out
}

/// Sieht der Name nach Fernseher aus? Fernseher melden meist nur die Marke („SAMSUNG“) oder „… TV“,
/// Monitore dagegen eine Modellnummer („CQ32G4“, „QG271“). HDMI allein reicht nicht.
pub fn looks_like_tv(t: &Target) -> bool {
    const BRANDS: [&str; 16] = ["SAMSUNG", "LG", "SONY", "PHILIPS", "TCL", "HISENSE", "PANASONIC", "TOSHIBA",
        "GRUNDIG", "TELEFUNKEN", "VIZIO", "SHARP", "MEDION", "METZ", "LOEWE", "XIAOMI"];
    if t.internal {
        return false;
    }
    let up = t.name.to_uppercase();
    let words: Vec<&str> = up.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.contains(&"TV") {
        return true;
    }
    let brand_only = words.iter().all(|w| BRANDS.contains(w) || !w.chars().any(|c| c.is_ascii_digit()));
    words.first().is_some_and(|w| BRANDS.contains(w)) && brand_only
}

/// Fernseher bestimmen. `preferred`: "" = automatisch, "-" = nie, sonst der gewählte Name.
pub fn find_tv(all: &[Target], preferred: &str) -> Option<Target> {
    match preferred {
        "-" => return None,
        "" => {}
        name => return all.iter().find(|t| t.name == name).cloned(),
    }
    if all.len() < 2 {
        return None; // nur ein Bildschirm: normaler Start
    }
    let cands: Vec<&Target> = all.iter().filter(|t| looks_like_tv(t)).collect();
    (cands.len() == 1).then(|| cands[0].clone())
}

/// Aktive Bildschirme mit ihren Desktop-Rechtecken
pub fn screens() -> Vec<Screen> {
    let Some((paths, modes)) = query(QDC_ONLY_ACTIVE_PATHS) else { return vec![] };
    let mut out: Vec<Screen> = vec![];
    for p in &paths {
        let idx = unsafe { p.sourceInfo.Anonymous.modeInfoIdx } as usize;
        let Some(m) = modes.get(idx).filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE) else { continue };
        let sm = unsafe { m.Anonymous.sourceMode };
        let t = &p.targetInfo;
        if out.iter().any(|s| same(s.adapter, t.adapterId) && s.id == t.id) {
            continue;
        }
        out.push(Screen {
            name: target_name(t.adapterId, t.id).0,
            adapter: t.adapterId,
            id: t.id,
            x: sm.position.x,
            y: sm.position.y,
            w: sm.width,
            h: sm.height,
        });
    }
    out
}

fn backup_file() -> PathBuf {
    crate::config::data_dir().join("display-backup.bin")
}

/// Aktive Konfiguration sichern (Speicher + Datei).
pub fn backup() -> Option<Saved> {
    let (paths, modes) = query(QDC_ONLY_ACTIVE_PATHS)?;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(paths.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&(modes.len() as u32).to_le_bytes());
    unsafe {
        bytes.extend_from_slice(std::slice::from_raw_parts(paths.as_ptr() as *const u8, paths.len() * size_of::<DISPLAYCONFIG_PATH_INFO>()));
        bytes.extend_from_slice(std::slice::from_raw_parts(modes.as_ptr() as *const u8, modes.len() * size_of::<DISPLAYCONFIG_MODE_INFO>()));
    }
    let _ = fs::create_dir_all(crate::config::data_dir());
    let _ = fs::write(backup_file(), bytes);
    log::line(&format!("Sicherung: {} aktive Pfade, {} Modi", paths.len(), modes.len()));
    Some(Saved { paths, modes })
}

/// Sicherung aus der Datei laden (nach einem Absturz in derselben Windows-Sitzung).
pub fn load_backup() -> Option<Saved> {
    let b = fs::read(backup_file()).ok()?;
    if b.len() < 8 {
        return None;
    }
    let np = u32::from_le_bytes(b[0..4].try_into().ok()?) as usize;
    let nm = u32::from_le_bytes(b[4..8].try_into().ok()?) as usize;
    let (sp, sm) = (size_of::<DISPLAYCONFIG_PATH_INFO>(), size_of::<DISPLAYCONFIG_MODE_INFO>());
    if b.len() != 8 + np * sp + nm * sm {
        return None;
    }
    let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np];
    let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm];
    unsafe {
        std::ptr::copy_nonoverlapping(b[8..].as_ptr(), paths.as_mut_ptr() as *mut u8, np * sp);
        std::ptr::copy_nonoverlapping(b[8 + np * sp..].as_ptr(), modes.as_mut_ptr() as *mut u8, nm * sm);
    }
    Some(Saved { paths, modes })
}

pub fn forget_backup() {
    let _ = fs::remove_file(backup_file());
}

fn is_active(tv: &Target) -> bool {
    screens().iter().any(|s| s.is(tv))
}

/// Fernseher einschalten (erweitern) und vorübergehend zum Hauptbildschirm machen.
/// Der Schreibtischmonitor bleibt an; seine Lage relativ zum Fernseher bleibt erhalten.
pub fn setup_tv(tv: &Target) -> Result<(), String> {
    if !is_active(tv) {
        let r = unsafe { SetDisplayConfig(None, None, SDC_APPLY | SDC_TOPOLOGY_EXTEND) };
        log::line(&format!("Erweitern (Fernseher war aus): Code {r}"));
        thread::sleep(Duration::from_millis(1500));
        if !is_active(tv) {
            return Err("Fernseher ließ sich nicht zuschalten".into());
        }
    }
    make_primary(tv.adapter, tv.id, "Fernseher")
}

/// Einen aktiven Bildschirm zum Hauptbildschirm machen: alle Positionen so verschieben, dass er bei 0,0
/// liegt. Nur die Anordnung ändert sich – kein Bildschirm wird ab- oder umgeschaltet, die Lage der
/// Bildschirme zueinander bleibt.
pub fn make_primary(adapter: LUID, id: u32, what: &str) -> Result<(), String> {
    let (paths, mut modes) = query(QDC_ONLY_ACTIVE_PATHS).ok_or("Abfrage fehlgeschlagen")?;
    let p = paths.iter().find(|p| same(p.targetInfo.adapterId, adapter) && p.targetInfo.id == id).ok_or("Pfad fehlt")?;
    let idx = unsafe { p.sourceInfo.Anonymous.modeInfoIdx } as usize;
    let pos = modes.get(idx).filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE)
        .map(|m| unsafe { m.Anonymous.sourceMode.position }).ok_or("Quellmodus fehlt")?;
    if pos.x != 0 || pos.y != 0 {
        for m in modes.iter_mut().filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE) {
            unsafe {
                m.Anonymous.sourceMode.position.x -= pos.x;
                m.Anonymous.sourceMode.position.y -= pos.y;
            }
        }
        let r = unsafe { SetDisplayConfig(Some(&paths), Some(&modes), SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES) };
        log::line(&format!("{what} als Hauptbildschirm: Code {r}"));
        if r != 0 {
            return Err(format!("Hauptbildschirm setzen fehlgeschlagen ({r})"));
        }
    } else {
        log::line(&format!("{what} ist bereits Hauptbildschirm"));
    }
    Ok(())
}

/// GDI-Gerätename (\\.\DISPLAYn) des aktiven Pfads zu einem Bildschirm.
fn gdi_name_of(tv: &Target) -> Option<Vec<u16>> {
    let (paths, _) = query(QDC_ONLY_ACTIVE_PATHS)?;
    let p = paths.iter().find(|p| same(p.targetInfo.adapterId, tv.adapter) && p.targetInfo.id == tv.id)?;
    source_gdi_name(p.sourceInfo.adapterId, p.sourceInfo.id)
}

/// Auflösung/Bildrate setzen, falls der Fernseher den Modus kann (nicht dauerhaft gespeichert).
pub fn set_mode(tv: &Target, w: u32, h: u32, hz: u32) -> bool {
    let Some(name) = gdi_name_of(tv) else { return false };
    let dev = PCWSTR(name.as_ptr());
    unsafe {
        let mut cur = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        if EnumDisplaySettingsW(dev, ENUM_CURRENT_SETTINGS, &mut cur).as_bool()
            && cur.dmPelsWidth == w && cur.dmPelsHeight == h && cur.dmDisplayFrequency == hz {
            return true;
        }
        let mut i = 0;
        loop {
            let mut dm = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
            if !EnumDisplaySettingsW(dev, ENUM_DISPLAY_SETTINGS_MODE(i), &mut dm).as_bool() {
                log::line(&format!("Modus {w}×{h} @ {hz} Hz wird nicht unterstützt"));
                return false;
            }
            if dm.dmPelsWidth == w && dm.dmPelsHeight == h && dm.dmDisplayFrequency == hz {
                dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
                let r = ChangeDisplaySettingsExW(dev, Some(&dm), None, CDS_TYPE(0), None);
                log::line(&format!("Modus {w}×{h} @ {hz} Hz: Code {}", r.0));
                return r == DISP_CHANGE_SUCCESSFUL;
            }
            i += 1;
        }
    }
}

/// Passt die Sicherung noch zu den angeschlossenen Bildschirmen? Fehlt einer (Fernseher ausgeschaltet) oder hat der
/// Grafiktreiber neu gestartet (dann ändert sich die Adapter-Kennung), lehnt Windows sie ab (Code 87) – dann gar nicht
/// erst versuchen, sondern gleich die Windows-Datenbank nehmen.
fn saved_present(saved: &Saved) -> bool {
    let now = targets();
    !saved.paths.is_empty()
        && saved.paths.iter().all(|p| now.iter().any(|t| same(t.adapter, p.targetInfo.adapterId) && t.id == p.targetInfo.id))
}

/// Warten, bis Windows mit dem Umbau der Bildschirme fertig ist (nach einem Wiederherstellen, einem Neustart des
/// Grafiktreibers, beim Einschalten des Fernsehers): zwei Abfragen kurz hintereinander müssen dasselbe ergeben.
/// `true` = stabil, `false` = nach `max` immer noch unruhig oder gar keine Antwort.
pub fn settle(max: Duration) -> bool {
    let key = || -> Vec<(String, i32, u32, u32, i32, i32, u32, u32)> {
        screens().into_iter().map(|s| (s.name, s.adapter.HighPart, s.adapter.LowPart, s.id, s.x, s.y, s.w, s.h)).collect()
    };
    let start = std::time::Instant::now();
    let mut last = key();
    loop {
        thread::sleep(Duration::from_millis(400));
        let now = key();
        if !now.is_empty() && now == last {
            return true;
        }
        if start.elapsed() >= max {
            log::line(&format!("Bildschirme nach {} s noch nicht stabil ({} aktiv)", max.as_secs(), now.len()));
            return false;
        }
        last = now;
    }
}

/// Gesicherte Konfiguration zurückspielen – mit Rückfallstufen. Jeder Schritt wird protokolliert.
pub fn restore(saved: &Saved) -> bool {
    let attempts: [(&str, SET_DISPLAY_CONFIG_FLAGS); 2] = [
        ("Sicherung (gespeichert)", SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES | SDC_SAVE_TO_DATABASE),
        ("Sicherung", SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES),
    ];
    if saved_present(saved) {
        for (what, flags) in attempts {
            let r = unsafe { SetDisplayConfig(Some(&saved.paths), Some(&saved.modes), flags) };
            log::line(&format!("Wiederherstellen per {what}: Code {r}"));
            if r == 0 {
                return true;
            }
        }
    } else {
        log::line("Sicherung passt nicht mehr (Bildschirm fehlt oder Grafiktreiber neu gestartet)");
    }
    let r = unsafe { SetDisplayConfig(None, None, SDC_APPLY | SDC_USE_DATABASE_CURRENT) };
    log::line(&format!("Wiederherstellen per Windows-Datenbank: Code {r}"));
    if r == 0 {
        return true;
    }
    // letzte Stufe: alle Bildschirme auf die in der Registry gespeicherten Einstellungen
    let g = unsafe { ChangeDisplaySettingsExW(PCWSTR::null(), None, None, CDS_TYPE(0), None) };
    log::line(&format!("Wiederherstellen per Registry: Code {}", g.0));
    g == DISP_CHANGE_SUCCESSFUL
}
