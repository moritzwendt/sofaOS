//! Mehrere Apps gleichzeitig + PS-Umschalter.
//! Jede gestartete App ist eine Sitzung mit eigener Beobachtung; SofaOS blendet sich aus, solange eine
//! App vorne liegt, und kommt zurück, wenn die App vorne geschlossen wird. Die PS-Taste öffnet – sobald
//! Steam läuft oder mehrere Apps offen sind – den Umschalter (wie Alt+Tab): SofaOS, Spiel, Steam,
//! YouTube, Spotify, Brave. Sonst holt sie direkt SofaOS.

use crate::app::{item, model, tint, App, View};
use crate::gamepad::{Btn, PROFILE_BRAVE, PROFILE_SPOTIFY, PROFILE_YOUTUBE};
use crate::launch::{self, Fg, Watch};
use crate::{data, system, HomeItem};
use slint::TimerMode;
use std::sync::atomic::Ordering;
use std::time::Duration;

/// Ein Ziel im Umschalter
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot { Sofa, Game, Steam, YouTube, Spotify, Brave }

/// Eine von SofaOS gestartete, noch laufende App
pub struct Session {
    pub id: u32,
    pub spot: Spot,
    pub h: launch::Handle,
}

const ORDER: [Spot; 5] = [Spot::Game, Spot::Steam, Spot::YouTube, Spot::Spotify, Spot::Brave];

impl App {
    fn session(&self, spot: Spot) -> Option<&Session> { self.sessions.iter().find(|x| x.spot == spot) }

