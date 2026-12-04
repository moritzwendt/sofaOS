//! Bedienungstöne, berechnet statt aus Dateien (wie die Hintergründe in backdrop.rs). Jedes Design hat einen
//! eigenen Klangsatz (`Look.sound` in ui/theme.slint); abgespielt werden sie von sound.rs.
//!
//! 0 Schlicht – Filzschlägel auf weichem Holz, kleiner dunkler Raum: ruhig und präzise
//! 1 Frutiger Aero – tiefe Blasen („blubb“), Glas mit weichem Anschlag, luftiger Raum: verspielt, federnd
//! 2 Orient – Oud mit dem Finger gezupft (Hijaz auf D, Mittellage), Rahmentrommel, Klangschale, Ney: fließend
//!
//! Leitlinie (Rückmeldung des Nutzers: die ersten Töne waren „viel zu hoch und viel zu direkt“, Vorbild
//! PlayStation 5 und Steam Big Picture): Grundtöne in der Mittellage (≈ 150–700 Hz), weicher Anschlag
//! (3–15 ms statt 1 ms), Obertöne klingen viel schneller ab als der Grundton, über jedem Klang ein Tiefpass
//! je Design, gedämpfter Raum mit etwas Vorverzögerung → die Töne liegen im Raum statt direkt im Ohr.
//! Mess-Ziel (`SofaOS.exe --klaenge`): Schritte/Tippen Klanghöhe unter ~700 Hz, kaum Energie über 2 kHz.
//!
//! Lautstärken: Fokus-Schritte und Tippen ganz leise, Bestätigen mittel, App-Start am deutlichsten.
//! Nichts hier darf eine Panic auslösen (der Panic-Hook in main.rs stellt die Bildschirme wieder her).

use std::cell::Cell;

use crate::sound::Sfx;

pub const RATE: u32 = 48_000;
const SR: f32 = RATE as f32;
const TAU: f64 = std::f64::consts::TAU;

/// fertiger Klang: Stereo, 16 Bit, 48 kHz
pub type Pcm = Vec<[i16; 2]>;

thread_local! {
    /// Tiefpass über jeden fertigen Klang (Hz, je Design; setzt `bank`)
    static TONE: Cell<f32> = const { Cell::new(2500.0) };
}

/// Klangsatz: je Ton (Reihenfolge wie `sound::ALL`) eine oder mehrere Varianten (werden reihum gespielt)
pub fn bank(kind: i32) -> Vec<Vec<Pcm>> {
    TONE.with(|t| t.set(match kind { 1 => 3000.0, 2 => 2600.0, _ => 2400.0 }));
    crate::sound::ALL.iter().map(|s| match kind {
        1 => aero(*s),
        2 => orient(*s),
        _ => schlicht(*s),
    }).collect()
}

// ---------------------------------------------------------------------------------------------------------
// Bausteine
// ---------------------------------------------------------------------------------------------------------

/// MIDI-Note → Hz
fn hz(m: f32) -> f32 { 440.0 * 2f32.powf((m - 69.0) / 12.0) }

fn n_of(sec: f32) -> usize { (sec.max(0.0) * SR) as usize }

/// Hüllkurve: weicher Anstieg über `a` s, dann exponentielles Abklingen (Zeitkonstante `d` s)
fn env(t: f32, a: f32, d: f32) -> f32 {
    if t < a {
        let x = t / a.max(1e-6);
        x * x * (3.0 - 2.0 * x)
    } else {
        (-(t - a) / d.max(1e-6)).exp()
    }
}

/// Länge, bis ein Ton mit Zeitkonstante `d` um gut 50 dB leiser ist (darunter hört man bei Bedienungstönen nichts)
fn tail(a: f32, d: f32) -> f32 { a + d * 6.0 }

/// Gleitende Tonhöhe: von f0 nach f1 in `glide` s, am Ende sanft auslaufend
fn glide_at(f0: f32, f1: f32, glide: f32, t: f32) -> f32 {
    if glide <= 0.0 || f0 <= 0.0 { return f1; }
    let k = (t / glide).min(1.0);
    let k = 1.0 - (1.0 - k) * (1.0 - k);
    f0 * (f1 / f0).powf(k)
}

/// Ton aus Teiltönen (Verhältnis, Lautstärke, Abklingen relativ zu `d`) mit gleitender Tonhöhe
fn tone(f0: f32, f1: f32, glide: f32, a: f32, d: f32, parts: &[(f32, f32, f32)]) -> Vec<f32> {
    let n = n_of(tail(a, d));
    let mut ph = vec![0f64; parts.len()];
    let mut out = vec![0f32; n];
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / SR;
        let f = glide_at(f0, f1, glide, t);
        let mut s = 0.0;
        for (j, &(r, amp, dr)) in parts.iter().enumerate() {
            let fr = f * r;
            if fr >= SR * 0.45 { continue; }
            ph[j] = (ph[j] + fr as f64 / SR as f64).fract();
            s += (ph[j] * TAU).sin() as f32 * amp * env(t, a, d * dr);
        }
        *o = s;
    }
    out
}

/// warm, fast ohne Obertöne
const SOFT: &[(f32, f32, f32)] = &[(1.0, 1.0, 1.0), (2.0, 0.12, 0.5), (3.0, 0.03, 0.3)];

/// Filzschlägel: die Obertöne klingen viel schneller ab als der Grundton → kurzes weiches „tup“, runder Nachklang
/// (wie ein Tiefpass, der sich nach dem Anschlag schließt)
const MALLET: &[(f32, f32, f32)] = &[(1.0, 1.0, 1.0), (2.0, 0.30, 0.3), (3.0, 0.12, 0.18), (4.0, 0.05, 0.1)];

/// FM-Glocke: Träger `f`, Modulator `f·ratio`; die Modulation klingt schneller ab als der Ton
fn fm(f: f32, ratio: f32, index: f32, index_d: f32, a: f32, d: f32) -> Vec<f32> {
    let n = n_of(tail(a, d));
    (0..n).map(|i| {
        let t = i as f64 / SR as f64;
        let m = (TAU * (f * ratio) as f64 * t).sin() * index as f64 * (-t / index_d.max(1e-6) as f64).exp();
        ((TAU * f as f64 * t + m).sin() as f32) * env(t as f32, a, d)
    }).collect()
}

/// Sinus, dessen Ton in `rise` s von f0 nach f1 gleitet (Blasen, Tropfen)
fn drop(f0: f32, f1: f32, rise: f32, a: f32, d: f32) -> Vec<f32> {
    let n = n_of(tail(a, d));
    let mut ph = 0f64;
    (0..n).map(|i| {
        let t = i as f32 / SR;
        ph = (ph + glide_at(f0, f1, rise, t) as f64 / SR as f64).fract();
        (ph * TAU).sin() as f32 * env(t, a, d)
    }).collect()
}

