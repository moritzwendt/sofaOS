//! Läuft gerade: was Windows über seine Mediensitzungen weiß (dieselben Daten wie im Lautstärke-Popup) –
//! Spotify, YouTube und andere Seiten in Brave. Titel, Interpret, Cover, spielt/pausiert; dazu Steuerung
//! (⏮ ⏯ ⏭) gezielt an diese App statt über die Medientasten an „irgendwen“.
//! Eigener Thread: fragt selten (sichtbar alle 2,5 s, sonst alle 10 s), Cover nur beim Titelwechsel,
//! verkleinert auf höchstens 256 px. Änderungen gehen per invoke_from_event_loop an App::set_media.

use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};

/// Woher die Musik bzw. das Video kommt
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source { Spotify, Browser }

/// Ein Titel, wie Windows ihn kennt
#[derive(Clone)]
pub struct Track {
    pub source: Source,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// Cover (verkleinert), `None` = keins
    pub cover: Option<SharedPixelBuffer<Rgba8Pixel>>,
}

impl Track {
    /// gleicher Titel (Cover und Status können sich ändern)
    fn same_song(&self, o: &Track) -> bool { self.source == o.source && self.title == o.title && self.artist == o.artist }
}

#[derive(Clone, Copy, Debug)]
pub enum Cmd { Toggle(Source), Next(Source), Prev(Source), Refresh }

static TX: OnceLock<Mutex<Sender<Cmd>>> = OnceLock::new();
/// SofaOS (oder eine Tafel) ist sichtbar: öfter nachsehen
static FAST: AtomicBool = AtomicBool::new(true);

pub fn set_fast(on: bool) { FAST.store(on, Ordering::Relaxed); }

/// Befehl an den Medien-Thread (danach sieht er sofort nach)
pub fn send(c: Cmd) {
    if let Some(tx) = TX.get() && let Ok(tx) = tx.lock() { let _ = tx.send(c); }
}

fn source_of(aumid: &str) -> Option<Source> {
    let a = aumid.to_lowercase();
    if a.contains("spotify") { Some(Source::Spotify) }
    else if a.contains("brave") || a.contains("chrome") || a.contains("msedge") { Some(Source::Browser) }
    else { None }
}

/// Je Quelle die passende Sitzung (eine, die spielt, geht vor)
fn sessions(m: &Manager) -> Vec<(Source, Session, bool)> {
    let mut out: Vec<(Source, Session, bool)> = vec![];
    let Ok(list) = m.GetSessions() else { return out };
    for s in list {
        let Some(src) = s.SourceAppUserModelId().ok().and_then(|a| source_of(&a.to_string_lossy())) else { continue };
        let playing = s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).map(|st| st == Status::Playing).unwrap_or(false);
        match out.iter_mut().find(|x| x.0 == src) {
            Some(x) if playing && !x.2 => *x = (src, s, playing),
            Some(_) => {}
            None => out.push((src, s, playing)),
        }
    }
    out
}

/// Cover lesen und verkleinern (JPG/PNG)
fn cover(s: &Session) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    use windows::Storage::Streams::DataReader;
    let props = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
    let stream = props.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()? as u32;
    if size == 0 || size > 8 * 1024 * 1024 { return None; }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    reader.LoadAsync(size).ok()?.join().ok()?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let k = (256.0 / w.max(h) as f32).min(1.0);
    let small = image::imageops::thumbnail(&img, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1));
    let (w, h) = small.dimensions();
    Some(SharedPixelBuffer::clone_from_slice(small.as_raw(), w, h))
}

fn read(m: &Manager, old: &[Track]) -> Vec<Track> {
    let mut out = vec![];
    for (src, s, playing) in sessions(m) {
        let Ok(props) = s.TryGetMediaPropertiesAsync().and_then(|op| op.join()) else { continue };
        let title = props.Title().map(|t| t.to_string_lossy()).unwrap_or_default().trim().to_string();
        if title.is_empty() { continue; }
        let artist = props.Artist().map(|t| t.to_string_lossy()).unwrap_or_default().trim().to_string();
        let mut t = Track { source: src, title, artist, playing, cover: None };
        // Cover nur neu holen, wenn der Titel wechselt
        match old.iter().find(|o| o.same_song(&t)) {
            Some(o) => t.cover = o.cover.clone(),
            None => t.cover = cover(&s),
        }
        out.push(t);
    }
    out
}