    /// Fenster einer laufenden App (auch wenn sie nicht über SofaOS gestartet wurde)
    pub fn window_of(&self, spot: Spot) -> Option<isize> {
        let own = self.session(spot).and_then(|x| x.h.window());
        match spot {
            Spot::Sofa => None,
            Spot::Game => own.or_else(|| (launch::running_game() != 0).then(launch::game_window).flatten()),
            Spot::Steam => launch::big_picture_window(),
            Spot::Spotify => own.or_else(|| launch::windows_of("spotify.exe").into_iter().find(|h| launch::alive(*h))),
            Spot::YouTube | Spot::Brave => own,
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

    /// Umschalter statt direkt SofaOS? Ja, sobald Steam läuft oder mindestens zwei Apps offen sind.
    pub fn switch_wanted(&self) -> bool {
        launch::steam_running() || self.running_now().len() >= 2
    }

    fn note(&mut self, spot: Spot) {
        self.recent.retain(|x| *x != spot);
        self.recent.insert(0, spot);
    }

    /// Was liegt gerade vorne?
    fn front(&self) -> Spot {
        let (h, pid) = launch::foreground();
        match launch::classify(h, pid) {
            Fg::Steam if launch::running_game() != 0 && launch::big_picture_window() != Some(h) => Spot::Game,
            Fg::Steam => Spot::Steam,
            Fg::App(PROFILE_YOUTUBE) => Spot::YouTube,
            Fg::App(PROFILE_SPOTIFY) => Spot::Spotify,
            Fg::App(PROFILE_BRAVE) => Spot::Brave,
            _ => Spot::Sofa,
        }
    }

    // ---------------- PS-Taste ----------------

    /// PS-Taste (bzw. Start + Ansicht), während SofaOS nicht vorne ist
    pub fn summon(&mut self) {
        self.couch();
        let from = self.front();
        if self.view == View::Switch { self.switch_back(); return; }
        if self.switch_wanted() { self.open_switcher(from); } else { self.come_back(); }
    }

    pub fn open_switcher(&mut self, from: Spot) {
        self.launch_timer.stop();
        let mut spots = vec![Spot::Sofa];
        spots.extend(self.running_now());
        // Fokus wie bei Alt+Tab: das zuletzt benutzte andere Ziel – einmal ✕ wechselt hin und her
        let target = self.recent.iter().copied().find(|x| *x != from && spots.contains(x))
            .or_else(|| spots.iter().copied().find(|x| *x != from)).unwrap_or(Spot::Sofa);
        self.switch_index = spots.iter().position(|x| *x == target).unwrap_or(0);
        self.switch = spots;
        self.switch_from = from;
        if self.view != View::Switch && self.view != View::Launch { self.switch_prev = self.view; }
        if self.view == View::Launch { self.switch_prev = self.stack.pop().unwrap_or(View::Home); }
        self.sync_switch();
        self.set_view(View::Switch);
        self.hidden = false;
        launch::show_self();
        // über Big Picture halten, das sich nach der PS-Taste gern selbst nach vorn holt; der Controller
        // bleibt beim Umschalter, und kurz danach holen wir uns den Fokus notfalls zurück
        launch::set_topmost(true);
        crate::gamepad::set_overlay(true);
        slint::Timer::single_shot(Duration::from_millis(600), || {
            crate::app::with(|a| if a.view == View::Switch { launch::show_self(); });
        });
    }

    fn switch_item(&mut self, spot: Spot) -> HomeItem {
        let here = spot == self.switch_from && spot != Spot::Sofa;
        match spot {
            Spot::Sofa => item("SofaOS", "Startbildschirm", 25, tint(spot), self.switch_from == Spot::Sofa),
            Spot::Game => {
                let id = launch::running_game();
                let name = self.library.iter().chain(self.games.iter()).find(|g| g.id == id).map(|g| g.name.clone())
                    .or_else(|| data::game_name(id)).unwrap_or_else(|| "Spiel".into());
                let mut it = item(&name, "Läuft gerade", 0, tint(spot), here);
                if let Some(img) = self.cover(id) { it.cover = img; it.has_cover = true; }
                it
            }
            Spot::Steam => item("Steam", if launch::big_picture_window().is_some() { "Big Picture" } else { "Big Picture öffnen" }, 27, tint(spot), here),
            Spot::YouTube => item("YouTube", "Fernsehansicht", 1, tint(spot), here),
            Spot::Spotify => item("Spotify", "Musik", 3, tint(spot), here),
            Spot::Brave => item("Brave", "Web", 2, tint(spot), here),
        }
    }

    fn sync_switch(&mut self) {
        let spots = self.switch.clone();
        let items: Vec<HomeItem> = spots.iter().map(|sp| self.switch_item(*sp)).collect();
        self.ui.set_switch_items(model(items));
        self.ui.set_switch_index(self.switch_index as i32);
    }

    fn closable(spot: Spot) -> bool { matches!(spot, Spot::YouTube | Spot::Spotify | Spot::Brave) }

    pub(crate) fn switch_hints(&self) -> Vec<(&'static str, &'static str)> {
        let mut v = vec![("a", "Wechseln")];
        if self.switch.get(self.switch_index).is_some_and(|sp| Self::closable(*sp)) { v.push(("y", "Schließen")); }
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
            Btn::A => { if let Some(sp) = self.switch.get(self.switch_index).copied() { self.switch_to(sp); } }
            Btn::Y => {
                let Some(sp) = self.switch.get(self.switch_index).copied().filter(|sp| Self::closable(*sp)) else { return };
                self.close_app(sp);
                self.switch.retain(|x| *x != sp);
                if self.switch_from == sp { self.switch_from = Spot::Sofa; }
                self.switch_index = self.switch_index.min(self.switch.len() - 1);
                self.sync_switch();
                self.sync_hints();
            }
            Btn::B | Btn::Select => self.switch_back(),
            _ => {}
        }
    }

    /// Umschalter schließen und dorthin zurück, wo man herkam
    pub fn switch_back(&mut self) {
        let from = self.switch_from;
        if from == Spot::Sofa || self.window_of(from).is_none() { self.close_switcher(); } else { self.switch_to(from); }
    }

    fn close_switcher(&mut self) {
        launch::set_topmost(false);
        crate::gamepad::set_overlay(false);
        if self.view == View::Switch {
            let v = self.switch_prev;
            if v == View::Home { self.sync_home(); }
            self.set_view(v);
        }
        self.note(Spot::Sofa);
    }

    pub fn switch_to(&mut self, spot: Spot) {
        if spot == Spot::Sofa {
            self.close_switcher();
            self.come_back();
            return;
        }
        match self.window_of(spot) {
            Some(h) => {
                self.close_switcher();
                self.front_app(spot, h);
            }
            None => {
                // z. B. Steam läuft, aber Big Picture ist zu → jetzt öffnen
                self.close_switcher();
                self.open_app(spot);
            }
        }
    }

    /// Laufende App nach vorn holen (auf den Fernseher) und SofaOS ausblenden
    fn front_app(&mut self, spot: Spot, h: isize) {
        launch::set_topmost(false);
        crate::gamepad::set_overlay(false);
        launch::bring_to_tv(h);
        launch::activate(h);
        self.note(spot);
        self.hidden = true;
        launch::hide_self();
        system::trim_memory();
    }

    /// App schließen (aus dem Umschalter, △)
    fn close_app(&mut self, spot: Spot) {
        if let Some(sess) = self.session(spot) {
            if spot == Spot::YouTube { sess.h.ctl.store(launch::KILL, Ordering::SeqCst); }
            else { for h in sess.h.wins.lock().map(|w| w.clone()).unwrap_or_default() { launch::close(h); } }
        } else if spot == Spot::Spotify {
            for h in launch::windows_of("spotify.exe") { launch::close(h); }
        }
        self.recent.retain(|x| *x != spot);
        self.running.retain(|x| *x != spot);
    }

    // ---------------- Starten ----------------

    /// App öffnen – läuft sie schon, nur hinwechseln (keine zweite Instanz)
    pub fn open_app(&mut self, spot: Spot) {
        if let Some(h) = self.window_of(spot) {
            self.couch();
            self.ensure_layout();
            self.front_app(spot, h);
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
                if launch::open_brave(None) { self.start_session(Spot::Brave, Watch::NewWindowsOf("brave.exe")); } else { self.failed("Brave"); }
            }
            Spot::Spotify => {
                self.show_launch(3, "Spotify", "Wird geöffnet");
                if launch::open_spotify() { self.start_session(Spot::Spotify, Watch::WindowsOf("spotify.exe")); } else { self.failed("Spotify"); }
            }
            Spot::Game => {}
        }
    }

