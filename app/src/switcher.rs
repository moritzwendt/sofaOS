//! Mehrere Apps gleichzeitig + PS-Umschalter.
//! Jede laufende App ist eine Sitzung mit eigener Beobachtung – von SofaOS gestartet oder übernommen
//! (z. B. ein YouTube, das schon vor SofaOS offen war, oder ein Brave-Fenster auf dem Fernseher).
//! Ziele sind einzelne Fenster: zwei Brave-Fenster = zwei Ziele, im Umschalter als Gruppe, auf dem
//! Startbildschirm als Schnellaktionen unter der Kachel (✕ wechselt, △ schließt).
//! SofaOS blendet sich aus, solange eine App vorne liegt, und kommt zurück, wenn die App vorne zugeht.
//! PS-Taste: aus einer App → Umschalter (sobald Steam läuft oder mehrere Fenster offen sind), sonst SofaOS;
//! auf dem Startbildschirm → zurück zur zuletzt benutzten App (PS, PS = hin und zurück).

use crate::app::{item, model, tint, App, View};
use crate::gamepad::{Btn, PROFILE_BRAVE, PROFILE_SPOTIFY, PROFILE_YOUTUBE};
use crate::launch::{self, Fg, Inst, Watch};
use crate::sound::Sfx;
use crate::{arcade, data, system, HomeItem, SwitchGroup};
use slint::TimerMode;
use std::process::Child;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// Eine App im Umschalter
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot { Sofa, Game, Arcade, Steam, YouTube, Spotify, Brave }

/// Ein Ziel: App und Fenster (0 = die App als Ganzes, z. B. SofaOS oder „Big Picture öffnen“)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target { pub spot: Spot, pub win: isize }

impl Target {
    pub const SOFA: Target = Target { spot: Spot::Sofa, win: 0 };
    pub fn app(spot: Spot) -> Target { Target { spot, win: 0 } }
}

/// Eine laufende App mit ihrer Beobachtung
pub struct Session {
    pub id: u32,
    pub spot: Spot,
    pub h: launch::Handle,
}

const ORDER: [Spot; 6] = [Spot::Game, Spot::Arcade, Spot::Steam, Spot::YouTube, Spot::Spotify, Spot::Brave];

/// Apps, deren Fenster einzeln gezeigt und geschlossen werden
pub fn multi(spot: Spot) -> bool { matches!(spot, Spot::YouTube | Spot::Brave | Spot::Arcade) }

fn inst(spot: Spot) -> Option<Inst> {
    match spot { Spot::YouTube => Some(Inst::YouTube), Spot::Arcade => Some(Inst::Arcade), _ => None }
}

/// Gleiche App, und – wo beide ein Fenster nennen – dasselbe Fenster
fn same(a: &Target, b: &Target) -> bool {
    a.spot == b.spot && (a.win == 0 || b.win == 0 || a.win == b.win || !multi(a.spot))
}

/// Fenstertitel ohne Programmnamen („Seite - Brave“ → „Seite“)
fn clean_title(t: &str) -> String {
    let t = t.trim();
    for suffix in [" - Brave", " – Brave", " - Microsoft Edge"] {
        if let Some(x) = t.strip_suffix(suffix) { return x.trim().to_string(); }
    }
    t.to_string()
}

impl App {
    fn session(&self, spot: Spot) -> Option<&Session> { self.sessions.iter().find(|x| x.spot == spot) }

    fn is_closing(&self, h: isize) -> bool {
        self.closing.iter().any(|(c, at)| *c == h && at.elapsed() < Duration::from_secs(4))
    }

    /// Offene Fenster einer App mit Einzelfenstern, vorderstes zuerst (ohne die gerade zugehenden)
    pub fn app_windows(&self, spot: Spot) -> Vec<isize> {
        let v = self.session(spot).map(|x| x.h.windows()).unwrap_or_default();
        v.into_iter().filter(|h| !self.is_closing(*h)).collect()
    }

    /// Hauptfenster einer laufenden App
    pub fn window_of(&self, spot: Spot) -> Option<isize> {
        let own = self.session(spot).and_then(|x| x.h.window());
        match spot {
            Spot::Sofa => None,
            Spot::Game => own.or_else(|| (launch::running_game() != 0).then(launch::game_window).flatten()),
            Spot::Steam => launch::big_picture_window(),
            Spot::Spotify => own.or_else(|| launch::windows_of("spotify.exe").into_iter().find(|h| launch::alive(*h))),
            Spot::YouTube | Spot::Brave | Spot::Arcade => self.best_window(spot),
        }
    }

