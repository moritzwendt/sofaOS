//! Ruhebild (ui/rest.slint): Nach einer Weile ohne Eingabe am Fernseher (Einstellungen → Ansicht → Ruhebild,
//! Standard 2 min) zeigt SofaOS eine große Uhr mit Datum, Wetter und dem, was gerade läuft – im Design.
//! Nur, solange SofaOS vorne ist (nie über einer App oder einem Spiel) und kein Übergang läuft. Jede Minute
//! wandert alles ein Stück (gegen Einbrennen); dauernde Bewegung im Hintergrund ist so lange aus.
//! Die erste Taste beendet es und tut sonst nichts.

use crate::app::{App, View};
use crate::config::REST;
use std::time::{Duration, Instant};

impl App {
    /// Eingabe gesehen: Ruhe-Uhr zurücksetzen. Lag das Ruhebild, nur das beenden → `true` (Taste verbraucht)
    pub fn rest_touch(&mut self) -> bool {
        self.last_input = Instant::now();
        if !self.rest_on { return false; }
        self.rest_on = false;
        self.ui.set_rest_on(false);
        self.sync_lively();
        true
    }

    /// Im 5-s-Takt: lange genug nichts gedrückt → Ruhebild
    pub fn rest_check(&mut self) {
        let mins = REST.get(self.cfg.rest.max(0) as usize).map(|r| r.0).unwrap_or(0);
        if self.rest_on || mins == 0 { return; }
        if self.hidden || self.intro_busy() || self.frozen() || matches!(self.view, View::Launch | View::Switch) { return; }
        if self.last_input.elapsed() < Duration::from_secs(mins * 60) { return; }
        self.rest_show();
    }

    pub fn rest_show(&mut self) {
        self.rest_on = true;
        self.rest_shift = 0;
        self.ui.set_rest_shift(0);
        self.ui.set_date(crate::system::date().into());
        self.ui.set_rest_on(true);
        self.sync_lively();
        crate::media::send(crate::media::Cmd::Refresh);
    }

    /// Jede Minute (wenn die Uhr umspringt): ein Stück weiter wandern
    pub fn rest_minute(&mut self) {
        if !self.rest_on { return; }
        self.rest_shift += 1;
        self.ui.set_rest_shift(self.rest_shift);
    }
}