    fn failed(&mut self, title: &str) {
        self.back();
        self.toast(&format!("{title} konnte nicht gestartet werden"));
    }

    /// YouTube (Fernsehansicht), optional direkt mit Suche. Eine laufende Instanz wird dafür ersetzt.
    pub fn start_youtube(&mut self, query: Option<&str>) {
        if let Some(sess) = self.session(Spot::YouTube) {
            if query.is_none() { if let Some(h) = sess.h.window() { self.couch(); self.front_app(Spot::YouTube, h); return; } }
            // gleiches Profil: alte Instanz erst beenden, sonst übernimmt sie den Aufruf
            if let Some(i) = self.sessions.iter().position(|x| x.spot == Spot::YouTube) {
                let old = self.sessions.remove(i);
                old.h.ctl.store(launch::STOP, Ordering::SeqCst);
                launch::kill_pid(launch::YOUTUBE_PID.swap(0, Ordering::Relaxed));
            }
        }
        let sub = query.map(|q| format!("„{q}“")).unwrap_or_else(|| "Fernsehansicht wird geöffnet".into());
        self.show_launch(1, "YouTube", &sub);
        match launch::open_youtube(query) {
            Some(c) => {
                launch::YOUTUBE_PID.store(c.id(), Ordering::Relaxed);
                self.start_session(Spot::YouTube, Watch::Child(c));
            }
            None => { self.back(); self.toast("Kein Browser gefunden"); }
        }
    }

