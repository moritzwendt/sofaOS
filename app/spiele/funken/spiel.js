'use strict';
// Funkenflug: linker Stick fliegt, rechter Stick zielt und feuert (ohne rechten Stick: ✕ halten = Auto-Ziel).
// ○ = Schockwelle (begrenzt). Gegner kommen in Wellen, jede etwas größer und schneller.
(() => {
  const { W, H, C } = Sofa;
  const A = { x: 48, y: 136, w: W - 96, h: H - 136 - 44 };   // Arena
  const SHIP = '#38E1FF', SHOT = '#E6FBFF', POWER = '#5BE37D';
  const KINDS = {
    drifter: { color: '#FF4D8D', r: 22, hp: 1, speed: 160, pts: 50 },
    dart: { color: '#FF9F1C', r: 20, hp: 1, speed: 560, pts: 100 },
    rock: { color: '#9B7BFF', r: 40, hp: 6, speed: 85, pts: 200 },
    shard: { color: '#C9B8FF', r: 13, hp: 1, speed: 250, pts: 30 },
  };

  let ship, bullets, enemies, pending, drops, rings, spawnList, spawnT, wave, waveT, banner;
  let lives, bombs, mult, kills, fireT, spread, nextLife, dead;

  const rnd = (a, b) => a + Math.random() * (b - a);
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const dist = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);
  const angLerp = (a, b, t) => a + Math.atan2(Math.sin(b - a), Math.cos(b - a)) * t;

  function reset() {
    ship = { x: W / 2, y: A.y + A.h / 2, vx: 0, vy: 0, ang: -Math.PI / 2, inv: 0 };
    bullets = []; enemies = []; pending = []; drops = []; rings = [];
    spawnList = []; spawnT = 0; wave = 0; waveT = 0.6; banner = null;
    lives = 3; bombs = 2; mult = 1; kills = 0; fireT = 0; spread = 0; nextLife = 25000; dead = false;
  }

  function speedScale() { return Math.min(1.6, 1 + (wave - 1) * 0.045); }

  function startWave() {
    wave++;
    const n = 5 + wave * 3;
    spawnList = [];
    for (let i = 0; i < n; i++) {
      const r = Math.random();
      let k = 'drifter';
      if (wave >= 2 && r < 0.3) k = 'dart';
      if (wave >= 3 && r > 0.88) k = 'rock';
      spawnList.push(k);
    }
    spawnT = 0.4;
    banner = { text: `Welle ${wave}`, t: 0 };
    if (wave > 1 && wave % 3 === 1 && bombs < 3) { bombs++; Sofa.float(W / 2, 220, '+1 Schockwelle', C.fg); }
    Sofa.sound('wave');
  }

  function spawnPoint() {
    for (let i = 0; i < 30; i++) {
      const p = { x: rnd(A.x + 60, A.x + A.w - 60), y: rnd(A.y + 60, A.y + A.h - 60) };
      if (dist(p, ship) > 460) return p;
    }
    return { x: ship.x < W / 2 ? A.x + A.w - 80 : A.x + 80, y: rnd(A.y + 80, A.y + A.h - 80) };
  }

  function makeEnemy(k, x, y, vx = 0, vy = 0) {
    const d = KINDS[k];
    enemies.push({ k, x, y, vx, vy, hp: d.hp, r: d.r, ang: Math.random() * 6, spin: rnd(-2, 2), t: rnd(0, 1), dash: 0 });
  }

  function nearest() {
    let best = null, bd = Infinity;
    for (const e of enemies) { const d = dist(e, ship); if (d < bd) { bd = d; best = e; } }
    return best;
  }

  function shoot(a) {
    const angles = spread > 0 ? [a - 0.13, a, a + 0.13] : [a];
    for (const b of angles) {
      bullets.push({ x: ship.x + Math.cos(a) * 24, y: ship.y + Math.sin(a) * 24, vx: Math.cos(b) * 1350, vy: Math.sin(b) * 1350, life: 0.9 });
    }
    Sofa.sound('shoot');
  }

  function kill(e, give = true) {
    const d = KINDS[e.k];
    if (give) {
      const pts = d.pts * mult;
      Sofa.add(pts);
      Sofa.float(e.x, e.y - 24, '+' + pts, d.color);
      kills++;
      if (kills % 12 === 0 && mult < 8) { mult++; Sofa.float(ship.x, ship.y - 46, `×${mult}`, C.fg); Sofa.sound('coin'); }
      if (Math.random() < 0.045 && drops.length < 2) drops.push({ x: e.x, y: e.y, t: 9 });
    }
    Sofa.burst(e.x, e.y, d.color, e.k === 'rock' ? 46 : 20, e.k === 'rock' ? 560 : 400, 0.7, 8);
    if (e.k === 'rock') {
      Sofa.sound('boom');
      Sofa.shake(10);
      for (let i = 0; i < 3; i++) {
        const a = Math.random() * 6.28;
        makeEnemy('shard', e.x, e.y, Math.cos(a) * 320, Math.sin(a) * 320);
      }
    } else {
      Sofa.sound('small');
    }
    if (Sofa.score >= nextLife) { nextLife += 25000; lives++; Sofa.float(ship.x, ship.y - 70, '+1 Leben', SHIP); Sofa.sound('power'); }
  }

  function hurt() {
    lives--;
    mult = 1;
    kills = 0;
    Sofa.sound('boom');
    Sofa.shake(34);
    Sofa.burst(ship.x, ship.y, SHIP, 70, 700, 1.0, 10);
    Sofa.burst(ship.x, ship.y, C.fg, 30, 420, 0.8, 7);
    for (const e of enemies) if (dist(e, ship) < 380) { e.dead = true; kill(e, false); }
    enemies = enemies.filter((e) => !e.dead);
    rings.push({ x: ship.x, y: ship.y, r: 0, max: 380, t: 0 });
    if (lives <= 0) { dead = true; Sofa.over(); return; }
    ship.inv = 2.2;
  }

  function bomb() {
    bombs--;
    Sofa.sound('boom');
    Sofa.sound('wave');
    Sofa.shake(20);
    rings.push({ x: ship.x, y: ship.y, r: 0, max: 460, t: 0 });
    for (const e of enemies) if (dist(e, ship) < 460) { e.dead = true; kill(e); }
    enemies = enemies.filter((e) => !e.dead);
    pending = pending.filter((p) => dist(p, ship) >= 460);
  }

  function update(dt) {
    const pad = Sofa.pad;
    // Schiff
    const m = pad.move();
    ship.vx += (m.x * 580 - ship.vx) * Math.min(1, dt * 12);
    ship.vy += (m.y * 580 - ship.vy) * Math.min(1, dt * 12);
    ship.x = clamp(ship.x + ship.vx * dt, A.x + 26, A.x + A.w - 26);
    ship.y = clamp(ship.y + ship.vy * dt, A.y + 26, A.y + A.h - 26);
    ship.inv = Math.max(0, ship.inv - dt);
    if (m.mag > 0.3 && Math.random() < dt * 40) {
      Sofa.burst(ship.x - Math.cos(ship.ang) * 18, ship.y - Math.sin(ship.ang) * 18, SHIP, 1, 90, 0.3, 5);
    }
    // Zielen + Feuer
    const aim = pad.aim();
    let fire = null;
    if (aim.mag > 0) fire = Math.atan2(aim.y, aim.x);
    else if (pad.down('a') || pad.down('rt')) {
      const e = nearest();
      fire = e ? Math.atan2(e.y - ship.y, e.x - ship.x) : ship.ang;
    }
    if (fire !== null) ship.ang = fire;
    else if (m.mag > 0.2) ship.ang = angLerp(ship.ang, Math.atan2(m.y, m.x), Math.min(1, dt * 10));
    fireT -= dt;
    spread = Math.max(0, spread - dt);
    // mit dem rechten Stick schneller als mit dem Auto-Ziel
    if (fire !== null && fireT <= 0) { fireT = aim.mag > 0 ? 0.105 : 0.15; shoot(fire); }
    if (pad.hit('b') && bombs > 0) bomb();

    // Schüsse
    for (const b of bullets) {
      b.x += b.vx * dt; b.y += b.vy * dt; b.life -= dt;
      if (b.x < A.x || b.x > A.x + A.w || b.y < A.y || b.y > A.y + A.h) {
        b.life = 0;
        Sofa.burst(clamp(b.x, A.x, A.x + A.w), clamp(b.y, A.y, A.y + A.h), SHOT, 2, 140, 0.25, 4);
      }
    }

    // Wellen und Ankündigungen
    if (!spawnList.length && !pending.length && !enemies.length) {
      waveT -= dt;
      if (waveT <= 0) { startWave(); waveT = 1.6; }
    }
    if (spawnList.length) {
      spawnT -= dt;
      if (spawnT <= 0) {
        spawnT = Math.max(0.16, 0.5 - wave * 0.025);
        const k = spawnList.shift();
        pending.push({ k, ...spawnPoint(), t: 0.85 });
      }
    }
    for (const p of pending) { p.t -= dt; if (p.t <= 0) makeEnemy(p.k, p.x, p.y); }
    pending = pending.filter((p) => p.t > 0);

    // Gegner
    const sc = speedScale();
    for (const e of enemies) {
      const d = KINDS[e.k];
      e.t += dt;
      e.ang += e.spin * dt;
      const to = Math.atan2(ship.y - e.y, ship.x - e.x);
      if (e.k === 'dart') {
        // abwechselnd zielen (stehen) und vorschießen
        e.dash -= dt;
        if (e.dash <= -0.65) { e.dash = 0.6; e.vx = Math.cos(to) * d.speed * sc; e.vy = Math.sin(to) * d.speed * sc; e.ang = to; }
        if (e.dash <= 0) { e.vx *= Math.pow(0.02, dt); e.vy *= Math.pow(0.02, dt); e.ang = angLerp(e.ang, to, Math.min(1, dt * 6)); }
      } else {
        const wob = e.k === 'drifter' ? Math.sin(e.t * 3) * 0.6 : 0;
        const tx = Math.cos(to + wob) * d.speed * sc, ty = Math.sin(to + wob) * d.speed * sc;
        const k = e.k === 'shard' ? 2.5 : 1.4;
        e.vx += (tx - e.vx) * Math.min(1, dt * k);
        e.vy += (ty - e.vy) * Math.min(1, dt * k);
      }
      e.x += e.vx * dt; e.y += e.vy * dt;
      if (e.x < A.x + e.r || e.x > A.x + A.w - e.r) { e.vx = -e.vx; e.x = clamp(e.x, A.x + e.r, A.x + A.w - e.r); }
      if (e.y < A.y + e.r || e.y > A.y + A.h - e.r) { e.vy = -e.vy; e.y = clamp(e.y, A.y + e.r, A.y + A.h - e.r); }
    }

    // Treffer
    for (const b of bullets) {
      if (b.life <= 0) continue;
      for (const e of enemies) {
        if (e.dead || Math.hypot(b.x - e.x, b.y - e.y) > e.r + 7) continue;
        b.life = 0;
        e.hp--;
        e.vx += b.vx * 0.04; e.vy += b.vy * 0.04;
        if (e.hp <= 0) { e.dead = true; kill(e); }
        else { Sofa.burst(b.x, b.y, KINDS[e.k].color, 4, 220, 0.3, 5); Sofa.sound('hit'); }
        break;
      }
    }
    bullets = bullets.filter((b) => b.life > 0);
    enemies = enemies.filter((e) => !e.dead);
    if (ship.inv <= 0) {
      for (const e of enemies) if (dist(e, ship) < e.r + 15) { hurt(); break; }
    }

    // Verstärkung: drei Schüsse gleichzeitig
    for (const d of drops) {
      d.t -= dt;
      if (dist(d, ship) < 44) {
        d.t = 0;
        spread = 10;
        Sofa.float(ship.x, ship.y - 50, 'Dreifach', POWER);
        Sofa.burst(d.x, d.y, POWER, 24, 360, 0.6, 8);
        Sofa.sound('power');
      }
    }
    drops = drops.filter((d) => d.t > 0);
    for (const r of rings) { r.t += dt; r.r = r.max * Math.min(1, r.t / 0.45); }
    rings = rings.filter((r) => r.t < 0.6);
    if (banner) { banner.t += dt; if (banner.t > 1.8) banner = null; }
  }

  // ---------- Zeichnen ----------

  // weiches Leuchten ohne shadowBlur: breiter, blasser Strich unter dem scharfen
  function glow(c, color, w, path) {
    c.strokeStyle = color;
    c.globalAlpha = 0.22; c.lineWidth = w * 3.2; path(); c.stroke();
    c.globalAlpha = 1; c.lineWidth = w; path(); c.stroke();
  }

  function shipPath(c, x, y, a, s) {
    const p = (dx, dy) => [x + (Math.cos(a) * dx - Math.sin(a) * dy) * s, y + (Math.sin(a) * dx + Math.cos(a) * dy) * s];
    return () => {
      c.beginPath();
      c.moveTo(...p(24, 0)); c.lineTo(...p(-16, 15)); c.lineTo(...p(-9, 0)); c.lineTo(...p(-16, -15)); c.closePath();
    };
  }

  function poly(c, x, y, r, n, a) {
    return () => {
      c.beginPath();
      for (let i = 0; i < n; i++) { const t = a + (i / n) * Math.PI * 2; c[i ? 'lineTo' : 'moveTo'](x + Math.cos(t) * r, y + Math.sin(t) * r); }
      c.closePath();
    };
  }

  function drawEnemy(c, e) {
    const d = KINDS[e.k];
    c.lineJoin = 'round';
    if (e.k === 'drifter') {
      const r = e.r * (0.9 + 0.1 * Math.sin(e.t * 6));
      glow(c, d.color, 4, () => { c.beginPath(); c.arc(e.x, e.y, r, 0, Math.PI * 2); });
      c.fillStyle = d.color; c.beginPath(); c.arc(e.x, e.y, 6, 0, Math.PI * 2); c.fill();
    } else if (e.k === 'dart') {
      const a = e.ang;
      glow(c, d.color, 4, () => {
        c.beginPath();
        c.moveTo(e.x + Math.cos(a) * 26, e.y + Math.sin(a) * 26);
        c.lineTo(e.x + Math.cos(a + 2.2) * 18, e.y + Math.sin(a + 2.2) * 18);
        c.lineTo(e.x - Math.cos(a) * 10, e.y - Math.sin(a) * 10);
        c.lineTo(e.x + Math.cos(a - 2.2) * 18, e.y + Math.sin(a - 2.2) * 18);
        c.closePath();
      });
    } else if (e.k === 'rock') {
      glow(c, d.color, 5, poly(c, e.x, e.y, e.r, 6, e.ang));
      c.globalAlpha = 0.5;
      c.lineWidth = 3;
      poly(c, e.x, e.y, e.r * (0.2 + 0.5 * e.hp / d.hp), 6, -e.ang)();
      c.stroke();
      c.globalAlpha = 1;
    } else {
      glow(c, d.color, 3, poly(c, e.x, e.y, e.r, 3, e.ang * 3));
    }
  }

  function arena(c, x, y, w, h) {
    c.fillStyle = C.low;
    Sofa.rrect(c, x, y, w, h, 28);
    c.fill();
    c.save();
    Sofa.rrect(c, x, y, w, h, 28);
    c.clip();
    c.strokeStyle = C.low2;
    c.lineWidth = 2;
    c.beginPath();
    for (let gx = x + 96; gx < x + w - 8; gx += 96) { c.moveTo(gx, y); c.lineTo(gx, y + h); }
    for (let gy = y + 96; gy < y + h - 8; gy += 96) { c.moveTo(x, gy); c.lineTo(x + w, gy); }
    c.stroke();
    c.restore();
  }

  function draw(c) {
    arena(c, A.x, A.y, A.w, A.h);
    c.save();
    c.beginPath();
    c.roundRect(A.x, A.y, A.w, A.h, 28);
    c.clip();
    c.lineCap = 'round';
    // Ankündigungen: Ring zieht sich zusammen
    for (const p of pending) {
      const d = KINDS[p.k];
      c.strokeStyle = d.color;
      c.globalAlpha = 0.25 + 0.5 * (1 - p.t / 0.85);
      c.lineWidth = 3;
      c.beginPath();
      c.arc(p.x, p.y, d.r + 40 * (p.t / 0.85), 0, Math.PI * 2);
      c.stroke();
    }
    c.globalAlpha = 1;
    for (const d of drops) {
      const s = 1 + 0.15 * Math.sin(Sofa.time * 8);
      c.globalAlpha = d.t < 2 ? (Math.sin(Sofa.time * 20) > 0 ? 1 : 0.3) : 1;
      glow(c, POWER, 4, poly(c, d.x, d.y, 16 * s, 4, Sofa.time * 2));
      c.globalAlpha = 1;
    }
    for (const e of enemies) drawEnemy(c, e);
    c.strokeStyle = spread > 0 ? POWER : SHOT;
    c.lineWidth = 5;
    for (const b of bullets) {
      const k = 0.014;
      c.beginPath(); c.moveTo(b.x - b.vx * k, b.y - b.vy * k); c.lineTo(b.x, b.y); c.stroke();
    }
    for (const r of rings) {
      c.strokeStyle = C.fg;
      c.globalAlpha = Math.max(0, 1 - r.t / 0.6);
      c.lineWidth = 10;
      c.beginPath(); c.arc(r.x, r.y, r.r, 0, Math.PI * 2); c.stroke();
    }
    c.globalAlpha = 1;
    const blink = ship.inv > 0 && Math.sin(Sofa.time * 30) < 0;
    if (!dead && !blink) {
      c.fillStyle = 'rgba(56,225,255,0.18)';
      shipPath(c, ship.x, ship.y, ship.ang, 1)();
      c.fill();
      glow(c, SHIP, 4, shipPath(c, ship.x, ship.y, ship.ang, 1));
    }
    if (banner) {
      const a = banner.t < 0.3 ? banner.t / 0.3 : Math.max(0, 1 - (banner.t - 1.2) / 0.6);
      Sofa.text(banner.text, W / 2, A.y + A.h / 2 - 160, { size: 64, alpha: a * 0.9, spacing: -0.5 });
    }
    c.restore();
    hud(c);
  }

  // oben mittig: Leben (Schiffe), Welle, Schockwellen (Ringe), Multiplikator
  function hud(c) {
    const y = 86;
    Sofa.text(`Welle ${Math.max(1, wave)}`, W / 2, y, { size: 24, weight: 400, color: C.mid });
    for (let i = 0; i < lives; i++) {
      c.strokeStyle = SHIP; c.lineWidth = 3; c.lineJoin = 'round';
      shipPath(c, W / 2 - 110 - i * 40, y, -Math.PI / 2, 0.62)();
      c.stroke();
    }
    for (let i = 0; i < bombs; i++) {
      c.strokeStyle = C.fg; c.lineWidth = 3;
      c.beginPath(); c.arc(W / 2 + 110 + i * 36, y, 11, 0, Math.PI * 2); c.stroke();
    }
    if (mult > 1) Sofa.text(`×${mult}`, W / 2 + 110 + Math.max(bombs, 1) * 36 + 20, y, { size: 30, align: 'left' });
  }

  function cover(c, w, h) {
    arena(c, 24, 24, w - 48, h - 48);
    c.lineCap = 'round';
    c.lineJoin = 'round';
    const s = w / 532;
    const sx = w * 0.42, sy = h * 0.66, a = -1.05;
    c.strokeStyle = SHOT; c.lineWidth = 6 * s;
    for (let i = 0; i < 4; i++) {
      const d = 60 * s + i * 62 * s;
      c.beginPath(); c.moveTo(sx + Math.cos(a) * d, sy + Math.sin(a) * d); c.lineTo(sx + Math.cos(a) * (d + 24 * s), sy + Math.sin(a) * (d + 24 * s)); c.stroke();
    }
    c.fillStyle = 'rgba(56,225,255,0.18)';
    c.save(); c.translate(sx, sy); c.scale(1.9 * s, 1.9 * s); c.translate(-sx, -sy);
    shipPath(c, sx, sy, a, 1)(); c.fill();
    glow(c, SHIP, 3.2, shipPath(c, sx, sy, a, 1));
    c.restore();
    const e = (k, x, y, ang) => drawEnemy(c, { k, x: x * w, y: y * h, ang, t: 0, hp: KINDS[k].hp, r: KINDS[k].r * 1.5 * s });
    e('rock', 0.68, 0.24, 0.3);
    e('drifter', 0.24, 0.3, 0);
    e('dart', 0.75, 0.55, 2.6);
    e('shard', 0.3, 0.12, 0.8);
    c.save();
    c.globalCompositeOperation = 'lighter';
    const col = KINDS.drifter.color;
    for (let i = 0; i < 26; i++) {
      const t = i * 2.39, r = (20 + (i * 37) % 90) * s;
      c.fillStyle = i % 3 ? col : C.fg;
      c.globalAlpha = 0.4 + (i % 5) * 0.12;
      const q = (6 + (i % 4) * 2) * s;
      c.fillRect(w * 0.6 + Math.cos(t) * r - q / 2, h * 0.4 + Math.sin(t) * r - q / 2, q, q);
    }
    c.restore();
  }

  // nur für Sofa.test (index.html?test)
  const debug = () => ({ ship: { ...ship }, enemies: enemies.length, pending: pending.length, wave, lives, bombs, mult, bullets: bullets.length });
  Sofa.game({
    id: 'funken',
    name: 'Funkenflug',
    accent: SHIP,
    controls: (kind) => kind === 'kb'
      ? [['move', 'Fliegen'], ['a', 'Feuer (zielt selbst)'], ['b', 'Schockwelle'], ['start', 'Pause']]
      : [['move', 'Fliegen'], ['aim', 'Zielen und feuern'], ['b', 'Schockwelle'], ['start', 'Pause']],
    reset, update, draw, cover, debug,
  });
})();
