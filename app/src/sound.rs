//! Bedienungstöne abspielen. Die Klänge selbst berechnet synth.rs – je Design ein eigener Satz (`Look.sound`).
//! Ein eigener Thread mischt und gibt über WASAPI aus (gemeinsamer Modus, Standard-Wiedergabegerät, ~20 ms
//! Verzögerung). Der Audio-Stream ist nur offen, solange etwas klingt und kurz danach – im Leerlauf und während
//! eines Spiels kostet das nichts. Wechselt das Standardgerät (z. B. Fernseher an/aus), wird neu geöffnet.
//! Fensterlose Vorschau (DRY_RUN): stumm. Nichts hier darf eine Panic auslösen (Panic-Hook in main.rs).

use crate::synth::{self, Pcm, RATE};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{mpsc, Arc, OnceLock};
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Threading::{CreateEventW, GetCurrentThread, SetThreadPriority, WaitForSingleObject, THREAD_PRIORITY_HIGHEST};

/// Was gerade passiert ist – jedes Design klingt dabei anders (synth.rs)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sfx {
    /// Fokus einen Schritt weiter (auch Werte ändern)
    Move,
    /// Ende erreicht, da geht es nicht weiter
    Edge,
    /// Bestätigen ohne Ansichtswechsel
    Select,
    /// Ordner/Menü öffnet sich, in eine laufende App wechseln
    Open,
    /// zurück, Ansicht schließt
    Back,
    /// App oder Spiel startet
    Launch,
    /// SofaOS kommt nach vorn (PS-Taste, Start), Umschalter
    Summon,
    On,
    Off,
    /// Taste der Bildschirmtastatur
    Key,
    /// Zeichen löschen, Fenster/App schließen
    Remove,
    /// geht nicht (Start fehlgeschlagen)
    Error,
    /// gedrückt halten (Beenden, Neustart): steigt 1,2 s lang, wird beim Loslassen ausgeblendet
    Hold,
    /// SofaOS startet: begleitet die Startanimation des Designs (3–4,2 s, Abschnitte wie in ui/intro.slint)
    Boot,
}

/// Reihenfolge der Klänge im Klangsatz (synth::bank)
pub const ALL: [Sfx; 14] = [Sfx::Move, Sfx::Edge, Sfx::Select, Sfx::Open, Sfx::Back, Sfx::Launch, Sfx::Summon,
    Sfx::On, Sfx::Off, Sfx::Key, Sfx::Remove, Sfx::Error, Sfx::Hold, Sfx::Boot];

/// Lautstärke der Bedienungstöne: 0 aus, 1 leise, 2 mittel, 3 laut (Einstellungen → Ton)
static LEVEL: AtomicI32 = AtomicI32::new(2);
/// Klangsatz des angezeigten Designs
static BANK: AtomicI32 = AtomicI32::new(0);

const GAIN: [f32; 4] = [0.0, 0.5, 1.0, 1.7];
/// so lange bleibt der Stream nach dem letzten Ton offen
const IDLE: Duration = Duration::from_secs(20);
/// höchstens so viele Töne gleichzeitig
const VOICES: usize = 12;

enum Cmd { Play(Sfx), Stop(Sfx), Warm }

fn tx() -> Option<&'static mpsc::Sender<Cmd>> {
    static TX: OnceLock<Option<mpsc::Sender<Cmd>>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("klang".into()).spawn(move || run(rx)).ok().map(|_| tx)
    }).as_ref()
}

fn active() -> bool { LEVEL.load(Ordering::Relaxed) > 0 && !crate::launch::dry() }

fn send(c: Cmd) {
    if active() && let Some(t) = tx() { let _ = t.send(c); }
}

pub fn play(s: Sfx) { send(Cmd::Play(s)); }

/// laufenden Ton ausblenden (Halten losgelassen)
pub fn stop(s: Sfx) { send(Cmd::Stop(s)); }

/// Klangsatz schon berechnen (Start, Design-Wechsel), damit der erste Ton nicht wartet
pub fn warm() { send(Cmd::Warm); }

pub fn set_level(l: i32) { LEVEL.store(l.clamp(0, 3), Ordering::Relaxed); }

/// Klangsatz wechseln (Design angezeigt); berechnet wird im Klang-Thread
pub fn set_bank(b: i32) {
    if BANK.swap(b, Ordering::Relaxed) != b { warm(); }
}

// ---------------------------------------------------------------------------------------------------------

struct Voice { pcm: Arc<Pcm>, pos: usize, sfx: Sfx, fade: f32, step: f32 }

