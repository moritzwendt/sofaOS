//! Zustand und Navigation von SofaOS. Alle Eingaben (Controller, Tastatur) landen hier;
//! nach jeder Änderung werden nur die betroffenen Eigenschaften der Oberfläche gesetzt.
//! Laufende Apps und der PS-Umschalter: switcher.rs · Spiele-Ordner (Steam + eigene): games.rs · Schreibtisch-Modus: desk.rs
//! Designs: design.rs (Ansicht, Anwenden) + backdrop.rs (Hintergründe) + ui/theme.slint (die Designs selbst)

use crate::config::{self, Config};
use crate::data::{self, Folder, Game};
use crate::gamepad::{self, Btn, Ev, Src};
use crate::media::{Cmd, Source};
use crate::motion::{self, Origin, Rect};
use crate::sound::{self, Sfx};
use crate::switcher::{multi, Session, Spot, Target};
use crate::{arcade, display, launch, system};
use crate::{AppWindow, Bookmark, Hint, HomeItem, PowerItem, Quick};
use slint::{Color, ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }
pub fn install(a: App) { APP.with(|x| *x.borrow_mut() = Some(a)); }
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|x| x.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View { Home = 0, Search = 1, Bookmarks = 2, Settings = 3, Power = 4, Launch = 5, Games = 6, Switch = 7, Design = 8 }

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HomeId { Library, Arcade, Steam, YouTube, Web, Music, Design, Settings, Power, Bookmarks }
pub const RAIL: [HomeId; 9] = [HomeId::Library, HomeId::Arcade, HomeId::Steam, HomeId::YouTube, HomeId::Web, HomeId::Music, HomeId::Design, HomeId::Settings, HomeId::Power];
pub const WHEEL: [HomeId; 8] = [HomeId::Library, HomeId::YouTube, HomeId::Music, HomeId::Settings, HomeId::Power, HomeId::Bookmarks, HomeId::Web, HomeId::Steam];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ctx { YouTube, Web, Place }

/// Was eine Schnellaktion unter der fokussierten Kachel tut: zu einem offenen Fenster wechseln oder eine feste Aktion
#[derive(Clone, Copy, PartialEq)]
pub enum QAct { Win(Target), Act(usize) }

/// Zustand vor/nach einem Tastendruck – daraus folgt der Bedienungston (`App::auto_sfx`)
#[derive(Clone, Copy)]
struct NavState { view: View, depth: usize, hidden: bool, frozen: bool, text: usize, sig: u64 }

/// Markenfarben – nur am fokussierten Element zu sehen (je nach Design im Icon oder als Fläche).
/// Durchsichtig = keine Markenfarbe: dann nimmt die Oberfläche die Akzentfarbe des Designs.
pub fn tint(spot: Spot) -> Color {
    match spot {
        Spot::YouTube => Color::from_rgb_u8(0xE6, 0x21, 0x17),
        Spot::Spotify => Color::from_rgb_u8(0x17, 0x9E, 0x47),
        Spot::Brave => Color::from_rgb_u8(0xE8, 0x55, 0x1F),
        Spot::Arcade => Color::from_rgb_u8(0x7C, 0x5C, 0xFF),
        _ => Color::from_argb_u8(0, 0, 0, 0),
    }
}

pub struct App {
    pub ui: AppWindow,
    pub cfg: Config,
    pub view: View,
    pub stack: Vec<View>,
    pub pad_mode: bool,
    /// PlayStation-Controller verbunden → Tastensymbole ✕ ○ □ △
    pub ps: bool,
    pub pad_connected: bool,
    pub battery: Option<u8>,
    pub held: HashSet<Btn>,
    pub tv: Option<crate::display::Target>,
    pub tv_active: bool,
    // Start
    pub home_index: usize,
    pub home_in_quick: bool,
    pub quick_index: usize,
    pub wheel_index: usize,
    pub wheel_needle: f32,
    /// zuletzt gespielte Spiele (Schnellstart unter „Spiele“)
    pub games: Vec<Game>,
    pub playing: bool,
    /// was gerade läuft (für die Punkte unter den Kacheln), alle paar Sekunden aufgefrischt
    pub running: Vec<Spot>,
    // Spiele-Ordner
    pub library: Vec<Game>,
    pub game_index: usize,
    pub game_model: Option<Rc<VecModel<HomeItem>>>,
    pub covers: HashMap<u32, Option<slint::Image>>,
    /// Regal im Spiele-Ordner: eigene Spiele (arcade.rs) statt Steam
    pub shelf_own: bool,
    pub own: Vec<arcade::OwnGame>,
    pub own_index: usize,
    /// laufendes eigenes Spiel (Ordnername, Anzeigename)
    pub arcade_id: String,
    pub arcade_name: String,
    // Laufende Apps + Umschalter
    pub sessions: Vec<Session>,
    pub next_session: u32,
    /// zuletzt benutzte Ziele, neuestes zuerst (Umschalter: Fokus wie bei Alt+Tab)
    pub recent: Vec<Target>,
    pub switch: Vec<Target>,
    pub switch_index: usize,
    pub switch_from: Target,
    pub switch_prev: View,
    /// gerade geschlossene Fenster (verschwinden nicht sofort) – bis dahin nicht mehr anzeigen
    pub closing: Vec<(isize, Instant)>,
    /// was die Schnellaktionen unter der fokussierten Kachel tun (gleiche Reihenfolge wie `quick`)
    pub quick_acts: Vec<QAct>,
    /// offene Fenster je App beim letzten Takt (Startbildschirm auffrischen, wenn sich etwas ändert)
    pub win_counts: Vec<usize>,
    // Suche
    pub ctx: Ctx,
    pub text: Vec<char>,
    pub caret: usize,
    pub shift: bool,
    pub layer: bool,
    pub key_index: usize,
    pub in_sugg: bool,
    pub sugg_index: usize,
    pub sugg: Vec<String>,
    pub ghost: String,
    pub petal: usize,
    pub kb_needle: f32,
    // Lesezeichen
    pub folders: Vec<Folder>,
    pub folder_index: usize,
    pub bm_index: usize,
    pub bm_in_tabs: bool,
    // Einstellungen
    pub cat_index: usize,
    pub row_index: usize,
    pub set_in_rows: bool,
    // Energie
    pub power_index: usize,
    pub hold_timer: Option<Timer>,
    // Design (design.rs)
    pub design_index: usize,
    /// gerade angezeigtes Design (beim Blättern im Design-Menü schon vor dem Speichern)
    pub shown_look: usize,
    /// zuletzt erzeugtes Hintergrundbild (Art, Bild) – wird nur einmal berechnet
    pub backdrop: Option<(i32, slint::Image, slint::Image)>,
    /// Hintergrund der Schreibtisch-Tafeln ohne Seifenblasen (Art, Bild) – nur solange sie im Design sind
    pub desk_backdrop: Option<(i32, slint::Image)>,
    // Bewegung (motion.rs)
    /// Renderer mit Grafikkarte (main.rs) – nur dann gibt es dauerhafte Bewegung im Hintergrund
    pub gpu: bool,
    /// Verzögerung des Inhalts der nächsten Ansicht (ms) – bis der Morph den Bildschirm bedeckt
    pub next_delay: u64,
    /// aus welchen Elementen die offenen Ansichten kamen (Zurück schrumpft wieder hinein)
    pub origins: Vec<Origin>,
    /// Lage des Elements, mit dem die laufende Aktion begann (App-Start, App nach vorn)
    pub from: Option<Rect>,
    /// woher der laufende App-Start kam (für die Rückkehr)
    pub launch_from: Option<Rect>,
    /// wofür SofaOS sich ausgeblendet hat
    pub away: Option<motion::Away>,
    /// bis dahin keine Eingaben (ein Morph läuft auf einen Ansichtswechsel zu)
    pub frozen_until: Option<Instant>,
    /// laufender Zurück-Morph, der seinem Element folgt (motion.rs: morph_follow)
    pub follow: Option<motion::Follow>,
    pub morph_timer: Timer,
    pub prev_timer: Timer,
    /// die laufende Eingabe hat ihren Bedienungston schon selbst gewählt (sonst: `auto_sfx`)
    pub sfx_done: bool,
    // Startanimation (intro.rs)
    pub intro: crate::intro::Intro,
    pub intro_timer: Timer,
    /// Meldung, die während der Startanimation kam – erscheint danach
    pub pending_toast: Option<String>,
    // Sonstiges
    pub toast_timer: Timer,
    pub hit_timer: Timer,
    pub launch_timer: Timer,
    /// SofaOS-Fenster ist ausgeblendet, eine App liegt vorne (setzen nur über set_hidden)
    pub hidden: bool,
    pub last_pad: Instant,
    /// schwarze Tafeln auf den Schreibtisch-Bildschirmen (nur wenn der Fernseher läuft)
    pub desks: Vec<crate::DeskWindow>,
    /// auf welchem Bildschirm jede Tafel liegt (gleiche Reihenfolge wie `desks`)
    pub desk_on: Vec<crate::display::Screen>,
    pub screen_names: Vec<String>,
    /// Fernseher-Wahl, noch nicht übernommen (←/→ wählt vor, ✕ speichert – ein versehentlicher Druck ändert nichts)
    pub tv_pick: Option<String>,
    /// letzter Versuch, den Fernseher wieder zum Hauptbildschirm zu machen (höchstens alle 30 s)
    pub layout_fix_at: Option<Instant>,
    /// Anordnung hat sich geändert, während SofaOS ausgeblendet war → beim Zurückkehren richten
    pub layout_dirty: bool,
    // Schreibtisch-Modus (desk.rs)
    /// jemand arbeitet am Schreibtisch: dessen Monitor ist Hauptbildschirm, Tafeln sind weg
    pub desk_mode: bool,
    /// bisheriger Hauptbildschirm am Schreibtisch (vor dem Start von SofaOS)
    pub desk_primary: Option<crate::display::Screen>,
    pub layout_changed_at: Instant,
    pub mouse_last: Option<(i32, i32)>,
    pub mouse_trail: f32,
    pub mouse_moved_at: Instant,
    // Läuft gerade (media.rs), Wetter (weather.rs)
    pub tracks: Vec<crate::media::Track>,
    pub weather: Option<crate::weather::Now>,
    // Lautstärke und Tonausgabe (audio.rs)
    /// zuletzt angezeigte Lautstärke (in der Vorschau die einzige – die echte bleibt unberührt)
    pub osd_volume: i32,
    pub volume_timer: Timer,
    pub outputs: Vec<crate::audio::Device>,
    pub output_id: String,
    // Ausschalt-Timer (timer.rs): Stufe (0 = aus), Hinweis schon gezeigt, Verzögerung für den Windows-Rückfall
    pub off_step: usize,
    pub off_warned: bool,
    pub off_timer: Timer,
    // Ruhebild (rest.rs)
    pub rest_on: bool,
    pub rest_shift: i32,
    pub last_input: Instant,
    // Fensterlisten der Schreibtisch-Tafel (desk.rs)
    pub desk_tv: Vec<isize>,
    pub desk_here: Vec<isize>,
    pub desk_sig: String,
}

