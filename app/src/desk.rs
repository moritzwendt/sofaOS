//! Schreibtisch-Modus: Wer an den PC kommt und die Maus auf einem Schreibtisch-Monitor bewegt, bekommt
//! seinen normalen Windows-Arbeitsplatz zurück – der Schreibtisch wird wieder Hauptbildschirm (Taskleiste,
//! Windows-Taste, neue Programme gehen dort auf), die schwarzen Tafeln verschwinden. SofaOS läuft auf dem
//! Fernseher weiter. Sobald der Controller wieder benutzt wird, ist der Fernseher wieder Hauptbildschirm.
//! Es wird dabei nie ein Bildschirm ab- oder umgeschaltet – nur die Anordnung ändert sich.

use crate::app::App;
use crate::display;
use slint::ComponentHandle;
use std::time::{Duration, Instant};

/// So viel Mausweg (Pixel) auf dem Schreibtisch, bis umgeschaltet wird – ein Anstoßen reicht nicht
const TRAIL: f32 = 160.0;

fn cursor() -> Option<(i32, i32)> {
    use windows::Win32::Foundation::POINT;
    let mut p = POINT::default();
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p) }.ok()?;
    Some((p.x, p.y))
}

impl App {
    /// Alle 300 ms: wurde die Maus auf einem Schreibtisch-Monitor bewegt?
    /// (Die Controller-Maus bleibt immer auf dem Fernseher, zählt hier also nie.)
    pub fn desk_poll(&mut self) {
        if !self.tv_active || self.desk_mode || self.desk_primary.is_none() { return; }
        // nach einer Umordnung springt der Zeiger evtl. von selbst – das ist keine Bewegung
        if self.layout_changed_at.elapsed() < Duration::from_secs(4) { self.mouse_last = None; self.mouse_trail = 0.0; return; }
        let Some(p) = cursor() else { return };
        let on_tv = display::tv_rect().is_some_and(|(x, y, w, h)| p.0 >= x && p.0 < x + w as i32 && p.1 >= y && p.1 < y + h as i32);
        let prev = self.mouse_last.replace(p);
        if on_tv { self.mouse_trail = 0.0; return; }
        let Some(q) = prev else { return };
        let d = (((p.0 - q.0) as f32).powi(2) + ((p.1 - q.1) as f32).powi(2)).sqrt();
        if d > 0.5 {
            self.mouse_trail += d;
            self.mouse_moved_at = Instant::now();
        } else if self.mouse_moved_at.elapsed() > Duration::from_millis(1500) {
            self.mouse_trail = 0.0;
        }
        if self.mouse_trail >= TRAIL { self.enter_desk(); }
    }

    /// Schreibtisch wird Hauptbildschirm, Tafeln gehen weg (Haupt-Tafel bleibt minimiert in der Taskleiste)
    pub fn enter_desk(&mut self) {
        let Some(d) = self.desk_primary.clone() else { return };
        self.desk_mode = true;
        self.mouse_trail = 0.0;
        crate::log::line("Maus am Schreibtisch – Schreibtisch wird Hauptbildschirm, Fernseher bleibt an");
        if let Err(e) = display::make_primary(d.adapter, d.id, "Schreibtisch") {
            crate::log::line(&format!("Umordnen fehlgeschlagen: {e}"));
        }
        self.layout_changed_at = Instant::now();
        for w in &self.desks {
            if w.get_main() { w.window().set_minimized(true); } else { let _ = w.hide(); }
        }
        if let Some(tv) = self.tv.clone() {
            if let Some(s) = display::screens().iter().find(|s| s.is(&tv)) { display::set_tv_rect(Some((s.x, s.y, s.w, s.h))); }
        }
        self.fit_windows();
    }

    /// Controller benutzt: zurück aufs Sofa – Fernseher wieder Hauptbildschirm, Tafeln wieder da
    pub fn couch(&mut self) {
        if !self.desk_mode { return; }
        self.desk_mode = false;
        self.mouse_last = None;
        crate::log::line("Controller benutzt – Fernseher wieder Hauptbildschirm");
        self.tv_primary();
        for w in &self.desks {
            let _ = w.show();
            w.window().set_minimized(false);
        }
        self.fit_windows();
    }
}