    /// Fenster einer App mit Einzelfenstern, das zuletzt benutzt wurde (sonst das vorderste)
    fn best_window(&self, spot: Spot) -> Option<isize> {
        let wins = self.app_windows(spot);
        self.recent.iter().filter(|r| r.spot == spot).find_map(|r| wins.iter().find(|h| **h == r.win).copied())
            .or_else(|| wins.first().copied())
    }

    /// Fenster eines Ziels; ist es weg, das Hauptfenster der App
    fn window_for(&self, t: Target) -> Option<isize> {
        if t.win != 0 && launch::alive(t.win) && !self.is_closing(t.win) { return Some(t.win); }
        self.window_of(t.spot)
    }

    /// Läuft etwas, das SofaOS nicht selbst gestartet hat (YouTube oder ein eigenes Spiel aus einer früheren
    /// Sitzung, ein Brave-Fenster auf dem Fernseher)? Dann als Sitzung übernehmen: es erscheint im Umschalter,
    /// ein erneuter Start wechselt nur hin, und geht es vorne zu, kommt SofaOS zurück.
    pub fn adopt(&mut self) {
        // während eines App-Starts nicht: eine gerade ersetzte Instanz würde sonst als neue Sitzung auftauchen
        if launch::dry() || self.view == View::Launch { return; }
        for spot in [Spot::YouTube, Spot::Arcade] {
            let Some(i) = inst(spot) else { continue };
            if self.session(spot).is_some() { continue; }
            let wins = launch::inst_windows(i);
            let Some(&h) = wins.first() else { continue };
            if spot == Spot::Arcade {
                self.arcade_id.clear();
                self.arcade_name = Some(launch::title_of(h)).filter(|t| !t.is_empty()).unwrap_or_else(|| "Eigenes Spiel".into());
                let _ = arcade::server(); // Controller-Weitergabe: die Seite verbindet sich von selbst neu
            }
            crate::log::line(&format!("Übernommen: {spot:?} ({} Fenster)", wins.len()));
            self.watch_session(spot, Watch::Inst(i, None), false);
        }
        if self.session(Spot::Brave).is_none() && !launch::brave_on_tv().is_empty() {
            crate::log::line("Übernommen: Brave auf dem Fernseher");
            self.watch_session(Spot::Brave, Watch::Brave, false);
        }
    }

    /// Was läuft gerade? (ohne SofaOS) – für Umschalter und die Punkte auf dem Startbildschirm
    pub fn running_now(&self) -> Vec<Spot> {
        let steam = launch::steam_running();
        ORDER.iter().copied().filter(|sp| match sp {
            Spot::Game => steam && launch::running_game() != 0,
            Spot::Steam => steam,
            Spot::Spotify => self.session(Spot::Spotify).is_some() || !launch::windows_of("spotify.exe").is_empty(),
            other => self.session(*other).is_some(),
        }).collect()
    }

    /// Alle Ziele außer SofaOS: je App eins, bei YouTube, Brave und eigenen Spielen je Fenster eins
    pub fn targets(&self) -> Vec<Target> {
        let mut v = vec![];
        for sp in self.running_now() {
            if multi(sp) {
                let wins = self.app_windows(sp);
                if wins.is_empty() { v.push(Target::app(sp)); } // startet gerade
                v.extend(wins.into_iter().map(|win| Target { spot: sp, win }));
            } else {
                v.push(Target { spot: sp, win: self.window_of(sp).unwrap_or(0) });
            }
        }
        v
    }

    /// Umschalter statt direkt SofaOS? Ja, sobald Steam läuft oder mindestens zwei Fenster offen sind.
    pub fn switch_wanted(&self) -> bool {
        launch::steam_running() || self.targets().len() >= 2
    }

    fn note(&mut self, t: Target) {
        self.recent.retain(|x| *x != t && !(t.win == 0 && x.spot == t.spot && x.win == 0));
        self.recent.insert(0, t);
        self.recent.truncate(32);
    }

    /// Was liegt gerade vorne?
    fn front(&self) -> Target {
        let (h, pid) = launch::foreground();
        let spot = match launch::classify(h, pid) {
            Fg::Steam if launch::running_game() != 0 && launch::big_picture_window() != Some(h) => Spot::Game,
            Fg::Steam => Spot::Steam,
            Fg::App(PROFILE_YOUTUBE) => Spot::YouTube,
            Fg::App(PROFILE_SPOTIFY) => Spot::Spotify,
            Fg::App(PROFILE_BRAVE) => Spot::Brave,
            Fg::Arcade => Spot::Arcade,
            _ => Spot::Sofa,
        };
        if spot == Spot::Sofa { Target::SOFA } else { Target { spot, win: h } }
    }