/// Energie-Menü: Titel, Unterzeile, Icon, gedrückt halten?
const POWER: [(&str, &str, i32, bool); 6] = [
    // gedrückt halten, damit SofaOS nie versehentlich zugeht
    ("SofaOS beenden", "Gedrückt halten", 15, true),
    ("Sperren", "", 12, false),
    ("Ruhemodus", "", 13, false),
    ("Neu starten", "Gedrückt halten", 14, true),
    ("Herunterfahren", "Gedrückt halten", 5, true),
    // ✕ schaltet die Stufen durch (timer.rs), die Unterzeile zeigt die Restzeit
    ("Ausschalt-Timer", "", 32, false),
];
/// Platz des Ausschalt-Timers im Energie-Menü
pub const POWER_TIMER: usize = 5;

pub fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> { ModelRc::new(VecModel::from(v)) }
pub fn s(x: &str) -> SharedString { SharedString::from(x) }

/// Eintrag mit Icon (ohne Bild)
pub fn item(title: &str, sub: &str, icon: i32, tint: Color, running: bool) -> HomeItem {
    HomeItem { title: s(title), sub: s(sub), icon, tint, running, cover: slint::Image::default(), has_cover: false, count: 0 }
}

/// Kürzester Weg für einen Zeiger, der auf `target` Grad zeigen soll
pub fn turn(cur: f32, target: f32) -> f32 {
    cur + ((target - cur) % 360.0 + 540.0) % 360.0 - 180.0
}

/// Winkel (0 = oben, im Uhrzeigersinn) → nächstes von acht Feldern
pub fn slot_of(angle: f32) -> usize { ((angle / 45.0).round() as i32).rem_euclid(8) as usize }

impl App {
    pub fn new(ui: AppWindow, cfg: Config, tv: Option<crate::display::Target>, tv_active: bool) -> App {
        let long_ago = Instant::now() - Duration::from_secs(60);
        App {
            ui, cfg, view: View::Home, stack: vec![], pad_mode: false, ps: false, pad_connected: false, battery: None,
            held: HashSet::new(), tv, tv_active,
            home_index: 0, home_in_quick: false, quick_index: 0, wheel_index: 0, wheel_needle: 0.0,
            games: data::steam_recent(3), playing: true, running: vec![],
            library: vec![], game_index: 0, game_model: None, covers: HashMap::new(),
            shelf_own: false, own: arcade::list(), own_index: 0, arcade_id: String::new(), arcade_name: String::new(),
            sessions: vec![], next_session: 1, recent: vec![Target::SOFA], switch: vec![], switch_index: 0,
            switch_from: Target::SOFA, switch_prev: View::Home, closing: vec![], quick_acts: vec![], win_counts: vec![],
            ctx: Ctx::YouTube, text: vec![], caret: 0, shift: false, layer: false, key_index: 0,
            in_sugg: false, sugg_index: 0, sugg: vec![], ghost: String::new(), petal: 0, kb_needle: 0.0,
            folders: vec![], folder_index: 0, bm_index: 0, bm_in_tabs: false,
            cat_index: 0, row_index: 0, set_in_rows: false,
            power_index: 0, hold_timer: None,
            design_index: 0, shown_look: 0, backdrop: None, desk_backdrop: None,
            gpu: false, next_delay: 0, origins: vec![], from: None, launch_from: None, away: None, frozen_until: None, follow: None,
            morph_timer: Timer::default(), prev_timer: Timer::default(), sfx_done: false,
            intro: crate::intro::Intro::Off, intro_timer: Timer::default(), pending_toast: None,
            toast_timer: Timer::default(), hit_timer: Timer::default(), launch_timer: Timer::default(), hidden: false,
            last_pad: long_ago,
            desks: vec![], desk_on: vec![], screen_names: vec![], tv_pick: None, layout_fix_at: None, layout_dirty: false,
            desk_mode: false, desk_primary: None, layout_changed_at: long_ago,
            mouse_last: None, mouse_trail: 0.0, mouse_moved_at: long_ago,
            tracks: vec![], weather: None, osd_volume: 50, volume_timer: Timer::default(), outputs: vec![], output_id: String::new(),
            off_step: 0, off_warned: false, off_timer: Timer::default(),
            rest_on: false, rest_shift: 0, last_input: Instant::now(),
            desk_tv: vec![], desk_here: vec![], desk_sig: String::new(),
        }
    }

