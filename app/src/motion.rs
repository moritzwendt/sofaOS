//! Bewegung zwischen Ansichten und Apps (Gegenstück zu ui/motion.slint und Enter in ui/common.slint):
//! - Überblendung: beim Ansichtswechsel bleibt die vorige Ansicht kurz stehen und blendet aus (`prev-view`).
//! - Morph: das gewählte Element wird zum Bildschirm (Ordner/Menü öffnen, App nach vorn holen) bzw. der
//!   Bildschirm schrumpft zurück hinein (Zurück, Rückkehr aus einer App). Wie es aussieht, bestimmt das Design.
//! - Ist der Bildschirm bedeckt (Theme.morph-hold), wechselt die Ansicht bzw. kommt die App nach vorn;
//!   bis dahin nimmt SofaOS keine Eingaben an (`frozen_until`), damit nichts dazwischenfunkt.
//! Alle Lagen in Bühnen-Koordinaten (1920 × 1080) – sie müssen zu den Maßen in ui/*.slint passen.

use crate::app::{tint, App, HomeId, View, RAIL, WHEEL};
use crate::switcher::Spot;
use crate::{Appearance, Place, Theme};
use slint::{Color, ComponentHandle, TimerMode};
use std::time::{Duration, Instant};

pub const OPEN: i32 = 1;
pub const CLOSE: i32 = 2;
pub const APP: i32 = 3;

/// Rechteck auf der Bühne mit Rundung
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub r: f32 }

impl Rect {
    pub const fn around(cx: f32, cy: f32, w: f32, h: f32, r: f32) -> Rect { Rect { x: cx - w / 2.0, y: cy - h / 2.0, w, h, r } }
    pub fn place(&self) -> Place { Place { x: self.x, y: self.y, w: self.w, h: self.h, r: self.r } }
}

/// Fokussierte Kachel der Leiste (Mitte, 168 px, fokussiert 1,12-fach, Rundung 26 %)
pub const RAIL_FOCUS: Rect = Rect::around(960.0, 414.0, 168.0 * 1.12, 168.0 * 1.12, 168.0 * 0.26 * 1.12);
/// Fokussiertes Cover im Spiele-Ordner (250 × 375, 1,07-fach)
pub const COVER_FOCUS: Rect = Rect::around(960.0, 214.0 + 187.5, 250.0 * 1.07, 375.0 * 1.07, 18.0 * 1.07);
/// Karte des App-Starts (views.slint: LaunchView, Mitte bei y = 370)
pub const LAUNCH_SQUARE: Rect = Rect { x: 860.0, y: 270.0, w: 200.0, h: 200.0, r: 52.0 };
pub const LAUNCH_COVER: Rect = Rect { x: 840.0, y: 190.0, w: 240.0, h: 360.0, r: 18.0 };
/// „Nirgendwoher“: LaunchView lässt die Karte dann in der Mitte aufgehen
pub const NOWHERE: Rect = Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0, r: 0.0 };

/// Punkt k des Rads (home.slint: Radius 330, Punkt 140 px, fokussiert 1,12-fach)
pub fn wheel_dot(k: usize) -> Rect {
    let a = (k as f32 * 45.0).to_radians();
    let d = 140.0 * 1.12;
    Rect::around(960.0 + 330.0 * a.sin(), 540.0 - 330.0 * a.cos(), d, d, d / 2.0)
}

/// Element i von n im Umschalter (views.slint: SwitchView)
pub fn switch_item(i: usize, n: usize) -> Rect {
    let (pitch, size) = (248.0, 176.0);
    let total = n as f32 * pitch - (pitch - size);
    let x0 = if total <= 1720.0 { (1920.0 - total) / 2.0 } else { 960.0 - (i as f32 * pitch + size / 2.0) };
    let d = size * 1.12;
    Rect::around(x0 + i as f32 * pitch + size / 2.0, 330.0 + size / 2.0, d, d, size * 0.26 * 1.12)
}