    /// Zuletzt benutzte App, die noch läuft
    fn last_app(&self, live: &[Target]) -> Option<Target> {
        self.recent.iter().filter(|r| r.spot != Spot::Sofa)
            .find_map(|r| live.iter().find(|t| **t == *r).or_else(|| live.iter().find(|t| same(t, r))).copied())
    }

    // ---------------- PS-Taste ----------------

    /// PS-Taste (bzw. Start + Ansicht), während SofaOS nicht vorne ist
    pub fn summon(&mut self) {
        self.couch();
        let from = self.front();
        if self.view == View::Switch { self.sfx(Sfx::Open); self.switch_back(); return; }
        self.sfx(Sfx::Summon);
        self.adopt();
        if from.spot != Spot::Sofa { self.note(from); }
        if self.switch_wanted() { self.open_switcher(from); } else { self.come_back(); }
    }

    /// PS-Taste auf dem Startbildschirm: zurück zur zuletzt benutzten App (wie ein zweites Alt+Tab).
    /// Ohne zuletzt benutzte App: Umschalter, falls er etwas zu bieten hat, bzw. die einzige offene App.
    /// Gibt zurück, ob etwas passiert ist.
    pub fn home_ps(&mut self) -> bool {
        self.adopt();
        let live = self.targets();
        if let Some(t) = self.last_app(&live) { self.switch_to(t); return true; }
        if self.switch_wanted() { self.open_switcher(Target::SOFA); return true; }
        if let [t] = live.as_slice() { self.switch_to(*t); return true; }
        false
    }

    pub fn open_switcher(&mut self, from: Target) {
        self.launch_timer.stop();
        // Läuft gerade frisch holen (der Medien-Thread fragt sonst nur alle 10 s, solange SofaOS weg ist)
        crate::media::send(crate::media::Cmd::Refresh);
        let mut list = vec![Target::SOFA];
        list.extend(self.targets());
        // Fokus wie bei Alt+Tab: das zuletzt benutzte andere Ziel – einmal ✕ wechselt hin und her
        let pick = self.recent.iter().filter(|r| !same(r, &from))
            .find_map(|r| list.iter().position(|t| t == r).or_else(|| list.iter().position(|t| same(t, r) && !same(t, &from))))
            .or_else(|| list.iter().position(|t| !same(t, &from)))
            .unwrap_or(0);
        self.switch_index = pick;
        self.switch = list;
        self.switch_from = from;
        if self.view != View::Switch && self.view != View::Launch { self.switch_prev = self.view; }
        if self.view == View::Launch { self.switch_prev = self.stack.pop().unwrap_or(View::Home); }
        self.sync_switch();
        self.set_view(View::Switch);
        self.set_hidden(false);
        launch::show_self();
        // über Big Picture halten, das sich nach der PS-Taste gern selbst nach vorn holt; der Controller
        // bleibt beim Umschalter, und kurz danach holen wir uns den Fokus notfalls zurück
        launch::set_topmost(true);
        crate::gamepad::set_overlay(true);
        slint::Timer::single_shot(Duration::from_millis(600), || {
            crate::app::with(|a| if a.view == View::Switch { launch::show_self(); });
        });
    }

    /// Beschriftung eines Fensters: Titel der Seite; ohne eigenen Titel nummeriert bzw. `fallback`
    pub fn win_label(&self, t: Target, fallback: &str, nth: usize, of: usize) -> String {
        let name = if t.spot == Spot::YouTube { "YouTube" } else { "" };
        let title = if t.win != 0 { clean_title(&launch::title_of(t.win)) } else { String::new() };
        // YouTube heißt immer „YouTube …“ (z. B. „YouTube auf Fernsehgeräten“) – kein eigener Titel
        let generic = title.is_empty() || title == self.arcade_name || (!name.is_empty() && title.starts_with(name));
        if !generic { return title; }
        if of > 1 { format!("Fenster {nth}") } else { fallback.to_string() }
    }