    pub fn init_ui(&mut self) {
        self.ui.set_power_items(model(POWER.iter().map(|p| PowerItem { title: s(p.0), sub: s(p.1), icon: p.2 }).collect()));
        // Ausschalt-Timer aus der letzten Sitzung übernehmen (bzw. vergessen, wenn er abgelaufen ist)
        self.off_restore();
        // Bedienungstöne: Lautstärke vor dem Design (das den Klangsatz wählt und vorbereitet)
        sound::set_level(self.cfg.ui_sounds);
        self.show_look(self.cfg.look.max(0) as usize);
        sound::warm();
        self.tick();
        self.sync_face();
        self.sync_home();
        self.set_view(View::Home);
        // Startton bzw. Startanimation mit eigenem Ton: main.rs (erst wenn das Fenster steht)
    }

    /// Tafeln für die Schreibtisch-Bildschirme übernehmen und befüllen
    pub fn set_desks(&mut self, desks: Vec<crate::DeskWindow>) {
        let tv = self.tv.as_ref().map(|t| t.name.clone()).unwrap_or_default();
        for d in &desks {
            d.set_tv_name(s(&tv));
            d.set_clock(self.ui.get_clock());
            d.set_date(self.ui.get_date());
            d.set_off_note(self.ui.get_off_note());
            d.set_now(self.ui.get_now());
            d.set_weather(self.ui.get_weather());
        }
        self.desks = desks;
        self.refresh_screens();
        self.sync_settings();
        self.sync_desk_look();
        self.desk_scan();
    }

    /// Uhr, Laufend-Anzeige und Bildschirm-Wächter (alle paar Sekunden aufgerufen)
    pub fn tick(&mut self) {
        let c = system::clock();
        if self.ui.get_clock().as_str() != c {
            self.ui.set_clock(s(&c));
            for d in &self.desks { d.set_clock(s(&c)); }
            // Datum und Ruhebild-Wanderung (einmal je Minute)
            let date = s(&system::date());
            if self.ui.get_date() != date {
                self.ui.set_date(date.clone());
                for d in &self.desks { d.set_date(date.clone()); }
            }
            self.rest_minute();
        }
        // schon laufende Apps übernehmen (z. B. YouTube aus einer früheren Sitzung)
        self.adopt();
        let run = self.running_now();
        let counts: Vec<usize> = [Spot::YouTube, Spot::Brave, Spot::Arcade].iter().map(|sp| self.app_windows(*sp).len()).collect();
        if run != self.running || counts != self.win_counts {
            self.running = run;
            self.win_counts = counts;
            if self.view == View::Home && !self.hidden { self.sync_home(); }
        }
        self.ensure_layout();
        self.intro_guard();
        self.off_check();
        self.rest_check();
        if !self.desks.is_empty() { self.desk_scan(); }
    }

    /// Liegt der Fernseher noch als Hauptbildschirm bei 0,0? Windows setzt die Anordnung z. B. nach
    /// einem HDMI-Neuaufbau des Fernsehers eigenmächtig zurück – dann gingen Apps auf dem Schreibtisch auf.
    /// Die Lage des Fernsehers (für Fenster-Verschieben und Controller-Maus) wird immer aktualisiert;
    /// korrigiert wird nur, solange SofaOS vorne ist – nie mitten in einem Spiel oder Video und nie,
    /// während jemand am Schreibtisch arbeitet.
    pub(crate) fn ensure_layout(&mut self) {
        if !self.tv_active { return; }
        let Some(tv) = self.tv.clone() else { return };
        let rect = |s: &display::Screen| (s.x, s.y, s.w, s.h);
        // Fernseher gerade aus (Standby, anderer Eingang): nichts erzwingen
        let Some(now) = display::screens().into_iter().find(|s| s.is(&tv)) else { return };
        display::set_tv_rect(Some(rect(&now)));
        if self.desk_mode || (now.x == 0 && now.y == 0) { return; }
        if self.hidden { self.layout_dirty = true; return; }
        if self.layout_fix_at.is_some_and(|t| t.elapsed() < Duration::from_secs(30)) { return; }
        self.layout_fix_at = Some(Instant::now());
        crate::log::line(&format!("Anordnung wurde zurückgesetzt (Fernseher bei {},{}) – Fernseher wieder Hauptbildschirm", now.x, now.y));
        self.tv_primary();
    }

    /// Fernseher zum Hauptbildschirm machen und alle Fenster nachziehen
    pub(crate) fn tv_primary(&mut self) {
        let Some(tv) = self.tv.clone() else { return };
        if let Err(e) = display::setup_tv(&tv) {
            crate::log::line(&format!("Fernseher als Hauptbildschirm fehlgeschlagen: {e}"));
            return;
        }
        self.layout_changed_at = Instant::now();
        let (w, h, hz, _) = config::RESOLUTIONS[self.cfg.resolution.clamp(0, 3) as usize];
        display::set_mode(&tv, w, h, hz);
        if let Some(s) = display::screens().iter().find(|s| s.is(&tv)) { display::set_tv_rect(Some((s.x, s.y, s.w, s.h))); }
        self.fit_windows();
    }

    /// Fernseher-Fenster und Tafeln wieder auf ihre Bildschirme setzen (nach einer neuen Anordnung)
    pub(crate) fn fit_windows(&mut self) {
        self.layout_dirty = false;
        let screens = display::screens();
        let place = |w: &slint::Window, s: &display::Screen| {
            let p = w.position();
            if p.x == s.x && p.y == s.y { return; }
            w.set_fullscreen(false);
            w.set_position(slint::PhysicalPosition::new(s.x, s.y));
            w.set_fullscreen(true);
        };
        if let Some(s) = self.tv.as_ref().and_then(|tv| screens.iter().find(|s| s.is(tv))) {
            place(self.ui.window(), s);
        }
        if self.desk_mode { return; } // Tafeln sind im Schreibtisch-Modus weg
        for (d, on) in self.desks.iter().zip(&self.desk_on) {
            if let Some(s) = screens.iter().find(|s| s.same(on)) { place(d.window(), s); }
        }
    }

    // ---------------- Eingabe ----------------

