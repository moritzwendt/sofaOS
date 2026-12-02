//! Spiele-Ordner: alle installierten Steam-Spiele als Cover, zuletzt gespielte zuerst.
//! Cover werden nur für die Spiele rund um den Fokus geladen (verkleinert) – der Speicher bleibt klein.

use crate::app::{s, tint, App, View};
use crate::gamepad::Btn;
use crate::switcher::Spot;
use crate::{data, launch, HomeItem};
use slint::{Model, ModelRc, Rgb8Pixel, SharedPixelBuffer, VecModel};
use std::rc::Rc;

/// Cover-Größe im Speicher (Kachel ist 250 × 375, fokussiert etwas größer)
const CW: u32 = 266;
const CH: u32 = 399;
/// so viele Spiele links und rechts vom Fokus bekommen ihr Bild
const NEAR: usize = 4;

/// Cover laden und auf Kachelgröße bringen (zugeschnitten, nicht verzerrt)
fn load_cover(id: u32) -> Option<slint::Image> {
    let path = data::cover_path(id)?;
    let img = image::open(&path).ok()?;
    let img = img.resize_to_fill(CW, CH, image::imageops::FilterType::Triangle).to_rgb8();
    let buf = SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(img.as_raw(), CW, CH);
    Some(slint::Image::from_rgb8(buf))
}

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

    pub(crate) fn games_enter(&mut self) {
        self.library = data::steam_library();
        let run = launch::running_game();
        let items: Vec<HomeItem> = self.library.iter().map(|g| HomeItem {
            title: s(&g.name), sub: s(&Self::game_sub(g, g.id == run)), icon: -1, tint: tint(Spot::Game),
            running: g.id == run, cover: slint::Image::default(), has_cover: false,
        }).collect();
        let m = Rc::new(VecModel::from(items));
        self.ui.set_game_items(ModelRc::from(m.clone()));
        self.game_model = Some(m);
        self.covers.clear();
        self.game_index = self.game_index.min(self.library.len().saturating_sub(1));
        self.sync_covers();
        self.ui.set_game_index(self.game_index as i32);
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

    pub(crate) fn games_press(&mut self, b: Btn) {
        let n = self.library.len();
        match b {
            Btn::Left | Btn::Right | Btn::LB | Btn::RB if n > 0 => {
                let d: i32 = match b { Btn::Right => 1, Btn::Left => -1, Btn::RB => 6, _ => -6 };
                let k = (self.game_index as i32 + d).clamp(0, n as i32 - 1) as usize;
                if k != self.game_index {
                    self.game_index = k;
                    self.ui.set_game_index(k as i32);
                    self.sync_covers();
                }
            }
            Btn::A if n > 0 => {
                let g = self.library[self.game_index].clone();
                self.play(g.id, &g.name);
            }
            Btn::B | Btn::Select => self.back(),
            Btn::Start => self.go(View::Power),
            _ => {}
        }
    }
}
