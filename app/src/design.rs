//! Design-Menü: Designs als Vorschau-Karten, Fokus fest in der Mitte (wie der Spiele-Ordner). Beim Blättern gilt
//! das Design sofort auf dem ganzen Bildschirm; ✕/A übernimmt und speichert, ○/B (und jeder andere Weg hinaus)
//! stellt das gespeicherte wieder her. Die Designs selbst stehen in ui/theme.slint (Looks.all),
//! erzeugte Hintergründe in backdrop.rs.

use crate::app::{model, App, View};
use crate::gamepad::Btn;
use crate::sound::{self, Sfx};
use crate::{backdrop, config, Appearance, Looks};
use slint::{ComponentHandle, Image, Model};
use std::time::Instant;

/// Größe der Vorschaubilder auf den Karten (Karte 560 × 315, fokussiert 7 % größer)
const THUMB: (u32, u32) = (600, 338);

impl App {
    pub fn looks_count(&self) -> usize { self.ui.global::<Looks>().get_all().row_count().max(1) }

    pub fn look_name(&self, i: usize) -> String {
        self.ui.global::<Looks>().get_all().row_data(i).map(|l| l.name.to_string()).unwrap_or_default()
    }

    fn look_backdrop(&self, i: usize) -> i32 {
        self.ui.global::<Looks>().get_all().row_data(i).map(|l| l.backdrop).unwrap_or(0)
    }

    /// Design anzeigen (ohne zu speichern). Das Hintergrundbild wird nur beim ersten Mal berechnet.
    /// Die Bedienungstöne wechseln mit (Klangsatz des Designs, synth.rs).
    pub fn show_look(&mut self, i: usize) {
        let i = i.min(self.looks_count() - 1);
        sound::set_bank(self.ui.global::<Looks>().get_all().row_data(i).map(|l| l.sound).unwrap_or(0));
        let (img, glow) = self.backdrop_image(self.look_backdrop(i));
        let t = self.ui.global::<Appearance>();
        t.set_backdrop(img);
        t.set_shine(glow);
        t.set_look(i as i32);
        self.shown_look = i;
        // Schreibtisch-Tafeln im selben Design (falls eingestellt)
        self.sync_desk_look();
    }

    /// Hintergrundbild und Leuchtbild (Orient: Goldlinien für den Lichtschimmer, halbe Auflösung)
    fn backdrop_image(&mut self, kind: i32) -> (Image, Image) {
        if kind <= 0 { return (Image::default(), Image::default()); }
        if let Some((k, img, glow)) = &self.backdrop && *k == kind { return (img.clone(), glow.clone()); }
        let t = Instant::now();
        let img = backdrop::render(kind, 1920, 1080);
        let glow = backdrop::glow(kind, 960, 540);
        crate::log::line(&format!("Hintergrund {kind} berechnet ({} ms)", t.elapsed().as_millis()));
        self.backdrop = Some((kind, img.clone(), glow.clone()));
        (img, glow)
    }

    /// Design wechseln und speichern (Einstellungen am Fernseher und auf der Schreibtisch-Tafel)
    pub(crate) fn set_look(&mut self, i: usize) {
        self.cfg.look = i as i32;
        config::save(&self.cfg);
        self.show_look(i);
        if self.view == View::Home { self.sync_home(); }
    }

    pub(crate) fn design_enter(&mut self) {
        let n = self.looks_count();
        self.design_index = (self.cfg.look.max(0) as usize).min(n - 1);
        let thumbs: Vec<Image> = (0..n).map(|i| backdrop::render(self.look_backdrop(i), THUMB.0, THUMB.1)).collect();
        self.ui.set_design_thumbs(model(thumbs));
        self.ui.set_design_active(self.design_index as i32);
        self.ui.set_design_index(self.design_index as i32);
    }

    /// Menü verlassen: gespeichertes Design zeigen, Vorschaubilder und unbenutzte Hintergründe freigeben
    pub(crate) fn design_leave(&mut self) {
        let saved = (self.cfg.look.max(0) as usize).min(self.looks_count() - 1);
        if self.shown_look != saved { self.show_look(saved); }
        self.ui.set_design_thumbs(model(vec![]));
        if self.look_backdrop(saved) <= 0 { self.backdrop = None; }
        // Schreibtisch-Tafel: beim Blättern nur vorläufig im Design – jetzt richtig (Aero ohne Blasen)
        self.desk_look(false);
    }

    pub(crate) fn design_press(&mut self, b: Btn) {
        let n = self.looks_count();
        match b {
            Btn::Left | Btn::Right => {
                let d: i32 = if b == Btn::Right { 1 } else { -1 };
                let i = (self.design_index as i32 + d).clamp(0, n as i32 - 1) as usize;
                if i != self.design_index {
                    self.design_index = i;
                    self.ui.set_design_index(i as i32);
                    self.show_look(i); // Vorschau auf dem ganzen Bildschirm
                    self.sfx(Sfx::Summon); // … und zum Anhören: so klingt das Design
                } else {
                    self.sfx(Sfx::Edge);
                }
            }
            Btn::A => {
                self.cfg.look = self.design_index as i32;
                config::save(&self.cfg);
                let name = self.look_name(self.design_index);
                self.sfx(Sfx::Select);
                self.back();
                self.toast(&format!("Design „{name}“"));
            }
            // Startanimation dieses Designs ansehen
            Btn::Y => self.intro_play(),
            Btn::B | Btn::Select => self.back(),
            _ => {}
        }
    }
}
