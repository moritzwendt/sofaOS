//! Kleines Protokoll unter %APPDATA%\SofaOS\sofaos.log – vor allem für die Bildschirm-Umschaltung,
//! damit sich Fehler auch ohne Konsole nachvollziehen lassen.

use std::io::Write;

pub fn line(msg: &str) {
    let path = crate::config::data_dir().join("sofaos.log");
    let _ = std::fs::create_dir_all(crate::config::data_dir());
    if std::fs::metadata(&path).map(|m| m.len() > 256 * 1024).unwrap_or(false) {
        let _ = std::fs::remove_file(&path);
    }
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{:02}.{:02}. {:02}:{:02}:{:02}  {msg}", t.wDay, t.wMonth, t.wHour, t.wMinute, t.wSecond);
    }
    #[cfg(debug_assertions)]
    eprintln!("{msg}");
}