/// Lesezeichen i (views.slint: BookmarksView, vier Spalten, die Reihe über dem Fokus bleibt sichtbar)
pub fn bookmark(i: usize, focus: usize) -> Rect {
    let top = (focus / 4).saturating_sub(1);
    let (col, line) = ((i % 4) as f32, (i / 4) as f32);
    Rect::around(396.0 + col * 296.0 + 120.0, 340.0 + (line - top as f32) * 262.0 + 80.0, 176.0, 176.0, 46.2)
}

/// Icon einer App (Nummern wie in ui/theme.slint: Icons)
pub fn spot_icon(spot: Spot) -> i32 {
    match spot {
        Spot::Sofa => 25, Spot::Game => 0, Spot::Arcade => 29, Spot::Steam => 27,
        Spot::YouTube => 1, Spot::Spotify => 3, Spot::Brave => 2,
    }
}

/// Markenfarbe zu einem Icon (App-Start kennt nur das Icon)
pub fn icon_tint(icon: i32) -> Color {
    match icon {
        1 => tint(Spot::YouTube), 2 => tint(Spot::Brave), 3 => tint(Spot::Spotify), 29 => tint(Spot::Arcade),
        _ => tint(Spot::Sofa),
    }
}

/// Wohin ein Morph zurückkehrt: Ansicht, Lage, Markenfarbe, Icon
#[derive(Clone, Copy)]
pub struct Origin { pub view: View, pub rect: Rect, pub tint: Color, pub icon: i32 }

/// Wofür SofaOS sich ausgeblendet hat (Rückkehr schrumpft in dieses Element)
#[derive(Clone, Copy)]
pub struct Away { pub spot: Spot, pub view: View, pub rect: Option<Rect> }

fn rail_spot(id: HomeId) -> Option<Spot> {
    match id {
        HomeId::Library => Some(Spot::Game), HomeId::Arcade => Some(Spot::Arcade), HomeId::Steam => Some(Spot::Steam),
        HomeId::YouTube => Some(Spot::YouTube), HomeId::Web => Some(Spot::Brave), HomeId::Music => Some(Spot::Spotify),
        _ => None,
    }
}

/// Element, in das ein Zurück-Morph schrumpft (Index in seiner Leiste bzw. seinem Raster)
#[derive(Clone, Copy, PartialEq)]
enum Anchor { Rail(usize), Wheel(usize), Shelf(usize), Mark(usize), Still }

/// Was bestimmt, welches Element gewählt ist – ändert es sich, hat das Element des Morphs den Fokus verloren
type FocusSig = (View, i32, usize, bool, usize, usize, bool, usize, usize, bool);

/// Laufender Zurück-Morph, der seinem Element folgt (`morph_follow`)
#[derive(Clone, Copy)]
pub struct Follow { rect: Rect, at: Option<(Anchor, FocusSig)> }

impl App {
    /// Zeitpunkt (ms), an dem der Morph den Bildschirm bedeckt – je Design (Theme.morph-hold)
    pub fn morph_hold(&self) -> u64 { self.ui.global::<Theme>().get_morph_hold().max(0) as u64 }

    /// Morph abspielen (ohne etwas anderes zu tun)
    pub fn morph(&mut self, kind: i32, r: Rect, tint: Color, icon: i32) {
        self.ui.set_morph_kind(kind);
        self.ui.set_morph_from(r.place());
        self.ui.set_morph_tint(tint);
        self.ui.set_morph_icon(icon);
        // Lage des neuen Morphs: noch nicht mitgeglitten (Morph setzt sie beim Start ohne Animation zurück)
        self.ui.set_morph_dx(0.0);
        self.ui.set_morph_dy(0.0);
        self.ui.set_morph_dz(1.0);
        self.ui.set_morph_loose(false);
        self.follow = (kind == CLOSE).then_some(Follow { rect: r, at: None });
        self.ui.set_morph_seq(self.ui.get_morph_seq().wrapping_add(1));
    }

    fn focus_sig(&self) -> FocusSig {
        (self.view, self.cfg.home_style, self.home_index, self.home_in_quick, self.wheel_index,
         if self.shelf_own { self.own_index } else { self.game_index }, self.shelf_own,
         self.folder_index, self.bm_index, self.bm_in_tabs)
    }