impl Voice {
    /// in `sec` Sekunden ausblenden (ein schon schnelleres Ausblenden bleibt)
    fn release(&mut self, sec: f32) {
        let st = 1.0 / (sec * RATE as f32).max(1.0);
        if st > self.step { self.step = st; }
    }
}

type Bank = Vec<Vec<Arc<Pcm>>>;

fn ensure(bank: &mut Option<(i32, Bank)>) {
    let want = BANK.load(Ordering::Relaxed);
    if bank.as_ref().is_some_and(|(k, _)| *k == want) { return; }
    *bank = None; // alten Satz zuerst freigeben
    let t = Instant::now();
    let b = synth::bank(want).into_iter().map(|list| list.into_iter().map(Arc::new).collect()).collect();
    crate::log::line(&format!("Klangsatz {want} berechnet ({} ms)", t.elapsed().as_millis()));
    *bank = Some((want, b));
}

fn run(rx: mpsc::Receiver<Cmd>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
    let mut bank: Option<(i32, Bank)> = None;
    let mut turn = [0usize; ALL.len()];
    let mut voices: Vec<Voice> = vec![];
    let mut out: Option<Out> = None;
    let mut last = Instant::now();
    let mut failed_at: Option<Instant> = None;
    let mut logged = false;
    loop {
        // nichts offen und nichts zu tun: schlafen bis zum nächsten Befehl
        let first = if out.is_none() && voices.is_empty() {
            match rx.recv() { Ok(c) => Some(c), Err(_) => return }
        } else { None };
        for c in first.into_iter().chain(rx.try_iter()) {
            match c {
                Cmd::Warm => ensure(&mut bank),
                // Startton (Startanimation übersprungen) klingt weich aus, alles andere schnell
                Cmd::Stop(s) => voices.iter_mut().filter(|v| v.sfx == s).for_each(|v| v.release(if s == Sfx::Boot { 0.6 } else { 0.05 })),
                Cmd::Play(s) => {
                    ensure(&mut bank);
                    let i = s as usize;
                    let Some(list) = bank.as_ref().and_then(|(_, b)| b.get(i)).filter(|l| !l.is_empty()) else { continue };
                    let Some(n) = turn.get_mut(i) else { continue };
                    let pcm = list[*n % list.len()].clone();
                    *n = n.wrapping_add(1);
                    // derselbe Ton noch einmal (schnelles Blättern): der alte geht kurz aus
                    voices.iter_mut().filter(|v| v.sfx == s).for_each(|v| v.release(0.008));
                    if voices.len() >= VOICES { voices.remove(0); }
                    voices.push(Voice { pcm, pos: 0, sfx: s, fade: 1.0, step: 0.0 });
                    last = Instant::now();
                }
            }
        }
        if out.is_none() {
            if voices.is_empty() { continue; }
            // Gerät fehlt: nicht ständig neu versuchen, Töne bis dahin verwerfen
            if failed_at.is_some_and(|t| t.elapsed() < Duration::from_secs(3)) { voices.clear(); continue; }
            match Out::open() {
                Ok(o) => { out = Some(o); failed_at = None; logged = false; }
                Err(e) => {
                    if !logged { crate::log::line(&format!("Töne: Wiedergabe nicht möglich ({e})")); logged = true; }
                    failed_at = Some(Instant::now());
                    voices.clear();
                    continue;
                }
            }
        }
        let gain = GAIN[LEVEL.load(Ordering::Relaxed).clamp(0, 3) as usize];
        let close = match out.as_mut() {
            Some(o) => match o.pump(&mut voices, gain) {
                Err(e) => {
                    // z. B. Gerät weg: beim nächsten Durchlauf neu öffnen (dann das neue Standardgerät)
                    crate::log::line(&format!("Töne: Ausgabe unterbrochen ({e})"));
                    true
                }
                Ok(()) => (voices.is_empty() && last.elapsed() > IDLE) || o.moved(),
            },
            None => false,
        };
        if close { out = None; continue; }
        if let Some(o) = &out { o.wait(); }
    }
}

/// Mischen: alle Töne addieren, sanft begrenzen (nie hart übersteuern)
fn mix(buf: &mut [f32], voices: &mut Vec<Voice>, gain: f32) {
    buf.fill(0.0);
    for v in voices.iter_mut() {
        for fr in buf.chunks_exact_mut(2) {
            let Some(s) = v.pcm.get(v.pos) else { break };
            if v.step > 0.0 {
                v.fade -= v.step;
                if v.fade <= 0.0 { v.pos = v.pcm.len(); break; }
            }
            let g = gain * v.fade / 32768.0;
            fr[0] += s[0] as f32 * g;
            fr[1] += s[1] as f32 * g;
            v.pos += 1;
        }
    }
    voices.retain(|v| v.pos < v.pcm.len());
    for x in buf.iter_mut() {
        let a = x.abs();
        if a > 0.8 { *x = x.signum() * (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh()); }
    }
}

