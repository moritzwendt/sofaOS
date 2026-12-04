'use strict';
// Schlange: Steuerkreuz oder linker Stick lenkt, ✕ halten = Tempo (doppelte Punkte).
// Goldene Happen tauchen kurz auf: +50 und die Schlange wächst um drei.
(() => {
  const { W, C } = Sofa;
  const COLS = 32, ROWS = 16, CELL = 54;
  const X0 = (W - COLS * CELL) / 2, Y0 = 160;
  const ACCENT = '#5BE37D', GOLD = '#FFC940';
  const DIR = { up: [0, -1], down: [0, 1], left: [-1, 0], right: [1, 0] };

  let body, prevBody, dir, queue, acc, interval, iv, food, gold, eaten, dead, grow, boost;

  const rnd = (n) => Math.floor(Math.random() * n);
  const cx = (x) => X0 + x * CELL + CELL / 2;
  const cy = (y) => Y0 + y * CELL + CELL / 2;
  const lerp = (a, b, t) => a + (b - a) * t;

  /** freies Feld (nicht auf Schlange oder Happen) */
  function free() {
    const occ = new Set(body.map(([x, y]) => x + ',' + y));
    if (food) occ.add(food.x + ',' + food.y);
    if (gold) occ.add(gold.x + ',' + gold.y);
    for (let i = 0; i < 400; i++) {
      const x = rnd(COLS), y = rnd(ROWS);
      if (!occ.has(x + ',' + y)) return { x, y };
    }
    for (let y = 0; y < ROWS; y++) for (let x = 0; x < COLS; x++) if (!occ.has(x + ',' + y)) return { x, y };
    return null;
  }

  function reset() {
    const y = ROWS >> 1;
    body = [[9, y], [8, y], [7, y], [6, y]];
    prevBody = body.map((s) => s.slice());
    dir = [1, 0];
    queue = [];
    acc = 0;
    interval = 0.13;
    iv = interval;
    eaten = 0;
    dead = false;
    grow = 0;
    boost = false;
    gold = null;
    food = null;
    food = free();
  }

  function die() {
    dead = true;
    Sofa.sound('lose');
    Sofa.shake(28);
    body.forEach(([x, y], i) => { if (i % 2 === 0) Sofa.burst(cx(x), cy(y), i === 0 ? C.fg : C.mid, 6, 280, 0.8, 8); });
    Sofa.over();
  }

  function tick() {
    // nächste gültige Richtung aus dem Puffer (nie direkt umkehren)
    while (queue.length) {
      const d = DIR[queue.shift()];
      const same = d[0] === dir[0] && d[1] === dir[1], back = d[0] === -dir[0] && d[1] === -dir[1];
      if (!same && !back) { dir = d; break; }
    }
    const old = body.map((s) => s.slice());
    const [hx, hy] = body[0];
    const nx = hx + dir[0], ny = hy + dir[1];
    // das Schwanzende rückt im selben Schritt weiter – dorthin darf der Kopf (außer beim Wachsen)
    const last = body.length - 1;
    const self = body.some(([x, y], i) => x === nx && y === ny && !(grow === 0 && i === last));
    if (nx < 0 || ny < 0 || nx >= COLS || ny >= ROWS || self) { die(); return; }
    body.unshift([nx, ny]);
    if (grow > 0) grow--; else body.pop();
    prevBody = old;

    if (food && nx === food.x && ny === food.y) {
      const pts = boost ? 20 : 10;
      Sofa.add(pts);
      Sofa.float(cx(nx), cy(ny) - 30, '+' + pts, ACCENT);
      Sofa.burst(cx(nx), cy(ny), ACCENT, 16, 320, 0.5, 8);
      Sofa.sound('eat');
      grow += 1;
      eaten++;
      interval = Math.max(0.062, interval - 0.0032);
      food = free();
      if (!food) { Sofa.over(); return; }
      if (eaten % 6 === 0 && !gold) { const g = free(); if (g) gold = { ...g, t: 6, max: 6 }; }
    }
    if (gold && nx === gold.x && ny === gold.y) {
      Sofa.add(50);
      Sofa.float(cx(nx), cy(ny) - 30, '+50', GOLD);
      Sofa.burst(cx(nx), cy(ny), GOLD, 34, 460, 0.7, 9);
      Sofa.shake(8);
      Sofa.sound('coin');
      grow += 3;
      gold = null;
    }
  }

  function update(dt) {
    const p = Sofa.pad;
    for (const d of ['up', 'down', 'left', 'right']) if (p.hit(d)) queue.push(d);
    if (queue.length > 3) queue = queue.slice(-3);
    boost = p.down('a');
    iv = boost ? interval * 0.55 : interval;
    if (gold) { gold.t -= dt; if (gold.t <= 0) { Sofa.burst(cx(gold.x), cy(gold.y), GOLD, 10, 200, 0.4, 6); gold = null; } }
    // beim Tempo kleine Funken hinter dem Schwanz
    if (boost && Math.random() < dt * 30) { const [tx, ty] = body[body.length - 1]; Sofa.burst(cx(tx), cy(ty), ACCENT, 1, 120, 0.35, 6); }
    acc += dt;
    while (acc >= iv && !dead) { acc -= iv; tick(); }
  }

  // Farbe entlang des Körpers: Kopf weiß → Schwanz grau
  function mix(k) {
    const a = [245, 246, 248], b = [88, 93, 104];
    return `rgb(${a.map((v, i) => Math.round(lerp(v, b[i], k))).join(',')})`;
  }

  function drawSnake(c, pts, width, colorAt, head) {
    c.lineCap = 'round';
    c.lineJoin = 'round';
    c.lineWidth = width;
    for (let i = pts.length - 1; i > 0; i--) {
      c.strokeStyle = colorAt(i / (pts.length - 1));
      c.beginPath();
      c.moveTo(pts[i][0], pts[i][1]);
      c.lineTo(pts[i - 1][0], pts[i - 1][1]);
      c.stroke();
    }
    const [hx, hy] = pts[0];
    c.fillStyle = head;
    c.beginPath();
    c.arc(hx, hy, width * 0.56, 0, Math.PI * 2);
    c.fill();
  }

  function eyes(c, x, y, d, size) {
    const [dx, dy] = d, px = -dy, py = dx;
    c.fillStyle = C.bg;
    for (const s of [-1, 1]) {
      c.beginPath();
      c.arc(x + dx * size * 0.18 + px * s * size * 0.2, y + dy * size * 0.18 + py * s * size * 0.2, size * 0.085, 0, Math.PI * 2);
      c.fill();
    }
  }

  function field(c, x, y, cols, rows, cell) {
    c.fillStyle = C.low;
    Sofa.rrect(c, x - 14, y - 14, cols * cell + 28, rows * cell + 28, 30);
    c.fill();
    c.fillStyle = C.low2;
    for (let j = 0; j < rows; j++) for (let i = 0; i < cols; i++) c.fillRect(x + i * cell + cell / 2 - 2, y + j * cell + cell / 2 - 2, 4, 4);
  }

  function dot(c, x, y, r, color, t) {
    const pulse = 0.5 + 0.5 * Math.sin(t * 6);
    c.strokeStyle = color;
    c.globalAlpha = 0.25 + pulse * 0.25;
    c.lineWidth = 4;
    c.beginPath();
    c.arc(x, y, r + 8 + pulse * 6, 0, Math.PI * 2);
    c.stroke();
    c.globalAlpha = 1;
    c.fillStyle = color;
    c.beginPath();
    c.arc(x, y, r, 0, Math.PI * 2);
    c.fill();
  }

  function draw(c) {
    const t = Sofa.time;
    field(c, X0, Y0, COLS, ROWS, CELL);
    if (food) dot(c, cx(food.x), cy(food.y), 13, ACCENT, t);
    if (gold) {
      dot(c, cx(gold.x), cy(gold.y), 16, GOLD, t * 1.6);
      // Restzeit als Bogen
      c.strokeStyle = GOLD;
      c.lineWidth = 4;
      c.beginPath();
      c.arc(cx(gold.x), cy(gold.y), 34, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * (gold.t / gold.max));
      c.stroke();
    }
    const p = dead ? 1 : Math.min(1, acc / iv);
    const pts = body.map((s, i) => {
      const f = prevBody[i] || s;
      return [lerp(cx(f[0]), cx(s[0]), p), lerp(cy(f[1]), cy(s[1]), p)];
    });
    if (dead) drawSnake(c, pts, CELL * 0.64, () => C.track, C.ghost);
    else drawSnake(c, pts, CELL * 0.64, (k) => mix(k * 0.85), boost ? ACCENT : C.fg);
    eyes(c, pts[0][0], pts[0][1], dir, CELL);
    // Länge oben mittig
    Sofa.text(`Länge ${body.length}`, W / 2, 86, { size: 24, weight: 400, color: C.mid });
  }

  function cover(c, w, h) {
    const cell = w / 7;
    const x0 = (w - 6 * cell) / 2, y0 = (h - 9 * cell) / 2;
    field(c, x0, y0, 6, 9, cell);
    const P = (x, y) => [x0 + x * cell + cell / 2, y0 + y * cell + cell / 2];
    const path = [[3, 2], [3, 3], [3, 4], [2, 4], [1, 4], [1, 5], [1, 6], [2, 6], [3, 6], [4, 6], [4, 7], [4, 8], [3, 8], [2, 8]].map(([x, y]) => P(x, y));
    drawSnake(c, path, cell * 0.64, (k) => mix(k * 0.85), C.fg);
    eyes(c, path[0][0], path[0][1], [0, -1], cell);
    dot(c, ...P(3, 0), cell * 0.24, ACCENT, 0.3);
    dot(c, ...P(5, 3), cell * 0.3, GOLD, 1.2);
  }

  // nur für Sofa.test (index.html?test)
  const debug = () => ({ body: body.map((s) => s.slice()), dir, food, gold, dead });
  Sofa.game({
    id: 'schlange',
    name: 'Schlange',
    accent: ACCENT,
    controls: [['dpad', 'Lenken'], ['a', 'Halten: Tempo, doppelte Punkte'], ['start', 'Pause']],
    reset, update, draw, cover, debug,
  });
})();