/// Zufall mit festem Startwert (gleicher Klang bei jedem Start)
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        let mut x = self.0.max(1);
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn noise(sec: f32, seed: u32) -> Vec<f32> {
    let mut r = Rng(seed.wrapping_mul(2_654_435_761).wrapping_add(12_345));
    (0..n_of(sec)).map(|_| r.next()).collect()
}

/// Bandpass (RBJ, 0 dB Spitze), Mittenfrequenz gleitet von f0 nach f1 über die ganze Länge
fn band(x: &[f32], f0: f32, f1: f32, q: f32) -> Vec<f32> {
    let n = x.len().max(1) as f32;
    let (mut x1, mut x2, mut y1, mut y2) = (0f32, 0f32, 0f32, 0f32);
    x.iter().enumerate().map(|(i, &v)| {
        let f = (f0 * (f1 / f0).powf(i as f32 / n)).clamp(20.0, SR * 0.45);
        let w = std::f32::consts::TAU * f / SR;
        let alpha = w.sin() / (2.0 * q.max(0.1));
        let a0 = 1.0 + alpha;
        let (b0, b2, a1, a2) = (alpha / a0, -alpha / a0, -2.0 * w.cos() / a0, (1.0 - alpha) / a0);
        let y = b0 * v + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1; x1 = v; y2 = y1; y1 = y;
        y
    }).collect()
}

/// Tiefpass erster Ordnung
fn lowpass(x: &[f32], fc: f32) -> Vec<f32> {
    let k = 1.0 - (-std::f32::consts::TAU * fc / SR).exp();
    let mut y = 0.0;
    x.iter().map(|&v| { y += k * (v - y); y }).collect()
}

/// Tiefpass zweiter Ordnung (RBJ, Q 0,707) – an Ort und Stelle
fn lp2(x: &mut [f32], fc: f32) {
    let w = std::f32::consts::TAU * fc.clamp(20.0, SR * 0.45) / SR;
    let alpha = w.sin() * std::f32::consts::FRAC_1_SQRT_2;
    let a0 = 1.0 + alpha;
    let c = w.cos();
    let (b0, b1, a1, a2) = ((1.0 - c) / 2.0 / a0, (1.0 - c) / a0, -2.0 * c / a0, (1.0 - alpha) / a0);
    let (mut x1, mut x2, mut y1, mut y2) = (0f32, 0f32, 0f32, 0f32);
    for v in x.iter_mut() {
        let y = b0 * *v + b1 * x1 + b0 * x2 - a1 * y1 - a2 * y2;
        x2 = x1; x1 = *v; y2 = y1; y1 = y;
        *v = y;
    }
}

fn shaped(mut x: Vec<f32>, a: f32, d: f32) -> Vec<f32> {
    for (i, v) in x.iter_mut().enumerate() { *v *= env(i as f32 / SR, a, d); }
    x
}

/// Rauschen durch einen gleitenden Bandpass: Luftzug
fn whoosh(f0: f32, f1: f32, q: f32, a: f32, d: f32, seed: u32) -> Vec<f32> {
    shaped(band(&noise(tail(a, d), seed), f0, f1, q), a, d)
}

/// weicher Anschlag-Hauch (dumpfes Rauschen um `f`, kein Klick)
fn felt(f: f32, d: f32, seed: u32) -> Vec<f32> {
    shaped(lowpass(&band(&noise(tail(0.0015, d), seed), f, f, 0.9), f * 1.5), 0.0015, d)
}

/// Gezupfte Saite (Karplus-Strong, Feinstimmung über Allpass). `decay` = Zeit bis −60 dB,
/// `bright` 0…1 = Härte des Anschlags – klein = mit der Fingerkuppe gezupft (rund, warm), groß = mit dem Plektrum.
/// Anregung wie eine echte gezupfte Saite: zum Dreieck ausgelenkt (Obertöne fallen mit 12 dB je Oktave, bei jeder
/// Variante gleich), dazu je nach Härte etwas Rauschen; beides durch zwei Tiefpässe bei f·(1,5 + 12·bright).
/// Danach ein Tiefpass als „Korpus“ (dämpft die Höhen wie das Holz der Oud).
fn pluck(f: f32, decay: f32, bright: f32, seed: u32) -> Vec<f32> {
    let f = f.max(30.0);
    let bright = bright.clamp(0.0, 1.0);
    let p = (SR / f).max(4.0);
    let len = ((p - 0.6).floor() as usize).max(2);
    let frac = (p - 0.5 - len as f32).clamp(0.05, 1.2);
    let c = (1.0 - frac) / (1.0 + frac);
    let g = 0.001f32.powf(1.0 / (decay.max(0.02) * f));
    // zwei Perioden (die erste füllt nur die Filter), dann eine Periode als Anregung, ohne Gleichanteil
    let fc = f * (1.5 + bright * 12.0);
    let apex = (len as f32 * 0.22).max(1.0);
    let raw: Vec<f32> = noise(2.0 * len as f32 / SR + 0.001, seed).iter().enumerate().map(|(i, r)| {
        let x = (i % len) as f32;
        let tri = if x < apex { x / apex } else { 1.0 - (x - apex) / (len as f32 - apex).max(1.0) };
        tri + r * (0.08 + bright * 0.5)
    }).collect();
    let soft = lowpass(&lowpass(&raw, fc), fc);
    let mut ex: Vec<f32> = soft.iter().skip(len).take(len).cloned().collect();
    ex.resize(len, 0.0);
    let mean = ex.iter().sum::<f32>() / len as f32;
    let peak = ex.iter().fold(0f32, |m, v| m.max((v - mean).abs())).max(1e-6);
    let mut line: Vec<f32> = ex.iter().map(|v| (v - mean) / peak).collect();
    let n = n_of(decay * 1.05 + 0.02);
    let (mut w, mut prev, mut ax, mut ay) = (0usize, 0f32, 0f32, 0f32);
    let mut out = vec![0f32; n];
    for o in out.iter_mut() {
        let x = line[w];
        let avg = 0.5 * (x + prev);
        prev = x;
        let v = g * avg;
        let ap = c * v + ax - c * ay;
        ax = v;
        ay = ap;
        line[w] = ap;
        *o = x;
        w += 1;
        if w >= len { w = 0; }
    }
    // weicher Einsatz statt Zupfgeräusch
    let k = n_of(0.004).max(1);
    for (i, o) in out.iter_mut().enumerate().take(k) {
        let x = i as f32 / k as f32;
        *o *= x * x * (3.0 - 2.0 * x);
    }
    lp2(&mut out, (f * (4.0 + bright * 8.0)).clamp(700.0, 6000.0));
    out
}