    fn switch_item(&mut self, t: Target, nth: usize, of: usize) -> HomeItem {
        let here = same(&t, &self.switch_from) && t.spot != Spot::Sofa;
        let spot = t.spot;
        match spot {
            Spot::Sofa => item("SofaOS", "Startbildschirm", 25, tint(spot), self.switch_from.spot == Spot::Sofa),
            Spot::Game => {
                let id = launch::running_game();
                let name = self.library.iter().chain(self.games.iter()).find(|g| g.id == id).map(|g| g.name.clone())
                    .or_else(|| data::game_name(id)).unwrap_or_else(|| "Spiel".into());
                let mut it = item(&name, "Läuft gerade", 0, tint(spot), here);
                if let Some(img) = self.cover(id) { it.cover = img; it.has_cover = true; }
                it
            }
            Spot::Steam => item("Steam", if launch::big_picture_window().is_some() { "Big Picture" } else { "Big Picture öffnen" }, 27, tint(spot), here),
            Spot::YouTube => item("YouTube", &self.win_label(t, "Fernsehansicht", nth, of), 1, tint(spot), here),
            Spot::Spotify => item("Spotify", "Musik", 3, tint(spot), here),
            Spot::Brave => item("Brave", &self.win_label(t, "Web", nth, of), 2, tint(spot), here),
            Spot::Arcade => {
                let name = self.arcade_name.clone();
                item(&name, &self.win_label(t, "Eigenes Spiel", nth, of), 29, tint(spot), here)
            }
        }
    }

    /// Umschalter füllen; Fenster derselben App stehen nebeneinander auf einer gemeinsamen Fläche
    fn sync_switch(&mut self) {
        let list = self.switch.clone();
        let (mut items, mut groups) = (vec![], vec![]);
        let mut i = 0;
        while i < list.len() {
            let n = list[i..].iter().take_while(|t| t.spot == list[i].spot).count();
            if n >= 2 { groups.push(SwitchGroup { start: i as i32, len: n as i32 }); }
            for k in 0..n { items.push(self.switch_item(list[i + k], k + 1, n)); }
            i += n;
        }
        self.ui.set_switch_items(model(items));
        self.ui.set_switch_groups(model(groups));
        self.ui.set_switch_index(self.switch_index as i32);
    }

    pub fn closable(spot: Spot) -> bool { matches!(spot, Spot::YouTube | Spot::Spotify | Spot::Brave | Spot::Arcade) }

    pub(crate) fn switch_hints(&self) -> Vec<(&'static str, &'static str)> {
        let mut v = vec![("a", "Wechseln")];
        if self.switch.get(self.switch_index).is_some_and(|t| Self::closable(t.spot)) { v.push(("y", "Schließen")); }
        // Läuft gerade: □ Pause/Weiter, L1/R1 Titel
        if let Some(t) = self.now_track() {
            v.push(("x", if t.playing { "Pause" } else { "Abspielen" }));
            v.push(("lrb", "Titel"));
        }
        v.push(("b", "Zurück"));
        v
    }

    pub(crate) fn switch_press(&mut self, b: Btn) {
        match b {
            Btn::Left | Btn::Right => {
                let d: i32 = if b == Btn::Right { 1 } else { -1 };
                let n = (self.switch_index as i32 + d).clamp(0, self.switch.len() as i32 - 1) as usize;
                if n != self.switch_index {
                    self.switch_index = n;
                    self.ui.set_switch_index(n as i32);
                    self.sync_hints();
                }
            }
            Btn::A => { if let Some(t) = self.switch.get(self.switch_index).copied() { self.switch_to(t); } }
            Btn::Y => {
                let Some(t) = self.switch.get(self.switch_index).copied().filter(|t| Self::closable(t.spot)) else { return };
                let whole = self.close_target(t);
                self.switch.retain(|x| if whole { x.spot != t.spot } else { *x != t });
                if same(&self.switch_from, &t) && (whole || self.switch_from.win == t.win) { self.switch_from = Target::SOFA; }
                self.switch_index = self.switch_index.min(self.switch.len().saturating_sub(1));
                self.sync_switch();
                self.sync_hints();
            }
            Btn::X | Btn::LB | Btn::RB => {
                let Some(src) = self.now_track().map(|t| t.source) else { return };
                let c = match b { Btn::X => crate::media::Cmd::Toggle(src), Btn::LB => crate::media::Cmd::Prev(src), _ => crate::media::Cmd::Next(src) };
                self.sfx(if b == Btn::X { Sfx::Select } else { Sfx::Move });
                self.media(c);
            }
            Btn::B | Btn::Select => self.switch_back(),
            _ => {}
        }
    }

