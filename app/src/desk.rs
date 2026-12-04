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
        self.sync_desk_mode();
        self.sync_lively();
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
        self.sync_desk_mode();
        self.sync_lively();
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

// ---------------- Haupt-Tafel: Design, Fenster, Steuerung ----------------

use crate::{launch, Appearance, DeskWin};
use slint::{Image, ModelRc, VecModel};

/// Höchstens so viele Fenster je Liste
const LIST_MAX: usize = 6;

impl App {
    /// Tafeln im Design des Fernsehers oder schlicht (Einstellungen → Anzeige → Schreibtisch-Tafel).
    /// Dauernde Bewegung gibt es auf den Tafeln nie.
    pub fn sync_desk_look(&mut self) { self.desk_look(self.view == crate::app::View::Design); }

    /// `quick`: beim Blättern im Design-Menü nichts zusätzlich berechnen (solange das Bild des Fernsehers, mit
    /// Blasen) – `design_leave` holt es nach
    pub fn desk_look(&mut self, quick: bool) {
        let tv = self.ui.global::<Appearance>();
        let on = self.cfg.desk_look && !self.desks.is_empty();
        // Hintergrund: der des Fernsehers – bei Aero ohne Seifenblasen (eigenes Bild, nur einmal berechnet)
        let kind = self.backdrop.as_ref().map(|b| b.0).unwrap_or(0);
        let cached = self.desk_backdrop.as_ref().is_some_and(|(k, _)| *k == kind);
        let img = if !on {
            Image::default()
        } else if crate::backdrop::has_bubbles(kind) && (cached || !quick) {
            match &self.desk_backdrop {
                Some((k, img)) if *k == kind => img.clone(),
                _ => {
                    let t = Instant::now();
                    let img = crate::backdrop::render_plain(kind, 1920, 1080);
                    crate::log::line(&format!("Tafel-Hintergrund {kind} berechnet ({} ms)", t.elapsed().as_millis()));
                    self.desk_backdrop = Some((kind, img.clone()));
                    img
                }
            }
        } else {
            tv.get_backdrop()
        };
        if !on || (!crate::backdrop::has_bubbles(kind) && !quick) { self.desk_backdrop = None; }
        for d in &self.desks {
            let g = d.global::<Appearance>();
            g.set_look(if on { tv.get_look() } else { 0 });
            g.set_backdrop(img.clone());
            g.set_shine(Image::default());
            g.set_gpu(self.gpu);
            g.set_lively(false);
        }
    }

    fn main_desk(&self) -> Option<usize> { self.desks.iter().position(|d| d.get_main()) }

    /// Fensterlisten der Haupt-Tafel: was auf dem Fernseher liegt und was auf ihrem Bildschirm
    /// (im 5-s-Takt und gleich nach jedem Verschieben)
    pub fn desk_scan(&mut self) {
        let Some(m) = self.main_desk() else { return };
        let (tv, here): (Vec<(isize, String, String)>, Vec<(isize, String, String)>) = if launch::dry() {
            // Vorschau: erfundene Fenster (die echten gehen niemanden etwas an)
            (vec![(1, "Rust-Dokumentation – Brave".into(), "Brave".into()), (2, "YouTube auf Fernsehgeräten".into(), "Brave".into())],
             vec![(3, "Projekte".into(), "Explorer".into())])
        } else {
            let rect = self.desk_on.get(m).map(|s| (s.x, s.y, s.w as i32, s.h as i32));
            let inside = |c: (i32, i32)| rect.is_some_and(|(x, y, w, h)| c.0 >= x && c.0 < x + w && c.1 >= y && c.1 < y + h);
            let mut tv = vec![];
            let mut here = vec![];
            for w in launch::app_windows() {
                if launch::on_tv(w.h) { tv.push((w.h, w.title, w.app)); } else if inside(w.center) { here.push((w.h, w.title, w.app)); }
            }
            tv.truncate(LIST_MAX);
            here.truncate(LIST_MAX);
            (tv, here)
        };
        let ids = |v: &[(isize, String, String)]| v.iter().map(|x| x.0).collect::<Vec<_>>();
        let sig = |v: &[(isize, String, String)]| v.iter().map(|x| format!("{}\u{1}{}", x.0, x.1)).collect::<Vec<_>>().join("\u{2}");
        let s = format!("{}\u{3}{}", sig(&tv), sig(&here));
        if s == self.desk_sig { return; }
        self.desk_sig = s;
        self.desk_tv = ids(&tv);
        self.desk_here = ids(&here);
        let list = |v: &[(isize, String, String)]| ModelRc::new(VecModel::from(
            v.iter().map(|x| DeskWin { title: x.1.as_str().into(), app: x.2.as_str().into() }).collect::<Vec<_>>()));
        let d = &self.desks[m];
        d.set_tv_wins(list(&tv));
        d.set_here_wins(list(&here));
    }

    /// „Hierher holen“: Fenster vom Fernseher auf den Bildschirm der Tafel, nach vorn
    pub fn desk_bring(&mut self, i: usize) {
        let (Some(m), Some(&h)) = (self.main_desk(), self.desk_tv.get(i)) else { return };
        let Some(s) = self.desk_on.get(m) else { return };
        launch::move_window(h, (s.x, s.y, s.w, s.h));
        launch::activate(h);
        self.desk_sig.clear();
        self.desk_scan();
    }

    /// „Zum Fernseher“: Fenster von hier auf den Fernseher, dort nach vorn (PS holt SofaOS wieder)
    pub fn desk_send(&mut self, i: usize) {
        let Some(&h) = self.desk_here.get(i) else { return };
        launch::bring_to_tv(h);
        launch::activate(h);
        self.desk_sig.clear();
        self.desk_scan();
    }

    /// ⏮ ⏯ ⏭ auf der Tafel – an das, was „Läuft gerade“ zeigt
    pub fn desk_media(&mut self, k: i32) {
        use crate::media::{Cmd, Source};
        let src = self.now_track().map(|t| t.source).unwrap_or(Source::Spotify);
        self.media(match k { 0 => Cmd::Prev(src), 2 => Cmd::Next(src), _ => Cmd::Toggle(src) });
    }

    /// Den Tafeln den Schreibtisch-Modus mitteilen (dann gibt es „Ausblenden“)
    pub(crate) fn sync_desk_mode(&self) {
        for d in &self.desks { d.set_desk_mode(self.desk_mode); }
    }
}
