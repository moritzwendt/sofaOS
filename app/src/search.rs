//! Suche mit Bildschirmtastatur: Raster (Standard) oder Rad (Option).

use crate::app::{turn, App, Ctx, View};
use crate::gamepad::{Btn, Src};
use crate::{config, data};
use crate::{KbKey, Petal};
use slint::{ComponentHandle, ModelRc, SharedString, TimerMode, VecModel};
use std::time::Duration;

const L0: [&str; 3] = ["abcdefghij", "klmnopqrst", "uvwxyzäöüß"];
const L1: [&str; 3] = ["1234567890", ".,-_/:@?!&", "#+=()\"'€%*"];
const G0: [&str; 8] = ["abcd", "efgh", "ijkl", "mnop", "qrst", "uvwx", "yzäö", "üß.-"];
const G1: [&str; 8] = ["1234", "5678", "90@#", "?!,:", "()/&", "+=_'", "€%*\"", ";<>~"];
const NKEYS: usize = 35; // 30 Zeichen + Umschalt, 123, Leerzeichen, Löschen, Suchen

/// (Spalte, Zeile, Breite) einer Taste
fn geo(i: usize) -> (usize, usize, usize) {
    match i {
        0..=29 => (i % 10, i / 10, 1),
        30 => (0, 3, 1),
        31 => (1, 3, 1),
        32 => (2, 3, 5),
        33 => (7, 3, 1),
        _ => (8, 3, 2),
    }
}

fn key_at(row: usize, col: usize) -> Option<usize> {
    (0..NKEYS).find(|&i| { let (c, r, w) = geo(i); r == row && col >= c && col < c + w })
}

fn up(c: char, shift: bool) -> String {
    if shift && c != 'ß' { c.to_uppercase().collect() } else { c.to_string() }
}

impl App {
    pub fn open_search(&mut self, ctx: Ctx) {
        self.ctx = ctx;
        self.go(View::Search);
    }

    pub(crate) fn search_enter(&mut self) {
        self.text.clear();
        self.caret = 0;
        self.shift = false;
        self.layer = false;
        self.key_index = 0;
        self.in_sugg = false;
        self.sugg_index = 0;
        if self.ctx == Ctx::Web && self.folders.is_empty() { self.folders = data::brave_bookmarks(); }
        // Wetter-Ort (Einstellungen → System): mit dem bisherigen Ort vorbelegt
        if self.ctx == Ctx::Place { self.text = self.cfg.weather_place.chars().collect(); self.caret = self.text.len(); }
        let (title, hint) = match self.ctx { Ctx::YouTube => ("YouTube", "Suchen"), Ctx::Web => ("Web", "Adresse oder Suche"), Ctx::Place => ("Wetter-Ort", "Stadt, z. B. Hamburg") };
        self.ui.set_search_title(SharedString::from(title));
        self.ui.set_placeholder(SharedString::from(hint));
        self.ui.set_kb_style(self.cfg.kb_style);
        self.ui.set_key_index(0);
        self.ui.set_petal(self.petal as i32);
        self.ui.set_kb_needle(self.kb_needle);
        self.ui.set_hit(-1);
        self.sync_keys();
        self.refresh();
    }

    fn letter(&self, i: usize) -> String {
        let rows = if self.layer { L1 } else { L0 };
        let c = rows[i / 10].chars().nth(i % 10).unwrap_or(' ');
        up(c, self.shift && !self.layer)
    }

