'use strict';
// Mauerbrecher: Schläger mit Stick oder Steuerkreuz, ✕ schießt den Ball ab. Wo der Ball den Schläger trifft,
// bestimmt den Winkel. Gold-Steine lassen immer eine Kapsel fallen: Breiter, Mehr Bälle, Langsamer, Leben.
(() => {
  const { W, H, C } = Sofa;
  const F = { x: 160, y: 150, w: W - 320, h: H - 150 };      // Spielfeld (unten offen)
  const COLS = 12, BW = 118, BH = 38, GAP = 10;
  const BX = (W - (COLS * BW + (COLS - 1) * GAP)) / 2, BY = 196;
  const PY = 986, PH = 22, R = 12;
  const ROW = ['#FF5D73', '#FF9F43', '#FFD34E', '#5BE37D', '#4CC9F0', '#7C8CFF', '#C77DFF'];
  const GOLD = '#FFC940';
  const POWERS = {
    wide: { label: 'B', name: 'Breiter', color: '#5BE37D' },
    multi: { label: 'M', name: 'Mehr Bälle', color: '#4CC9F0' },
    slow: { label: 'L', name: 'Langsamer', color: '#C77DFF' },
    life: { label: '+', name: '+1 Leben', color: '#FF5D73' },
  };
  // . leer · 1 normal · 2 hart (zwei Treffer) · * Gold (Kapsel)
  const LEVELS = [
    ['............', '111111111111', '111111111111', '11111**11111', '111111111111'],
    ['.....11.....', '....1111....', '...111111...', '..11122111..', '.1112**2111.', '111222222111'],
    ['1.1.1.1.1.1.', '.2.2.2.2.2.2', '1.1.1*1.1.1.', '.2.2.2.2.2.2', '1.1.1.1.1.1.'],
    ['222222222222', '2..........2', '2.11111111.2', '2.1**11**1.2', '2.11111111.2', '2..........2', '222222222222'],
    ['.....22.....', '....2112....', '...211112...', '..211**112..', '...211112...', '....2112....', '.....22.....'],
  ];

  let paddle, balls, bricks, caps, level, lives, wideT, slowT, combo, banner, trail;

  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));

  function build() {
    const L = LEVELS[level % LEVELS.length];
    bricks = [];
    L.forEach((row, r) => [...row].forEach((ch, i) => {
      if (ch === '.') return;
      bricks.push({ x: BX + i * (BW + GAP), y: BY + r * (BH + GAP), w: BW, h: BH, hp: ch === '2' ? 2 : 1, gold: ch === '*', color: ROW[r % ROW.length], flash: 0 });
    }));
    banner = { text: `Level ${level + 1}`, t: 0 };
  }

  function baseSpeed() { return Math.min(1000, 700 + level * 45); }

  function newBall() { balls = [{ x: paddle.x, y: PY - R, vx: 0, vy: 0, stuck: true, speed: baseSpeed() }]; }

  function reset() {
    paddle = { x: W / 2, w: 210, vx: 0 };
    level = 0; lives = 3; wideT = 0; slowT = 0; combo = 0; caps = []; trail = [];
    build();
    newBall();
  }

  function launch(b) {
    const a = (Math.random() - 0.5) * 0.6;
    b.stuck = false;
    b.vx = Math.sin(a) * b.speed;
    b.vy = -Math.cos(a) * b.speed;
    Sofa.sound('bounce');
  }

  function setSpeed(b, s) {
    const m = Math.hypot(b.vx, b.vy) || 1;
    b.vx *= s / m; b.vy *= s / m;
    // nie fast waagerecht (sonst pendelt der Ball ewig)
    const min = s * 0.32;
    if (Math.abs(b.vy) < min) { b.vy = Math.sign(b.vy || -1) * min; b.vx = Math.sign(b.vx || 1) * Math.sqrt(s * s - min * min); }
  }

  function hitBrick(k, b) {
    k.hp--;
    k.flash = 0.12;
    combo++;
    const cx = k.x + k.w / 2, cy = k.y + k.h / 2;
    if (k.hp > 0) { Sofa.sound('hit'); Sofa.burst(cx, cy, k.color, 6, 200, 0.3, 6); return; }
    k.dead = true;
    const pts = (k.gold ? 50 : 10) + (combo - 1) * 5;
    Sofa.add(pts);
    if (combo > 2 || k.gold) Sofa.float(cx, cy - 10, '+' + pts, k.gold ? GOLD : k.color);
    Sofa.burst(cx, cy, k.gold ? GOLD : k.color, k.gold ? 30 : 16, 360, 0.55, 8);
    Sofa.sound('brick');
    b.speed = Math.min(1250, b.speed + 7);
    if (k.gold || Math.random() < 0.07) {
      const r = Math.random();
      const kind = r < 0.08 ? 'life' : r < 0.4 ? 'wide' : r < 0.72 ? 'multi' : 'slow';
      caps.push({ x: cx, y: cy, kind });
    }
  }

  function collide(b) {
    // Wände
    if (b.x < F.x + R) { b.x = F.x + R; b.vx = Math.abs(b.vx); Sofa.sound('bounce'); }
    if (b.x > F.x + F.w - R) { b.x = F.x + F.w - R; b.vx = -Math.abs(b.vx); Sofa.sound('bounce'); }
    if (b.y < F.y + R) { b.y = F.y + R; b.vy = Math.abs(b.vy); Sofa.sound('bounce'); }
    // Schläger: Trefferpunkt bestimmt den Winkel (Mitte gerade nach oben, Rand bis 62°)
    const pw = paddle.w;
    if (b.vy > 0 && b.y + R >= PY && b.y - R <= PY + PH && b.x >= paddle.x - pw / 2 - R && b.x <= paddle.x + pw / 2 + R) {
      const rel = clamp((b.x - paddle.x) / (pw / 2), -1, 1);
      const a = rel * 1.08;
      const s = b.speed * (slowT > 0 ? 0.68 : 1);
      b.vx = Math.sin(a) * s;
      b.vy = -Math.cos(a) * s;
      b.y = PY - R;
      combo = 0;
      Sofa.sound('bounce');
      Sofa.burst(b.x, PY, C.fg, 4, 160, 0.25, 5);
    }
    // Steine (pro Teilschritt höchstens einer)
    for (const k of bricks) {
      if (k.dead) continue;
      const nx = clamp(b.x, k.x, k.x + k.w), ny = clamp(b.y, k.y, k.y + k.h);
      if ((b.x - nx) ** 2 + (b.y - ny) ** 2 > R * R) continue;
      const kx = k.x + k.w / 2, ky = k.y + k.h / 2;
      const ox = k.w / 2 + R - Math.abs(b.x - kx), oy = k.h / 2 + R - Math.abs(b.y - ky);
      if (ox < oy) { const s = Math.sign(b.x - kx) || 1; b.vx = s * Math.abs(b.vx); b.x += s * ox; }
      else { const s = Math.sign(b.y - ky) || 1; b.vy = s * Math.abs(b.vy); b.y += s * oy; }
      hitBrick(k, b);
      break;
    }
  }

  function loseLife() {
    lives--;
    combo = 0;
    wideT = 0;
    slowT = 0;
    caps = [];
    Sofa.sound('lose');
    Sofa.shake(22);
    Sofa.burst(paddle.x, PY, C.fg, 30, 500, 0.8, 8);
    if (lives <= 0) { Sofa.over(); return; }
    newBall();
  }

  function update(dt) {
    const pad = Sofa.pad;
    // Schläger: Stick fein (anteilig), Steuerkreuz volle Fahrt
    const m = pad.move();
    paddle.vx = m.x * 1500;
    wideT = Math.max(0, wideT - dt);
    slowT = Math.max(0, slowT - dt);
    const target = wideT > 0 ? 320 : 210;
    paddle.w += (target - paddle.w) * Math.min(1, dt * 8);
    paddle.x = clamp(paddle.x + paddle.vx * dt, F.x + paddle.w / 2, F.x + F.w - paddle.w / 2);

    for (const b of balls) {
      if (b.stuck) {
        b.x = paddle.x; b.y = PY - R;
        if (pad.hit('a')) launch(b);
        continue;
      }
      const s = b.speed * (slowT > 0 ? 0.68 : 1);
      setSpeed(b, s);
      // Teilschritte gegen das Durchtunneln (höchstens 8 px pro Schritt)
      const n = Math.max(1, Math.ceil((s * dt) / 8));
      for (let i = 0; i < n; i++) {
        b.x += (b.vx * dt) / n;
        b.y += (b.vy * dt) / n;
        collide(b);
      }
      if (b.y > H + 40) b.lost = true;
    }
    if (balls.some((b) => !b.stuck)) trail.push(...balls.filter((b) => !b.stuck).map((b) => ({ x: b.x, y: b.y, t: 0 })));
    for (const t of trail) t.t += dt;
    trail = trail.filter((t) => t.t < 0.16);
    balls = balls.filter((b) => !b.lost);
    if (!balls.length) { loseLife(); return; }

    // Kapseln
    for (const c of caps) {
      c.y += 280 * dt;
      if (c.y > PY - 18 && c.y < PY + PH + 18 && Math.abs(c.x - paddle.x) < paddle.w / 2 + 34) {
        c.done = true;
        const p = POWERS[c.kind];
        Sofa.float(c.x, PY - 50, p.name, p.color);
        Sofa.burst(c.x, PY, p.color, 24, 360, 0.6, 8);
        Sofa.sound('power');
        if (c.kind === 'wide') wideT = 14;
        if (c.kind === 'slow') slowT = 10;
        if (c.kind === 'life') lives++;
        if (c.kind === 'multi') {
          const src = balls.find((b) => !b.stuck) || balls[0];
          if (src.stuck) launch(src);
          for (const d of [-0.5, 0.5]) {
            const a = Math.atan2(src.vy, src.vx) + d;
            balls.push({ x: src.x, y: src.y, vx: Math.cos(a) * src.speed, vy: Math.sin(a) * src.speed, stuck: false, speed: src.speed });
          }
        }
      }
      if (c.y > H + 30) c.done = true;
    }
    caps = caps.filter((c) => !c.done);
    for (const k of bricks) k.flash = Math.max(0, k.flash - dt);
    bricks = bricks.filter((k) => !k.dead);
    if (banner) { banner.t += dt; if (banner.t > 1.6) banner = null; }

    // Mauer weg: Bonus und nächstes Level
    if (!bricks.length) {
      const bonus = 500 * (level + 1);
      Sofa.add(bonus);
      Sofa.float(W / 2, 560, `Geschafft  +${Sofa.fmt(bonus)}`, GOLD);
      Sofa.sound('wave');
      level++;
      caps = [];
      build();
      newBall();
    }
  }

  // ---------- Zeichnen ----------

  function brick(c, k) {
    const hard = k.hp > 1;
    c.fillStyle = k.flash > 0 ? C.fg : k.gold ? GOLD : k.color;
    c.globalAlpha = hard || k.gold || k.flash > 0 ? 1 : 0.82;
    Sofa.rrect(c, k.x, k.y, k.w, k.h, 9);
    c.fill();
    c.globalAlpha = 1;
    if (hard) {
      c.fillStyle = C.bg;
      c.globalAlpha = 0.35;
      Sofa.rrect(c, k.x + 8, k.y + 8, k.w - 16, k.h - 16, 5);
      c.fill();
      c.globalAlpha = 1;
    }
    if (k.gold) {
      // Glanzstreifen
      c.fillStyle = 'rgba(255,255,255,0.45)';
      const s = ((Sofa.time * 0.6) % 1) * (k.w + 60) - 30;
      c.save();
      Sofa.rrect(c, k.x, k.y, k.w, k.h, 9);
      c.clip();
      c.beginPath();
      c.moveTo(k.x + s, k.y); c.lineTo(k.x + s + 16, k.y); c.lineTo(k.x + s - 4, k.y + k.h); c.lineTo(k.x + s - 20, k.y + k.h);
      c.fill();
      c.restore();
    }
  }

  function draw(c) {
    c.fillStyle = C.low;
    Sofa.rrect(c, F.x, F.y, F.w, F.h + 60, 28);
    c.fill();
    for (const k of bricks) brick(c, k);
    for (const cp of caps) {
      const p = POWERS[cp.kind];
      c.fillStyle = p.color;
      Sofa.rrect(c, cp.x - 38, cp.y - 17, 76, 34, 17);
      c.fill();
      Sofa.text(p.label, cp.x, cp.y + 1, { size: 24, color: C.bg });
    }
    // Ball-Spur, Bälle, Schläger
    for (const t of trail) {
      c.fillStyle = C.fg;
      c.globalAlpha = 0.25 * (1 - t.t / 0.16);
      c.beginPath(); c.arc(t.x, t.y, R * (1 - t.t / 0.3), 0, Math.PI * 2); c.fill();
    }
    c.globalAlpha = 1;
    c.fillStyle = C.fg;
    for (const b of balls) { c.beginPath(); c.arc(b.x, b.y, R, 0, Math.PI * 2); c.fill(); }
    c.fillStyle = wideT > 0 ? POWERS.wide.color : C.fg;
    Sofa.rrect(c, paddle.x - paddle.w / 2, PY, paddle.w, PH, PH / 2);
    c.fill();
    if (slowT > 0) Sofa.text('Langsam', paddle.x, PY + 50, { size: 20, weight: 400, color: POWERS.slow.color });
    if (balls.some((b) => b.stuck) && Sofa.mode === 'play') {
      Sofa.glyph('a', paddle.x - 20, PY - 90, 40);
    }
    if (banner) {
      const a = banner.t < 0.25 ? banner.t / 0.25 : Math.max(0, 1 - (banner.t - 1.0) / 0.6);
      Sofa.text(banner.text, W / 2, 700, { size: 64, alpha: a * 0.9, spacing: -0.5 });
    }
    // oben mittig: Leben als kleine Schläger
    for (let i = 0; i < lives; i++) {
      c.fillStyle = C.fg;
      Sofa.rrect(c, W / 2 - (lives * 56) / 2 + i * 56 + 6, 80, 44, 12, 6);
      c.fill();
    }
  }

  function cover(c, w, h) {
    const s = w / 532;
    c.fillStyle = C.low;
    Sofa.rrect(c, 24 * s, 24 * s, w - 48 * s, h, 28 * s);
    c.fill();
    const cols = 5, bw = 80 * s, bh = 30 * s, gap = 10 * s;
    const x0 = (w - (cols * bw + (cols - 1) * gap)) / 2;
    const pattern = ['11111', '11*11', '1.1.1', '11.11', '.1.1.'];
    pattern.forEach((row, r) => [...row].forEach((ch, i) => {
      if (ch === '.') return;
      c.fillStyle = ch === '*' ? GOLD : ROW[r];
      c.globalAlpha = ch === '*' ? 1 : 0.85;
      Sofa.rrect(c, x0 + i * (bw + gap), 90 * s + r * (bh + gap), bw, bh, 7 * s);
      c.fill();
    }));
    c.globalAlpha = 1;
    // Flugbahn des Balls
    c.fillStyle = C.fg;
    const pts = [[0.36, 0.86], [0.43, 0.76], [0.5, 0.66], [0.57, 0.56]];
    pts.forEach(([px, py], i) => {
      c.globalAlpha = 0.15 + i * 0.25;
      c.beginPath(); c.arc(px * w, py * h, 13 * s, 0, Math.PI * 2); c.fill();
    });
    c.globalAlpha = 1;
    Sofa.rrect(c, w * 0.22, h * 0.9, w * 0.34, 20 * s, 10 * s);
    c.fill();
    c.globalCompositeOperation = 'lighter';
    for (let i = 0; i < 18; i++) {
      const a = i * 2.39, r = (14 + (i * 23) % 60) * s, q = (6 + (i % 3) * 3) * s;
      c.fillStyle = i % 2 ? ROW[3] : ROW[4];
      c.globalAlpha = 0.5;
      c.fillRect(w * 0.62 + Math.cos(a) * r, h * 0.44 + Math.sin(a) * r, q, q);
    }
    c.globalCompositeOperation = 'source-over';
    c.globalAlpha = 1;
  }

  // nur für Sofa.test (index.html?test)
  const debug = () => ({ paddle: { ...paddle }, balls: balls.map((b) => ({ ...b })), bricks: bricks.length, lives, level, caps: caps.length });
  Sofa.game({
    id: 'mauer',
    name: 'Mauerbrecher',
    accent: GOLD,
    controls: [['move', 'Schläger'], ['a', 'Ball abschießen'], ['start', 'Pause']],
    reset, update, draw, cover, debug,
  });
})();