    /// Welches Element liegt (gerade gewählt) an der Stelle `r`?
    fn anchor_at(&self, r: Rect) -> Anchor {
        match self.view {
            View::Home if self.cfg.home_style == 0 && r == RAIL_FOCUS => Anchor::Rail(self.home_index),
            View::Home if self.cfg.home_style == 1 => (0..WHEEL.len()).find(|&k| wheel_dot(k) == r).map_or(Anchor::Still, Anchor::Wheel),
            View::Games if r == COVER_FOCUS => Anchor::Shelf(if self.shelf_own { self.own_index } else { self.game_index }),
            View::Bookmarks if r == bookmark(self.bm_index, self.bm_index) => Anchor::Mark(self.bm_index),
            _ => Anchor::Still,
        }
    }

    /// Nach jeder Eingabe (und am Ende der Rückkehr): schrumpft der Bildschirm noch in ein Element, dessen Lage
    /// oder Fokus sich inzwischen geändert hat, gleitet der Morph mit (Leiste unter dem Fixpunkt) und löst sich
    /// auf – sonst bliebe die Karte mit dem alten Icon in der Mitte stehen, während die Kachel weggleitet.
    /// Beim ersten Aufruf merkt er sich Element und Fokus (dann sind Ansicht und Fokus der Rückkehr gesetzt; der
    /// Morph hat da noch nicht begonnen), danach nur, solange er läuft (`morph-busy`: Slints Uhr, nicht die Wanduhr).
    pub fn morph_follow(&mut self) {
        let Some(mut f) = self.follow else { return };
        if f.at.is_some() && !self.ui.get_morph_busy() { self.follow = None; return; }
        let sig = self.focus_sig();
        let (anchor, sig0) = *f.at.get_or_insert_with(|| (self.anchor_at(f.rect), sig));
        self.follow = Some(f);
        if sig == sig0 { return; }
        let same_view = sig.0 == sig0.0 && sig.1 == sig0.1;
        let slide = |k: usize, cur: usize, pitch: f32| (k as f32 - cur as f32) * pitch;
        let (dx, dy, zoom) = match anchor {
            _ if !same_view => (0.0, 0.0, 1.0),
            Anchor::Rail(k) => (slide(k, self.home_index, 236.0), 0.0, 1.12),
            Anchor::Wheel(_) => (0.0, 0.0, 1.12),
            Anchor::Shelf(k) if sig.6 == sig0.6 => (slide(k, sig.5, 292.0), 0.0, 1.07),
            Anchor::Mark(k) if sig.7 == sig0.7 => {
                let now = bookmark(k, self.bm_index);
                (now.x - f.rect.x, now.y - f.rect.y, 1.0)
            }
            _ => (0.0, 0.0, 1.0),
        };
        self.ui.set_morph_dx(dx);
        self.ui.set_morph_dy(dy);
        self.ui.set_morph_dz(1.0 / zoom);
        self.ui.set_morph_loose(true);
    }

    /// Morph abspielen und `then` ausführen, sobald der Bildschirm bedeckt ist (+ `extra` ms).
    /// Bis dahin keine Eingaben. Danach wird der Schleier sicher wieder gelüftet, falls SofaOS sichtbar blieb.
    pub fn morph_then(&mut self, kind: i32, r: Rect, tint: Color, icon: i32, extra: u64, then: impl FnOnce(&mut App) + 'static) {
        self.morph(kind, r, tint, icon);
        let ms = self.morph_hold() + extra;
        self.frozen_until = Some(Instant::now() + Duration::from_millis(ms + 60));
        let mut f = Some(then);
        self.morph_timer.start(TimerMode::SingleShot, Duration::from_millis(ms), move || {
            let Some(f) = f.take() else { return };
            crate::app::with(|a| {
                a.frozen_until = None;
                f(a);
                if !a.hidden { a.ui.set_veil(false); }
            });
        });
    }

    pub fn frozen(&self) -> bool { self.frozen_until.is_some_and(|t| Instant::now() < t) }