    fn sync_keys(&mut self) {
        let k = |label: &str, icon: i32, i: usize, active: bool| {
            let (col, row, span) = geo(i);
            KbKey { label: SharedString::from(label), icon, col: col as i32, row: row as i32, span: span as i32, active }
        };
        let mut v: Vec<KbKey> = (0..30).map(|i| k(&self.letter(i), -1, i, false)).collect();
        v.push(k("", 17, 30, self.shift));
        v.push(k(if self.layer { "abc" } else { "123" }, -1, 31, self.layer));
        v.push(k("", 19, 32, false));
        v.push(k("", 18, 33, false));
        v.push(k("", 7, 34, false));
        self.ui.set_keys(ModelRc::new(VecModel::from(v)));
        let g = if self.layer { G1 } else { G0 };
        let sh = self.shift && !self.layer;
        let petals: Vec<Petal> = g.iter().map(|p| {
            let c: Vec<String> = p.chars().map(|c| up(c, sh)).collect();
            Petal { t: c[0].clone().into(), r: c[1].clone().into(), b: c[2].clone().into(), l: c[3].clone().into() }
        }).collect();
        self.ui.set_groups(ModelRc::new(VecModel::from(petals)));
    }

    fn query(&self) -> String { self.text.iter().collect() }

    fn refresh(&mut self) {
        let q = self.query();
        let before: String = self.text[..self.caret].iter().collect();
        let after: String = self.text[self.caret..].iter().collect();
        let web = self.ctx == Ctx::Web;
        let hist = if web { &self.cfg.recent_web } else { &self.cfg.recent_searches };
        // Wetter-Ort: keine Vorschläge (der Ort geht nur an den Wetterdienst)
        let list = if self.cfg.suggestions && self.ctx != Ctx::Place { data::suggest(&q, hist, &self.folders, web, 4) } else { vec![] };
        self.ghost.clear();
        let lq = q.to_lowercase();
        if self.cfg.kb_style == 0 && !q.is_empty() && self.caret == self.text.len() {
            if let Some(full) = list.iter().find(|s| s.to_lowercase().starts_with(&lq) && s.chars().count() > q.chars().count()) {
                self.ghost = full.chars().skip(q.chars().count()).collect();
            }
        }
        self.sugg = if self.cfg.kb_style == 0 {
            let ghost_full = format!("{lq}{}", self.ghost.to_lowercase());
            list.into_iter().filter(|s| self.ghost.is_empty() || s.to_lowercase() != ghost_full).take(3).collect()
        } else {
            let mut v: Vec<String> = if q.trim().is_empty() { vec![] } else { vec![q.clone()] };
            v.extend(list.into_iter().take(3));
            v
        };
        if self.sugg.is_empty() { self.in_sugg = false; }
        self.sugg_index = self.sugg_index.min(self.sugg.len().saturating_sub(1));
        self.ui.set_before(before.into());
        self.ui.set_after(after.into());
        self.ui.set_ghost(self.ghost.clone().into());
        self.ui.set_suggestions(ModelRc::new(VecModel::from(self.sugg.iter().map(|s| SharedString::from(s.as_str())).collect::<Vec<_>>())));
        self.ui.set_in_suggestions(self.in_sugg);
        self.ui.set_sugg_index(self.sugg_index as i32);
        self.sync_hints();
    }

    pub fn type_text(&mut self, s: &str) {
        for ch in s.chars() { self.text.insert(self.caret, ch); self.caret += 1; }
        if self.shift && !self.layer { self.shift = false; self.sync_keys(); }
        self.refresh();
    }

    fn del(&mut self) {
        if self.caret > 0 { self.caret -= 1; self.text.remove(self.caret); self.refresh(); }
    }

    fn toggle_shift(&mut self) { self.shift = !self.shift; self.sync_keys(); }
    fn toggle_layer(&mut self) { self.layer = !self.layer; self.shift = false; self.sync_keys(); }

    fn accept_ghost(&mut self) {
        if self.ghost.is_empty() { return; }
        let g = std::mem::take(&mut self.ghost);
        self.type_text(&g);
    }

    fn toggle_kb_style(&mut self) {
        self.cfg.kb_style = 1 - self.cfg.kb_style;
        config::save(&self.cfg);
        self.in_sugg = false;
        self.ui.set_kb_style(self.cfg.kb_style);
        self.refresh();
    }