    pub fn play(&mut self, id: u32, name: &str) {
        // läuft genau dieses Spiel schon → hinwechseln
        if launch::running_game() == id {
            if let Some(h) = self.window_of(Spot::Game) { self.couch(); self.front_app(Spot::Game, h); return; }
        }
        self.show_launch(0, name, "Wird über Steam gestartet");
        if launch::shell_open(&format!("steam://rungameid/{id}")) {
            self.start_session(Spot::Game, Watch::SteamGame);
        } else {
            self.failed("Steam");
        }
    }

    pub fn open_url(&mut self, url: &str, title: &str) {
        self.show_launch(2, title, &data::domain(url));
        if launch::open_brave(Some(url)) {
            self.start_session(Spot::Brave, Watch::NewWindowsOf("brave.exe"));
        } else {
            self.back();
            self.toast("Brave nicht gefunden");
        }
    }

    /// Beobachtung starten; nach kurzem Übergang SofaOS ausblenden und Speicher freigeben.
    fn start_session(&mut self, spot: Spot, w: Watch) {
        // eine ältere Beobachtung desselben Ziels endet still (die App selbst läuft weiter)
        if let Some(i) = self.sessions.iter().position(|x| x.spot == spot) {
            let old = self.sessions.remove(i);
            old.h.ctl.store(launch::STOP, Ordering::SeqCst);
        }
        let id = self.next_session;
        self.next_session += 1;
        let h = launch::watch(w, self.tv_active, move || {
            let _ = slint::invoke_from_event_loop(move || { crate::app::with(|a| a.session_ended(id)); });
        });
        self.sessions.push(Session { id, spot, h });
        self.note(spot);
        if !self.running.contains(&spot) { self.running.push(spot); }
        self.launch_timer.start(TimerMode::SingleShot, Duration::from_millis(1100), move || {
            crate::app::with(|a| {
                if a.view != View::Launch { return; }
                a.back();
                a.hidden = true;
                launch::hide_self();
                system::trim_memory();
            });
        });
    }

    /// Eine beobachtete App ist zu (oder nie erschienen)
    pub fn session_ended(&mut self, id: u32) {
        let Some(i) = self.sessions.iter().position(|x| x.id == id) else { return };
        let spot = self.sessions.remove(i).spot;
        self.recent.retain(|x| *x != spot);
        self.running = self.running_now();
        if self.view == View::Switch {
            self.switch.retain(|x| *x != spot);
            self.switch_index = self.switch_index.min(self.switch.len().saturating_sub(1));
            self.sync_switch();
            return;
        }
        if self.view == View::Launch {
            self.come_back();
            return;
        }
        if self.hidden {
            // Liegt jetzt eine andere App auf dem Fernseher vorne, bleibt sie dort; sonst kommt SofaOS zurück.
            let (h, pid) = launch::foreground();
            let other = matches!(launch::classify(h, pid), Fg::Steam | Fg::App(_)) && launch::on_tv(h);
            if !other { self.come_back(); }
        } else if self.view == View::Home {
            self.sync_home();
        }
    }

    /// SofaOS wieder nach vorn (nach dem Schließen einer App oder per PS-Taste)
    pub fn come_back(&mut self) {
        launch::set_topmost(false);
        crate::gamepad::set_overlay(false);
        self.hidden = false;
        self.launch_timer.stop();
        self.held.clear();
        if self.view == View::Launch { self.back(); }
        if self.view == View::Switch { let v = self.switch_prev; self.set_view(v); }
        self.games = data::steam_recent(3);
        self.running = self.running_now();
        if self.view == View::Home { self.sync_home(); }
        // hat Windows die Bildschirme umgeordnet, während SofaOS weg war: jetzt richten
        self.ensure_layout();
        if self.layout_dirty { self.fit_windows(); }
        // arbeitet gerade jemand am Schreibtisch, nicht den Fokus wegnehmen
        if self.desk_mode { launch::show_self_quietly(); } else { launch::show_self(); }
        self.note(Spot::Sofa);
    }
}
