//! Hintergründe für Designs – berechnet statt als Bilddatei: weich, ohne harte Kanten, in jeder Größe
//! (Bildschirm 1920 × 1080, Vorschau-Karten klein). Alle Maße im Entwurfsraster 1920 × 1080.
//! Leichtes Rauschen verhindert Farbstufen in den großen Verläufen am Fernseher.
//! Inhalte (Kacheln, Schrift) liegen in der Bildmitte – dort bleibt der Himmel ruhig und dunkel genug
//! für weiße Schrift; Blasen nur an den Rändern, die Hinweisleiste unten liegt auf dunkler Wiese.
//!
//! 1 = „Frutiger Aero“: Himmel mit Sonnenlicht und Lichtschweif, Wolken am Horizont, Wiese, Seifenblasen.
//! 2 = „Orient“: achtzackige Sterne (zwei verschränkte Quadrate) mit feinen Goldlinien auf Nachtblau;
//!     dazu ein Leuchtbild nur der Linien (`glow`) für den Lichtschimmer (ui/motion.slint: Shimmer).

use slint::{Image, Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer};
use std::f32::consts::PI;

pub fn render(kind: i32, w: u32, h: u32) -> Image {
    match kind {
        1 => aero(w.max(16), h.max(9), true),
        2 => orient(w.max(16), h.max(9)),
        _ => Image::default(),
    }
}

/// Ohne Seifenblasen – für die Schreibtisch-Tafel, deren Inhalte bis an die Ränder reichen (die Blasen sind auf
/// die Ansichten am Fernseher abgestimmt). Orient hat keine Blasen: dort genügt das Bild des Fernsehers.
pub fn has_bubbles(kind: i32) -> bool { kind == 1 }
pub fn render_plain(kind: i32, w: u32, h: u32) -> Image {
    match kind {
        1 => aero(w.max(16), h.max(9), false),
        _ => render(kind, w, h),
    }
}

/// Leuchtbild zum Hintergrund (durchsichtig bis auf das, was aufleuchten kann) – nur Orient hat eins.
/// Halbe Auflösung genügt: hochgerechnet wird es weich, das passt zu einem Schein.
pub fn glow(kind: i32, w: u32, h: u32) -> Image {
    match kind {
        2 => orient_glow(w.max(16), h.max(9)),
        _ => Image::default(),
    }
}

type Rgb = [f32; 3];
const WHITE: Rgb = [1.0, 1.0, 1.0];

fn hex(c: u32) -> Rgb { [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0] }
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] }
fn smooth(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
/// Farbe deckend darüberlegen (Deckkraft a)
fn over(c: Rgb, l: Rgb, a: f32) -> Rgb { mix(c, l, a.clamp(0.0, 1.0)) }
/// Licht addieren, ohne zu überstrahlen („Negativ multiplizieren“)
fn screen(c: Rgb, l: Rgb, a: f32) -> Rgb {
    let a = a.clamp(0.0, 1.0);
    [1.0 - (1.0 - c[0]) * (1.0 - l[0] * a), 1.0 - (1.0 - c[1]) * (1.0 - l[1] * a), 1.0 - (1.0 - c[2]) * (1.0 - l[2] * a)]
}
fn gauss(d: f32, s: f32) -> f32 { let t = d / s; (-t * t).exp() }
/// Verlauf über Stützstellen (Position, Farbe), weich verbunden
fn ramp(stops: &[(f32, Rgb)], v: f32) -> Rgb {
    if v <= stops[0].0 { return stops[0].1; }
    for p in stops.windows(2) {
        if v <= p[1].0 { return mix(p[0].1, p[1].1, smooth((v - p[0].0) / (p[1].0 - p[0].0))); }
    }
    stops[stops.len() - 1].1
}
/// Pseudo-Zufall 0..1 je Pixel (für das Rauschen gegen Farbstufen)
fn noise(x: u32, y: u32) -> f32 {
    let mut n = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) & 0xFFFF) as f32 / 65535.0
}