/// Rahmentrommel: „dum“ (tief, Mitte des Fells) bzw. „tek“ (Rand) – beide mit der Hand, ohne harten Schlag
fn daf(dum: bool, seed: u32) -> Vec<f32> {
    if dum {
        let mut s = tone(130.0, 82.0, 0.06, 0.004, 0.15, &[(1.0, 1.0, 1.0), (1.5, 0.25, 0.4)]);
        let slap = shaped(lowpass(&noise(0.05, seed), 500.0), 0.003, 0.012);
        for (o, v) in s.iter_mut().zip(slap) { *o += v * 0.35; }
        s
    } else {
        let mut s = shaped(band(&noise(0.1, seed), 1300.0, 1000.0, 1.0), 0.002, 0.016);
        let body = tone(320.0, 290.0, 0.02, 0.002, 0.03, &[(1.0, 1.0, 1.0)]);
        for (o, v) in s.iter_mut().zip(body) { *o += v * 0.5; }
        s
    }
}

// ---------------------------------------------------------------------------------------------------------
// Mischen, Hall, Fertigstellen
// ---------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Room { size: f32, damp: f32, wet: f32, pre: f32 }

struct Mix { l: Vec<f32>, r: Vec<f32> }

impl Mix {
    fn new() -> Mix { Mix { l: vec![], r: vec![] } }