    /// Umschalter schließen und dorthin zurück, wo man herkam
    pub fn switch_back(&mut self) {
        let from = self.switch_from;
        if from.spot == Spot::Sofa || self.window_for(from).is_none() { self.close_switcher(); } else { self.switch_to(from); }
    }

    fn close_switcher(&mut self) {
        launch::set_topmost(false);
        crate::gamepad::set_overlay(false);
        if self.view == View::Switch {
            let v = self.switch_prev;
            if v == View::Home { self.sync_home(); }
            self.set_view(v);
        }
        self.note(Target::SOFA);
    }

    pub fn switch_to(&mut self, t: Target) {
        // im Umschalter: der Wechsel geht von der gewählten Kachel aus (bzw. von der des Ziels)
        if self.view == View::Switch && self.from.is_none() {
            let k = self.switch.iter().position(|x| *x == t).or_else(|| self.switch.iter().position(|x| same(x, &t)));
            self.from = Some(crate::motion::switch_item(k.unwrap_or(self.switch_index), self.switch.len()));
        }
        if t.spot == Spot::Sofa {
            self.close_switcher();
            self.come_back();
            return;
        }
        match self.window_for(t) {
            // der Umschalter schließt erst, wenn die App nach vorn kommt (front_now)
            Some(h) => self.front_app(Target { spot: t.spot, win: h }),
            None => {
                // z. B. Steam läuft, aber Big Picture ist zu → jetzt öffnen
                self.close_switcher();
                self.open_app(t.spot);
            }
        }
    }

    /// Laufende App nach vorn holen (auf den Fernseher) und SofaOS ausblenden. Ist SofaOS sichtbar, geht die App
    /// erst aus dem gewählten Element auf (Morph in Markenfarbe), dann kommt sie nach vorn.
    fn front_app(&mut self, t: Target) {
        if self.hidden {
            self.front_now(t);
            return;
        }
        let r = self.from.take().unwrap_or(crate::motion::LAUNCH_SQUARE);
        // Rückkehr: in dasselbe Element – außer aus dem Umschalter (der ist dann zu; der Start nimmt die Kachel der App)
        let back_rect = (self.view != View::Switch).then_some(r);
        self.away = Some(crate::motion::Away { spot: t.spot, view: self.view_after_front(), rect: back_rect });
        self.ui.set_veil(true);
        self.morph_then(crate::motion::APP, r, tint(t.spot), crate::motion::spot_icon(t.spot), 90, move |a| a.front_now(t));
    }

    /// Ansicht, in der SofaOS nach dem Nach-vorn-Holen steht (der Umschalter schließt dabei)
    fn view_after_front(&self) -> View { if self.view == View::Switch { self.switch_prev } else { self.view } }

    fn front_now(&mut self, t: Target) {
        if self.view == View::Switch { self.close_switcher(); }
        let away = self.away.filter(|a| a.spot == t.spot);
        launch::set_topmost(false);
        crate::gamepad::set_overlay(false);
        launch::bring_to_tv(t.win);
        launch::activate(t.win);
        self.note(t);
        self.set_hidden(true);
        self.away = away.or(Some(crate::motion::Away { spot: t.spot, view: self.view, rect: None }));
        launch::hide_self();
        system::trim_memory();
    }

    /// Fenster bzw. App schließen (Umschalter △, Startbildschirm △). Ist es das letzte Fenster der App
    /// (oder die App als Ganzes gemeint), geht die App zu – eigene Instanzen werden dabei notfalls beendet,
    /// damit Schließen immer klappt. Gibt zurück, ob die ganze App zugeht.
    pub fn close_target(&mut self, t: Target) -> bool {
        let wins = if multi(t.spot) { self.app_windows(t.spot) } else { vec![] };
        let whole = t.win == 0 || !multi(t.spot) || wins.len() <= 1 || !wins.contains(&t.win);
        let now = Instant::now();
        match (t.spot, inst(t.spot)) {
            (_, Some(i)) if whole => {
                match self.session(t.spot) {
                    Some(sess) => sess.h.ctl.store(launch::KILL, Ordering::SeqCst),
                    None => { std::thread::spawn(move || launch::close_inst(i)); }
                }
                self.closing.extend(wins.iter().map(|h| (*h, now)));
            }
            (Spot::YouTube | Spot::Arcade | Spot::Brave, _) => {
                for h in if whole { wins } else { vec![t.win] } { launch::close(h); self.closing.push((h, now)); }
            }
            (Spot::Spotify, _) => for h in launch::windows_of("spotify.exe") { launch::close(h); },
            _ => return false,
        }
        self.sfx(Sfx::Remove);
        crate::log::line(&format!("Schließen: {:?}{}", t.spot, if whole { "" } else { " (ein Fenster)" }));
        if whole {
            self.recent.retain(|x| x.spot != t.spot);
            self.running.retain(|x| *x != t.spot);
        } else {
            self.recent.retain(|x| *x != t);
        }
        self.closing.retain(|(_, at)| at.elapsed() < Duration::from_secs(4));
        // Fenster gehen nicht sofort zu: Startbildschirm kurz danach noch einmal auffrischen
        for ms in [600, 1600] {
            slint::Timer::single_shot(Duration::from_millis(ms), || {
                crate::app::with(|a| if a.view == View::Home && !a.hidden { a.sync_home(); });
            });
        }
        whole
    }