fn changed(a: &[Track], b: &[Track]) -> bool {
    a.len() != b.len() || a.iter().zip(b).any(|(x, y)| !x.same_song(y) || x.playing != y.playing || x.cover.is_some() != y.cover.is_some())
}

fn command(m: &Manager, c: Cmd) {
    let (src, what) = match c { Cmd::Toggle(s) => (s, 0), Cmd::Next(s) => (s, 1), Cmd::Prev(s) => (s, 2), Cmd::Refresh => return };
    let Some((_, s, _)) = sessions(m).into_iter().find(|x| x.0 == src) else { return };
    let op = match what { 0 => s.TryTogglePlayPauseAsync(), 1 => s.TrySkipNextAsync(), _ => s.TrySkipPreviousAsync() };
    if let Ok(op) = op { let _ = op.join(); }
}

/// Medien-Thread starten; `publish` bekommt jede Änderung (im Thread – selbst auf den UI-Thread bringen)
pub fn start(publish: impl Fn(Vec<Track>) + Send + 'static) {
    let (tx, rx) = channel::<Cmd>();
    let _ = TX.set(Mutex::new(tx));
    std::thread::spawn(move || {
        use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        if crate::launch::dry() { return; }
        let Ok(m) = Manager::RequestAsync().and_then(|op| op.join()) else {
            crate::log::line("Läuft gerade: Windows-Mediensitzungen nicht verfügbar");
            return;
        };
        let mut last: Vec<Track> = vec![];
        loop {
            let tracks = read(&m, &last);
            if changed(&tracks, &last) { publish(tracks.clone()); }
            last = tracks;
            let wait = Duration::from_millis(if FAST.load(Ordering::Relaxed) { 2500 } else { 10_000 });
            match rx.recv_timeout(wait) {
                Ok(c) => {
                    command(&m, c);
                    // Spotify & Co. brauchen einen Moment, bis der neue Stand gemeldet wird
                    if !matches!(c, Cmd::Refresh) { std::thread::sleep(Duration::from_millis(350)); }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
}

// ---------------- In SofaOS: Anzeige und Steuerung ----------------

use crate::app::{App, HomeId, View, RAIL, WHEEL};
use crate::switcher::Spot;
use crate::NowPlaying;
use slint::Model;

impl Track {
    pub fn image(&self) -> Option<slint::Image> { self.cover.as_ref().map(|b| slint::Image::from_rgba8(b.clone())) }
}

impl App {
    /// Neuer Stand vom Medien-Thread
    pub fn set_media(&mut self, tracks: Vec<Track>) {
        self.tracks = tracks;
        self.sync_media();
    }

    pub fn track(&self, src: Source) -> Option<&Track> { self.tracks.iter().find(|t| t.source == src) }

    /// Was „Läuft gerade“ zeigt: was spielt (Spotify zuerst), sonst das zuletzt Pausierte
    pub fn now_track(&self) -> Option<&Track> {
        self.tracks.iter().find(|t| t.playing && t.source == Source::Spotify)
            .or_else(|| self.tracks.iter().find(|t| t.playing))
            .or_else(|| self.track(Source::Spotify))
            .or_else(|| self.tracks.first())
    }

    /// Name und Icon der Quelle: Browser-Medien laufen meist in YouTube (eigene Instanz), sonst in Brave
    pub fn source_of(&self, s: Source) -> (&'static str, i32) {
        match s {
            Source::Spotify => ("Spotify", 3),
            Source::Browser if self.running.contains(&Spot::YouTube) => ("YouTube", 1),
            Source::Browser => ("Brave", 2),
        }
    }

    pub fn now_playing(&self) -> NowPlaying {
        let Some(t) = self.now_track() else { return NowPlaying::default() };
        let (name, icon) = self.source_of(t.source);
        let img = t.image();
        NowPlaying {
            shown: true, title: t.title.as_str().into(), artist: t.artist.as_str().into(), source: name.into(), icon,
            has_cover: img.is_some(), cover: img.unwrap_or_default(), playing: t.playing,
        }
    }

    /// Anzeigen auffrischen: Ruhebild, Umschalter, Tafeln und die Kacheln Musik, YouTube und Web
    pub fn sync_media(&mut self) {
        let np = self.now_playing();
        self.ui.set_now(np.clone());
        for d in &self.desks { d.set_now(np.clone()); }
        if self.hidden { return; }
        self.media_tiles();
        if self.view == View::Switch { self.sync_hints(); }
    }

    /// Nur die betroffenen Kacheln neu setzen (der Rest der Leiste bleibt, wie er ist – keine Animation springt)
    fn media_tiles(&mut self) {
        let is_media = |id: &HomeId| matches!(id, HomeId::Music | HomeId::YouTube | HomeId::Web);
        for (model, ids) in [(self.ui.get_home_items(), &RAIL[..]), (self.ui.get_wheel_items(), &WHEEL[..])] {
            for (i, id) in ids.iter().enumerate().filter(|(_, id)| is_media(id)) {
                if i >= model.row_count() { continue; }
                let it = self.home_item(*id);
                if model.row_data(i).as_ref() != Some(&it) { model.set_row_data(i, it); }
            }
        }
        if self.view == View::Home && is_media(&RAIL[self.home_index]) { self.sync_quick(); }
    }

    /// Steuern (Kachel, Umschalter, Tafel): gezielt an die App; ohne Mediensitzung über die Medientasten.
    /// Pause/Weiter wird sofort angezeigt (Windows meldet den neuen Stand erst etwas später).
    pub fn media(&mut self, c: Cmd) {
        let src = match c { Cmd::Toggle(s) | Cmd::Next(s) | Cmd::Prev(s) => s, Cmd::Refresh => { send(c); return; } };
        if self.track(src).is_some() {
            send(c);
        } else if !crate::launch::dry() {
            match c { Cmd::Toggle(_) => crate::system::play_pause(), Cmd::Next(_) => crate::system::next_track(), _ => crate::system::prev_track() }
        }
        if let Cmd::Toggle(_) = c {
            match self.tracks.iter_mut().find(|t| t.source == src) {
                Some(t) => t.playing = !t.playing,
                None => self.playing = !self.playing,
            }
            self.sync_media();
        }
    }

    /// Läuft Musik bei Spotify? (ohne Mediensitzung: was SofaOS zuletzt selbst geschaltet hat)
    pub fn music_playing(&self) -> bool { self.track(Source::Spotify).map(|t| t.playing).unwrap_or(self.playing) }
}

/// Nur Vorschau: erfundene Titel (Spotify mit Cover, YouTube im Browser)
#[cfg(debug_assertions)]
pub fn fake() -> Vec<Track> {
    let (w, h) = (256u32, 256u32);
    let mut px = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            let d = (((x as f32 - 90.0).powi(2) + (y as f32 - 80.0).powi(2)).sqrt() / 260.0).min(1.0);
            px[i] = (240.0 - 150.0 * d) as u8;
            px[i + 1] = (110.0 - 60.0 * d) as u8;
            px[i + 2] = (70.0 + 90.0 * d) as u8;
            px[i + 3] = 255;
        }
    }
    vec![
        Track { source: Source::Spotify, title: "Midnight City".into(), artist: "M83".into(), playing: true,
            cover: Some(SharedPixelBuffer::clone_from_slice(&px, w, h)) },
        Track { source: Source::Browser, title: "Die Geschichte des Fernsehens".into(), artist: "Doku-Kanal".into(), playing: false, cover: None },
    ]
}
