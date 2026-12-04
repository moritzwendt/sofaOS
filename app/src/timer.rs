//! Ausschalt-Timer (Energie → „Ausschalt-Timer“): fährt den PC nach 15 … 120 Minuten wirklich herunter.
//! Doppelt abgesichert: SofaOS fährt zum Zeitpunkt selbst herunter (Bildschirme vorher zurück, Programme, die sich
//! sträuben, werden geschlossen), und bei Windows ist zusätzlich ein Herunterfahren eine Minute später angemeldet
//! (`shutdown /s /t …`) – das greift auch, wenn SofaOS bis dahin beendet wurde oder abgestürzt ist.
//! Der Zeitpunkt steht in settings.json (`off_at`) und überlebt einen Neustart von SofaOS; ein Zeitpunkt, der beim
//! Start (oder nach dem Aufwachen aus dem Ruhemodus) schon länger vorbei ist, wird vergessen – nie gleich ausschalten.

use crate::app::{with, App};
use crate::config::{self, OFF_STEPS};
use crate::{launch, system};
use slint::{Model, TimerMode};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn now_secs() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }

/// Rückfall bei Windows anmelden (Sekunden) bzw. zurücknehmen (`None`) – im Hintergrund, shutdown.exe braucht etwas
fn arm_windows(secs: Option<u64>) {
    if launch::dry() { return; }
    std::thread::spawn(move || {
        // ein schon angemeldetes Herunterfahren lässt Windows nicht überschreiben: erst zurücknehmen
        system::abort_shutdown();
        if let Some(s) = secs { system::schedule_shutdown(s); }
    });
}

/// Stufe (0 = aus, 1.. = OFF_STEPS) zu einer Restzeit
fn step_of(left: i64) -> usize {
    OFF_STEPS.iter().position(|m| m * 60 >= left).map(|i| i + 1).unwrap_or(OFF_STEPS.len())
}

impl App {
    /// Restzeit in Sekunden (`None` = aus)
    pub fn off_left(&self) -> Option<i64> {
        (self.cfg.off_at > 0).then(|| (self.cfg.off_at - now_secs()).max(0))
    }

    /// „Aus in 28 min“ (leer = aus)
    pub fn off_note(&self) -> String {
        match self.off_left() {
            None => String::new(),
            Some(s) if s < 60 => "Aus in unter 1 min".into(),
            Some(s) => format!("Aus in {} min", (s + 59) / 60),
        }
    }

    /// Timer stellen: `min` Minuten ab jetzt, 0 = aus
    pub fn off_set(&mut self, min: i64) {
        self.cfg.off_at = if min > 0 { now_secs() + min * 60 } else { 0 };
        self.off_step = if min > 0 { step_of(min * 60) } else { 0 };
        self.off_warned = false;
        config::save(&self.cfg);
        crate::log::line(&if min > 0 { format!("Ausschalt-Timer: {min} min") } else { "Ausschalt-Timer aus".to_string() });
        // Windows-Rückfall erst, wenn sich nichts mehr ändert (beim Durchschalten der Stufen nicht jedes Mal)
        self.off_timer.start(TimerMode::SingleShot, Duration::from_millis(2500), || {
            with(|a| arm_windows(a.off_left().map(|s| s as u64 + 60)));
        });
        self.sync_off();
    }

    /// ✕ im Energie-Menü: nächste Stufe (aus → 15 → 30 → 45 → 60 → 90 → 120 → aus)
    pub fn off_cycle(&mut self) {
        let next = (self.off_step + 1) % (OFF_STEPS.len() + 1);
        let min = if next == 0 { 0 } else { OFF_STEPS[next - 1] };
        self.off_set(min);
        self.toast(&if min > 0 { format!("Der PC schaltet sich in {min} Minuten aus") } else { "Ausschalt-Timer aus".into() });
    }

    /// Beim Start: laufenden Timer übernehmen (Windows-Rückfall neu anmelden – nach einem Neustart des PCs fehlt er),
    /// abgelaufenen vergessen
    pub fn off_restore(&mut self) {
        match self.off_left() {
            Some(left) if left > 30 => {
                self.off_step = step_of(left);
                crate::log::line(&format!("Ausschalt-Timer läuft noch {} min", (left + 59) / 60));
                // ist der Rückfall noch angemeldet (nur SofaOS neu gestartet), lehnt Windows den zweiten ab – passt
                if !launch::dry() { std::thread::spawn(move || system::schedule_shutdown(left as u64 + 60)); }
            }
            Some(_) => { self.cfg.off_at = 0; config::save(&self.cfg); }
            None => {}
        }
        self.sync_off();
    }

    /// Im 5-s-Takt: Hinweis eine Minute vorher, zum Zeitpunkt herunterfahren
    pub fn off_check(&mut self) {
        if self.cfg.off_at <= 0 { return; }
        let over = now_secs() - self.cfg.off_at;
        // weit überfällig: der PC hat geschlafen – nicht gleich nach dem Aufwachen ausschalten
        if over > 120 {
            crate::log::line("Ausschalt-Timer verpasst (Ruhemodus?) – abgebrochen");
            self.off_set(0);
            self.toast("Ausschalt-Timer abgebrochen");
            return;
        }
        if over < -60 { self.sync_off(); return; }
        if !self.off_warned {
            self.off_warned = true;
            self.toast("Der PC schaltet sich in einer Minute aus");
        }
        if over < 0 { self.sync_off(); return; }
        crate::log::line("Ausschalt-Timer abgelaufen – fahre den PC herunter");
        self.cfg.off_at = 0;
        config::save(&self.cfg);
        self.sync_off();
        // fensterlose Sichtprüfung: nie wirklich ausschalten
        if launch::dry() { self.toast("Ausschalt-Timer abgelaufen"); return; }
        crate::restore_displays();
        // den angemeldeten Rückfall ersetzen, sonst lehnt Windows das Herunterfahren jetzt ab
        system::abort_shutdown();
        system::power_off_forced();
        let _ = slint::quit_event_loop();
    }

    /// Anzeige des Timers: Kopfzeile, Ruhebild, Energie-Menü, Schreibtisch-Tafel
    pub fn sync_off(&mut self) {
        let note = self.off_note();
        if self.ui.get_off_note().as_str() != note {
            self.ui.set_off_note(note.as_str().into());
            for d in &self.desks { d.set_off_note(note.as_str().into()); }
        }
        {
            let items = self.ui.get_power_items();
            if let Some(mut it) = items.row_data(crate::app::POWER_TIMER) {
                let sub = self.off_sub();
                if it.sub.as_str() != sub { it.sub = sub.into(); items.set_row_data(crate::app::POWER_TIMER, it); }
            }
        }
    }

    /// Unterzeile im Energie-Menü
    pub fn off_sub(&self) -> String {
        let n = self.off_note();
        if n.is_empty() { "Aus".into() } else { n }
    }
}