    pub fn on_pad(&mut self, ev: Ev) {
        match ev {
            Ev::Press(b, src, rep) => {
                self.last_pad = Instant::now();
                // Controller in der Hand → zurück vom Schreibtisch auf das Sofa
                self.couch();
                self.set_pad_mode(true);
                // Ruhebild: die erste Taste beendet es nur
                if self.rest_touch() { return; }
                if src != Src::Stick && matches!(b, Btn::Up | Btn::Down | Btn::Left | Btn::Right) { self.held.insert(b); }
                self.press(b, src, rep);
            }
            Ev::Release(b, src) => { self.last_pad = Instant::now(); self.held.remove(&b); self.release(b, src); }
            Ev::Stick(a) => { if !self.rest_touch() { self.stick(a) } }
            Ev::StickCenter => {}
            Ev::Connected(name) => {
                self.pad_connected = name.is_some();
                if let Some(n) = name { self.ps = n.starts_with("Dual"); }
                self.sync_face();
                self.sync_hints();
                if name.is_none() { self.battery = None; self.held.clear(); }
                self.sync_status();
                if !self.hidden {
                    match name {
                        Some(n) => { self.toast(&format!("{n} verbunden")); if !self.intro_busy() { sound::play(Sfx::On); } }
                        None => { self.toast("Controller getrennt"); if !self.intro_busy() { sound::play(Sfx::Off); } }
                    }
                }
            }
            Ev::Battery(b) => { self.battery = b; self.sync_status(); }
            Ev::Summon => { self.last_pad = Instant::now(); self.last_input = Instant::now(); self.summon(); }
        }
    }

    /// Echte Tastatur: Pfeile, Enter (A), Esc (B), ⌫ (X), Leertaste (Y), Bild↑/↓ (LB/RB),
    /// Tab (Ansicht wechseln), F10 (Energie). In der Suche wird alles andere direkt getippt.
    pub fn key(&mut self, text: &str, pressed: bool, repeat: bool) {
        use slint::platform::Key;
        let is = |k: Key| text.chars().eq(std::iter::once(char::from(k)));
        let b = if is(Key::UpArrow) { Some(Btn::Up) } else if is(Key::DownArrow) { Some(Btn::Down) }
            else if is(Key::LeftArrow) { Some(Btn::Left) } else if is(Key::RightArrow) { Some(Btn::Right) }
            else if is(Key::Return) { Some(Btn::A) } else if is(Key::Escape) { Some(Btn::B) }
            else if is(Key::Backspace) { Some(Btn::X) } else if is(Key::Space) { Some(Btn::Y) }
            else if is(Key::PageUp) { Some(Btn::LB) } else if is(Key::PageDown) { Some(Btn::RB) }
            else if is(Key::Tab) { Some(Btn::LS) } else if is(Key::F10) { Some(Btn::Start) }
            else if is(Key::Home) { Some(Btn::Home) } else { None };
        // Steam übersetzt PlayStation-Controller im Desktop-Modus teils in Pfeiltasten: diese doppelten
        // Tastatur-Ereignisse kurz nach einer echten Controller-Eingabe ignorieren.
        if b.is_some() && self.last_pad.elapsed() < Duration::from_millis(250) { return; }
        // Ruhebild: die erste Taste beendet es nur
        if pressed && self.rest_touch() { return; }
        if let Some(b) = b {
            let dir = matches!(b, Btn::Up | Btn::Down | Btn::Left | Btn::Right);
            if pressed {
                self.set_pad_mode(false);
                if dir { self.held.insert(b); }
                self.press(b, Src::Keyboard, repeat);
            } else {
                if dir { self.held.remove(&b); }
                self.release(b, Src::Keyboard);
            }
            return;
        }
        let printable = !text.is_empty() && text.chars().all(|c| !c.is_control() && !('\u{E000}'..='\u{F8FF}').contains(&c));
        if pressed && printable && self.view == View::Search && !self.hidden {
            self.set_pad_mode(false);
            self.type_text(text);
            sound::play(Sfx::Key);
        }
    }

    pub fn set_pad_mode(&mut self, on: bool) {
        if self.pad_mode != on {
            self.pad_mode = on;
            self.ui.set_pad_mode(on);
            self.sync_face();
            self.sync_hints();
        }
    }

    pub fn press(&mut self, b: Btn, src: Src, rep: bool) {
        // Startanimation läuft: jede Taste blendet sie nur aus
        if self.intro_busy() { if !rep { self.intro_skip(); } return; }
        if self.hidden { return; }
        // ein Morph läuft auf einen Wechsel zu: nichts dazwischen
        if self.frozen() { return; }
        // gehalten wiederholen nur die Richtungen und L2/R2 (Lautstärke)
        if rep && !matches!(b, Btn::Up | Btn::Down | Btn::Left | Btn::Right | Btn::LT | Btn::RT) { return; }
        let before = self.nav_state();
        self.sfx_done = false;
        self.handle(b, src, rep);
        if !self.sfx_done { self.auto_sfx(b, rep, before); }
        self.morph_follow();
    }

    /// Bedienungston, den eine Aktion selbst wählt (dann entfällt der automatische)
    pub fn sfx(&mut self, s: Sfx) {
        self.sfx_done = true;
        sound::play(s);
    }

    /// Fingerabdruck von allem, was ein Tastendruck verändern kann (Ansicht, Fokus, Werte)
    fn nav_state(&self) -> NavState {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        (self.home_index, self.home_in_quick, self.quick_index, self.quick_acts.len(), self.wheel_index).hash(&mut h);
        (self.game_index, self.own_index, self.shelf_own, self.design_index, self.playing).hash(&mut h);
        (self.key_index, self.petal, self.layer, self.shift, self.in_sugg, self.sugg_index, self.caret).hash(&mut h);
        (self.folder_index, self.bm_index, self.bm_in_tabs, self.cat_index, self.row_index, self.set_in_rows).hash(&mut h);
        (self.power_index, self.hold_timer.is_some(), self.switch_index, self.switch.len(), &self.tv_pick).hash(&mut h);
        (self.cfg.home_style, self.cfg.kb_style).hash(&mut h);
        NavState { view: self.view, depth: self.stack.len(), hidden: self.hidden, frozen: self.frozen(), text: self.text.len(), sig: h.finish() }
    }

    /// Bedienungston nach dem, was der Tastendruck bewirkt hat: neue Ansicht (tiefer → Öffnen, höher → Zurück),
    /// App-Start, in eine App wechseln, Tippen/Löschen, Fokus bewegt, Bestätigen – oder nichts ging („tock“)
    fn auto_sfx(&mut self, b: Btn, rep: bool, s0: NavState) {
        let s1 = self.nav_state();
        let dir = matches!(b, Btn::Up | Btn::Down | Btn::Left | Btn::Right | Btn::LB | Btn::RB);
        let s = if s1.view != s0.view {
            match s1.view {
                View::Launch => Sfx::Launch,
                View::Switch => Sfx::Summon,
                _ if s1.depth > s0.depth => Sfx::Open,
                _ => Sfx::Back,
            }
        } else if (s1.hidden && !s0.hidden) || (s1.frozen && !s0.frozen) {
            Sfx::Open // der Bildschirm geht in eine laufende App über
        } else if s1.text > s0.text {
            Sfx::Key
        } else if s1.text < s0.text {
            Sfx::Remove
        } else if s1.sig != s0.sig {
            if dir { Sfx::Move } else if b == Btn::B { Sfx::Back } else { Sfx::Select }
        } else if rep {
            return; // am Ende festgehalten: nicht dauernd „tock“
        } else if dir || b == Btn::Home {
            Sfx::Edge
        } else if b == Btn::A {
            Sfx::Select
        } else {
            return;
        };
        sound::play(s);
    }

