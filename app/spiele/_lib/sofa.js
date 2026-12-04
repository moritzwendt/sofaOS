'use strict';
// Gemeinsame Grundlage der eigenen SofaOS-Spiele.
// - Bühne immer 1920 × 1080 (wie SofaOS), skaliert auf das Fenster
// - Controller: über SofaOS (/pad, Server-Sent Events – Xbox und PlayStation, auch per Bluetooth);
//   ohne SofaOS über die Gamepad-API des Browsers oder die Tastatur
// - Ablauf: Countdown → Spiel → Pause (Options/≡) bzw. Ende, Rekorde, Partikel, Töne
// - index.html#cover zeichnet nur das Cover-Bild (für tools\spiele-cover.ps1)
//
// Ein Spiel ruft Sofa.game({ id, name, controls, reset, update(dt), draw(ctx), cover(ctx, w, h) }) auf.

const Sofa = (() => {
  const W = 1920, H = 1080;
  // Farben und Schrift wie SofaOS (ui/theme.slint)
  const C = { bg: '#0D0E12', fg: '#F5F6F8', mid: '#9499A4', low: '#17191F', low2: '#22252D', track: '#30333B', ghost: '#585D68' };
  const FONT = '"Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif';
  const font = (px, weight = 600) => `${weight} ${px}px ${FONT}`;
  const NAMES = ['up', 'down', 'left', 'right', 'a', 'b', 'x', 'y', 'lb', 'rb', 'lt', 'rt', 'start', 'select', 'ls', 'rs'];
  const DIRS = ['up', 'down', 'left', 'right'];
  const viaSofa = /^https?:$/.test(location.protocol);
  const coverMode = location.hash === '#cover';
  // ?test: keine eigene Schleife, Bilder werden von außen weitergeschaltet (Sofa.test – nur zum Prüfen)
  const testMode = new URLSearchParams(location.search).has('test');

  // ---------------- Bühne ----------------
  const style = document.createElement('style');
  style.textContent = 'html,body{margin:0;height:100%;background:#000;overflow:hidden;cursor:none}canvas{display:block}';
  document.head.appendChild(style);
  const canvas = document.createElement('canvas');
  document.body.appendChild(canvas);
  const ctx = canvas.getContext('2d');
  let scale = 1, ox = 0, oy = 0;
  function resize() {
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.max(1, Math.round(innerWidth * dpr));
    canvas.height = Math.max(1, Math.round(innerHeight * dpr));
    canvas.style.width = innerWidth + 'px';
    canvas.style.height = innerHeight + 'px';
    scale = Math.min(canvas.width / W, canvas.height / H);
    ox = (canvas.width - W * scale) / 2;
    oy = (canvas.height - H * scale) / 2;
  }
  addEventListener('resize', resize);
  resize();

  // ---------------- Eingabe ----------------
  // SofaOS schickt bei jeder Änderung: c verbunden, ps PlayStation?, b Tasten-Bits (Reihenfolge NAMES), a Sticks in %
  // latch: seit dem letzten Bild gedrückte Tasten – ein Tipp kürzer als ein Bild geht so nicht verloren
  const sse = { open: false, c: false, ps: false, b: 0, latch: 0, a: [0, 0, 0, 0] };
  if (viaSofa && !coverMode && typeof EventSource !== 'undefined') {
    const es = new EventSource('/pad');
    es.onopen = () => { sse.open = true; };
    es.onerror = () => { sse.open = false; };
    es.onmessage = (e) => {
      try {
        const d = JSON.parse(e.data);
        sse.c = !!d.c; sse.ps = !!d.ps; sse.b = d.b | 0; sse.latch |= sse.b;
        sse.a = Array.isArray(d.a) ? d.a.map((v) => (+v || 0) / 100) : [0, 0, 0, 0];
      } catch { /* kaputte Zeile: ignorieren */ }
    };
  }
  const KEYS = {
    ArrowUp: 'up', KeyW: 'up', ArrowDown: 'down', KeyS: 'down', ArrowLeft: 'left', KeyA: 'left', ArrowRight: 'right', KeyD: 'right',
    Enter: 'a', Space: 'a', KeyK: 'a', Backspace: 'b', KeyL: 'b', KeyJ: 'x', KeyI: 'y', KeyQ: 'lb', KeyE: 'rb',
    Escape: 'start', KeyP: 'start', Tab: 'select',
  };
  const kb = new Set(), kbTap = new Set();
  let source = 'kb';
  addEventListener('keydown', (e) => {
    const n = KEYS[e.code];
    if (!n) return;
    e.preventDefault();
    kb.add(n);
    kbTap.add(n);
    if (!(sse.open && sse.c)) source = 'kb';
  });
  addEventListener('keyup', (e) => { const n = KEYS[e.code]; if (n) { kb.delete(n); e.preventDefault(); } });
  // Standard-Belegung der Gamepad-API
  const GP = ['a', 'b', 'x', 'y', 'lb', 'rb', 'lt', 'rt', 'select', 'start', 'ls', 'rs', 'up', 'down', 'left', 'right'];

  let held = {}, prev = {};
  let lx = 0, ly = 0, rx = 0, ry = 0;
  let stickDir = {};                 // linker Stick als Richtungstaste (mit Hysterese wie in SofaOS)
  const repeatAt = {};               // Tastenwiederholung für Menüs
  let now = 0;

  function poll() {
    prev = held;
    const h = {};
    let a = [0, 0, 0, 0];
    if (sse.open && sse.c) {
      // SofaOS hat den Controller: Tastatur ignorieren (Steam übersetzt den Controller teils in Pfeiltasten)
      const bits = sse.b | sse.latch;
      NAMES.forEach((n, i) => { if (bits & (1 << i)) h[n] = true; });
      a = sse.a;
      source = sse.ps ? 'ps' : 'xbox';
    } else {
      for (const n of kb) h[n] = true;
      for (const n of kbTap) h[n] = true;
      const pads = navigator.getGamepads ? navigator.getGamepads() : [];
      for (const g of pads) {
        if (!g || !g.connected) continue;
        let used = false;
        g.buttons.forEach((b, i) => { if (GP[i] && (b.pressed || b.value > 0.5)) { h[GP[i]] = true; used = true; } });
        const ax = [0, 1, 2, 3].map((i) => +g.axes[i] || 0);
        if (Math.hypot(ax[0], ax[1]) > 0.4 || Math.hypot(ax[2], ax[3]) > 0.4) used = true;
        if (Math.hypot(ax[0], ax[1]) > Math.hypot(a[0], a[1])) { a[0] = ax[0]; a[1] = ax[1]; }
        if (Math.hypot(ax[2], ax[3]) > Math.hypot(a[2], a[3])) { a[2] = ax[2]; a[3] = ax[3]; }
        if (used) source = /054c|dualsense|dualshock|wireless controller/i.test(g.id) ? 'ps' : 'xbox';
      }
    }
    [lx, ly, rx, ry] = a;
    const mag = Math.hypot(lx, ly);
    const sd = {};
    if (mag > 0.55) {
      sd[Math.abs(lx) > Math.abs(ly) ? (lx > 0 ? 'right' : 'left') : (ly > 0 ? 'down' : 'up')] = true;
    } else if (mag >= 0.35) {
      Object.assign(sd, stickDir);
    }
    stickDir = sd;
    for (const d of DIRS) if (sd[d]) h[d] = true;
    held = h;
    sse.latch = 0;
    kbTap.clear();
  }

  /** Gehaltene Tasten gelten als schon gedrückt (nach Fokuswechsel, Menü → Spiel) */
  function sync() { prev = { ...held }; for (const d of DIRS) repeatAt[d] = Infinity; }

  // Richtung mit Radialer Totzone, auf 0…1 neu skaliert
  function axis(x, y, dead = 0.2) {
    const m = Math.hypot(x, y);
    if (m < dead) return { x: 0, y: 0, mag: 0 };
    const s = Math.min(1, (m - dead) / (1 - dead)) / m;
    return { x: x * s, y: y * s, mag: Math.min(1, (m - dead) / (1 - dead)) };
  }

  const pad = {
    down: (n) => !!held[n],
    hit: (n) => !!held[n] && !prev[n],
    /** linker Stick, sonst Steuerkreuz (−1…1) */
    move() {
      const dx = (held.right ? 1 : 0) - (held.left ? 1 : 0), dy = (held.down ? 1 : 0) - (held.up ? 1 : 0);
      const st = axis(lx, ly);
      if (st.mag > 0) return st;
      if (!dx && !dy) return { x: 0, y: 0, mag: 0 };
      const m = Math.hypot(dx, dy);
      return { x: dx / m, y: dy / m, mag: 1 };
    },
    /** rechter Stick */
    aim() { return axis(rx, ry, 0.3); },
    /** Richtung für Menüs: Druck + Wiederholung nach 380 ms alle 110 ms */
    nav() {
      for (const d of DIRS) {
        if (held[d] && !prev[d]) { repeatAt[d] = now + 0.38; return d; }
        if (held[d] && now >= repeatAt[d]) { repeatAt[d] = now + 0.11; return d; }
      }
      return null;
    },
    get kind() { return source; },
  };

  // ---------------- Töne (kleiner Synthesizer, keine Dateien) ----------------
  let ac = null, master = null, noiseBuf = null;
  function audio() {
    if (coverMode) return null;
    try {
      if (!ac) {
        ac = new AudioContext();
        master = ac.createGain();
        master.gain.value = 0.5;
        master.connect(ac.destination);
        noiseBuf = ac.createBuffer(1, ac.sampleRate, ac.sampleRate);
        const d = noiseBuf.getChannelData(0);
        for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1;
      }
      if (ac.state === 'suspended') ac.resume();
      return ac;
    } catch { return null; }
  }
  function tone(f1, f2, dur, type = 'square', vol = 0.12, delay = 0) {
    const a = audio();
    if (!a) return;
    const t = a.currentTime + delay;
    const o = a.createOscillator(), g = a.createGain();
    o.type = type;
    o.frequency.setValueAtTime(f1, t);
    o.frequency.exponentialRampToValueAtTime(Math.max(20, f2), t + dur);
    g.gain.setValueAtTime(vol, t);
    g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
    o.connect(g).connect(master);
    o.start(t);
    o.stop(t + dur + 0.02);
  }
  function noise(dur, vol = 0.25, from = 1800, to = 120) {
    const a = audio();
    if (!a) return;
    const t = a.currentTime;
    const s = a.createBufferSource(), f = a.createBiquadFilter(), g = a.createGain();
    s.buffer = noiseBuf;
    f.type = 'lowpass';
    f.frequency.setValueAtTime(from, t);
    f.frequency.exponentialRampToValueAtTime(to, t + dur);
    g.gain.setValueAtTime(vol, t);
    g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
    s.connect(f).connect(g).connect(master);
    s.start(t, Math.random() * 0.5);
    s.stop(t + dur + 0.02);
  }
  const SOUNDS = {
    blip: () => tone(660, 660, 0.05, 'square', 0.06),
    select: () => { tone(520, 520, 0.05, 'square', 0.07); tone(780, 780, 0.07, 'square', 0.07, 0.05); },
    eat: () => tone(420, 980, 0.09, 'square', 0.09),
    coin: () => { tone(988, 988, 0.06, 'square', 0.08); tone(1319, 1319, 0.14, 'square', 0.08, 0.06); },
    shoot: () => tone(880, 220, 0.06, 'square', 0.025),
    hit: () => tone(300, 90, 0.08, 'sawtooth', 0.08),
    bounce: () => tone(440, 440, 0.04, 'triangle', 0.12),
    brick: () => tone(700 + Math.random() * 300, 500, 0.06, 'square', 0.06),
    boom: () => { noise(0.45, 0.32); tone(140, 40, 0.4, 'sawtooth', 0.12); },
    small: () => noise(0.16, 0.16, 2600, 300),
    power: () => { [523, 659, 784, 1047].forEach((f, i) => tone(f, f, 0.08, 'square', 0.07, i * 0.06)); },
    lose: () => { tone(392, 98, 0.7, 'sawtooth', 0.1); noise(0.5, 0.12, 900, 80); },
    start: () => tone(523, 1047, 0.18, 'square', 0.08),
    tick: () => tone(440, 440, 0.07, 'square', 0.06),
    wave: () => { tone(330, 660, 0.25, 'triangle', 0.12); tone(495, 990, 0.25, 'triangle', 0.08, 0.08); },
  };
  function sound(name) { try { SOUNDS[name] && SOUNDS[name](); } catch { /* Ton ist Nebensache */ } }

  // ---------------- Partikel, schwebende Zahlen, Wackeln ----------------
  const parts = [];
  const floats = [];
  let shakeAmt = 0;
  function burst(x, y, color, n = 16, speed = 420, life = 0.6, size = 7) {
    for (let i = 0; i < n && parts.length < 1600; i++) {
      const ang = Math.random() * Math.PI * 2, sp = speed * (0.25 + Math.random() * 0.75);
      parts.push({ x, y, vx: Math.cos(ang) * sp, vy: Math.sin(ang) * sp, life: life * (0.6 + Math.random() * 0.4), max: life, size: size * (0.5 + Math.random() * 0.7), color });
    }
  }
  function float(x, y, text, color = C.fg) { floats.push({ x, y, text, color, t: 0 }); }
  function shake(a) { shakeAmt = Math.max(shakeAmt, a); }
  function stepFx(dt) {
    for (let i = parts.length - 1; i >= 0; i--) {
      const p = parts[i];
      p.x += p.vx * dt; p.y += p.vy * dt;
      p.vx *= Math.pow(0.04, dt); p.vy *= Math.pow(0.04, dt);
      p.life -= dt;
      if (p.life <= 0) parts.splice(i, 1);
    }
    for (let i = floats.length - 1; i >= 0; i--) { floats[i].t += dt; if (floats[i].t > 0.9) floats.splice(i, 1); }
    shakeAmt = Math.max(0, shakeAmt - dt * 40);
  }
  function drawFx(c) {
    c.save();
    c.globalCompositeOperation = 'lighter';
    for (const p of parts) {
      c.globalAlpha = Math.max(0, p.life / p.max);
      c.fillStyle = p.color;
      const s = p.size * (0.4 + 0.6 * p.life / p.max);
      c.fillRect(p.x - s / 2, p.y - s / 2, s, s);
    }
    c.restore();
    for (const f of floats) {
      text(f.text, f.x, f.y - f.t * 70, { size: 34, color: f.color, alpha: 1 - f.t / 0.9 });
    }
  }

  // ---------------- Zeichnen: Text, Tasten-Symbole, Hinweise ----------------
  function text(s, x, y, o = {}) {
    ctx.save();
    ctx.font = font(o.size || 30, o.weight || 600);
    ctx.fillStyle = o.color || C.fg;
    ctx.textAlign = o.align || 'center';
    ctx.textBaseline = o.baseline || 'middle';
    if (o.alpha !== undefined) ctx.globalAlpha = Math.max(0, o.alpha);
    if (o.spacing) ctx.letterSpacing = o.spacing + 'px';
    ctx.fillText(s, x, y);
    ctx.restore();
  }
  function rrect(c, x, y, w, h, r) {
    c.beginPath();
    c.roundRect(x, y, w, h, r);
  }
  // Beschriftung je Controller (PlayStation zeichnet ✕ ○ □ △ als Formen – wie SofaOS)
  const LABEL = {
    xbox: { a: 'A', b: 'B', x: 'X', y: 'Y', lb: 'LB', rb: 'RB', lt: 'LT', rt: 'RT', start: '≡', select: '⧉', ls: 'LS', rs: 'RS', dpad: '✚', move: 'LS', aim: 'RS' },
    ps: { lb: 'L1', rb: 'R1', lt: 'L2', rt: 'R2', start: 'Options', select: 'Create', ls: 'L3', rs: 'R3', dpad: '✚', move: 'L', aim: 'R' },
    kb: { a: 'Enter', b: '⌫', x: 'J', y: 'I', lb: 'Q', rb: 'E', start: 'Esc', select: 'Tab', ls: 'WASD', rs: '–', dpad: 'Pfeile', move: 'Pfeile', aim: '–' },
  };
  /** Tasten-Symbol in einer runden Fläche; gibt die Breite zurück */
  function glyph(name, x, y, h = 40) {
    const kind = source;
    const shape = kind === 'ps' && 'abxy'.includes(name) && name.length === 1;
    const label = shape ? '' : (LABEL[kind][name] || name.toUpperCase());
    ctx.save();
    ctx.font = font(h * 0.5, 600);
    const w = shape ? h : Math.max(h, ctx.measureText(label).width + h * 0.55);
    ctx.fillStyle = C.low2;
    rrect(ctx, x, y - h / 2, w, h, h / 2);
    ctx.fill();
    ctx.strokeStyle = C.fg;
    ctx.fillStyle = C.fg;
    ctx.lineWidth = h * 0.075;
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    const cx = x + w / 2, r = h * 0.24;
    if (shape) {
      ctx.beginPath();
      if (name === 'a') { ctx.moveTo(cx - r, y - r); ctx.lineTo(cx + r, y + r); ctx.moveTo(cx + r, y - r); ctx.lineTo(cx - r, y + r); }
      if (name === 'b') ctx.arc(cx, y, r, 0, Math.PI * 2);
      if (name === 'x') ctx.rect(cx - r * 0.9, y - r * 0.9, r * 1.8, r * 1.8);
      if (name === 'y') { ctx.moveTo(cx, y - r * 1.1); ctx.lineTo(cx + r * 1.1, y + r * 0.8); ctx.lineTo(cx - r * 1.1, y + r * 0.8); ctx.closePath(); }
      ctx.stroke();
    } else {
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(label, cx, y + h * 0.03);
    }
    ctx.restore();
    return w;
  }
  /** Hinweisleiste unten mittig wie in SofaOS: [[Taste, Bedeutung], …] */
  function hints(list, y = H - 54 - 22) {
    ctx.save();
    ctx.font = font(24, 400);
    const items = list.map(([k, l]) => {
      ctx.font = font(20, 600);
      const label = LABEL[source][k] || '';
      const gw = (source === 'ps' && 'abxy'.includes(k) && k.length === 1) ? 40 : Math.max(40, ctx.measureText(label || k.toUpperCase()).width + 22);
      ctx.font = font(24, 400);
      return { k, l, gw, w: gw + 12 + ctx.measureText(l).width };
    });
    const total = items.reduce((s, i) => s + i.w, 0) + 40 * Math.max(0, items.length - 1);
    let x = (W - total) / 2;
    for (const i of items) {
      glyph(i.k, x, y, 40);
      text(i.l, x + i.gw + 12, y, { size: 24, weight: 400, color: C.mid, align: 'left' });
      x += i.w + 40;
    }
    ctx.restore();
  }
  /** Senkrechte Auswahl (Pause, Ende): Fokus weiß gefüllt wie in SofaOS */
  function menu(items, sel, y) {
    items.forEach((label, i) => {
      const yy = y + i * 88, w = 520, x = (W - w) / 2;
      if (i === sel) {
        ctx.fillStyle = C.fg;
        rrect(ctx, x, yy, w, 76, 38);
        ctx.fill();
      }
      text(label, W / 2, yy + 38, { size: 30, weight: i === sel ? 600 : 400, color: i === sel ? C.bg : C.mid });
    });
  }
  const fmt = (n) => Math.floor(n).toLocaleString('de-DE');

  // ---------------- Rekorde ----------------
  async function loadRecord(id) {
    if (viaSofa) {
      try { const r = await fetch(`/rekord?spiel=${encodeURIComponent(id)}`); if (r.ok) return +(await r.text()) || 0; } catch { /* lokal weiter */ }
    }
    return +(localStorage.getItem('rekord:' + id) || 0);
  }
  async function saveRecord(id, s) {
    let best = Math.max(s, +(localStorage.getItem('rekord:' + id) || 0));
    try { localStorage.setItem('rekord:' + id, String(best)); } catch { /* egal */ }
    if (viaSofa) {
      try { const r = await fetch(`/rekord?spiel=${encodeURIComponent(id)}&punkte=${Math.floor(s)}`); if (r.ok) best = +(await r.text()) || best; } catch { /* lokal reicht */ }
    }
    return best;
  }

  // ---------------- Ablauf ----------------
  let def = null;
  let mode = 'ready';          // ready → play → (pause) → over
  let modeT = 0;
  let sel = 0;
  let score = 0, record = 0, recordBefore = 0, newRecord = false;
  let time = 0;

  const PAUSE = ['Weiter', 'Neu starten', 'Zurück zu SofaOS'];
  const OVER = ['Nochmal', 'Zurück zu SofaOS'];

  function quit() {
    sound('select');
    if (viaSofa) fetch('/ende').catch(() => {});
    else history.back();
  }
  function restart() {
    score = 0;
    newRecord = false;
    parts.length = 0;
    floats.length = 0;
    def.reset();
    mode = 'ready';
    modeT = 2;   // Nochmal: kürzerer Countdown
    sync();
  }
  function openPause() { if (mode === 'play' || mode === 'ready') { mode = 'pause'; sel = 0; sync(); sound('blip'); } }
  function resume() { mode = 'ready'; modeT = 1; sync(); }

  function over(final) {
    if (mode !== 'play') return;
    score = Math.floor(final ?? score);
    mode = 'over';
    modeT = 0;
    sel = 0;
    newRecord = score > recordBefore && score > 0;
    saveRecord(def.id, score).then((r) => { record = r; });
    sync();
  }

  function step(dt) {
    switch (mode) {
      case 'ready': {
        const before = Math.ceil(modeT);
        modeT -= dt;
        if (Math.ceil(modeT) !== before && modeT > 0) sound('tick');
        if (pad.hit('start')) { openPause(); break; }
        if (modeT <= 0) { mode = 'play'; sound('start'); }
        break;
      }
      case 'play':
        if (pad.hit('start')) { openPause(); break; }
        def.update(dt);
        break;
      case 'pause': {
        const d = pad.nav();
        if (d === 'up' || d === 'down') { sel = (sel + (d === 'down' ? 1 : PAUSE.length - 1)) % PAUSE.length; sound('blip'); }
        if (pad.hit('b') || pad.hit('start')) { resume(); break; }
        if (pad.hit('a')) {
          sound('select');
          if (sel === 0) resume(); else if (sel === 1) restart(); else quit();
        }
        break;
      }
      case 'over': {
        modeT += dt;
        if (modeT < 0.8) break;   // kurz durchatmen, damit niemand aus Versehen weiterdrückt
        const d = pad.nav();
        if (d === 'up' || d === 'down') { sel = 1 - sel; sound('blip'); }

        if (pad.hit('a')) { sound('select'); if (sel === 0) restart(); else quit(); }
        break;
      }
    }
    if (mode !== 'pause') stepFx(dt);
  }

  function hud() {
    text(fmt(score), 96, 86, { size: 46, align: 'left', spacing: -0.4 });
    const best = Math.max(record, score);
    if (best > 0) text(`Rekord ${fmt(best)}`, W - 96, 86, { size: 24, weight: 400, color: C.mid, align: 'right' });
  }

  function overlay() {
    if (mode === 'play') return;
    ctx.fillStyle = 'rgba(13,14,18,0.72)';
    ctx.fillRect(0, 0, W, H);
    if (mode === 'ready') {
      const n = Math.max(1, Math.ceil(modeT));
      const p = modeT - Math.floor(modeT);
      text(def.name, W / 2, 330, { size: 46, spacing: -0.4 });
      text(String(n), W / 2, 520, { size: 150 + p * 40, alpha: 0.35 + p * 0.65 });
      hints((typeof def.controls === 'function' ? def.controls(source) : def.controls) || []);
    } else if (mode === 'pause') {
      text('Pause', W / 2, 300, { size: 46, spacing: -0.4 });
      menu(PAUSE, sel, 420);
      hints([['a', 'Auswählen'], ['b', 'Weiter']]);
    } else if (mode === 'over') {
      const a = Math.min(1, modeT / 0.4);
      ctx.globalAlpha = a;
      text(fmt(score), W / 2, 330, { size: 130, spacing: -1 });
      if (newRecord) text('Neuer Rekord', W / 2, 440, { size: 30, color: def.accent || C.fg });
      else text(record > 0 ? `Rekord ${fmt(record)}` : 'Punkte', W / 2, 440, { size: 30, weight: 400, color: C.mid });
      menu(OVER, sel, 540);
      ctx.globalAlpha = 1;
      if (modeT >= 0.8) hints([['a', 'Auswählen']]);
    }
  }

  let last = 0;
  function advance(dt) {
    now += dt;
    time += dt;
    poll();
    step(dt);
  }

  function frame(t) {
    advance(last ? Math.min(0.05, (t - last) / 1000) : 1 / 60);
    last = t;
    render();
    requestAnimationFrame(frame);
  }

  function render() {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.fillStyle = '#000';
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.setTransform(scale, 0, 0, scale, ox, oy);
    ctx.save();
    ctx.beginPath();
    ctx.rect(0, 0, W, H);
    ctx.clip();
    ctx.fillStyle = C.bg;
    ctx.fillRect(0, 0, W, H);
    ctx.save();
    if (shakeAmt > 0 && mode !== 'pause') ctx.translate((Math.random() - 0.5) * shakeAmt, (Math.random() - 0.5) * shakeAmt);
    def.draw(ctx);
    drawFx(ctx);
    ctx.restore();
    hud();
    overlay();
    ctx.restore();
  }

  // Fenster verliert den Fokus (PS-Taste, Umschalter): pausieren; zurück: gehaltene Tasten nicht als neu werten
  if (!testMode) {
    addEventListener('blur', () => { kb.clear(); openPause(); });
    document.addEventListener('visibilitychange', () => { if (document.hidden) openPause(); });
  }
  addEventListener('focus', () => sync());

  function game(d) {
    def = d;
    document.title = d.name;
    if (coverMode) {
      // Cover: Fenstergröße = Bildgröße (tools\spiele-cover.ps1), ohne Schleife und ohne Controller.
      // Bei jeder Größenänderung neu zeichnen – die leert die Fläche, und headless kommt die Größe evtl. erst später.
      const paint = () => {
        resize();
        ctx.setTransform(1, 0, 0, 1, 0, 0);
        ctx.fillStyle = C.bg;
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        d.cover(ctx, canvas.width, canvas.height);
      };
      addEventListener('resize', paint);
      paint();
      requestAnimationFrame(paint);
      return;
    }
    d.reset();
    mode = 'ready';
    modeT = 3;
    loadRecord(d.id).then((r) => { recordBefore = r; record = Math.max(record, r); });
    if (testMode) { render(); return; }
    requestAnimationFrame(frame);
  }

  return {
    W, H, C, font, text, rrect, glyph, hints, fmt,
    pad, sound, burst, float, shake, over, game,
    get mode() { return mode; },
    get time() { return time; },
    get score() { return score; },
    set score(v) { score = Math.max(0, Math.floor(v)); },
    add(n) { score += Math.floor(n); },
    // nur mit ?test: Sekunden in 60-Hz-Bildern ablaufen lassen, Tasten halten/loslassen (Namen wie NAMES)
    test: testMode ? {
      run(sec) { for (let i = 0; i < Math.round(sec * 60); i++) advance(1 / 60); render(); return { mode, score }; },
      hold(...n) { n.forEach((x) => { kb.add(x); kbTap.add(x); }); },
      free(...n) { n.forEach((x) => kb.delete(x)); },
      tap(n) { kb.add(n); kbTap.add(n); advance(1 / 60); kb.delete(n); advance(1 / 60); render(); return { mode, score }; },
      get state() { return def.debug ? def.debug() : null; },
    } : undefined,
  };
})();