    fn submit(&mut self, q: String) {
        let q = q.trim().to_string();
        // Wetter-Ort übernehmen (leer = kein Wetter) und zurück in die Einstellungen
        if self.ctx == Ctx::Place { self.set_place(&q); self.back(); self.sync_settings(); return; }
        if q.is_empty() { self.toast("Erst etwas eingeben"); return; }
        match self.ctx {
            Ctx::YouTube => {
                config::remember(&mut self.cfg.recent_searches, &q);
                config::save(&self.cfg);
                self.youtube_search(&q);
            }
            Ctx::Web => {
                config::remember(&mut self.cfg.recent_web, &q);
                config::save(&self.cfg);
                let url = if !q.contains(' ') && q.contains('.') {
                    if q.contains("://") { q.clone() } else { format!("https://{q}") }
                } else {
                    format!("https://search.brave.com/search?q={}", q.replace(' ', "+"))
                };
                self.open_url(&url, &q);
            }
            Ctx::Place => {}
        }
    }

    fn youtube_search(&mut self, q: &str) {
        self.start_youtube(Some(q));
    }

    pub(crate) fn search_press(&mut self, b: Btn, src: Src) {
        if b == Btn::LS { self.toggle_kb_style(); return; }
        if self.cfg.kb_style == 1 { self.radial_press(b, src) } else { self.grid_press(b) }
    }

    // ---------- Raster ----------

    fn grid_press(&mut self, b: Btn) {
        if self.in_sugg {
            match b {
                Btn::Left | Btn::Right => {
                    let d: i32 = if b == Btn::Right { 1 } else { -1 };
                    self.sugg_index = (self.sugg_index as i32 + d).clamp(0, self.sugg.len() as i32 - 1) as usize;
                    self.ui.set_sugg_index(self.sugg_index as i32);
                }
                Btn::Down | Btn::B => { self.in_sugg = false; self.ui.set_in_suggestions(false); self.sync_hints(); }
                Btn::A => { let q = self.sugg[self.sugg_index].clone(); self.submit(q); }
                Btn::Select => self.back(),
                _ => {}
            }
            return;
        }
        let (col, row, span) = geo(self.key_index);
        let target = match b {
            Btn::Left if col > 0 => key_at(row, col - 1),
            Btn::Right if col + span < 10 => key_at(row, col + span),
            Btn::Up if row == 0 => {
                if !self.sugg.is_empty() { self.in_sugg = true; self.ui.set_in_suggestions(true); self.sync_hints(); }
                None
            }
            Btn::Up => key_at(row - 1, col + (span - 1) / 2),
            Btn::Down if row < 3 => key_at(row + 1, col + (span - 1) / 2),
            Btn::A => { self.key_action(self.key_index); None }
            Btn::X => { self.del(); None }
            Btn::Y => { self.type_text(" "); None }
            Btn::RB => { self.accept_ghost(); None }
            Btn::LB => { if self.caret > 0 { self.caret -= 1; self.refresh(); } None }
            Btn::LT => { self.toggle_shift(); None }
            Btn::RT => { self.toggle_layer(); None }
            Btn::Start => { let q = self.query(); self.submit(q); None }
            Btn::B | Btn::Select => { self.back(); None }
            _ => None,
        };
        if let Some(t) = target {
            self.key_index = t;
            self.ui.set_key_index(t as i32);
        }
    }

    fn key_action(&mut self, i: usize) {
        match i {
            0..=29 => { let l = self.letter(i); self.type_text(&l); }
            30 => self.toggle_shift(),
            31 => self.toggle_layer(),
            32 => self.type_text(" "),
            33 => self.del(),
            _ => { let q = self.query(); self.submit(q); }
        }
    }

    // ---------- Rad ----------

    pub(crate) fn petal_select(&mut self, k: usize) {
        if k == self.petal { return; }
        self.petal = k;
        self.kb_needle = turn(self.kb_needle, k as f32 * 45.0);
        self.ui.set_petal(k as i32);
        self.ui.set_kb_needle(self.kb_needle);
    }