    // ---------------- Starten ----------------

    /// App öffnen – läuft sie schon, nur hinwechseln (keine zweite Instanz)
    pub fn open_app(&mut self, spot: Spot) {
        self.adopt();
        if let Some(h) = self.window_of(spot) {
            self.couch();
            self.ensure_layout();
            self.front_app(Target { spot, win: h });
            return;
        }
        match spot {
            Spot::Sofa => self.come_back(),
            Spot::Steam => {
                self.show_launch(27, "Steam", "Big Picture wird geöffnet");
                if launch::shell_open("steam://open/bigpicture") { self.start_session(Spot::Steam, Watch::BigPicture); } else { self.failed("Steam"); }
            }
            Spot::YouTube => self.start_youtube(None),
            Spot::Brave => {
                self.show_launch(2, "Brave", "Wird geöffnet");
                if launch::open_brave(None) { self.start_session(Spot::Brave, Watch::Brave); } else { self.failed("Brave"); }
            }
            Spot::Spotify => {
                self.show_launch(3, "Spotify", "Wird geöffnet");
                if launch::open_spotify() { self.start_session(Spot::Spotify, Watch::WindowsOf("spotify.exe")); } else { self.failed("Spotify"); }
            }
            Spot::Game | Spot::Arcade => {}
        }
    }

    fn failed(&mut self, title: &str) {
        self.sfx(Sfx::Error);
        self.back();
        self.toast(&format!("{title} konnte nicht gestartet werden"));
    }

    /// YouTube (Fernsehansicht), optional direkt mit Suche. Ohne Suche wechselt ein laufendes YouTube nur
    /// nach vorn; mit Suche wird es ersetzt (gleiches Profil: es würde den Aufruf sonst selbst übernehmen).
    pub fn start_youtube(&mut self, query: Option<&str>) {
        self.adopt();
        if query.is_none() && let Some(h) = self.best_window(Spot::YouTube) {
            self.couch();
            self.front_app(Target { spot: Spot::YouTube, win: h });
            return;
        }
        let sub = query.map(|q| format!("„{q}“")).unwrap_or_else(|| "Fernsehansicht wird geöffnet".into());
        self.show_launch(1, "YouTube", &sub);
        let q = query.map(str::to_string);
        let restart = query.is_some() && !launch::dry() && !launch::inst_windows(Inst::YouTube).is_empty();
        self.launch_inst(Spot::YouTube, Inst::YouTube, restart, move || launch::open_youtube(q.as_deref()));
    }

    pub fn play(&mut self, id: u32, name: &str) {
        // läuft genau dieses Spiel schon → hinwechseln
        if launch::running_game() == id {
            if let Some(h) = self.window_of(Spot::Game) { self.couch(); self.front_app(Target { spot: Spot::Game, win: h }); return; }
        }
        let cover = self.cover(id);
        self.show_launch_with(0, name, "Wird über Steam gestartet", cover);
        if launch::shell_open(&format!("steam://rungameid/{id}")) {
            self.start_session(Spot::Game, Watch::SteamGame);
        } else {
            self.failed("Steam");
        }
    }

