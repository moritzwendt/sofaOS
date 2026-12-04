//! Startanimation (Gegenstück zu ui/intro.slint): jedes Design hat seine eigene, dazu einen eigenen Startton
//! (`Sfx::Boot`, synth.rs – passt zeitlich zu den Abschnitten der Animation).
//! Beim Start: `intro_ready` legt die Abdeckung (erstes Bild) über alles, bevor das Fenster erscheint; kurz danach –
//! Fenster steht, der Fernseher hat nach dem Umschalten Bild – startet `intro_play` die Uhr und den Ton (main.rs).
//! Die Ansicht darunter läuft ab Theme.intro-reveal ein. Im Design-Menü spielt △ die Animation zum Ansehen ab.
//! Solange sie läuft, nimmt SofaOS keine Eingaben an: jede Taste blendet sie schnell aus (`intro_skip`).
//! Sicherungen gegen ein unbedienbares SofaOS: die Animation ist am Ende von selbst durchsichtig, und `tick`
//! räumt eine hängengebliebene weg (`intro_guard`).

use crate::app::{App, View, RAIL, WHEEL};
use crate::motion::NOWHERE;
use crate::sound::{self, Sfx};
use crate::Theme;
use slint::{ComponentHandle, TimerMode};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Intro {
    Off,
    /// Abdeckung liegt, die Uhr steht (vor dem ersten Bild)
    Ready(Instant),
    Playing(Instant),
    /// Taste gedrückt: blendet aus
    Leaving(Instant),
}

impl App {
    pub fn intro_busy(&self) -> bool { self.intro != Intro::Off }

    /// Beim Start, bevor das Fenster erscheint: Abdeckung hinlegen (falls die Startanimation an ist)
    pub fn intro_ready(&mut self) -> bool {
        if !self.cfg.intro { return false; }
        self.ui.set_intro_run(false);
        self.ui.set_intro_skip(false);
        self.ui.set_intro_on(true);
        self.intro = Intro::Ready(Instant::now());
        true
    }

    /// Startanimation des angezeigten Designs abspielen (beim Start nach `intro_ready`, sonst zum Ansehen)
    pub fn intro_play(&mut self) {
        if matches!(self.intro, Intro::Playing(_) | Intro::Leaving(_)) { return; }
        let th = self.ui.global::<Theme>();
        let total = th.get_intro_time().max(0) as u64;
        let reveal = th.get_intro_reveal().max(0) as u64;
        // Orient landet in der fokussierten Kachel bzw. im Rad-Punkt des Startbildschirms
        let (to, icon) = if self.view == View::Home && !self.home_in_quick {
            let id = if self.cfg.home_style == 1 { WHEEL[self.wheel_index.min(WHEEL.len() - 1)] } else { RAIL[self.home_index.min(RAIL.len() - 1)] };
            let o = self.home_origin(id);
            (o.rect, o.icon)
        } else { (NOWHERE, -1) };
        self.ui.set_intro_to(to.place());
        self.ui.set_intro_icon(icon);
        self.ui.set_intro_skip(false);
        self.ui.set_intro_run(true);
        self.ui.set_intro_on(true);
        // die Ansicht darunter läuft ein, sobald die Animation sie freigibt
        self.ui.set_enter_delay(reveal as i64);
        self.ui.set_enter_seq(self.ui.get_enter_seq().wrapping_add(1));
        self.sfx(Sfx::Boot);
        self.intro = Intro::Playing(Instant::now());
        self.intro_timer.start(TimerMode::SingleShot, Duration::from_millis(total + 120), || { crate::app::with(|a| a.intro_end()); });
    }

    /// Taste während der Animation: schnell ausblenden, die Ansicht läuft sofort ein. Tasten vor dem Start der Uhr
    /// und in den ersten 400 ms zählen nicht – sie können noch vom Starten von SofaOS stammen.
    pub fn intro_skip(&mut self) {
        match self.intro {
            Intro::Off | Intro::Ready(_) | Intro::Leaving(_) => return,
            Intro::Playing(t) if t.elapsed() < Duration::from_millis(400) => return,
            Intro::Playing(_) => {}
        }
        self.intro = Intro::Leaving(Instant::now());
        self.ui.set_intro_skip(true);
        self.replay();
        sound::stop(Sfx::Boot);
        self.intro_timer.start(TimerMode::SingleShot, Duration::from_millis(320), || { crate::app::with(|a| a.intro_end()); });
    }

    pub fn intro_end(&mut self) {
        self.intro_timer.stop();
        self.intro = Intro::Off;
        self.ui.set_intro_on(false);
        self.ui.set_intro_run(false);
        self.ui.set_intro_skip(false);
        if let Some(t) = self.pending_toast.take() { self.toast(&t); }
    }

    /// Sicherung (alle 5 s aus `tick`): eine hängengebliebene Startanimation wegräumen, Ansicht neu zeigen
    pub fn intro_guard(&mut self) {
        let stuck = match self.intro {
            Intro::Off => false,
            Intro::Ready(t) | Intro::Playing(t) => t.elapsed() > Duration::from_secs(9),
            Intro::Leaving(t) => t.elapsed() > Duration::from_secs(2),
        };
        if stuck {
            crate::log::line(&format!("Startanimation hing ({:?}) – weggeräumt", self.intro));
            self.intro_end();
            self.replay();
        }
    }
}