    /// Mono-Signal ab `at` s einmischen; `pan` −1 (links) … 1 (rechts), Mitte = volle Lautstärke auf beiden Seiten
    fn add(&mut self, at: f32, sig: &[f32], gain: f32, pan: f32) -> &mut Mix {
        let a = (pan.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
        let (gl, gr) = (a.cos() * gain * std::f32::consts::SQRT_2, a.sin() * gain * std::f32::consts::SQRT_2);
        let start = n_of(at);
        let need = start + sig.len();
        if need > self.l.len() { self.l.resize(need, 0.0); self.r.resize(need, 0.0); }
        for (i, x) in sig.iter().enumerate() {
            self.l[start + i] += x * gl;
            self.r[start + i] += x * gr;
        }
        self
    }

    /// Doppelsaite: eine Saite etwas links, die andere etwas rechts
    fn add2(&mut self, at: f32, (a, b): &(Vec<f32>, Vec<f32>), gain: f32, pan: f32) -> &mut Mix {
        self.add(at, a, gain * 0.6, pan - 0.15);
        self.add(at, b, gain * 0.6, pan + 0.15)
    }

    /// Hall (Freeverb-Art: 6 Kammfilter mit Dämpfung, 3 Allpässe, rechts leicht versetzt → Breite)
    fn reverb(&mut self, room: Room, tail_s: f32) -> &mut Mix {
        const COMBS: [usize; 6] = [1116, 1188, 1277, 1356, 1422, 1557];
        const APS: [usize; 3] = [556, 441, 341];
        let n = self.l.len() + n_of(tail_s);
        self.l.resize(n, 0.0);
        self.r.resize(n, 0.0);
        let input: Vec<f32> = self.l.iter().zip(&self.r).map(|(a, b)| (a + b) * 0.5).collect();
        let pre = n_of(room.pre);
        let fb = room.size * 0.28 + 0.7;
        let damp = room.damp * 0.4;
        let scale = |d: usize| ((d as f32 * SR / 44_100.0) as usize).max(1);
        for ch in 0..2 {
            let spread = if ch == 0 { 0 } else { 23 };
            let mut combs: Vec<(Vec<f32>, usize, f32)> = COMBS.iter().map(|d| (vec![0f32; scale(d + spread)], 0, 0f32)).collect();
            let mut aps: Vec<(Vec<f32>, usize)> = APS.iter().map(|d| (vec![0f32; scale(d + spread)], 0)).collect();
            let out = if ch == 0 { &mut self.l } else { &mut self.r };
            for i in 0..n {
                let x = if i >= pre { input[i - pre] * 0.015 } else { 0.0 };
                let mut y = 0.0;
                for (buf, k, filt) in combs.iter_mut() {
                    let o = buf[*k];
                    *filt = o * (1.0 - damp) + *filt * damp;
                    buf[*k] = x + *filt * fb;
                    *k += 1;
                    if *k >= buf.len() { *k = 0; }
                    y += o;
                }
                for (buf, k) in aps.iter_mut() {
                    let b = buf[*k];
                    let o = b - y;
                    buf[*k] = y + b * 0.5;
                    *k += 1;
                    if *k >= buf.len() { *k = 0; }
                    y = o;
                }
                out[i] += y * room.wet * 3.0;
            }
        }
        self
    }

    /// Tiefpass des Designs, dann auf Lautheit `db` bringen (lautestes 20-ms-Stück, Effektivwert in dBFS – so
    /// klingen ein gezupfter und ein gesungener Ton gleich laut, auch wenn ihre Spitzen verschieden sind),
    /// Spitze höchstens −3 dBFS, leises Ende (48 dB unter der Spitze) abschneiden, höchstens 2,4 s,
    /// in 16 Bit wandeln
    fn done(&mut self, db: f32) -> Pcm { self.done_max(db, 2.4) }

    /// wie `done`, aber höchstens `max_s` lang (Startton)
    fn done_max(&mut self, db: f32, max_s: f32) -> Pcm {
        let fc = TONE.with(|t| t.get());
        lp2(&mut self.l, fc);
        lp2(&mut self.r, fc);
        let peak = self.l.iter().chain(&self.r).fold(0f32, |m, v| if v.is_finite() { m.max(v.abs()) } else { m });
        if peak < 1e-7 { return vec![]; }
        let win = n_of(0.02).max(1);
        let loud = self.l.chunks(win).zip(self.r.chunks(win)).map(|(a, b)| {
            let s: f32 = a.iter().chain(b).map(|v| if v.is_finite() { v * v } else { 0.0 }).sum();
            (s / (a.len() + b.len()).max(1) as f32).sqrt()
        }).fold(0f32, f32::max).max(1e-9);
        let gain = (10f32.powf(db / 20.0) / loud).min(10f32.powf(-3.0 / 20.0) / peak);
        let floor = peak * 10f32.powf(-48.0 / 20.0);
        let mut end = (0..self.l.len()).rev().find(|&i| self.l[i].abs() > floor || self.r[i].abs() > floor).map(|i| i + 1).unwrap_or(0);
        // zu lang: weich ausblenden statt abschneiden
        let fade = if end > n_of(max_s) { end = n_of(max_s); n_of(0.35) } else { n_of(0.012) }.min(end).max(1);
        (0..end).map(|i| {
            let f = if i + fade >= end { (end - i) as f32 / fade as f32 } else { 1.0 };
            let q = |v: f32| { let v = if v.is_finite() { v } else { 0.0 }; (v * gain * f * 32767.0).round().clamp(-32767.0, 32767.0) as i16 };
            [q(self.l[i]), q(self.r[i])]
        }).collect()
    }
}

// ---------------------------------------------------------------------------------------------------------
// 0 · Schlicht – Filz auf Holz, dunkel und ruhig (Grundton D)
// ---------------------------------------------------------------------------------------------------------

const ROOM_S: Room = Room { size: 0.5, damp: 0.85, wet: 0.14, pre: 0.012 };

/// Filzschlägel mit weichem Anschlag
fn mallet(f: f32, d: f32) -> Vec<f32> { tone(f, f, 0.0, 0.004, d, MALLET) }

/// weicher Ton ohne Anschlag (Fläche unter Akkorden)
fn pad(f: f32, a: f32, d: f32) -> Vec<f32> { tone(f, f, 0.0, a, d, SOFT) }

fn schlicht(s: Sfx) -> Vec<Pcm> {
    let room = |wet: f32| Room { wet, ..ROOM_S };
    match s {
        // weiches, kurzes „tup“ – drei kaum hörbar verschiedene Varianten, damit schnelles Blättern nicht rattert
        Sfx::Move => [(440.0f32, 1u32), (437.0, 2), (443.0, 3)].iter().map(|&(f, k)| {
            Mix::new().add(0.0, &mallet(f, 0.045), 1.0, 0.0).add(0.0, &felt(900.0, 0.006, k), 0.12, 0.0)
                .reverb(room(0.1), 0.3).done(-35.0)
        }).collect(),
        // Ende erreicht: gedämpftes, tieferes „tock“
        Sfx::Edge => vec![Mix::new()
            .add(0.0, &tone(220.0, 170.0, 0.05, 0.003, 0.04, &[(1.0, 1.0, 1.0), (2.0, 0.3, 0.4)]), 1.0, 0.0)
            .add(0.0, &felt(500.0, 0.01, 4), 0.2, 0.0)
            .reverb(room(0.08), 0.3).done(-33.0)],
        // Bestätigen: zwei Schläge aufwärts (A → D), darunter leise das tiefe D
        Sfx::Select => vec![Mix::new()
            .add(0.0, &mallet(440.0, 0.16), 0.75, -0.08)
            .add(0.05, &mallet(587.3, 0.2), 1.0, 0.08)
            .add(0.05, &pad(293.7, 0.01, 0.2), 0.3, 0.0)
            .reverb(room(0.16), 0.5).done(-27.0)],
        // Ordner/Menü öffnen: weicher Ton gleitet aufwärts, ein leiser Schlag, wenn die Ansicht ankommt
        Sfx::Open => vec![Mix::new()
            .add(0.0, &tone(293.7, 440.0, 0.1, 0.02, 0.16, SOFT), 1.0, 0.0)
            .add(0.08, &mallet(587.3, 0.16), 0.4, 0.15)
            .add(0.0, &whoosh(300.0, 1400.0, 0.8, 0.06, 0.08, 7), 0.15, 0.0)
            .reverb(room(0.18), 0.5).done(-27.0)],
        Sfx::Back => vec![Mix::new()
            .add(0.0, &tone(440.0, 293.7, 0.1, 0.012, 0.13, SOFT), 1.0, 0.0)
            .add(0.0, &whoosh(1200.0, 300.0, 0.8, 0.02, 0.07, 8), 0.12, 0.0)
            .reverb(room(0.15), 0.45).done(-29.0)],
        // App-Start: ruhiger D-Dur-Akkord aus der Tiefe, von unten nach oben angeschlagen
        Sfx::Launch => {
            let mut m = Mix::new();
            for (i, note) in [50.0f32, 57.0, 62.0, 66.0, 69.0].iter().enumerate() {
                let k = i as f32;
                m.add(k * 0.03, &pad(hz(*note), 0.015, 0.5), 0.75 - k * 0.07, -0.3 + k * 0.15);
            }
            m.add(0.0, &whoosh(250.0, 1500.0, 0.7, 0.2, 0.15, 9), 0.12, 0.0)
                .reverb(Room { size: 0.72, wet: 0.24, ..ROOM_S }, 0.9);
            vec![m.done(-22.0)]
        }
        // SofaOS kommt (PS-Taste, Start): weiche Quinte, darüber ein Schlag
        Sfx::Summon => vec![Mix::new()
            .add(0.0, &pad(293.7, 0.012, 0.3), 0.7, -0.15)
            .add(0.0, &pad(440.0, 0.012, 0.3), 0.5, 0.15)
            .add(0.08, &mallet(587.3, 0.3), 0.8, 0.05)
            .reverb(room(0.2), 0.8).done(-24.0)],
        Sfx::On => vec![Mix::new()
            .add(0.0, &mallet(440.0, 0.08), 0.8, 0.0).add(0.04, &mallet(587.3, 0.1), 1.0, 0.0)
            .reverb(room(0.1), 0.3).done(-30.0)],
        Sfx::Off => vec![Mix::new()
            .add(0.0, &mallet(587.3, 0.08), 0.9, 0.0).add(0.04, &mallet(440.0, 0.1), 1.0, 0.0)
            .reverb(room(0.1), 0.3).done(-31.0)],
        // Tippen: noch kürzer als ein Schritt, eine Spur heller
        Sfx::Key => [(523.3f32, 20u32), (519.0, 21), (527.5, 22)].iter().map(|&(f, k)| {
            Mix::new().add(0.0, &tone(f, f, 0.0, 0.003, 0.025, MALLET), 1.0, 0.0).add(0.0, &felt(1100.0, 0.004, k), 0.12, 0.0)
                .reverb(room(0.06), 0.2).done(-35.0)
        }).collect(),
        Sfx::Remove => vec![Mix::new()
            .add(0.0, &tone(520.0, 260.0, 0.06, 0.003, 0.06, SOFT), 1.0, 0.0)
            .add(0.0, &felt(700.0, 0.008, 11), 0.15, 0.0)
            .reverb(room(0.08), 0.25).done(-32.0)],
        // geht nicht: zwei dumpfe Töne, einen Halbton abwärts
        Sfx::Error => {
            const P: &[(f32, f32, f32)] = &[(1.0, 1.0, 1.0), (2.0, 0.25, 0.4), (3.0, 0.1, 0.3)];
            vec![Mix::new()
                .add(0.0, &tone(233.1, 233.1, 0.0, 0.006, 0.14, P), 1.0, 0.0)
                .add(0.12, &tone(220.0, 220.0, 0.0, 0.006, 0.17, P), 1.0, 0.0)
                .reverb(room(0.1), 0.4).done(-27.0)]
        }
        // Gedrückt halten: Ton steigt eine Oktave, oben bestätigen zwei Schläge
        Sfx::Hold => vec![Mix::new()
            .add(0.0, &tone(293.7, 587.3, 1.2, 1.15, 0.12, SOFT), 0.7, 0.0)
            .add(1.2, &mallet(587.3, 0.25), 1.0, -0.1)
            .add(1.22, &mallet(440.0, 0.3), 0.6, 0.1)
            .reverb(room(0.18), 0.6).done(-26.0)],
        // Start (Zeiten wie ui/intro.slint, Schlicht): Luft und eine Quinte steigen, während die Funken kommen;
        // Aufprall bei 1 s: tiefer weicher Schlag und D-Dur aus der Tiefe; der Ring läuft mit vier Schlägen herum
        // (oben, rechts, unten, links); leiser Glanz; die Blende öffnet mit einem Luftzug über dem Grundton
        Sfx::Boot => {
            let mut m = Mix::new();
            m.add(0.12, &whoosh(180.0, 1800.0, 1.1, 0.85, 0.06, 61), 0.45, 0.0)
                .add(0.15, &tone(146.8, 293.7, 0.85, 0.8, 0.07, SOFT), 0.3, -0.15)
                .add(0.15, &tone(220.0, 440.0, 0.85, 0.8, 0.07, SOFT), 0.2, 0.15)
                .add(0.98, &tone(98.0, 55.0, 0.12, 0.006, 0.22, &[(1.0, 1.0, 1.0), (2.0, 0.2, 0.4)]), 0.9, 0.0)
                .add(0.98, &felt(400.0, 0.03, 62), 0.3, 0.0);
            for (i, note) in [50.0f32, 57.0, 62.0, 66.0, 69.0].iter().enumerate() {
                let k = i as f32;
                m.add(1.0 + k * 0.012, &pad(hz(*note), 0.03, 1.1), 0.5 - k * 0.05, -0.3 + k * 0.15);
            }
            for &(t, note, pan) in [(1.06f32, 62.0f32, 0.0f32), (1.11, 66.0, 0.45), (1.18, 69.0, 0.0), (1.27, 74.0, -0.45)].iter() {
                m.add(t, &mallet(hz(note), 0.25), 0.32, pan);
            }
            m.add(1.88, &mallet(hz(81.0), 0.35), 0.14, 0.3)
                .add(2.2, &whoosh(250.0, 2200.0, 0.9, 0.5, 0.25, 64), 0.4, 0.0)
                .add(2.35, &pad(hz(50.0), 0.25, 0.7), 0.35, 0.0)
                .add(2.4, &pad(hz(62.0), 0.3, 0.8), 0.25, -0.1)
                .add(2.42, &pad(hz(69.0), 0.3, 0.8), 0.18, 0.1)
                .reverb(Room { size: 0.75, wet: 0.24, ..ROOM_S }, 1.4);
            vec![m.done_max(-21.0, 4.6)]
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// 1 · Frutiger Aero – Wasser, Blasen, Glas (C-Dur-Pentatonik)
// ---------------------------------------------------------------------------------------------------------

const ROOM_A: Room = Room { size: 0.8, damp: 0.6, wet: 0.2, pre: 0.016 };

/// Glas: Grundton und die unharmonischen Teiltöne eines angeschlagenen Glases (2,76 · 5,4), weicher Anschlag
fn glass(f: f32, d: f32) -> Vec<f32> {
    tone(f, f, 0.0, 0.004, d, &[(1.0, 1.0, 1.0), (2.76, 0.16, 0.35), (5.40, 0.04, 0.18)])
}

/// tiefe Blase („blubb“): Ton steigt in 30 ms von 0,7·f auf f
fn bloop(f: f32, d: f32) -> Vec<f32> { drop(f * 0.7, f, 0.03, 0.003, d) }

/// Seifenblase platzt – gedämpft, eher „pff“ als „knack“
fn pop(seed: u32) -> Vec<f32> {
    let mut s = shaped(band(&noise(0.04, seed), 900.0, 700.0, 1.2), 0.002, 0.008);
    let lo = drop(400.0, 700.0, 0.006, 0.002, 0.015);
    s.resize(s.len().max(lo.len()), 0.0);
    for (x, y) in s.iter_mut().zip(lo) { *x += y * 0.5; }
    s
}

/// Federnder Ton: Tonhöhe schwingt kurz nach (passt zur federnden Bewegung des Designs)
fn spring(f: f32, d: f32) -> Vec<f32> {
    let n = n_of(tail(0.004, d));
    let mut ph = 0f64;
    (0..n).map(|i| {
        let t = i as f32 / SR;
        let ff = f * (1.0 + 0.06 * (-t / 0.09).exp() * (std::f32::consts::TAU * 17.0 * t).sin());
        ph = (ph + ff as f64 / SR as f64).fract();
        (ph * TAU).sin() as f32 * env(t, 0.004, d)
    }).collect()
}

fn aero(s: Sfx) -> Vec<Pcm> {
    let room = |wet: f32| Room { wet, ..ROOM_A };
    match s {
        // jeder Schritt eine kleine Blase – drei Tonhöhen im Wechsel, damit es lebendig bleibt
        Sfx::Move => [(392.0f32, -0.1f32), (440.0, 0.05), (523.3, 0.12)].iter().map(|&(f, p)| {
            Mix::new().add(0.0, &bloop(f, 0.04), 1.0, p).reverb(room(0.14), 0.35).done(-35.0)
        }).collect(),
        Sfx::Edge => vec![Mix::new()
            .add(0.0, &spring(220.0, 0.09), 1.0, 0.0)
            .add(0.0, &glass(440.0, 0.05), 0.2, 0.0)
            .reverb(room(0.1), 0.3).done(-33.0)],
        Sfx::Select => vec![Mix::new()
            .add(0.0, &glass(392.0, 0.22), 0.9, -0.12)
            .add(0.05, &glass(587.3, 0.26), 0.8, 0.12)
            .add(0.0, &bloop(523.3, 0.04), 0.35, 0.0)
            .reverb(room(0.22), 0.55).done(-27.0)],
        // Blasen steigen auf (C-Dur aufwärts), dazu ein Luftzug und ein Glas
        Sfx::Open => {
            let mut m = Mix::new();
            for (i, f) in [261.6f32, 329.6, 392.0, 523.3].iter().enumerate() {
                let k = i as f32;
                m.add(k * 0.035, &bloop(*f, 0.05), 0.7 + k * 0.05, -0.4 + k * 0.27);
            }
            m.add(0.0, &whoosh(400.0, 2000.0, 1.0, 0.08, 0.12, 21), 0.1, 0.0)
                .add(0.14, &glass(523.3, 0.2), 0.35, 0.2)
                .reverb(room(0.24), 0.7);
            vec![m.done(-27.0)]
        }
        Sfx::Back => {
            let mut m = Mix::new();
            for (i, f) in [392.0f32, 329.6, 261.6].iter().enumerate() {
                m.add(i as f32 * 0.03, &bloop(*f, 0.045), 0.85, 0.3 - i as f32 * 0.3);
            }
            m.add(0.1, &pop(22), 0.3, 0.0).reverb(room(0.18), 0.7);
            vec![m.done(-29.0)]
        }
        // Glas-Akkord (C-Dur mit None) aus der Tiefe, darüber aufsteigende Blasen und ein Luftzug
        Sfx::Launch => {
            let mut m = Mix::new();
            for (i, note) in [48.0f32, 55.0, 60.0, 64.0, 67.0, 74.0].iter().enumerate() {
                let k = i as f32;
                m.add(k * 0.025, &glass(hz(*note), 0.7 - k * 0.05), 0.6 - k * 0.03, -0.5 + k * 0.2);
            }
            let bubbles = [(0.12f32, 523.3f32), (0.2, 659.3), (0.27, 587.3), (0.36, 784.0), (0.44, 880.0), (0.53, 659.3), (0.62, 784.0)];
            for (k, (t, f)) in bubbles.iter().enumerate() {
                m.add(*t, &bloop(*f, 0.04), 0.2, if k % 2 == 0 { -0.35 } else { 0.35 });
            }
            m.add(0.0, &whoosh(300.0, 2500.0, 0.6, 0.2, 0.25, 23), 0.12, 0.0)
                .reverb(Room { size: 0.86, wet: 0.28, ..ROOM_A }, 1.1);
            vec![m.done(-22.0)]
        }
        Sfx::Summon => vec![Mix::new()
            .add(0.0, &glass(196.0, 0.3), 0.8, -0.2)
            .add(0.06, &glass(293.7, 0.3), 0.8, 0.0)
            .add(0.12, &glass(392.0, 0.38), 0.9, 0.2)
            .add(0.15, &bloop(587.3, 0.04), 0.3, -0.3)
            .add(0.22, &bloop(698.5, 0.04), 0.3, 0.3)
            .reverb(room(0.26), 0.8).done(-24.0)],
        Sfx::On => vec![Mix::new()
            .add(0.0, &bloop(392.0, 0.04), 1.0, -0.1)
            .add(0.05, &bloop(587.3, 0.045), 1.0, 0.1)
            .reverb(room(0.15), 0.4).done(-30.0)],
        Sfx::Off => vec![Mix::new()
            .add(0.0, &bloop(587.3, 0.04), 1.0, 0.1)
            .add(0.05, &bloop(392.0, 0.045), 1.0, -0.1)
            .add(0.08, &pop(31), 0.3, 0.0)
            .reverb(room(0.15), 0.4).done(-31.0)],
        // Tippen: winzige Blasen in der C-Dur-Pentatonik
        Sfx::Key => [392.0f32, 440.0, 523.3, 587.3, 659.3].iter().enumerate().map(|(k, &f)| {
            Mix::new().add(0.0, &bloop(f, 0.03), 1.0, -0.2 + k as f32 * 0.1)
                .reverb(room(0.1), 0.3).done(-35.0)
        }).collect(),
        Sfx::Remove => vec![Mix::new()
            .add(0.0, &pop(41), 0.8, 0.0)
            .add(0.004, &tone(600.0, 280.0, 0.05, 0.003, 0.045, &[(1.0, 1.0, 1.0)]), 0.7, 0.0)
            .reverb(room(0.1), 0.3).done(-32.0)],
        Sfx::Error => vec![Mix::new()
            .add(0.0, &fm(196.0, 1.41, 1.0, 0.05, 0.006, 0.18), 1.0, -0.1)
            .add(0.12, &fm(185.0, 1.41, 1.0, 0.05, 0.006, 0.2), 1.0, 0.1)
            .add(0.12, &spring(147.0, 0.12), 0.3, 0.0)
            .reverb(room(0.12), 0.5).done(-27.0)],
        // Halten: immer schnellere, immer höhere Blasen, oben ein Glas-Akkord
        Sfx::Hold => {
            let mut m = Mix::new();
            let mut t = 0.0f32;
            while t < 1.18 {
                let k = t / 1.2;
                let f = 300.0 * (900.0f32 / 300.0).powf(k);
                m.add(t, &bloop(f, 0.04), 0.5 + 0.3 * k, (k * 9.0).sin() * 0.4);
                t += 0.15 * (1.0 - k) + 0.03;
            }
            m.add(0.0, &whoosh(300.0, 2000.0, 0.8, 1.0, 0.2, 51), 0.1, 0.0)
                .add(1.2, &glass(261.6, 0.4), 0.6, -0.2)
                .add(1.2, &glass(392.0, 0.4), 0.5, 0.0)
                .add(1.2, &glass(523.3, 0.4), 0.4, 0.2)
                .reverb(room(0.24), 0.8);
            vec![m.done(-26.0)]
        }
        // Start (Zeiten wie ui/intro.slint, Aero): die Kugeln kreisen herein – Luft mit immer schnellerem Wirbel,
        // ein Blasen-Lauf aufwärts, der Blasen-Lauf wird dichter; Verschmelzen bei 1,5 s: Glas-Akkord aus der Tiefe
        // und ein großes „blubb“; kleine Blasen, die Blase holt Luft und platzt bei 2,65 s („pff“, Tropfen, Glas)
        Sfx::Boot => {
            let mut m = Mix::new();
            let mut whirl = whoosh(250.0, 1800.0, 1.2, 1.25, 0.08, 71);
            for (i, v) in whirl.iter_mut().enumerate() {
                let t = i as f32 / SR;
                *v *= 0.65 + 0.35 * (std::f32::consts::TAU * (3.0 * t + 4.0 * t * t)).sin();
            }
            m.add(0.12, &whirl, 0.4, 0.0);
            let run = [60.0f32, 62.0, 64.0, 67.0, 69.0, 72.0, 74.0, 76.0, 79.0];
            for (k, note) in run.iter().enumerate() {
                let x = k as f32 / run.len() as f32;
                m.add(0.2 + 1.25 * x.powf(0.6), &bloop(hz(*note), 0.05), 0.18 + 0.02 * k as f32, (k as f32 * 1.9).sin() * 0.6);
            }
            for (i, note) in [48.0f32, 55.0, 60.0, 64.0, 67.0, 74.0].iter().enumerate() {
                let k = i as f32;
                m.add(1.5 + k * 0.02, &glass(hz(*note), 1.1 - k * 0.08), 0.55 - k * 0.04, -0.5 + k * 0.2);
            }
            m.add(1.5, &bloop(196.0, 0.18), 0.6, 0.0)
                .add(1.5, &pad(130.8, 0.02, 0.8), 0.35, 0.0)
                .add(1.72, &bloop(659.3, 0.04), 0.14, -0.4)
                .add(1.95, &bloop(784.0, 0.04), 0.14, 0.4)
                .add(2.18, &bloop(587.3, 0.04), 0.14, -0.3)
                .add(2.4, &bloop(880.0, 0.04), 0.12, 0.3)
                .add(2.36, &drop(220.0, 520.0, 0.26, 0.08, 0.06), 0.25, 0.0)
                .add(2.65, &pop(74), 1.0, 0.0)
                .add(2.65, &bloop(392.0, 0.06), 0.4, 0.0);
            for (k, &(t, f)) in [(2.7f32, 784.0f32), (2.74, 659.3), (2.79, 880.0), (2.85, 523.3), (2.92, 698.5)].iter().enumerate() {
                m.add(t, &bloop(f, 0.035), 0.2, if k % 2 == 0 { -0.5 } else { 0.5 });
            }
            for (i, note) in [72.0f32, 76.0, 79.0, 84.0].iter().enumerate() {
                m.add(2.68 + i as f32 * 0.045, &glass(hz(*note), 0.45), 0.22, -0.3 + i as f32 * 0.2);
            }
            m.add(2.62, &whoosh(400.0, 2500.0, 0.8, 0.05, 0.35, 75), 0.22, 0.0)
                .reverb(Room { size: 0.86, wet: 0.28, ..ROOM_A }, 1.5);
            vec![m.done_max(-21.0, 5.0)]
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// 2 · Orient – Oud, Rahmentrommel, Klangschale, Ney; Tonleiter Hijaz auf D (D Es Fis G A B C)
// ---------------------------------------------------------------------------------------------------------

const ROOM_O: Room = Room { size: 0.8, damp: 0.75, wet: 0.22, pre: 0.02 };
/// D4 … D5
const HIJAZ: [f32; 8] = [62.0, 63.0, 66.0, 67.0, 69.0, 70.0, 72.0, 74.0];

/// Oud-Saite, mit der Fingerkuppe gezupft
fn oud1(m: f32, decay: f32, seed: u32) -> Vec<f32> { pluck(hz(m), decay, 0.15, seed) }

/// Oud-Chor: zwei leicht verstimmte Saiten (Doppelsaite)
fn oud(m: f32, decay: f32, seed: u32) -> (Vec<f32>, Vec<f32>) {
    (pluck(hz(m), decay, 0.16, seed), pluck(hz(m + 0.05), decay, 0.14, seed.wrapping_add(7)))
}

/// Klangschale: unharmonische Teiltöne (1 · 2,76 · 5,40 · 8,93), je zweimal leicht verstimmt → langsames Schweben;
/// Anschlag mit dem Filzklöppel
fn bowl(f: f32, d: f32) -> Vec<f32> {
    const P: [(f32, f32, f32); 4] = [(1.0, 1.0, 1.0), (2.76, 0.45, 0.7), (5.40, 0.18, 0.45), (8.93, 0.06, 0.3)];
    let n = n_of(tail(0.008, d));
    (0..n).map(|i| {
        let t = i as f64 / SR as f64;
        P.iter().map(|&(r, a, dr)| {
            let fr = f as f64 * r as f64;
            let e = env(t as f32, 0.008, d * dr);
            (((TAU * fr * t).sin() + (TAU * (fr + 1.3 * r as f64) * t).sin()) * 0.5) as f32 * a * e
        }).sum::<f32>()
    }).collect()
}

/// Ney (Rohrflöte): gehauchter Ton mit spätem Vibrato
fn ney(f: f32, sec: f32, a: f32, seed: u32) -> Vec<f32> {
    let n = n_of(sec);
    let air1 = band(&noise(sec, seed), f, f, 7.0);
    let air2 = band(&noise(sec, seed.wrapping_add(3)), f * 2.0, f * 2.0, 3.0);
    let mut ph = 0f64;
    (0..n).map(|i| {
        let t = i as f32 / SR;
        let vib = 1.0 + 0.005 * ((t - 0.15).max(0.0) * 3.0).min(1.0) * (std::f32::consts::TAU * 5.2 * t).sin();
        ph = (ph + (f * vib) as f64 / SR as f64).fract();
        let x = ph * TAU;
        let s = x.sin() as f32 + 0.22 * (2.0 * x).sin() as f32 + 0.07 * (3.0 * x).sin() as f32;
        // Anstieg, Halten, Ausklingen über das letzte Drittel
        let e = if t < a { (t / a).powf(1.5) } else { let r = ((t - a) / (sec - a).max(0.01)).min(1.0); (1.0 - r * r).max(0.0) };
        let (a1, a2) = (air1.get(i).copied().unwrap_or(0.0), air2.get(i).copied().unwrap_or(0.0));
        (s * 0.55 + a1 * 1.6 + a2 * 0.5) * e
    }).collect()
}

fn orient(s: Sfx) -> Vec<Pcm> {
    let room = |wet: f32| Room { wet, ..ROOM_O };
    match s {
        // leise Saite – drei Töne der Tonleiter im Wechsel (A G Fis: beim Blättern ein kleines Motiv)
        Sfx::Move => [69.0f32, 67.0, 66.0].iter().enumerate().map(|(k, &m)| {
            Mix::new().add(0.0, &oud1(m, 0.3, 100 + k as u32), 1.0, -0.1 + k as f32 * 0.1)
                .reverb(room(0.12), 0.4).done(-35.0)
        }).collect(),
        // Ende: abgedämpfte tiefe Saite und ein leises „tek“
        Sfx::Edge => vec![Mix::new()
            .add(0.0, &pluck(hz(57.0), 0.15, 0.1, 7), 1.0, 0.0)
            .add(0.0, &lowpass(&daf(false, 8), 700.0), 0.3, 0.0)
            .reverb(room(0.08), 0.3).done(-33.0)],
        Sfx::Select => vec![Mix::new()
            .add2(0.0, &oud(62.0, 0.6, 110), 1.0, -0.1)
            .add2(0.025, &oud(69.0, 0.6, 120), 0.9, 0.1)
            .add(0.0, &daf(true, 130), 0.25, 0.0)
            .reverb(room(0.22), 0.9).done(-27.0)],
        // Lauf aufwärts mit der übermäßigen Sekunde (Es → Fis), darunter ein weiches „dum“
        Sfx::Open => {
            let mut m = Mix::new();
            for (i, note) in [62.0f32, 63.0, 66.0, 69.0].iter().enumerate() {
                let last = i == 3;
                m.add(i as f32 * 0.045, &oud1(*note, if last { 0.8 } else { 0.4 }, 140 + i as u32), 0.7 + i as f32 * 0.05, -0.3 + i as f32 * 0.2);
            }
            m.add(0.0, &daf(true, 150), 0.3, 0.0).reverb(room(0.26), 0.8);
            vec![m.done(-27.0)]
        }
        Sfx::Back => {
            let mut m = Mix::new();
            for (i, note) in [69.0f32, 67.0, 66.0].iter().enumerate() {
                m.add(i as f32 * 0.045, &oud1(*note, 0.4, 160 + i as u32), 0.85, 0.3 - i as f32 * 0.3);
            }
            m.reverb(room(0.2), 0.9);
            vec![m.done(-29.0)]
        }
        // Klangschale, Trommel, Oud-Akkord aus der Tiefe und ein Ney-Hauch
        Sfx::Launch => {
            let mut m = Mix::new();
            m.add(0.0, &bowl(146.8, 0.9), 0.45, 0.0).add(0.0, &daf(true, 171), 0.5, 0.0);
            for (i, note) in [50.0f32, 57.0, 62.0, 66.0].iter().enumerate() {
                m.add2(i as f32 * 0.03, &oud(*note, 1.1, 180 + i as u32 * 3), 0.55, -0.3 + i as f32 * 0.2);
            }
            m.add(0.05, &ney(hz(62.0), 1.4, 0.25, 190), 0.35, 0.0)
                .reverb(Room { size: 0.84, wet: 0.3, ..ROOM_O }, 1.1);
            vec![m.done(-22.0)]
        }
        Sfx::Summon => {
            let mut m = Mix::new();
            m.add(0.0, &bowl(220.0, 0.6), 0.5, 0.0);
            for (i, note) in [57.0f32, 62.0, 69.0].iter().enumerate() {
                m.add(0.03 + i as f32 * 0.06, &oud1(*note, 0.7, 210 + i as u32), 0.8, -0.2 + i as f32 * 0.2);
            }
            m.reverb(room(0.26), 0.9);
            vec![m.done(-24.0)]
        }
        Sfx::On => vec![Mix::new()
            .add(0.0, &oud1(66.0, 0.35, 220), 0.9, -0.1).add(0.04, &oud1(69.0, 0.35, 221), 1.0, 0.1)
            .reverb(room(0.16), 0.6).done(-30.0)],
        Sfx::Off => vec![Mix::new()
            .add(0.0, &oud1(69.0, 0.3, 230), 1.0, 0.1).add(0.04, &oud1(66.0, 0.3, 231), 0.9, -0.1)
            .reverb(room(0.16), 0.6).done(-31.0)],
        // Tippen spielt die Tonleiter – Wörter werden zu kleinen Melodien
        Sfx::Key => HIJAZ[..7].iter().enumerate().map(|(k, &m)| {
            Mix::new().add(0.0, &oud1(m, 0.22, 240 + k as u32), 1.0, -0.25 + k as f32 * 0.08)
                .reverb(room(0.1), 0.4).done(-35.0)
        }).collect(),
        Sfx::Remove => vec![Mix::new()
            .add(0.0, &pluck(hz(62.0), 0.2, 0.1, 250), 1.0, 0.0)
            .add(0.0, &lowpass(&daf(false, 251), 800.0), 0.25, 0.0)
            .reverb(room(0.1), 0.4).done(-32.0)],
        Sfx::Error => vec![Mix::new()
            .add(0.0, &daf(true, 260), 1.0, 0.0)
            .add(0.14, &daf(true, 261), 0.8, 0.0)
            .add2(0.0, &oud(58.0, 0.4, 262), 0.7, -0.1)
            .add2(0.0, &oud(57.0, 0.4, 265), 0.7, 0.1)
            .reverb(room(0.15), 0.6).done(-27.0)],
        // Halten: Oud-Tremolo steigt die Tonleiter hinauf, oben Klangschale und ein Akkord
        Sfx::Hold => {
            let mut m = Mix::new();
            let (mut t, mut i) = (0.0f32, 0u32);
            while t < 1.18 {
                let k = t / 1.2;
                let note = HIJAZ[((k * HIJAZ.len() as f32) as usize).min(HIJAZ.len() - 1)];
                m.add(t, &oud1(note, 0.3, 270 + i), 0.45 + 0.35 * k, if i % 2 == 0 { -0.2 } else { 0.2 });
                t += 0.075 * (1.0 - k) + 0.04;
                i += 1;
            }
            m.add(1.2, &bowl(293.7, 0.5), 0.45, 0.0);
            for (k, note) in [62.0f32, 69.0, 74.0].iter().enumerate() {
                m.add(1.2 + k as f32 * 0.02, &oud1(*note, 0.8, 310 + k as u32), 0.6, -0.2 + k as f32 * 0.2);
            }
            m.reverb(room(0.26), 0.9);
            vec![m.done(-26.0)]
        }
        // Start (Zeiten wie ui/intro.slint, Orient): Klangschale und Ney-Hauch, während der Punkt glimmt; die zwei
        // Lichtspitzen zeichnen den Stern – an jeder Ecke ein Ton der Hijaz-Tonleiter (Oud rechts, eine Oktave
        // tiefer links); Stern voll (1,8 s): „dum“, Schale, Akkord; das Licht läuft nach außen (Luft, Ney, Saiten
        // rieseln); der Stern sinkt in die Kachel (3,05 s): Trommel, Schale, Oud
        Sfx::Boot => {
            let mut m = Mix::new();
            m.add(0.0, &bowl(146.8, 1.2), 0.35, 0.0)
                .add(0.05, &ney(hz(62.0), 2.2, 0.7, 401), 0.22, 0.0);
            for (k, note) in HIJAZ.iter().enumerate() {
                // die Spitzen erreichen Ecke k + 1, wenn 8 · flow(x) = k + 1 (Abschnitt 400 … 1800 ms)
                let x = (1.0 - 2.0 * (k as f32 + 1.0) / 8.0).clamp(-1.0, 1.0).acos() / std::f32::consts::PI;
                let t = 0.4 + 1.4 * x;
                m.add(t, &oud1(*note, 0.7, 410 + k as u32), 0.32 + 0.03 * k as f32, 0.35)
                    .add(t + 0.012, &oud1(*note - 12.0, 0.9, 420 + k as u32), 0.24, -0.35);
            }
            m.add(1.8, &daf(true, 430), 0.7, 0.0).add(1.8, &bowl(293.7, 1.0), 0.3, 0.0);
            for (i, note) in [50.0f32, 57.0, 62.0, 66.0].iter().enumerate() {
                m.add2(1.82 + i as f32 * 0.03, &oud(*note, 1.6, 440 + i as u32 * 3), 0.4, -0.3 + i as f32 * 0.2);
            }
            m.add(2.35, &whoosh(250.0, 1600.0, 0.9, 0.9, 0.5, 450), 0.2, 0.0)
                .add(2.4, &ney(hz(69.0), 1.6, 0.4, 451), 0.18, 0.0);
            for k in 0..8u32 {
                m.add(2.5 + k as f32 * 0.065, &oud1(74.0, 0.25, 460 + k), 0.12 * (1.0 - k as f32 / 10.0), if k % 2 == 0 { -0.25 } else { 0.25 });
            }
            m.add(3.05, &daf(true, 470), 0.4, 0.0)
                .add(3.05, &bowl(220.0, 1.2), 0.3, 0.0)
                .add2(3.08, &oud(62.0, 1.4, 471), 0.5, -0.1)
                .add2(3.1, &oud(69.0, 1.4, 475), 0.35, 0.1)
                .reverb(Room { size: 0.84, wet: 0.3, ..ROOM_O }, 1.6);
            vec![m.done_max(-21.0, 5.6)]
        }
    }
}
