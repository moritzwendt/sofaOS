//! Einstellungen: nur Dinge, die wirklich etwas tun. Pro Zeile Name + Wert.
//! Bedienbar am Fernseher (Controller) und auf der Schreibtisch-Tafel (Maus).

use crate::app::{App, View};
use crate::app::Ctx;
use crate::config::{self, RESOLUTIONS, REST};
use crate::gamepad::{self, Btn};
use crate::sound::{self, Sfx};
use crate::{display, system};
use crate::SettingRow;
use slint::{ModelRc, SharedString, VecModel};

const CATS: [&str; 5] = ["Ansicht", "Anzeige", "Ton", "Controller", "System"];

#[derive(Clone, Copy, PartialEq)]
enum Sid { Look, Anim, Intro, Rest, HomeStyle, KbStyle, Suggest, TvChoice, TvNow, Resolution, DeskLook, Volume, Output, Sounds, Pad, Vibration, MouseSpeed, Combo, Place, Restore, Version, Memory }

enum Kind { Values(Vec<String>, usize), Toggle(bool), Range(i32), Info(String), Text(String) }

fn rows_of(cat: usize) -> &'static [Sid] {
    match cat {
        0 => &[Sid::Look, Sid::Anim, Sid::Intro, Sid::Rest, Sid::HomeStyle, Sid::KbStyle, Sid::Suggest],
        1 => &[Sid::TvChoice, Sid::TvNow, Sid::Resolution, Sid::DeskLook],
        2 => &[Sid::Volume, Sid::Output, Sid::Sounds],
        3 => &[Sid::Pad, Sid::Vibration, Sid::MouseSpeed, Sid::Combo],
        _ => &[Sid::Place, Sid::Restore, Sid::Version, Sid::Memory],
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

    /// Position in `tv_choices` – der vorgewählten Wahl, sonst der gespeicherten
    fn tv_choice_index(&self) -> usize {
        let c = self.tv_choices();
        match self.tv_pick.as_deref().unwrap_or(&self.cfg.tv_name) {
            "" => 0,
            "-" => c.len() - 1,
            n => c.iter().position(|x| x == n).unwrap_or(0),
        }
    }

    /// Fernseher vorwählen (Controller ←/→): gespeichert wird erst mit ✕ – ein versehentlicher Druck
    /// hätte sonst beim nächsten Start den Schreibtisch-Monitor zum „Fernseher“ gemacht
    fn tv_step(&mut self, d: i32) {
        let c = self.tv_choices();
        let n = (self.tv_choice_index() as i32 + d).clamp(0, c.len() as i32 - 1) as usize;
        let name = if n == 0 { String::new() } else if n == c.len() - 1 { "-".into() } else { c[n].clone() };
        self.tv_pick = (name != self.cfg.tv_name).then_some(name);
    }

    fn tv_confirm(&mut self) {
        let Some(name) = self.tv_pick.take() else { return };
        self.cfg.tv_name = name;
        config::save(&self.cfg);
        let shown = match self.cfg.tv_name.as_str() { "" => "automatisch", "-" => "keiner", n => n };
        crate::log::line(&format!("Einstellung Fernseher: {shown}"));
        self.toast(&format!("Fernseher: {shown} – gilt ab dem nächsten Start"));
    }

    fn row(&self, id: Sid) -> (&'static str, Kind) {
        match id {
            Sid::Look => ("Design", Kind::Values((0..self.looks_count()).map(|i| self.look_name(i)).collect(), self.cfg.look.max(0) as usize)),
            Sid::Anim => ("Animationen", v(&["voll", "sparsam"], self.cfg.anim)),
            Sid::Intro => ("Startanimation", Kind::Toggle(self.cfg.intro)),
            Sid::Rest => ("Ruhebild", Kind::Values(REST.iter().map(|r| r.1.to_string()).collect(), self.cfg.rest.max(0) as usize)),
            Sid::HomeStyle => ("Startbildschirm", v(&["Leiste", "Rad"], self.cfg.home_style)),
            Sid::KbStyle => ("Bildschirmtastatur", v(&["Raster", "Rad"], self.cfg.kb_style)),
            Sid::Suggest => ("Vorschläge beim Tippen", Kind::Toggle(self.cfg.suggestions)),
            Sid::TvChoice => ("Fernseher", Kind::Values(self.tv_choices(), self.tv_choice_index())),
            Sid::TvNow => ("Gerade genutzt", Kind::Info(match (&self.tv, self.tv_active) {
                (Some(t), true) => t.name.clone(),
                _ => "kein Fernseher".into(),
            })),
            Sid::Resolution => ("Auflösung am Fernseher", Kind::Values(RESOLUTIONS.iter().map(|r| r.3.to_string()).collect(), self.cfg.resolution as usize)),
            Sid::DeskLook => ("PC-Bildschirm", v(&["schlicht", "im Design"], self.cfg.desk_look as i32)),
            Sid::MouseSpeed => ("Mausgeschwindigkeit in Apps", v(&["langsam", "mittel", "schnell"], self.cfg.mouse_speed)),
            Sid::Volume => ("Lautstärke", Kind::Range(if crate::launch::dry() { self.osd_volume } else { system::volume().unwrap_or(50) })),
            Sid::Output if self.outputs.is_empty() => ("Ausgabe", Kind::Info("kein Gerät gefunden".into())),
            Sid::Output => ("Ausgabe", Kind::Values(self.output_names(), self.outputs.iter().position(|d| d.id == self.output_id).unwrap_or(0))),
            Sid::Sounds => ("Bedienungstöne", v(&["aus", "leise", "mittel", "laut"], self.cfg.ui_sounds)),
            Sid::Pad => ("Controller", Kind::Info(if self.pad_connected { "verbunden".into() } else { "nicht verbunden".into() })),
            Sid::Vibration => ("Vibration", Kind::Toggle(self.cfg.vibration)),
            Sid::Combo => ("Zurück zu SofaOS", Kind::Info(if self.ps { "Options + Create halten".into() } else { "Start + Ansicht halten".into() })),
            Sid::Place => ("Wetter-Ort", Kind::Text(self.cfg.weather_place.clone())),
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
                Kind::Text(t) => { r.kind = 4; r.value = t.into(); }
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
        let id = rows_of(self.cat_index)[self.row_index];
        if id == Sid::Look { return vec![("lr", "Ändern"), ("a", "Alle ansehen"), ("b", "Zurück")]; }
        if id == Sid::TvChoice && self.tv_pick.is_some() { return vec![("lr", "Ändern"), ("a", "Übernehmen"), ("b", "Abbrechen")]; }
        match self.row(id).1 {
            Kind::Values(..) => vec![("lr", "Ändern"), ("b", "Zurück")],
            Kind::Toggle(_) => vec![("a", "Umschalten"), ("b", "Zurück")],
            Kind::Range(_) => vec![("lr", "Anpassen"), ("b", "Zurück")],
            Kind::Info(_) => vec![("b", "Zurück")],
            Kind::Text(_) => vec![("a", "Ändern"), ("b", "Zurück")],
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
            // Fernseher: erst vorwählen, ✕ übernimmt; jede andere Taste verwirft die Vorwahl
            if id == Sid::TvChoice {
                match b {
                    Btn::Left | Btn::Right => { self.tv_step(if b == Btn::Right { 1 } else { -1 }); self.sync_settings(); return; }
                    Btn::A => { self.tv_confirm(); self.sync_settings(); return; }
                    Btn::B if self.tv_pick.is_some() => { self.tv_pick = None; self.sync_settings(); return; }
                    _ => self.tv_pick = None,
                }
            }
            match b {
                Btn::Up | Btn::Down => {
                    let d: i32 = if b == Btn::Down { 1 } else { -1 };
                    self.row_index = (self.row_index as i32 + d).clamp(0, rows.len() as i32 - 1) as usize;
                }
                Btn::Left => self.change_heard(id, -1, false),
                Btn::Right => self.change_heard(id, 1, false),
                // Design: A öffnet das Design-Menü mit Vorschau-Karten
                Btn::A if id == Sid::Look => { self.go(View::Design); return; }
                // Wetter-Ort: Bildschirmtastatur
                Btn::A if id == Sid::Place => { self.open_search(Ctx::Place); return; }
                Btn::A => self.change_heard(id, 1, true),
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
        if open { self.refresh_screens(); self.refresh_outputs(); }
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

    /// Wert ändern und hörbar machen: Schalter an/aus, Werte und Lautstärke als Schritt (die Lautstärke
    /// klingt so schon neu), Design mit seinem eigenen Klang, am Ende bzw. ohne Wirkung ein „tock“
    fn change_heard(&mut self, id: Sid, d: i32, wrap: bool) {
        let value = |a: &App| match a.row(id).1 {
            Kind::Values(_, i) => i.to_string(),
            Kind::Toggle(on) => on.to_string(),
            Kind::Range(x) => x.to_string(),
            Kind::Info(t) | Kind::Text(t) => t,
        };
        let before = value(self);
        self.change(id, d, wrap);
        let s = match self.row(id).1 {
            _ if value(self) == before => Sfx::Edge,
            Kind::Toggle(on) => if on { Sfx::On } else { Sfx::Off },
            _ if id == Sid::Look => Sfx::Summon,
            _ if id == Sid::Sounds || wrap => Sfx::Select,
            _ => Sfx::Move,
        };
        self.sfx(s);
    }

    fn change(&mut self, id: Sid, d: i32, wrap: bool) {
        let step = |cur: i32, n: i32| if wrap { (cur + d).rem_euclid(n) } else { (cur + d).clamp(0, n - 1) };
        match id {
            Sid::Look => { let n = step(self.cfg.look, self.looks_count() as i32); if n != self.cfg.look { self.set_look(n as usize); } }
            // Renderer wechselt erst beim nächsten Start (main.rs); Blasen u. Ä. sofort aus bzw. an
            Sid::Anim => {
                let n = step(self.cfg.anim, 2);
                if n != self.cfg.anim { self.cfg.anim = n; self.sync_lively(); if (n == 0) != self.gpu { self.toast("Gilt ab dem nächsten Start von SofaOS"); } }
            }
            Sid::HomeStyle => { let n = step(self.cfg.home_style, 2); if n != self.cfg.home_style { self.toggle_home_style(); } }
            Sid::KbStyle => self.cfg.kb_style = step(self.cfg.kb_style, 2),
            Sid::Suggest if wrap => self.cfg.suggestions = !self.cfg.suggestions,
            Sid::Intro if wrap => self.cfg.intro = !self.cfg.intro,
            Sid::MouseSpeed => { self.cfg.mouse_speed = step(self.cfg.mouse_speed, 3); gamepad::set_mouse_speed(self.cfg.mouse_speed); }
            Sid::Vibration if wrap => { self.cfg.vibration = !self.cfg.vibration; if self.cfg.vibration { gamepad::rumble(150); } }
            // nur noch per Maus auf der Schreibtisch-Tafel (bewusster Klick): sofort speichern
            Sid::TvChoice => {
                self.tv_pick = None;
                let c = self.tv_choices();
                let cur = self.tv_choice_index() as i32;
                let n = step(cur, c.len() as i32) as usize;
                if n as i32 != cur {
                    self.cfg.tv_name = if n == 0 { String::new() } else if n == c.len() - 1 { "-".into() } else { c[n].clone() };
                    crate::log::line(&format!("Einstellung Fernseher (Tafel): {}", c[n]));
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
            Sid::Volume if !wrap && crate::launch::dry() => self.osd_volume = (self.osd_volume + d * 5).clamp(0, 100),
            Sid::Volume if !wrap => { let cur = system::volume().unwrap_or(50); system::set_volume(cur + d * 5); }
            Sid::Output => {
                let cur = self.outputs.iter().position(|o| o.id == self.output_id).unwrap_or(0) as i32;
                let n = step(cur, self.outputs.len().max(1) as i32);
                if n != cur { self.output_pick(n as usize); }
            }
            Sid::Rest => self.cfg.rest = step(self.cfg.rest, REST.len() as i32),
            Sid::DeskLook => { self.cfg.desk_look = step(self.cfg.desk_look as i32, 2) == 1; self.sync_desk_look(); }
            // gilt sofort; der Ton danach (change_heard) klingt schon in der neuen Lautstärke
            Sid::Sounds => { self.cfg.ui_sounds = step(self.cfg.ui_sounds, 4); sound::set_level(self.cfg.ui_sounds); }
            _ => return,
        }
        config::save(&self.cfg);
    }
}

impl App {
    /// Textzeile auf der Tafel übernommen (Enter oder ✓)
    pub fn desk_text(&mut self, row: usize, text: &str) {
        if rows_of(self.cat_index).get(row) == Some(&Sid::Place) { self.set_place(text); }
        self.sync_settings();
    }
}