    fn type_petal(&mut self, j: usize) {
        let g = if self.layer { G1 } else { G0 };
        let c = g[self.petal].chars().nth(j).unwrap_or(' ');
        let s = up(c, self.shift && !self.layer);
        self.type_text(&s);
        self.ui.set_hit(j as i32);
        let w = self.ui.as_weak();
        self.hit_timer.start(TimerMode::SingleShot, Duration::from_millis(160), move || { if let Some(u) = w.upgrade() { u.set_hit(-1); } });
    }

    fn pick_mode(&mut self) {
        if self.sugg.is_empty() { self.toast("Erst etwas eingeben"); return; }
        self.in_sugg = true;
        self.sugg_index = 0;
        self.ui.set_in_suggestions(true);
        self.ui.set_sugg_index(0);
        self.sync_hints();
    }

    fn radial_press(&mut self, b: Btn, src: Src) {
        if self.in_sugg {
            match b {
                Btn::Up | Btn::Down => {
                    let d: i32 = if b == Btn::Down { 1 } else { -1 };
                    self.sugg_index = (self.sugg_index as i32 + d).clamp(0, self.sugg.len() as i32 - 1) as usize;
                    self.ui.set_sugg_index(self.sugg_index as i32);
                }
                Btn::A => { let q = self.sugg[self.sugg_index].clone(); self.submit(q); }
                Btn::B => { self.in_sugg = false; self.ui.set_in_suggestions(false); self.sync_hints(); }
                Btn::Select => self.back(),
                _ => {}
            }
            return;
        }
        match b {
            Btn::Up | Btn::Down | Btn::Left | Btn::Right => {
                if src == Src::Stick { return; }
                if let Some(k) = self.held_slot() { self.petal_select(k); }
            }
            // echte Tastatur: Enter = fertig, Esc = zurück, Buchstaben werden direkt getippt
            Btn::A if src == Src::Keyboard => self.pick_mode(),
            Btn::B if src == Src::Keyboard => self.back(),
            Btn::X if src == Src::Keyboard => self.del(),
            Btn::Y if src == Src::Keyboard => self.type_text(" "),
            // Controller: Buchstabe an der Position der Taste (Y oben, B rechts, A unten, X links)
            Btn::Y => self.type_petal(0),
            Btn::B => self.type_petal(1),
            Btn::A => self.type_petal(2),
            Btn::X => self.type_petal(3),
            Btn::LB => self.del(),
            Btn::RB => self.type_text(" "),
            Btn::LT => self.toggle_shift(),
            Btn::RT => self.toggle_layer(),
            Btn::Start => self.pick_mode(),
            Btn::Select => self.back(),
            _ => {}
        }
    }

    pub(crate) fn search_hints(&self) -> Vec<(&'static str, &'static str)> {
        let pad = self.pad_mode;
        let go = if self.ctx == Ctx::Place { "Übernehmen" } else { "Suchen" };
        if self.cfg.kb_style == 1 {
            if self.in_sugg {
                if pad { return vec![("ud", "Wählen"), ("a", go), ("b", "Weiter tippen"), ("select", "Zurück")]; }
                return vec![("ud", "Wählen"), ("a", go), ("b", "Zurück")];
            }
            if pad {
                // alle vier Tasten tippen Buchstaben – „Zurück“ liegt auf Ansicht/Create und muss sichtbar sein
                return vec![("dpad", "Gruppe"), ("abxy", "Buchstabe"), ("lb", "Löschen"), ("rb", "Leer"), ("start", "Fertig"), ("ls", "Raster"), ("select", "Zurück")];
            }
            return vec![("type", "direkt eingeben"), ("dpad", "Gruppe"), ("a", "Fertig"), ("ls", "Raster"), ("b", "Zurück")];
        }
        if self.in_sugg { return vec![("lr", "Wählen"), ("a", go), ("b", "Zurück")]; }
        let mut v = vec![("x", "Löschen"), ("y", "Leerzeichen")];
        if !self.ghost.is_empty() { v.push(("rb", "Übernehmen")); }
        v.extend([("start", go), ("ls", "Rad"), ("b", "Zurück")]);
        if !pad { v.insert(0, ("type", "direkt eingeben")); }
        v
    }
}