    fn handle(&mut self, b: Btn, src: Src, rep: bool) {
        self.from = None;
        if b == Btn::Home {
            // PS-Taste bzw. Pos1: Umschalter schließen; auf dem Start zurück zur zuletzt benutzten App
            // (PS, PS = SofaOS und zurück); sonst zum Start
            if self.view == View::Switch { self.switch_back(); return; }
            if self.view == View::Home && self.stack.is_empty() && self.home_ps() { return; }
            if self.view != View::Home { self.close_into_origin(self.view, true); }
            self.origins.clear();
            self.stack.clear();
            self.home_in_quick = false;
            self.sync_home();
            self.set_view(View::Home);
            return;
        }
        // L2/R2: Lautstärke – überall außer in der Suche (dort Umschalt- bzw. Zahlen-Ebene)
        if matches!(b, Btn::LT | Btn::RT) && self.view != View::Search {
            self.volume_step(if b == Btn::RT { 1 } else { -1 });
            return;
        }
        if rep && matches!(b, Btn::LT | Btn::RT) { return; }
        match self.view {
            View::Home => self.home_press(b, src),
            View::Search => self.search_press(b, src),
            View::Bookmarks => self.bm_press(b),
            View::Settings => self.settings_press(b),
            View::Power => self.power_press(b),
            View::Games => self.games_press(b, rep),
            View::Switch => self.switch_press(b),
            View::Design => self.design_press(b),
            View::Launch => if b == Btn::B { self.launch_timer.stop(); self.back(); },
        }
    }

    pub fn release(&mut self, b: Btn, _src: Src) {
        if self.view == View::Power && b == Btn::A && self.hold_timer.is_some() {
            self.hold_timer = None;
            self.ui.set_holding(false);
            sound::stop(Sfx::Hold);
        }
    }

    fn stick(&mut self, angle: f32) {
        if self.hidden || self.frozen() || self.intro_busy() { return; }
        let was = (self.wheel_index, self.petal);
        match self.view {
            View::Home if self.cfg.home_style == 1 => self.wheel_select(slot_of(angle)),
            View::Search if self.cfg.kb_style == 1 && !self.in_sugg => self.petal_select(slot_of(angle)),
            _ => {}
        }
        if (self.wheel_index, self.petal) != was { sound::play(Sfx::Move); }
        self.morph_follow();
    }

    /// Richtung aus den gehaltenen Pfeilen/Steuerkreuz-Tasten (zwei gleichzeitig = schräg)
    pub fn held_slot(&self) -> Option<usize> {
        let h = &self.held;
        let x = h.contains(&Btn::Right) as i32 - h.contains(&Btn::Left) as i32;
        let y = h.contains(&Btn::Down) as i32 - h.contains(&Btn::Up) as i32;
        if x == 0 && y == 0 { return None; }
        Some(slot_of((x as f32).atan2(-(y as f32)).to_degrees().rem_euclid(360.0)))
    }

    // ---------------- Ansichten ----------------

    pub fn set_view(&mut self, v: View) {
        // Design-Menü auf irgendeinem Weg verlassen (Zurück, PS-Taste, …) ohne zu übernehmen → gespeichertes Design
        if self.view == View::Design && v != View::Design { self.design_leave(); }
        let old = self.view;
        self.view = v;
        // Inhalt der neuen Ansicht ggf. erst nach dem Morph; die alte bleibt kurz stehen und blendet aus
        self.ui.set_enter_delay(std::mem::take(&mut self.next_delay) as i64);
        self.ui.set_veil(false);
        if old != v {
            self.ui.set_prev_view(old as i32);
            let w = self.ui.as_weak();
            self.prev_timer.start(TimerMode::SingleShot, Duration::from_millis(480), move || {
                if let Some(ui) = w.upgrade() { ui.set_prev_view(-1); }
            });
        }
        self.ui.set_view(v as i32);
        self.sync_hints();
    }

    pub fn go(&mut self, v: View) {
        if self.view != v { self.stack.push(self.view); }
        match v {
            View::Search => self.search_enter(),
            View::Bookmarks => self.bm_enter(),
            View::Settings => { self.cat_index = 0; self.row_index = 0; self.set_in_rows = false; self.tv_pick = None; self.refresh_screens(); self.refresh_outputs(); self.sync_settings(); }
            View::Power => { self.power_index = 0; self.sync_power(); }
            View::Games => self.games_enter(),
            View::Design => self.design_enter(),
            _ => {}
        }
        self.set_view(v);
    }

    pub fn back(&mut self) {
        match self.stack.pop() {
            Some(v) => {
                // kam die Ansicht aus einer Kachel, schrumpft sie wieder hinein
                self.close_into_origin(self.view, false);
                if v == View::Home { self.sync_home(); }
                self.set_view(v);
            }
            None => self.go(View::Power), // B auf dem Startbildschirm → Energie-Menü
        }
    }

    pub fn toast(&mut self, msg: &str) {
        // während der Startanimation: danach zeigen
        if self.intro_busy() { self.pending_toast = Some(msg.to_string()); return; }
        self.ui.set_toast(s(msg));
        self.ui.set_toast_shown(true);
        let w = self.ui.as_weak();
        self.toast_timer.start(TimerMode::SingleShot, Duration::from_millis(2600), move || {
            if let Some(ui) = w.upgrade() { ui.set_toast_shown(false); }
        });
    }

    /// Beschriftung der vier Tasten der Raute (oben, rechts, unten, links) für die Rad-Tastatur
    pub fn sync_face(&mut self) {
        let f: [&str; 4] = match (self.pad_mode, self.ps) {
            (true, true) => ["", "", "", ""],
            (true, false) => ["Y", "B", "A", "X"],
            _ => ["", "", "", ""],
        };
        self.ui.set_face(ModelRc::new(VecModel::from(f.iter().map(|s| SharedString::from(*s)).collect::<Vec<_>>())));
        let icons: Vec<i32> = if self.pad_mode && self.ps { vec![23, 21, 20, 22] } else { vec![-1; 4] };
        self.ui.set_face_icons(ModelRc::new(VecModel::from(icons)));
    }

    /// PlayStation-Symbole als Icons (✕ ○ □ △ fehlen in Segoe UI bzw. wären ungleich groß)
    pub fn glyph_icon(&self, b: &str) -> i32 {
        if !(self.pad_mode && self.ps) { return -1; }
        match b { "a" => 20, "b" => 21, "x" => 22, "y" => 23, "abxy" => 24, _ => -1 }
    }