/// Ereignis-Handle, wird beim Aufräumen geschlossen
struct Event(HANDLE);
impl Drop for Event {
    fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } }
}

struct Out {
    client: IAudioClient,
    render: IAudioRenderClient,
    event: Event,
    /// Puffergröße und Füllziel (Frames)
    frames: u32,
    target: u32,
    en: IMMDeviceEnumerator,
    id: String,
    checked: Instant,
}

fn device_id(d: &IMMDevice) -> String {
    unsafe {
        match d.GetId() {
            Ok(p) => {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            }
            Err(_) => String::new(),
        }
    }
}

impl Out {
    fn open() -> windows::core::Result<Out> {
        unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let id = device_id(&dev);
            let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
            // Stereo, 32-Bit-Float, 48 kHz – Windows wandelt in das Format des Geräts um
            let fmt = WAVEFORMATEX {
                wFormatTag: 3, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 8,
                nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0,
            };
            let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 400_000, 0, &fmt, None)?;
            let event = Event(CreateEventW(None, false, false, PCWSTR::null())?);
            client.SetEventHandle(event.0)?;
            let frames = client.GetBufferSize()?;
            let mut period = 0i64;
            let _ = client.GetDevicePeriod(Some(&mut period), None);
            // zwei Perioden vorlegen (~20 ms): kurz genug für die Bedienung, sicher genug gegen Aussetzer
            let per = ((period.clamp(30_000, 200_000) as u64 * RATE as u64) / 10_000_000) as u32;
            let target = (per * 2).min(frames).max(1);
            let render: IAudioRenderClient = client.GetService()?;
            client.Start()?;
            Ok(Out { client, render, event, frames, target, en, id, checked: Instant::now() })
        }
    }

    /// Puffer bis zum Füllziel nachfüllen
    fn pump(&mut self, voices: &mut Vec<Voice>, gain: f32) -> windows::core::Result<()> {
        unsafe {
            let pad = self.client.GetCurrentPadding()?;
            let want = self.target.saturating_sub(pad).min(self.frames.saturating_sub(pad));
            if want == 0 { return Ok(()); }
            let p = self.render.GetBuffer(want)?;
            if !p.is_null() {
                let buf = std::slice::from_raw_parts_mut(p as *mut f32, want as usize * 2);
                mix(buf, voices, gain);
            }
            self.render.ReleaseBuffer(want, 0)?;
        }
        Ok(())
    }

    /// bis zur nächsten Periode warten (höchstens 20 ms)
    fn wait(&self) { unsafe { let _ = WaitForSingleObject(self.event.0, 20); } }

    /// Hat Windows ein anderes Standardgerät gewählt? (alle 2 s geprüft)
    fn moved(&mut self) -> bool {
        if self.checked.elapsed() < Duration::from_secs(2) { return false; }
        self.checked = Instant::now();
        unsafe { self.en.GetDefaultAudioEndpoint(eRender, eConsole).map(|d| device_id(&d) != self.id).unwrap_or(true) }
    }
}

impl Drop for Out {
    fn drop(&mut self) { unsafe { let _ = self.client.Stop(); } }
}

// ---------------------------------------------------------------------------------------------------------

/// Nur Debug: Ausgabe still prüfen – Gerät öffnen, eine halbe Sekunde Stille schreiben (nichts hörbar)
#[cfg(debug_assertions)]
pub fn probe() {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    match Out::open() {
        Ok(mut o) => {
            println!("Gerät geöffnet: Puffer {} Frames, Füllziel {} Frames (~{} ms)", o.frames, o.target, o.target * 1000 / RATE);
            let (mut voices, t, mut n) = (vec![], Instant::now(), 0);
            while t.elapsed() < Duration::from_millis(500) {
                if let Err(e) = o.pump(&mut voices, 0.0) { println!("Fehler beim Schreiben: {e}"); return; }
                o.wait();
                n += 1;
            }
            println!("{n} Durchläufe in 0,5 s (erwartet ~50)");
        }
        Err(e) => println!("Öffnen fehlgeschlagen: {e}"),
    }
}