    /// Eigenes Spiel starten (arcade.rs). Läuft genau dieses schon, nur hinwechseln; ein anderes wird ersetzt
    /// (gleiches Browser-Profil: die alte Instanz würde den Aufruf sonst übernehmen).
    pub fn start_arcade(&mut self, id: &str, name: &str) {
        self.adopt();
        if self.arcade_id == id && let Some(h) = self.best_window(Spot::Arcade) {
            self.couch();
            self.front_app(Target { spot: Spot::Arcade, win: h });
            return;
        }
        let cover = arcade::cover_path(id).and_then(|p| crate::games::load_image(&p));
        self.show_launch_with(29, name, "Wird gestartet", cover);
        let Some(url) = arcade::server().map(|port| format!("http://127.0.0.1:{port}/{id}/")) else {
            self.sfx(Sfx::Error);
            self.back();
            self.toast("Spiel konnte nicht gestartet werden");
            return;
        };
        self.arcade_id = id.to_string();
        self.arcade_name = name.to_string();
        let restart = !launch::inst_windows(Inst::Arcade).is_empty();
        self.launch_inst(Spot::Arcade, Inst::Arcade, restart, move || launch::open_arcade(&url));
    }

    /// Eigene Browser-Instanz starten. Läuft sie noch (`restart`), wird sie erst im Hintergrund geschlossen –
    /// die Oberfläche zeigt derweil den Start-Übergang und hängt nicht.
    fn launch_inst(&mut self, spot: Spot, i: Inst, restart: bool, open: impl FnOnce() -> Option<Child> + Send + 'static) {
        // alte Beobachtung endet still; geht die alte Instanz zu, soll SofaOS nicht „zurückkommen“
        if let Some(k) = self.sessions.iter().position(|x| x.spot == spot) {
            let old = self.sessions.remove(k);
            old.h.ctl.store(launch::STOP, Ordering::SeqCst);
        }
        if !restart {
            let c = open();
            self.inst_started(spot, i, c);
            return;
        }
        std::thread::spawn(move || {
            launch::close_inst(i);
            let c = open();
            let _ = slint::invoke_from_event_loop(move || { crate::app::with(|a| a.inst_started(spot, i, c)); });
        });
    }

    fn inst_started(&mut self, spot: Spot, i: Inst, c: Option<Child>) {
        match c {
            Some(c) => self.start_session(spot, Watch::Inst(i, Some(c))),
            None => {
                self.sfx(Sfx::Error);
                if self.view == View::Launch { self.back(); }
                self.toast(if spot == Spot::YouTube { "Kein Browser gefunden" } else { "Spiel konnte nicht gestartet werden" });
            }
        }
    }

    /// Im Spiel „Zurück zu SofaOS“ gewählt (Spiele-Server, /ende): Spiel schließen, SofaOS kommt zurück
    pub fn arcade_quit(&mut self) {
        if let Some(i) = self.sessions.iter().position(|x| x.spot == Spot::Arcade) {
            let old = self.sessions.remove(i);
            old.h.ctl.store(launch::STOP, Ordering::SeqCst);
        }
        std::thread::spawn(|| launch::close_inst(Inst::Arcade));
        self.recent.retain(|x| x.spot != Spot::Arcade);
        self.running.retain(|x| *x != Spot::Arcade);
        if self.view == View::Switch {
            self.switch.retain(|x| x.spot != Spot::Arcade);
            self.switch_index = self.switch_index.min(self.switch.len().saturating_sub(1));
            self.sync_switch();
        } else if self.hidden {
            self.sfx(Sfx::Back);
            self.come_back();
        } else if self.view == View::Games && self.shelf_own {
            self.games_enter();
        } else if self.view == View::Home {
            self.sync_home();
        }
    }

    pub fn open_url(&mut self, url: &str, title: &str) {
        self.show_launch(2, title, &data::domain(url));
        if launch::open_brave(Some(url)) {
            self.start_session(Spot::Brave, Watch::Brave);
        } else {
            self.sfx(Sfx::Error);
            self.back();
            self.toast("Brave nicht gefunden");
        }
    }

    /// Beobachtung starten (ohne Start-Übergang; auch für übernommene Apps).
    /// `to_tv`: Fenster, die woanders aufgehen, auf den Fernseher holen (nicht bei übernommenen Apps –
    /// wer sie bewusst auf den Schreibtisch gelegt hat, behält sie dort)
    fn watch_session(&mut self, spot: Spot, w: Watch, to_tv: bool) {
        if let Some(i) = self.sessions.iter().position(|x| x.spot == spot) {
            let old = self.sessions.remove(i);
            old.h.ctl.store(launch::STOP, Ordering::SeqCst);
        }
        let id = self.next_session;
        self.next_session += 1;
        let h = launch::watch(w, to_tv && self.tv_active, move || {
            let _ = slint::invoke_from_event_loop(move || { crate::app::with(|a| a.session_ended(id)); });
        });
        self.sessions.push(Session { id, spot, h });
        if !self.running.contains(&spot) { self.running.push(spot); }
    }

