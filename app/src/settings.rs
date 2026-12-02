//! Einstellungen: nur Dinge, die wirklich etwas tun. Pro Zeile Name + Wert.
//! Bedienbar am Fernseher (Controller) und auf der Schreibtisch-Tafel (Maus).

use crate::app::{App, View};
use crate::config::{self, RESOLUTIONS};
use crate::gamepad::{self, Btn};
use crate::{display, system};
use crate::SettingRow;
use slint::{ModelRc, SharedString, VecModel};

const CATS: [&str; 5] = ["Ansicht", "Anzeige", "Ton", "Controller", "System"];

#[derive(Clone, Copy, PartialEq)]
enum Sid { HomeStyle, KbStyle, Suggest, TvChoice, TvNow, Resolution, Volume, Pad, Vibration, MouseSpeed, Combo, Restore, Version, Memory }

enum Kind { Values(Vec<String>, usize), Toggle(bool), Range(i32), Info(String) }

fn rows_of(cat: usize) -> &'static [Sid] {
    match cat {
        0 => &[Sid::HomeStyle, Sid::KbStyle, Sid::Suggest],
        1 => &[Sid::TvChoice, Sid::TvNow, Sid::Resolution],
        2 => &[Sid::Volume],
        3 => &[Sid::Pad, Sid::Vibration, Sid::MouseSpeed, Sid::Combo],
        _ => &[Sid::Restore, Sid::Version, Sid::Memory],
    }
}

fn v(list: &[&str], i: i32) -> Kind { Kind::Values(list.iter().map(|s| s.to_string()).collect(), i.max(0) as usize) }

impl App {
    /// Auswahl für „Fernseher“: automatisch, jeder angeschlossene Bildschirm, keiner
    fn tv_choices(&self) -> Vec<String> {
        let mut v = vec!["automatisch".to_string()];
        v.extend(self.screen_names.iter().cloned());
        v.push("keiner".into());
        v
    }

    fn tv_choice_index(&self) -> usize {
        let c = self.tv_choices();
        match self.cfg.tv_name.as_str() {
            "" => 0,
            "-" => c.len() - 1,
            n => c.iter().position(|x| x == n).unwrap_or(0),
        }
    }

    fn row(&self, id: Sid) -> (&'static str, Kind) {
        match id {
            Sid::HomeStyle => ("Startbildschirm", v(&["Leiste", "Rad"], self.cfg.home_style)),
            Sid::KbStyle => ("Bildschirmtastatur", v(&["Raster", "Rad"], self.cfg.kb_style)),
            Sid::Suggest => ("Vorschläge beim Tippen", Kind::Toggle(self.cfg.suggestions)),
            Sid::TvChoice => ("Fernseher", Kind::Values(self.tv_choices(), self.tv_choice_index())),
            Sid::TvNow => ("Gerade genutzt", Kind::Info(match (&self.tv, self.tv_active) {
                (Some(t), true) => t.name.clone(),
                _ => "kein Fernseher".into(),
            })),
            Sid::Resolution => ("Auflösung am Fernseher", Kind::Values(RESOLUTIONS.iter().map(|r| r.3.to_string()).collect(), self.cfg.resolution as usize)),
            Sid::MouseSpeed => ("Mausgeschwindigkeit in Apps", v(&["langsam", "mittel", "schnell"], self.cfg.mouse_speed)),
            Sid::Volume => ("Lautstärke", Kind::Range(system::volume().unwrap_or(50))),
            Sid::Pad => ("Controller", Kind::Info(if self.pad_connected { "verbunden".into() } else { "nicht verbunden".into() })),
            Sid::Vibration => ("Vibration", Kind::Toggle(self.cfg.vibration)),
            Sid::Combo => ("Zurück zu SofaOS", Kind::Info(if self.ps { "Options + Create halten".into() } else { "Start + Ansicht halten".into() })),
            Sid::Restore => ("Beim Beenden", Kind::Info("alles wiederherstellen".into())),
            Sid::Version => ("Version", Kind::Info(env!("CARGO_PKG_VERSION").into())),
            Sid::Memory => ("Arbeitsspeicher", Kind::Info(format!("{:.0} MB", system::memory_mb()))),
        }
    }

    /// Liste der angeschlossenen Bildschirme neu einlesen (beim Öffnen der Einstellungen)
    pub(crate) fn refresh_screens(&mut self) {
        self.screen_names = display::targets().into_iter().map(|t| t.name).collect();
    }

    pub(crate) fn sync_settings(&mut self) {
        let cats = ModelRc::new(VecModel::from(CATS.iter().map(|c| SharedString::from(*c)).collect::<Vec<_>>()));
        let rows: Vec<SettingRow> = rows_of(self.cat_index).iter().map(|id| {
            let (label, kind) = self.row(*id);
            let mut r = SettingRow { label: label.into(), kind: 3, value: "".into(), on: false, fraction: 0.0, at_start: false, at_end: false };
            match kind {
                Kind::Values(list, i) => { r.kind = 0; r.value = list[i.min(list.len() - 1)].clone().into(); r.at_start = i == 0; r.at_end = i + 1 >= list.len(); }
                Kind::Toggle(on) => { r.kind = 1; r.on = on; }
                Kind::Range(x) => { r.kind = 2; r.value = format!("{x} %").into(); r.fraction = x as f32 / 100.0; }
                Kind::Info(t) => { r.kind = 3; r.value = t.into(); }
            }
            r
        }).collect();
        let rows = ModelRc::new(VecModel::from(rows));
        self.ui.set_categories(cats.clone());
        self.ui.set_rows(rows.clone());
        self.ui.set_cat_index(self.cat_index as i32);
        self.ui.set_row_index(self.row_index as i32);
        self.ui.set_set_in_rows(self.set_in_rows);
        for d in &self.desks {
            d.set_categories(cats.clone());
            d.set_rows(rows.clone());
            d.set_cat_index(self.cat_index as i32);
        }
        self.sync_hints();
    }