// Seifenblasen (x, y, Radius) – nur wo in keiner Ansicht etwas liegt: Ränder links von x = 90 und rechts von
// x = 1832 (Einstellungen reichen von 96 bis 1824), schmales Band über den Inhalten (y < 176), unten links
// neben der Bildschirmtastatur (x < 364) und unten rechts unter den Einstellungen (y > 690, x > 1580).
const BUBBLES: [(f32, f32, f32); 18] = [
    (48.0, 300.0, 30.0), (150.0, 642.0, 24.0), (52.0, 560.0, 34.0), (250.0, 790.0, 88.0), (455.0, 150.0, 15.0),
    (60.0, 900.0, 22.0), (40.0, 440.0, 12.0), (205.0, 168.0, 11.0),
    (1876.0, 238.0, 36.0), (1480.0, 156.0, 14.0), (1874.0, 640.0, 34.0), (1700.0, 805.0, 96.0), (1610.0, 150.0, 13.0),
    (1880.0, 905.0, 21.0), (1890.0, 450.0, 12.0),
    (610.0, 146.0, 8.0), (1330.0, 146.0, 9.0), (520.0, 905.0, 10.0),
];
// Wolken am Horizont (x, y, Breite, Höhe, Deckkraft) – werden von den Hügeln halb verdeckt
const CLOUDS: [(f32, f32, f32, f32, f32); 7] = [
    (300.0, 812.0, 250.0, 38.0, 0.5), (610.0, 880.0, 210.0, 28.0, 0.4), (960.0, 905.0, 280.0, 30.0, 0.38),
    (1300.0, 890.0, 240.0, 30.0, 0.42), (1580.0, 818.0, 230.0, 36.0, 0.5), (1830.0, 782.0, 190.0, 28.0, 0.42),
    (40.0, 790.0, 160.0, 26.0, 0.4),
];
const SUN: (f32, f32) = (1250.0, -140.0);