/// Nur Debug: alle Klangsätze als WAV-Dateien schreiben (zum Anhören) und Pegel ausgeben
#[cfg(debug_assertions)]
pub fn export(dir: &std::path::Path) {
    for (kind, name) in [(0, "schlicht"), (1, "aero"), (2, "orient")] {
        let t = Instant::now();
        let bank = synth::bank(kind);
        println!("{name}: berechnet in {} ms", t.elapsed().as_millis());
        let d = dir.join(name);
        let _ = std::fs::create_dir_all(&d);
        let mut bytes = 0;
        for (s, list) in ALL.iter().zip(&bank) {
            for (k, pcm) in list.iter().enumerate() {
                let peak = pcm.iter().flat_map(|f| f.iter()).map(|v| (*v as i32).unsigned_abs()).max().unwrap_or(0);
                // Lautheit wie in synth.rs: lautestes 20-ms-Stück
                let loud = pcm.chunks((RATE / 50) as usize).map(|c| {
                    let s: f64 = c.iter().flat_map(|f| f.iter()).map(|v| (*v as f64 / 32768.0).powi(2)).sum();
                    (s / (c.len().max(1) * 2) as f64).sqrt()
                }).fold(0f64, f64::max);
                let db = |x: f64| 20.0 * x.max(1e-9).log10();
                let (hz, high, attack) = character(pcm);
                println!("  {:<7} {k}: {:.2} s  Spitze {:6.1} dBFS  Lautheit {:6.1} dBFS  Klanghöhe {:5.0} Hz  über 2 kHz {:4.1} %  Anschlag {:4.1} ms",
                    format!("{s:?}"), pcm.len() as f32 / RATE as f32, db(peak as f64 / 32768.0), db(loud), hz, high, attack);
                bytes += pcm.len() * 4;
                let _ = std::fs::write(d.join(format!("{}-{k}.wav", format!("{s:?}").to_lowercase())), wav(pcm));
            }
        }
        println!("  Speicher: {:.1} MB", bytes as f64 / 1_048_576.0);
    }
}

/// Nur Debug: wie hoch und wie direkt ein Ton klingt.
/// Klanghöhe = Effektivfrequenz aus der Energie der Differenz (bei einem Sinus genau seine Frequenz,
/// Obertöne und Rauschen ziehen sie nach oben); Anteil der Energie über 2 kHz (Hochpass 2. Ordnung);
/// Anschlag = Zeit, bis die 1-ms-Lautstärke 90 % ihres Höchstwerts erreicht (unter ~2 ms klingt es „hart“).
#[cfg(debug_assertions)]
fn character(pcm: &Pcm) -> (f64, f64, f64) {
    let x: Vec<f64> = pcm.iter().map(|f| (f[0] as f64 + f[1] as f64) / 65536.0).collect();
    let e: f64 = x.iter().map(|v| v * v).sum();
    if e < 1e-12 { return (0.0, 0.0, 0.0); }
    let ed: f64 = x.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
    let hz = RATE as f64 / std::f64::consts::PI * ((ed / e).sqrt() / 2.0).min(1.0).asin();
    // RBJ-Hochpass 2 kHz, Q 0,707
    let w = std::f64::consts::TAU * 2000.0 / RATE as f64;
    let alpha = w.sin() / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
    let a0 = 1.0 + alpha;
    let (b0, b1, a1, a2) = ((1.0 + w.cos()) / 2.0 / a0, -(1.0 + w.cos()) / a0, -2.0 * w.cos() / a0, (1.0 - alpha) / a0);
    let (mut x1, mut x2, mut y1, mut y2, mut eh) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for &v in &x {
        let y = b0 * v + b1 * x1 + b0 * x2 - a1 * y1 - a2 * y2;
        x2 = x1; x1 = v; y2 = y1; y1 = y;
        eh += y * y;
    }
    let ms: Vec<f64> = x.chunks((RATE / 1000) as usize).map(|c| c.iter().map(|v| v * v).sum::<f64>()).collect();
    let top = ms.iter().cloned().fold(0.0, f64::max);
    let attack = ms.iter().position(|v| *v >= top * 0.81).unwrap_or(0) as f64;
    (hz, eh / e * 100.0, attack)
}

#[cfg(debug_assertions)]
fn wav(pcm: &Pcm) -> Vec<u8> {
    let data = (pcm.len() * 4) as u32;
    let mut v = Vec::with_capacity(44 + data as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&RATE.to_le_bytes());
    v.extend_from_slice(&(RATE * 4).to_le_bytes());
    v.extend_from_slice(&4u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data.to_le_bytes());
    for f in pcm { v.extend_from_slice(&f[0].to_le_bytes()); v.extend_from_slice(&f[1].to_le_bytes()); }
    v
}