    /// Beobachtung einer gestarteten App; nach kurzem Übergang geht die Start-Karte in den Bildschirm auf (Morph),
    /// dann blendet SofaOS sich aus und gibt Speicher frei.
    fn start_session(&mut self, spot: Spot, w: Watch) {
        // eine ältere Beobachtung desselben Ziels endet still (die App selbst läuft weiter)
        self.watch_session(spot, w, true);
        self.note(Target::app(spot));
        self.launch_timer.start(TimerMode::SingleShot, Duration::from_millis(1100), move || {
            crate::app::with(|a| a.launch_done(spot));
        });
    }

    /// App-Start ist durch: die Karte wird zum Bildschirm, dann blendet SofaOS sich aus
    pub(crate) fn launch_done(&mut self, spot: Spot) {
        if self.view != View::Launch { return; }
        let card = if self.ui.get_launch_has_cover() { crate::motion::LAUNCH_COVER } else { crate::motion::LAUNCH_SQUARE };
        let icon = self.ui.get_launch_icon();
        self.ui.set_veil(true);
        self.morph_then(crate::motion::APP, card, crate::motion::icon_tint(icon), icon, 90, move |a| {
            if a.view != View::Launch { return; }
            a.back();
            // Rückkehr schrumpft in das Element, aus dem gestartet wurde
            a.away = Some(crate::motion::Away { spot, view: a.view, rect: a.launch_from.take() });
            a.set_hidden(true);
            launch::hide_self();
            system::trim_memory();
        });
    }

    /// Eine beobachtete App ist zu (oder nie erschienen)
    pub fn session_ended(&mut self, id: u32) {
        let Some(i) = self.sessions.iter().position(|x| x.id == id) else { return };
        let spot = self.sessions.remove(i).spot;
        self.recent.retain(|x| x.spot != spot);
        self.running = self.running_now();
        if self.view == View::Switch {
            self.switch.retain(|x| x.spot != spot);
            self.switch_index = self.switch_index.min(self.switch.len().saturating_sub(1));
            self.sync_switch();
            self.sync_hints();
            return;
        }
        if self.view == View::Launch {
            // App ist nicht erschienen
            self.sfx(Sfx::Error);
            self.come_back();
            return;
        }
        if self.hidden {
            // Liegt jetzt eine andere App auf dem Fernseher vorne, bleibt sie dort; sonst kommt SofaOS zurück.
            let (h, pid) = launch::foreground();
            let other = matches!(launch::classify(h, pid), Fg::Steam | Fg::App(_) | Fg::Arcade) && launch::on_tv(h);
            if !other { self.sfx(Sfx::Back); self.come_back(); }
        } else if self.view == View::Home {
            self.sync_home();
        } else if self.view == View::Games && self.shelf_own {
            self.games_enter();
        }
    }

    /// SofaOS wieder nach vorn (nach dem Schließen einer App oder per PS-Taste)
    pub fn come_back(&mut self) {
        launch::set_topmost(false);
        crate::gamepad::set_overlay(false);
        let was_hidden = self.hidden;
        self.set_hidden(false);
        self.launch_timer.stop();
        self.morph_timer.stop();
        self.frozen_until = None;
        self.held.clear();
        if self.view == View::Launch { self.back(); }
        if self.view == View::Switch { let v = self.switch_prev; self.set_view(v); }
        self.games = data::steam_recent(3);
        self.running = self.running_now();
        // aus einer App zurück: Bildschirm schrumpft in deren Kachel, die Ansicht öffnet neu (setzt ggf. den Fokus)
        // (auch über den Umschalter: away ist dann noch gesetzt)
        if was_hidden || self.away.is_some() { self.return_motion(); } else { self.ui.set_veil(false); }
        if self.view == View::Home { self.sync_home(); }
        // eigene Spiele: neuer Rekord bzw. „läuft gerade“ sofort sichtbar
        if self.view == View::Games && self.shelf_own { self.games_enter(); }
        // hat Windows die Bildschirme umgeordnet, während SofaOS weg war: jetzt richten
        self.ensure_layout();
        if self.layout_dirty { self.fit_windows(); }
        // arbeitet gerade jemand am Schreibtisch, nicht den Fokus wegnehmen
        if self.desk_mode { launch::show_self_quietly(); } else { launch::show_self(); }
        self.note(Target::SOFA);
    }
}