    pub(crate) fn settings_hints(&self) -> Vec<(&'static str, &'static str)> {
        if !self.set_in_rows { return vec![("a", "Öffnen"), ("b", "Zurück")]; }
        match self.row(rows_of(self.cat_index)[self.row_index]).1 {
            Kind::Values(..) => vec![("lr", "Ändern"), ("b", "Zurück")],
            Kind::Toggle(_) => vec![("a", "Umschalten"), ("b", "Zurück")],
            Kind::Range(_) => vec![("lr", "Anpassen"), ("b", "Zurück")],
            Kind::Info(_) => vec![("b", "Zurück")],
        }
    }

    pub(crate) fn settings_press(&mut self, b: Btn) {
        let rows = rows_of(self.cat_index);
        if !self.set_in_rows {
            match b {
                Btn::Up | Btn::Down => {
                    let d: i32 = if b == Btn::Down { 1 } else { -1 };
                    self.cat_index = (self.cat_index as i32 + d).clamp(0, CATS.len() as i32 - 1) as usize;
                }
                Btn::Right | Btn::A => { self.set_in_rows = true; self.row_index = 0; }
                Btn::B | Btn::Select => { self.back(); return; }
                Btn::Start => { self.go(View::Power); return; }
                _ => return,
            }
        } else {
            let id = rows[self.row_index];
            match b {
                Btn::Up | Btn::Down => {
                    let d: i32 = if b == Btn::Down { 1 } else { -1 };
                    self.row_index = (self.row_index as i32 + d).clamp(0, rows.len() as i32 - 1) as usize;
                }
                Btn::Left => self.change(id, -1, false),
                Btn::Right => self.change(id, 1, false),
                Btn::A => self.change(id, 1, true),
                Btn::B => self.set_in_rows = false,
                Btn::Select => { self.back(); return; }
                _ => return,
            }
        }
        self.sync_settings();
    }

    // ---------- Schreibtisch-Tafel (Maus) ----------

    pub fn desk_toggle_settings(&mut self) {
        let open = !self.desks.first().map(|d| d.get_settings_open()).unwrap_or(false);
        if open { self.refresh_screens(); }
        for d in &self.desks { d.set_settings_open(open); }
        self.sync_settings();
    }

    pub fn desk_category(&mut self, i: usize) {
        self.cat_index = i.min(CATS.len() - 1);
        self.row_index = 0;
        self.set_in_rows = false;
        self.sync_settings();
    }

    /// Klick auf eine Zeile: d = 0 → wie A (umschalten/weiter), ±1 → Pfeil links/rechts
    pub fn desk_row(&mut self, row: usize, d: i32) {
        let Some(id) = rows_of(self.cat_index).get(row).copied() else { return };
        self.row_index = row;
        if d == 0 { self.change(id, 1, true) } else { self.change(id, d, false) }
        self.sync_settings();
    }

    fn change(&mut self, id: Sid, d: i32, wrap: bool) {
        let step = |cur: i32, n: i32| if wrap { (cur + d).rem_euclid(n) } else { (cur + d).clamp(0, n - 1) };
        match id {
            Sid::HomeStyle => { let n = step(self.cfg.home_style, 2); if n != self.cfg.home_style { self.toggle_home_style(); } }
            Sid::KbStyle => self.cfg.kb_style = step(self.cfg.kb_style, 2),
            Sid::Suggest if wrap => self.cfg.suggestions = !self.cfg.suggestions,
            Sid::MouseSpeed => { self.cfg.mouse_speed = step(self.cfg.mouse_speed, 3); gamepad::set_mouse_speed(self.cfg.mouse_speed); }
            Sid::Vibration if wrap => { self.cfg.vibration = !self.cfg.vibration; if self.cfg.vibration { gamepad::rumble(150); } }
            Sid::TvChoice => {
                let c = self.tv_choices();
                let cur = self.tv_choice_index() as i32;
                let n = step(cur, c.len() as i32) as usize;
                if n as i32 != cur {
                    self.cfg.tv_name = if n == 0 { String::new() } else if n == c.len() - 1 { "-".into() } else { c[n].clone() };
                    self.toast("Gilt ab dem nächsten Start");
                }
            }
            Sid::Resolution => {
                let n = step(self.cfg.resolution, RESOLUTIONS.len() as i32);
                if n != self.cfg.resolution {
                    self.cfg.resolution = n;
                    if let (true, Some(tv)) = (self.tv_active, self.tv.clone()) {
                        let (w, h, hz, _) = RESOLUTIONS[n as usize];
                        if !display::set_mode(&tv, w, h, hz) { self.toast("Dieser Modus wird vom Fernseher nicht unterstützt"); }
                        // neue Größe für Fenster-Verschieben und Controller-Maus übernehmen
                        let r = display::screens().iter().find(|s| s.is(&tv)).map(|s| (s.x, s.y, s.w, s.h));
                        if r.is_some() { display::set_tv_rect(r); }
                    }
                }
            }
            Sid::Volume if !wrap => { let cur = system::volume().unwrap_or(50); system::set_volume(cur + d * 5); }
            _ => return,
        }
        config::save(&self.cfg);
    }
}