fn aero(w: u32, h: u32, with_bubbles: bool) -> Image {
    let (sx, sy) = (1920.0 / w as f32, 1080.0 / h as f32);
    let px = sx.max(sy).max(1.0); // Größe eines Pixels im Entwurfsraster (Kantenglättung)
    let sky = [
        (0.0, hex(0x0A3A88)), (330.0, hex(0x0F53AD)), (640.0, hex(0x1970CD)), (800.0, hex(0x2C8CDC)),
        (890.0, hex(0x6FC3F2)), (970.0, hex(0xB4E6FF)), (1080.0, hex(0xC6EDFF)),
    ];
    let back_hill = [(0.0, hex(0xA2E35F)), (22.0, hex(0x79C944)), (150.0, hex(0x3C952A))];
    let front_hill = [(0.0, hex(0x86D646)), (24.0, hex(0x56B232)), (75.0, hex(0x2C8222)), (170.0, hex(0x15561A))];
    let ribbon = hex(0xCCF6FF);
    let tones = (hex(0xBDF3FF), hex(0xFFD9F4)); // schillernder Blasenrand: eisblau ↔ zartrosa

    // je Spalte: Kammlinien der Hügel und Mitte der Lichtschweife
    struct Col { u: f32, back: f32, front: f32, r1: f32, r2: f32, env: f32 }
    let cols: Vec<Col> = (0..w).map(|x| {
        let u = (x as f32 + 0.5) * sx;
        let t = u / 1920.0 - 0.5;
        let back = 860.0 + 50.0 * (2.0 * PI * t).cos() + 16.0 * (u / 1920.0 * 3.0 * PI + 1.0).sin();
        let front = 1000.0 - 78.0 * (PI * t * 1.3).cos();
        let r1 = 250.0 - 95.0 * (2.0 * PI * (u / 1920.0) * 0.75 - 0.6).sin();
        let r2 = r1 + 46.0 + 18.0 * (u / 400.0).sin();
        Col { u, back, front, r1, r2, env: 0.35 + 0.65 * (PI * u / 1920.0).sin() }
    }).collect();

    let mut buf = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
    let out = buf.make_mut_slice();
    for y in 0..h {
        let v = (y as f32 + 0.5) * sy;
        let base = ramp(&sky, v);
        // nur Blasen und Wolken prüfen, die diese Zeile berühren
        let bubbles: Vec<&(f32, f32, f32)> =
            BUBBLES.iter().filter(|b| with_bubbles && (v - b.1).abs() < b.2 + 3.0 * px).collect();
        let clouds: Vec<&(f32, f32, f32, f32, f32)> = CLOUDS.iter().filter(|c| (v - c.1).abs() < c.3 * 3.0).collect();
        for x in 0..w {
            let col = &cols[x as usize];
            let u = col.u;
            // Himmel, nach rechts (zur Sonne) eine Spur heller
            let mut c = screen(base, WHITE, 0.05 * u / 1920.0);
            // Sonnenlicht oben + feine Strahlen
            let (dx, dy) = (u - SUN.0, v - SUN.1);
            let d = (dx * dx + dy * dy).sqrt();
            c = screen(c, [0.92, 0.98, 1.0], 0.5 * gauss(d, 420.0) + 0.2 * gauss(d, 950.0));
            if d < 2200.0 {
                let a = dx.atan2(dy);
                let ray = (0.5 + 0.5 * (a * 26.0 + 0.6 * (a * 7.0).sin()).cos()).powi(8);
                c = screen(c, WHITE, 0.07 * ray * gauss(d, 1150.0) * smooth((d - 120.0) / 320.0));
            }
            // Lichtschweif (zwei Bänder, oben über den Kacheln)
            let d1 = v - col.r1;
            if d1.abs() < 260.0 {
                let l = 0.12 * gauss(d1, 70.0) + 0.2 * gauss(d1, 9.0) + 0.32 * gauss(d1, 1.4 * px);
                c = screen(c, ribbon, l * col.env);
            }
            let d2 = v - col.r2;
            if d2.abs() < 200.0 {
                let l = 0.07 * gauss(d2, 48.0) + 0.16 * gauss(d2, 5.0) + 0.2 * gauss(d2, 1.2 * px);
                c = screen(c, ribbon, l * col.env * 0.8);
            }
            // Wolken
            for k in &clouds {
                let (ex, ey) = ((u - k.0) / k.2, (v - k.1) / k.3);
                let q = ex * ex + ey * ey;
                if q < 9.0 { c = over(c, WHITE, k.4 * (-q).exp()); }
            }
            // hintere Wiese mit Lichtkante, davor ein Schimmer über dem Kamm
            let db = v - col.back;
            if db < 0.0 {
                c = screen(c, [0.85, 1.0, 0.7], 0.14 * gauss(db, 18.0));
            }
            if db > -px {
                let g = screen(ramp(&back_hill, db), WHITE, 0.35 * gauss(db, 3.0));
                c = over(c, g, smooth(0.5 + db / px));
            }
            // vordere Wiese (dunkler, trägt die Hinweisleiste)
            let df = v - col.front;
            if df < 0.0 {
                c = screen(c, [0.85, 1.0, 0.7], 0.16 * gauss(df, 14.0));
            }
            if df > -px {
                let sheen = 0.16 * gauss(u - 760.0, 520.0) * gauss(df, 45.0);
                let g = screen(ramp(&front_hill, df), WHITE, 0.42 * gauss(df, 3.2) + sheen);
                c = over(c, g, smooth(0.5 + df / px));
            }
            // Seifenblasen
            for b in &bubbles {
                let (bx, by) = (u - b.0, v - b.1);
                let dist = (bx * bx + by * by).sqrt();
                if dist > b.2 + 3.0 * px { continue; }
                let sd = dist - b.2; // Abstand zur Kante, innen negativ
                let inside = smooth(0.5 - sd / px);
                let n = (dist / b.2).min(1.0);
                let tone = mix(tones.0, tones.1, 0.5 + 0.5 * (by.atan2(bx) + 0.8).sin());
                c = over(c, tone, inside * (0.05 + 0.3 * n.powi(4)));
                c = screen(c, WHITE, 0.55 * gauss(sd, (b.2 * 0.03).max(1.1).max(0.7 * px)));
                let (hx, hy) = ((bx / b.2 + 0.36) / 0.30, (by / b.2 + 0.40) / 0.20);
                let (gx, gy) = ((bx / b.2 - 0.42) / 0.13, (by / b.2 - 0.46) / 0.10);
                let spec = 0.85 * (-(hx * hx + hy * hy) * 1.6).exp() + 0.4 * (-(gx * gx + gy * gy) * 1.6).exp();
                c = screen(c, WHITE, spec * inside);
            }
            // obere Ecken etwas dunkler: Uhr und Status bleiben gut lesbar
            let corner = gauss(u, 700.0).max(gauss(1920.0 - u, 700.0)) * gauss(v, 420.0);
            c = mix(c, [0.0, 0.05, 0.2], 0.3 * corner);
            let dither = (noise(x, y) - 0.5) * (1.6 / 255.0);
            let to8 = |f: f32| ((f + dither).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            out[(y * w + x) as usize] = Rgb8Pixel { r: to8(c[0]), g: to8(c[1]), b: to8(c[2]) };
        }
    }
    Image::from_rgb8(buf)
}

// ---------- 2 = Orient ----------

/// Raster des Sternmusters (Entwurfsmaß). Klassisches „Stern und Kreuz“: achtzackige Sterne, deren Spitzen sich
/// berühren; dazwischen bleiben Kreuze frei. In jedem Stern ein kleiner Stern.
const STAR_P: f32 = 200.0;
const STAR_R: f32 = STAR_P / 2.0;
const STAR_RI: f32 = 0.34 * STAR_R;

/// in den ersten Achtelkreis falten (0 ≤ b ≤ a) – der Stern ist achtfach symmetrisch
fn fold(x: f32, y: f32) -> (f32, f32) {
    let (a, b) = (x.abs(), y.abs());
    if b > a { (b, a) } else { (a, b) }
}

/// Abstand des Punkts (px, py) zur Strecke (ax, ay)–(bx, by)
fn seg(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    let (ex, ey) = (px - ax - t * dx, py - ay - t * dy);
    (ex * ex + ey * ey).sqrt()
}

/// Abstand zum Umriss eines achtzackigen Sterns (Außenradius r; zwei verschränkte Quadrate mit halber Kante
/// s = r/√2) – im ersten Achtelkreis: Spitze (r, 0) → Innenecke (s, r − s) → Ecke (s, s)
fn star_outline(a: f32, b: f32, r: f32) -> f32 {
    let s = r / std::f32::consts::SQRT_2;
    seg(a, b, r, 0.0, s, r - s).min(seg(a, b, s, r - s, s, s))
}

fn in_star(u: f32, v: f32, r: f32) -> bool {
    let s = r / std::f32::consts::SQRT_2;
    u.abs().max(v.abs()) <= s || u.abs() + v.abs() <= r
}

/// Abstand zum nächsten Strich des Musters und Lage (0 im Kreuz, 1 im Stern, 2 im kleinen Stern).
/// (u, v) relativ zur Bildmitte, dort liegt ein Stern.
fn star_lines(u: f32, v: f32) -> (f32, u8) {
    let p = STAR_P;
    let (cu, cv) = (u - (u / p).round() * p, v - (v / p).round() * p);
    let (a, b) = fold(cu, cv);
    let d = star_outline(a, b, STAR_R).min(star_outline(a, b, STAR_RI));
    let inside = if in_star(cu, cv, STAR_RI) { 2 } else if in_star(cu, cv, STAR_R) { 1 } else { 0 };
    (d, inside)
}

/// Wie deutlich das Muster an dieser Stelle ist: in der Mitte (Kacheln, Schrift) zurückhaltend, zum Rand hin mehr
fn star_emphasis(u: f32, v: f32) -> f32 {
    let q = (((u - 960.0) / 960.0).powi(2) + ((v - 470.0) / 620.0).powi(2)).sqrt();
    0.3 + 0.7 * smooth((q - 0.25) / 0.8)
}

fn orient(w: u32, h: u32) -> Image {
    let (sx, sy) = (1920.0 / w as f32, 1080.0 / h as f32);
    let px = sx.max(sy).max(1.0);
    let night = [(0.0, hex(0x0D2330)), (520.0, hex(0x0A1A23)), (1080.0, hex(0x07121A))];
    let petrol = hex(0x1D4654);
    let (fill1, fill2) = (hex(0x0F2B37), hex(0x1A3A44));
    let gold = hex(0xC9A45E);
    let mut buf = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
    let out = buf.make_mut_slice();
    for y in 0..h {
        let v = (y as f32 + 0.5) * sy;
        let base = ramp(&night, v);
        for x in 0..w {
            let u = (x as f32 + 0.5) * sx;
            // Petrol-Schein hinter der Mitte (über den Kacheln), sehr schwach
            let mut c = screen(base, petrol, 0.5 * gauss(u - 960.0, 780.0) * gauss(v - 400.0, 440.0));
            let e = star_emphasis(u, v);
            let (d, inside) = star_lines(u - 960.0, v - 540.0);
            if inside > 0 { c = mix(c, if inside == 2 { fill2 } else { fill1 }, 0.5 * e); }
            // Goldlinie (~1,6 breit, geglättet) und ein Hauch Schein daneben
            let cov = smooth((0.8 + 0.5 * px - d) / px);
            c = over(c, gold, cov * (0.13 + 0.3 * e));
            c = screen(c, gold, 0.05 * e * gauss(d, 5.0));
            // obere Ecken etwas dunkler: Uhr und Status bleiben gut lesbar
            let corner = gauss(u, 700.0).max(gauss(1920.0 - u, 700.0)) * gauss(v, 380.0);
            c = mix(c, [0.02, 0.06, 0.09], 0.35 * corner);
            let dither = (noise(x, y) - 0.5) * (1.6 / 255.0);
            let to8 = |f: f32| ((f + dither).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            out[(y * w + x) as usize] = Rgb8Pixel { r: to8(c[0]), g: to8(c[1]), b: to8(c[2]) };
        }
    }
    Image::from_rgb8(buf)
}

/// Nur die Goldlinien, hell und mit weichem Schein – liegt (in runden Ausschnitten) über dem Hintergrund
fn orient_glow(w: u32, h: u32) -> Image {
    let (sx, sy) = (1920.0 / w as f32, 1080.0 / h as f32);
    let px = sx.max(sy).max(1.0);
    let mut buf = SharedPixelBuffer::<Rgba8Pixel>::new(w, h);
    let out = buf.make_mut_slice();
    for y in 0..h {
        let v = (y as f32 + 0.5) * sy;
        for x in 0..w {
            let u = (x as f32 + 0.5) * sx;
            let (d, _) = star_lines(u - 960.0, v - 540.0);
            let a = (0.9 * smooth((1.2 + 0.5 * px - d) / px) + 0.45 * gauss(d, 4.5)).min(1.0)
                * (0.55 + 0.45 * star_emphasis(u, v));
            out[(y * w + x) as usize] = Rgba8Pixel { r: 255, g: 228, b: 166, a: (a * 255.0 + 0.5) as u8 };
        }
    }
    Image::from_rgba8(buf)
}