    pub fn glyph(&self, b: &str) -> &'static str {
        if self.pad_mode && self.ps {
            match b { "lb" => "L1", "rb" => "R1", "lt" => "L2", "rt" => "R2",
                "lrb" => "L1 R1", "start" => "≡", "select" => "Create", "ls" => "L3", "dpad" => "✚", "lr" => "↔", "ud" => "↕", "home" => "PS", _ => "" }
        } else if self.pad_mode {
            match b { "a" => "A", "b" => "B", "x" => "X", "y" => "Y", "lb" => "LB", "rb" => "RB", "lt" => "LT", "rt" => "RT",
                "lrb" => "LB RB", "start" => "≡", "select" => "⧉", "ls" => "LS", "dpad" => "✚", "lr" => "↔", "ud" => "↕", "abxy" => "A B X Y", "home" => "Xbox", _ => "" }
        } else {
            match b { "a" => "Enter", "b" => "Esc", "x" => "⌫", "y" => "Leer", "lb" => "Bild↑", "rb" => "Bild↓", "lrb" => "Bild↑↓",
                "start" => "F10", "ls" => "Tab", "dpad" => "Pfeile", "lr" => "←→", "ud" => "↑↓", "type" => "Tippen", "home" => "Pos1", _ => "" }
        }
    }

    pub fn sync_hints(&mut self) {
        let spec: Vec<(&str, &str)> = match self.view {
            View::Home if self.cfg.home_style == 1 => vec![("dpad", "Richtung"), ("a", "Öffnen"), ("ls", "Leiste"), ("start", "Energie")],
            View::Home if self.home_in_quick && matches!(self.quick_acts.get(self.quick_index), Some(QAct::Win(_))) =>
                vec![("a", "Wechseln"), ("y", "Schließen"), ("b", "Zurück")],
            View::Home => vec![("a", "Öffnen"), ("y", "Suchen"), ("ls", "Rad"), ("start", "Energie")],
            View::Search => self.search_hints(),
            View::Bookmarks => vec![("a", "Öffnen"), ("lrb", "Ordner"), ("y", "Adresse"), ("b", "Zurück")],
            View::Settings => self.settings_hints(),
            View::Power if self.power_index == POWER_TIMER => {
                let mut v = vec![("a", "Minuten wählen")];
                if self.cfg.off_at > 0 { v.push(("y", "Timer aus")); }
                v.push(("b", "Zurück"));
                v
            }
            View::Power => vec![("a", if POWER[self.power_index].3 { "Gedrückt halten" } else { "Auswählen" }), ("b", "Abbrechen")],
            View::Games if self.shelf_own => vec![("a", "Spielen"), ("ud", "Steam-Spiele"), ("b", "Zurück")],
            View::Games => vec![("a", "Spielen"), ("lrb", "Blättern"), ("ud", "Eigene Spiele"), ("b", "Zurück")],
            View::Switch => self.switch_hints(),
            View::Design => vec![("lr", "Design"), ("a", "Übernehmen"), ("y", "Start ansehen"), ("b", "Zurück")],
            View::Launch => vec![],
        };
        let hints: Vec<Hint> = spec.into_iter()
            .filter_map(|(k, l)| {
                let (g, i) = (self.glyph(k), self.glyph_icon(k));
                (!g.is_empty() || i >= 0).then(|| Hint { glyph: s(g), label: s(l), icon: i })
            })
            .collect();
        self.ui.set_hints(model(hints));
    }

    pub fn sync_status(&mut self) {
        let t = match (self.pad_connected, self.battery) {
            (false, _) => "",
            (true, None) => "",
            (true, Some(255)) => "Kabel",
            (true, Some(3)) => "voll",
            (true, Some(2)) => "mittel",
            (true, Some(1)) => "schwach",
            (true, Some(_)) => "leer",
        };
        self.ui.set_battery(s(t));
    }

    // ---------------- Startbildschirm ----------------

    fn spot_of(id: HomeId) -> Option<Spot> {
        match id {
            HomeId::Library => Some(Spot::Game),
            HomeId::Arcade => Some(Spot::Arcade),
            HomeId::Steam => Some(Spot::Steam),
            HomeId::YouTube => Some(Spot::YouTube),
            HomeId::Web => Some(Spot::Brave),
            HomeId::Music => Some(Spot::Spotify),
            _ => None,
        }
    }

    pub(crate) fn home_item(&self, id: HomeId) -> HomeItem {
        let run = |s: Spot| self.running.contains(&s);
        let bg = tint(Spot::Sofa);
        let mut it = match id {
            HomeId::Library => {
                let sub = self.games.first().map(|g| format!("{} · {}", g.name, data::ago(g.last))).unwrap_or_else(|| "Bibliothek".into());
                item("Spiele", &sub, 26, bg, run(Spot::Game))
            }
            HomeId::Arcade => item("Eigene Spiele", &self.own_sub(), 29, tint(Spot::Arcade), run(Spot::Arcade)),
            HomeId::Steam => item("Steam", "Big Picture", 27, bg, run(Spot::Steam)),
            // Läuft gerade (media.rs): YouTube bzw. Brave zeigen den Titel des Videos, Musik Titel, Interpret und Cover
            HomeId::YouTube => {
                let video = self.track(Source::Browser).filter(|_| run(Spot::YouTube)).map(|t| t.title.as_str());
                item("YouTube", video.unwrap_or("Fernsehansicht"), 1, tint(Spot::YouTube), run(Spot::YouTube))
            }
            HomeId::Web => {
                let page = self.track(Source::Browser).filter(|_| run(Spot::Brave) && !run(Spot::YouTube)).map(|t| t.title.as_str());
                item("Web", page.unwrap_or("Brave"), 2, tint(Spot::Brave), run(Spot::Brave))
            }
            HomeId::Music => match self.track(Source::Spotify) {
                Some(t) => {
                    let sub = if t.artist.is_empty() { "Spotify".to_string() } else { format!("{} · Spotify", t.artist) };
                    let mut it = item(&t.title, &sub, 3, tint(Spot::Spotify), run(Spot::Spotify));
                    if let Some(img) = t.image() { it.cover = img; it.has_cover = true; }
                    it
                }
                None => item("Musik", "Spotify", 3, tint(Spot::Spotify), run(Spot::Spotify)),
            },
            HomeId::Design => item("Design", &self.look_name(self.cfg.look.max(0) as usize), 30, bg, false),
            HomeId::Settings => item("Einstellungen", "", 4, bg, false),
            HomeId::Power => item("Energie", "", 5, bg, false),
            HomeId::Bookmarks => item("Lesezeichen", "Brave", 6, bg, false),
        };
        // mehrere Fenster offen: Kachel als kleiner Stapel, die Fenster stehen darunter als Schnellaktionen
        if let Some(sp) = Self::spot_of(id).filter(|sp| multi(*sp)) {
            let n = self.app_windows(sp).len();
            it.count = n as i32;
            if n >= 2 { it.sub = s(&format!("{n} Fenster offen")); }
        }
        it
    }

    /// Schnellaktionen unter der fokussierten Kachel: zuerst die offenen Fenster der App
    /// (✕ wechselt hin, △ schließt), dann die festen Aktionen
    fn quick_of(&self, id: HomeId) -> Vec<(Quick, QAct)> {
        let q = |l: &str, icon: i32, lead: i32| Quick { label: s(l), icon, lead };
        let mut v: Vec<(Quick, QAct)> = vec![];
        if let Some(sp) = Self::spot_of(id).filter(|sp| multi(*sp)) {
            let wins = self.app_windows(sp);
            let n = wins.len();
            let icon = match sp { Spot::YouTube => 1, Spot::Brave => 2, _ => 29 };
            let fallback = match sp { Spot::YouTube => "YouTube", Spot::Brave => "Brave", _ => self.arcade_name.as_str() };
            // höchstens vier Fenster (die zuletzt benutzten) – alle stehen im Umschalter
            for (k, h) in wins.into_iter().take(4).enumerate() {
                let t = Target { spot: sp, win: h };
                v.push((q(&self.win_label(t, fallback, k + 1, n), -1, icon), QAct::Win(t)));
            }
        }
        let fixed: Vec<Quick> = match id {
            HomeId::Library => self.games.iter().take(3).map(|g| q(&g.name, -1, -1)).collect(),
            // läuft ein Video: ⏯ daneben
            HomeId::YouTube => match self.track(Source::Browser).filter(|_| self.running.contains(&Spot::YouTube)) {
                Some(t) => vec![q("Suchen", -1, -1), q("", if t.playing { 9 } else { 8 }, -1)],
                None => vec![q("Suchen", -1, -1)],
            },
            HomeId::Web => vec![q("Lesezeichen", -1, -1), q("Adresse", -1, -1)],
            HomeId::Music => vec![q("", 11, -1), q("", if self.music_playing() { 9 } else { 8 }, -1), q("", 10, -1)],
            _ => vec![],
        };
        v.extend(fixed.into_iter().enumerate().map(|(i, x)| (x, QAct::Act(i))));
        v
    }

    /// Schnellaktionen der fokussierten Kachel neu setzen (Auswahl bleibt im gültigen Bereich)
    pub(crate) fn sync_quick(&mut self) {
        let list = self.quick_of(RAIL[self.home_index]);
        if list.is_empty() { self.home_in_quick = false; }
        self.quick_index = self.quick_index.min(list.len().saturating_sub(1));
        self.quick_acts = list.iter().map(|x| x.1).collect();
        self.ui.set_quick(model(list.into_iter().map(|x| x.0).collect()));
        self.ui.set_quick_index(self.quick_index as i32);
        self.ui.set_home_in_quick(self.home_in_quick);
        if self.view == View::Home { self.sync_hints(); }
    }

    pub fn sync_home(&mut self) {
        self.ui.set_home_style(self.cfg.home_style);
        self.ui.set_home_items(model(RAIL.iter().map(|id| self.home_item(*id)).collect()));
        self.ui.set_wheel_items(model(WHEEL.iter().map(|id| self.home_item(*id)).collect()));
        self.ui.set_home_index(self.home_index as i32);
        self.ui.set_wheel_index(self.wheel_index as i32);
        self.ui.set_wheel_needle(self.wheel_needle);
        self.sync_quick();
    }

    fn wheel_select(&mut self, k: usize) {
        if k == self.wheel_index { return; }
        self.wheel_index = k;
        self.wheel_needle = turn(self.wheel_needle, k as f32 * 45.0);
        self.ui.set_wheel_index(k as i32);
        self.ui.set_wheel_needle(self.wheel_needle);
    }

    pub fn toggle_home_style(&mut self) {
        self.cfg.home_style = 1 - self.cfg.home_style;
        // gleiche Auswahl in beiden Ansichten behalten
        if self.cfg.home_style == 1 {
            let id = RAIL[self.home_index];
            let k = WHEEL.iter().position(|w| *w == id).unwrap_or(0);
            self.wheel_index = k;
            self.wheel_needle = k as f32 * 45.0;
        } else {
            let id = WHEEL[self.wheel_index];
            self.home_index = RAIL.iter().position(|r| *r == id).unwrap_or(0);
        }
        self.home_in_quick = false;
        config::save(&self.cfg);
        self.sync_home();
        self.sync_hints();
    }

    fn set_in_quick(&mut self, on: bool) {
        self.home_in_quick = on;
        self.ui.set_home_in_quick(on);
        self.sync_hints();
    }

    fn home_press(&mut self, b: Btn, src: Src) {
        if self.cfg.home_style == 1 {
            match b {
                Btn::Up | Btn::Down | Btn::Left | Btn::Right => {
                    if src == Src::Stick { return; } // Stick wählt direkt über den Winkel
                    if let Some(k) = self.held_slot() { self.wheel_select(k); }
                }
                Btn::LB | Btn::RB => self.wheel_select((self.wheel_index + if b == Btn::RB { 1 } else { 7 }) % 8),
                Btn::A => self.open(WHEEL[self.wheel_index]),
                Btn::Y => self.open_search(Ctx::YouTube),
                Btn::LS => self.toggle_home_style(),
                Btn::Start | Btn::B => self.go(View::Power),
                _ => {}
            }
            return;
        }
        let n_quick = self.quick_acts.len();
        match b {
            Btn::Left | Btn::Right => {
                let d: i32 = if b == Btn::Right { 1 } else { -1 };
                if self.home_in_quick {
                    let n = (self.quick_index as i32 + d).clamp(0, n_quick as i32 - 1);
                    self.quick_index = n as usize;
                    self.ui.set_quick_index(n);
                    self.sync_hints();
                } else {
                    let n = (self.home_index as i32 + d).clamp(0, RAIL.len() as i32 - 1) as usize;
                    if n != self.home_index {
                        self.home_index = n;
                        self.quick_index = 0;
                        self.ui.set_home_index(n as i32);
                        self.sync_quick();
                    }
                }
            }
            Btn::Down if !self.home_in_quick && n_quick > 0 => self.set_in_quick(true),
            Btn::Up if self.home_in_quick => self.set_in_quick(false),
            Btn::A => {
                if self.home_in_quick { self.quick_action(self.quick_index) } else { self.open(RAIL[self.home_index]) }
            }
            Btn::B if self.home_in_quick => self.set_in_quick(false),
            // △ auf einem Fenster: dieses Fenster schließen
            Btn::Y if self.home_in_quick => {
                if let Some(QAct::Win(t)) = self.quick_acts.get(self.quick_index).copied() {
                    self.close_target(t);
                    self.sync_home();
                }
            }
            Btn::Y => self.open_search(Ctx::YouTube),
            Btn::LS => self.toggle_home_style(),
            Btn::Start | Btn::B => self.go(View::Power),
            _ => {}
        }
    }

    /// Kachel bzw. Rad-Punkt öffnen: Ordner und Menüs gehen aus der Kachel auf (Morph), Apps starten aus ihr heraus
    fn open(&mut self, id: HomeId) {
        let o = self.home_origin(id);
        self.from = Some(o.rect);
        match id {
            HomeId::Library => { self.shelf_own = false; self.go_from(View::Games, Some(o)) }
            HomeId::Arcade => { self.shelf_own = true; self.go_from(View::Games, Some(o)) }
            HomeId::Steam => self.open_app(Spot::Steam),
            HomeId::YouTube => self.open_app(Spot::YouTube),
            HomeId::Web => self.open_app(Spot::Brave),
            HomeId::Music => self.open_app(Spot::Spotify),
            HomeId::Design => self.go_from(View::Design, Some(o)),
            HomeId::Settings => self.go_from(View::Settings, Some(o)),
            HomeId::Power => self.go_from(View::Power, Some(o)),
            HomeId::Bookmarks => self.go_from(View::Bookmarks, Some(o)),
        }
    }

    fn quick_action(&mut self, i: usize) {
        let id = RAIL[self.home_index];
        // Schnellaktionen starten aus der Kachel darüber
        let o = self.home_origin(id);
        self.from = Some(o.rect);
        let k = match self.quick_acts.get(i).copied() {
            Some(QAct::Win(t)) => { self.switch_to(t); return; }
            Some(QAct::Act(k)) => k,
            None => return,
        };
        match id {
            HomeId::Library => if let Some(g) = self.games.get(k) { let (name, gid) = (g.name.clone(), g.id); self.play(gid, &name) },
            HomeId::YouTube if k == 1 => self.media(Cmd::Toggle(Source::Browser)),
            HomeId::YouTube => self.open_search(Ctx::YouTube),
            HomeId::Web => if k == 0 { self.go_from(View::Bookmarks, Some(Origin { icon: 6, ..o })) } else { self.open_search(Ctx::Web) },
            // gezielt an Spotify (media.rs); ohne Mediensitzung über die Medientasten
            HomeId::Music => match k {
                0 => self.media(Cmd::Prev(Source::Spotify)),
                1 => self.media(Cmd::Toggle(Source::Spotify)),
                _ => self.media(Cmd::Next(Source::Spotify)),
            },
            _ => {}
        }
    }

    // ---------------- App-Start-Übergang ----------------

    /// Start-Übergang: die gewählte Kachel (self.from) fliegt in die Mitte und wird zur Karte.
    /// `cover`: Spiele zeigen ihr Cover statt des Icons.
    pub(crate) fn show_launch(&mut self, icon: i32, title: &str, sub: &str) {
        self.show_launch_with(icon, title, sub, None);
    }

    pub(crate) fn show_launch_with(&mut self, icon: i32, title: &str, sub: &str, cover: Option<slint::Image>) {
        // vor jedem Start: Fernseher muss Hauptbildschirm sein, sonst gehen Apps auf dem Schreibtisch auf
        self.couch();
        self.ensure_layout();
        let from = self.from.take();
        self.launch_from = from;
        self.ui.set_launch_from(from.unwrap_or(motion::NOWHERE).place());
        self.ui.set_launch_tint(motion::icon_tint(icon));
        self.ui.set_launch_has_cover(cover.is_some());
        self.ui.set_launch_cover(cover.unwrap_or_default());
        self.ui.set_launch_icon(icon);
        self.ui.set_launch_title(s(title));
        self.ui.set_launch_sub(s(sub));
        self.go(View::Launch);
    }

    // ---------------- Lesezeichen ----------------

    fn bm_enter(&mut self) {
        self.folders = data::brave_bookmarks();
        if self.folders.is_empty() {
            self.folders.push(Folder { name: "Favoriten".into(), items: vec![] });
            self.toast("Keine Brave-Lesezeichen gefunden");
        }
        self.folder_index = self.folder_index.min(self.folders.len() - 1);
        self.bm_index = 0;
        self.bm_in_tabs = self.folders[self.folder_index].items.is_empty();
        self.ui.set_folders(model(self.folders.iter().map(|f| s(&f.name)).collect()));
        self.sync_bm();
    }

    fn sync_bm(&mut self) {
        let f = &self.folders[self.folder_index];
        self.ui.set_bookmarks(model(f.items.iter().map(|(t, _)| Bookmark { name: s(t), mono: s(&data::mono(t)) }).collect()));
        self.ui.set_folder_index(self.folder_index as i32);
        self.ui.set_bm_index(self.bm_index as i32);
        self.ui.set_bm_in_tabs(self.bm_in_tabs);
    }

    fn bm_press(&mut self, b: Btn) {
        let n = self.folders[self.folder_index].items.len();
        let cols = 4usize;
        match b {
            Btn::LB | Btn::RB => {
                let d = if b == Btn::RB { 1 } else { self.folders.len() - 1 };
                self.folder_index = (self.folder_index + d) % self.folders.len();
                self.bm_index = 0;
                if self.folders[self.folder_index].items.is_empty() { self.bm_in_tabs = true; }
            }
            Btn::Left | Btn::Right if self.bm_in_tabs => {
                let d: i32 = if b == Btn::Right { 1 } else { -1 };
                self.folder_index = (self.folder_index as i32 + d).clamp(0, self.folders.len() as i32 - 1) as usize;
                self.bm_index = 0;
            }
            Btn::Down if self.bm_in_tabs && n > 0 => self.bm_in_tabs = false,
            Btn::Left if self.bm_index % cols > 0 => self.bm_index -= 1,
            Btn::Right if self.bm_index % cols < cols - 1 && self.bm_index + 1 < n => self.bm_index += 1,
            Btn::Up if !self.bm_in_tabs => { if self.bm_index >= cols { self.bm_index -= cols } else { self.bm_in_tabs = true } }
            Btn::Down if !self.bm_in_tabs && self.bm_index + cols < n.div_ceil(cols) * cols => self.bm_index = (self.bm_index + cols).min(n - 1),
            Btn::A if !self.bm_in_tabs => {
                if let Some((t, u)) = self.folders[self.folder_index].items.get(self.bm_index).cloned() {
                    self.from = Some(motion::bookmark(self.bm_index, self.bm_index));
                    self.open_url(&u, &t);
                }
                return;
            }
            Btn::A => { if n > 0 { self.bm_in_tabs = false } }
            Btn::Y => { self.open_search(Ctx::Web); return; }
            Btn::B if !self.bm_in_tabs => self.bm_in_tabs = true,
            Btn::B | Btn::Select => { self.back(); return; }
            Btn::Start => { self.go(View::Power); return; }
            _ => return,
        }
        self.sync_bm();
    }

    // ---------------- Energie ----------------

    pub fn sync_power(&mut self) {
        self.ui.set_power_index(self.power_index as i32);
        self.ui.set_hold_item(POWER[self.power_index].3);
        self.ui.set_holding(false);
        self.sync_off();
        self.sync_hints();
    }

    fn power_press(&mut self, b: Btn) {
        match b {
            Btn::Left | Btn::Right => {
                let d: i32 = if b == Btn::Right { 1 } else { -1 };
                self.power_index = (self.power_index as i32 + d).clamp(0, POWER.len() as i32 - 1) as usize;
                self.hold_timer = None;
                self.sync_power();
            }
            // Ausschalt-Timer: ✕ nächste Stufe, △ aus
            Btn::A if self.power_index == POWER_TIMER => { self.sfx(Sfx::Select); self.off_cycle(); self.sync_power(); }
            Btn::Y if self.power_index == POWER_TIMER && self.cfg.off_at > 0 => {
                self.sfx(Sfx::Off);
                self.off_set(0);
                self.toast("Ausschalt-Timer aus");
                self.sync_power();
            }
            Btn::A if POWER[self.power_index].3 => {
                self.ui.set_holding(true);
                let t = Timer::default();
                let i = self.power_index;
                t.start(TimerMode::SingleShot, Duration::from_millis(1200), move || { with(|a| a.power_do(i)); });
                self.hold_timer = Some(t);
                // steigt, solange gehalten wird; oben (nach 1,2 s) bestätigt der Klang selbst
                self.sfx(Sfx::Hold);
            }
            Btn::A => { self.sfx(Sfx::Select); self.power_do(self.power_index) }
            Btn::B | Btn::Start | Btn::Select => self.back(),
            _ => {}
        }
    }

    fn power_do(&mut self, i: usize) {
        self.hold_timer = None;
        self.ui.set_holding(false);
        if self.cfg.vibration && POWER[i].3 { gamepad::rumble(180); }
        // fensterlose Sichtprüfung: PC nie wirklich sperren oder ausschalten
        if launch::DRY_RUN.load(std::sync::atomic::Ordering::Relaxed) && i > 0 { self.back(); return; }
        match i {
            0 => slint::quit_event_loop().unwrap_or(()),
            1 => { self.back(); system::lock() }
            2 => { self.back(); system::sleep() }
            3 | 4 => {
                // ein angemeldeter Ausschalt-Timer würde das Herunterfahren bzw. den Neustart blockieren
                if self.cfg.off_at > 0 {
                    self.cfg.off_at = 0;
                    config::save(&self.cfg);
                    system::abort_shutdown();
                }
                crate::restore_displays();
                system::shutdown(i == 3);
                let _ = slint::quit_event_loop();
            }
            _ => {}
        }
    }
}
