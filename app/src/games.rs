//! Spiele-Ordner mit zwei Regalen (↕ wechselt):
//! - Steam: alle installierten Steam-Spiele als Cover, zuletzt gespielte zuerst. Cover werden nur für die
//!   Spiele rund um den Fokus geladen (verkleinert) – der Speicher bleibt klein.
//! - Eigene Spiele: die HTML-Spiele aus dem Ordner `spiele\` (arcade.rs), mit Rekord.

use crate::app::{model, s, tint, App, View};
use crate::gamepad::Btn;
use crate::switcher::Spot;
use crate::{arcade, data, launch, HomeItem};
use slint::{Model, ModelRc, Rgb8Pixel, SharedPixelBuffer, VecModel};
use std::path::Path;
use std::rc::Rc;

/// Cover-Größe im Speicher (Kachel ist 250 × 375, fokussiert etwas größer)
const CW: u32 = 266;
const CH: u32 = 399;
/// so viele Spiele links und rechts vom Fokus bekommen ihr Bild
const NEAR: usize = 4;

/// Bild laden und auf Kachelgröße bringen (zugeschnitten, nicht verzerrt)
pub(crate) fn load_image(path: &Path) -> Option<slint::Image> {
    let img = image::open(path).ok()?;
    let img = img.resize_to_fill(CW, CH, image::imageops::FilterType::Triangle).to_rgb8();
    let buf = SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(img.as_raw(), CW, CH);
    Some(slint::Image::from_rgb8(buf))
}

fn load_cover(id: u32) -> Option<slint::Image> { load_image(&data::cover_path(id)?) }

impl App {
    /// Cover aus dem Zwischenspeicher (oder laden)
    pub fn cover(&mut self, id: u32) -> Option<slint::Image> {
        self.covers.entry(id).or_insert_with(|| load_cover(id)).clone()
    }

    fn game_sub(g: &data::Game, running: bool) -> String {
        if running { "Läuft gerade".into() }
        else if g.last > 0 { format!("Zuletzt gespielt: {}", data::ago(g.last)) }
        else { "Noch nicht gespielt".into() }
    }

    /// Untertitel der Kachel „Eigene Spiele“ auf dem Startbildschirm
    pub(crate) fn own_sub(&self) -> String {
        match self.own.len() {
            0 => "Ordner ist leer".into(),
            1..=3 => self.own.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(" · "),
            n => format!("{n} Spiele"),
        }
    }

    pub(crate) fn games_enter(&mut self) {
        self.ui.set_games_title(s(if self.shelf_own { "Eigene Spiele" } else { "Spiele" }));
        if self.shelf_own { self.own_enter(); return; }
        self.ui.set_games_empty(s("Keine installierten Steam-Spiele gefunden"));
        self.library = data::steam_library();
        let run = launch::running_game();
        let items: Vec<HomeItem> = self.library.iter().map(|g| HomeItem {
            title: s(&g.name), sub: s(&Self::game_sub(g, g.id == run)), icon: -1, tint: tint(Spot::Game),
            running: g.id == run, cover: slint::Image::default(), has_cover: false, count: 0,
        }).collect();
        let m = Rc::new(VecModel::from(items));
        self.ui.set_game_items(ModelRc::from(m.clone()));
        self.game_model = Some(m);
        self.covers.clear();
        self.game_index = self.game_index.min(self.library.len().saturating_sub(1));
        self.sync_covers();
        self.ui.set_game_index(self.game_index as i32);
    }

    /// Eigene Spiele: wenige, kleine Bilder – alle auf einmal laden
    fn own_enter(&mut self) {
        self.ui.set_games_empty(s("Noch keine eigenen Spiele im Ordner"));
        self.own = arcade::list();
        self.game_model = None;
        self.covers.clear();
        let rec = arcade::records();
        let playing = self.sessions.iter().any(|x| x.spot == Spot::Arcade);
        let items: Vec<HomeItem> = self.own.iter().map(|g| {
            let running = playing && g.id == self.arcade_id;
            let sub = if running { "Läuft gerade".to_string() } else {
                match rec.get(&g.id).copied().filter(|r| *r > 0) {
                    Some(r) => format!("Rekord: {}", arcade::points(r)),
                    None => g.info.clone(),
                }
            };
            let cover = arcade::cover_path(&g.id).and_then(|p| load_image(&p));
            HomeItem {
                title: s(&g.name), sub: s(&sub), icon: -1, tint: tint(Spot::Arcade), running,
                has_cover: cover.is_some(), cover: cover.unwrap_or_default(), count: 0,
            }
        }).collect();
        self.ui.set_game_items(model(items));
        self.own_index = self.own_index.min(self.own.len().saturating_sub(1));
        self.ui.set_game_index(self.own_index as i32);
    }

    /// Bilder rund um den Fokus setzen, weiter entfernte freigeben
    fn sync_covers(&mut self) {
        let Some(m) = self.game_model.clone() else { return };
        let (lo, hi) = (self.game_index.saturating_sub(NEAR), self.game_index + NEAR);
        let keep: Vec<u32> = self.library.iter().enumerate().filter(|(i, _)| *i >= lo && *i <= hi).map(|(_, g)| g.id).collect();
        self.covers.retain(|id, _| keep.contains(id));
        for i in 0..m.row_count() {
            let Some(mut row) = m.row_data(i) else { continue };
            let near = i >= lo && i <= hi;
            if near && !row.has_cover {
                let id = self.library[i].id;
                if let Some(img) = self.cover(id) { row.cover = img; row.has_cover = true; m.set_row_data(i, row); }
            } else if !near && row.has_cover {
                row.cover = slint::Image::default();
                row.has_cover = false;
                m.set_row_data(i, row);
            }
        }
    }

    pub(crate) fn games_press(&mut self, b: Btn, rep: bool) {
        match b {
            // ↕ wechselt das Regal (gehaltene Taste wechselt nicht hin und her)
            Btn::Up | Btn::Down => {
                if !rep {
                    self.shelf_own = !self.shelf_own;
                    self.games_enter();
                    self.replay();
                    self.sync_hints();
                }
                return;
            }
            Btn::B | Btn::Select => { self.back(); return; }
            Btn::Start => { self.go(View::Power); return; }
            _ => {}
        }
        let (n, cur) = if self.shelf_own { (self.own.len(), self.own_index) } else { (self.library.len(), self.game_index) };
        if n == 0 { return; }
        match b {
            Btn::Left | Btn::Right | Btn::LB | Btn::RB => {
                let d: i32 = match b { Btn::Right => 1, Btn::Left => -1, Btn::RB => 6, _ => -6 };
                let k = (cur as i32 + d).clamp(0, n as i32 - 1) as usize;
                if k == cur { return; }
                self.ui.set_game_index(k as i32);
                if self.shelf_own { self.own_index = k; } else { self.game_index = k; self.sync_covers(); }
            }
            Btn::A if self.shelf_own => {
                let Some(g) = self.own.get(cur).cloned() else { return };
                self.from = Some(crate::motion::COVER_FOCUS);
                self.start_arcade(&g.id, &g.name);
            }
            Btn::A => {
                let Some(g) = self.library.get(cur).cloned() else { return };
                self.from = Some(crate::motion::COVER_FOCUS);
                self.play(g.id, &g.name);
            }
            _ => {}
        }
    }
}