    /// Öffnen der aktuellen Ansicht noch einmal abspielen (z. B. Rückkehr aus einer App)
    pub fn replay(&mut self) {
        self.ui.set_enter_delay(0);
        self.ui.set_enter_seq(self.ui.get_enter_seq().wrapping_add(1));
    }

    /// Ansicht aus einem Element heraus öffnen (Kachel → Bildschirm); Zurück schrumpft wieder hinein
    pub fn go_from(&mut self, v: View, o: Option<Origin>) {
        if let Some(o) = o {
            self.morph(OPEN, o.rect, o.tint, o.icon);
            self.next_delay = self.ui.global::<Theme>().get_morph_show().max(0) as u64;
            self.origins.push(Origin { view: v, ..o });
            self.frozen_until = Some(Instant::now() + Duration::from_millis(self.morph_hold()));
        }
        self.go(v);
    }

    /// Herkunft der fokussierten Kachel bzw. des Rad-Punkts auf dem Startbildschirm
    pub fn home_origin(&self, id: HomeId) -> Origin {
        let it = self.home_item(id);
        let rect = if self.cfg.home_style == 1 {
            WHEEL.iter().position(|w| *w == id).map(wheel_dot).unwrap_or(RAIL_FOCUS)
        } else { RAIL_FOCUS };
        Origin { view: View::Home, rect, tint: it.tint, icon: it.icon }
    }

    /// Beim Verlassen von `cur` (Zurück, PS): in das Element schrumpfen, aus dem die Ansicht kam
    pub fn close_into_origin(&mut self, cur: View, all: bool) {
        let o = if all {
            let first = self.origins.first().copied();
            self.origins.clear();
            first
        } else {
            self.origins.iter().rposition(|o| o.view == cur).map(|k| self.origins.remove(k))
        };
        if let Some(o) = o { self.morph(CLOSE, o.rect, o.tint, o.icon); }
    }

    /// SofaOS ausgeblendet (App vorne) bzw. wieder sichtbar: dauerhafte Bewegung nur, solange man sie sieht
    pub fn set_hidden(&mut self, h: bool) {
        self.hidden = h;
        // Läuft gerade: öfter nachsehen, solange SofaOS zu sehen ist
        crate::media::set_fast(!h);
        self.sync_lively();
    }

    /// Dauerhafte Bewegung (Seifenblasen u. Ä.) nur bei „Animationen: voll“, solange SofaOS sichtbar ist und
    /// niemand am Schreibtisch arbeitet (dann schaut keiner auf den Fernseher)
    pub fn sync_lively(&self) {
        self.ui.global::<Appearance>().set_lively(!self.hidden && !self.desk_mode && !self.rest_on && self.gpu && self.cfg.anim == 0);
    }

    /// Rückkehr aus einer App: der Bildschirm schrumpft in die Kachel (bzw. das Cover, das Lesezeichen) der App,
    /// die Ansicht öffnet neu. Auf dem Startbildschirm wandert der Fokus auf die Kachel der App.
    pub fn return_motion(&mut self) {
        self.ui.set_veil(false);
        let away = self.away.take();
        let mut rect = away.filter(|a| a.view == self.view).and_then(|a| a.rect);
        let spot = away.map(|a| a.spot);
        if self.view == View::Home && !self.home_in_quick && let Some(sp) = spot {
            if self.cfg.home_style == 0 {
                if let Some(k) = RAIL.iter().position(|id| rail_spot(*id) == Some(sp)) {
                    self.home_index = k;
                    self.quick_index = 0;
                    rect = Some(RAIL_FOCUS);
                }
            } else if let Some(k) = WHEEL.iter().position(|id| rail_spot(*id) == Some(sp)) {
                self.wheel_index = k;
                self.wheel_needle = crate::app::turn(self.wheel_needle, k as f32 * 45.0);
                rect = Some(wheel_dot(k));
            }
        }
        self.replay();
        if let (Some(r), Some(sp)) = (rect, spot) { self.morph(CLOSE, r, tint(sp), spot_icon(sp)); }
        self.morph_follow();
    }
}
