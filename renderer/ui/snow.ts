/* The snow of the winter dressing (ui/winter.ts): flakes falling, a drift that grows along the
 * bottom of the window and spreads out like the real thing, a shovel, and the window's own shake.
 *
 * One canvas between the title bar and the status bar, out of the pointer's way except while the
 * shovel is held. The drift is a row of columns, CELL px wide, each holding units of snow (FULL units
 * are CELL px of height). Settling is column against neighbour: whenever two neighbours differ by
 * more than REPOSE units (a slope steeper than about 27 degrees) the taller one gives snow to the lower one,
 * and every column that changes wakes the ones within two of it, so a spike cannot stand. The drift
 * is drawn at the device's full resolution as a smooth outline with a gradient fill, and redrawn
 * only when it changes. It never melts: the only thing that takes snow away is the shovel, and
 * what the shovel throws flies off past the window's side edges (what falls back on the drift
 * stays in it). A shake lifts snow off the drift as grains with the inertia of the jar they are in;
 * they bounce off the window's walls and settle again where they fall, so a shake moves the snow
 * and never loses any.
 *
 * With less motion asked for, nothing falls and nothing moves: the drift stays as it was and
 * only the shovel changes it.
 */

import { ambientState, onAmbient } from './ambient.ts';

/** cell size, CSS px */
const CELL = 4;
/** units of snow a full cell holds */
const FULL = 8;
/** flakes in the air per snowfall level: none, a little, snowfall, blizzard */
const FLAKES = [0, 70, 160, 360];
/** how hard the wind blows at each level, px/s */
const WIND = [0, 14, 22, 70];
const GRAIN_LIMIT = 6000;
const GRAVITY = 1400;
/** the steepest step between neighbouring columns the drift keeps, units: half a cell, about 27 degrees */
const REPOSE = FULL / 2;
/** the drift stands no higher than this share of the window, nor than MAX_RISE px */
const MAX_SHARE = 0.6;
const MAX_RISE = 360;
const TICK = 1 / 60;
const KEY = 'mm-snow';
const SAVE_EVERY_MS = 10000;
/** the blade: a capsule BLADE_LEN long and 2 * BLADE_R across, crosswise to the way it moves */
const BLADE_LEN = 32;
const BLADE_R = 8;
/** the path between two pointer events is walked in steps this long, px */
const PATH_STEP = 2.5;
/** how deep the drift has to be for the shovel to show up, px (ui/winter.ts reads depth()) */
const SHOVEL_DEPTH = 14;
/** a window knocked about in its first half second is the window opening, not a shake */
const SETTLE_MS = 500;
const SHAKE_CLAMP = 250;
/** window speed under which the drift only creeps away from the way it moves, px/s; above it snow flies */
const SLIDE_MAX = 600;
const FLING_RANGE = 2400;
/** a moved window pushes the falling flakes: px/s per px moved, the most it gives, and how fast it fades, 1/s */
const PUSH = 2.2;
const PUSH_MAX = 420;
const PUSH_FADE = 2.4;

const SHOVEL_SVG = `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32">`
  + `<path d="M5 27l9-9" stroke="#8a5a2b" stroke-width="3.2" stroke-linecap="round"/>`
  + `<path d="M12 14l6 6 7-3 4-6-6-6-6 4z" fill="#c9d4de" stroke="#46566a" stroke-width="1.4" stroke-linejoin="round"/>`
  + `<path d="M3 29l3-3" stroke="#5a3a18" stroke-width="3.4" stroke-linecap="round"/></svg>`;
const SHOVEL_CURSOR = `url("data:image/svg+xml,${encodeURIComponent(SHOVEL_SVG)}") 4 28, grab`;

/** vx, vy: what a moved window gave it, px/s, fading back to the plain fall */
interface Flake { x: number; y: number; r: number; fall: number; phase: number; sway: number; vx: number; vy: number }
/** m: units of snow the grain carries; kept: stays in the window and settles again (a shake); otherwise
 *  it is spray from the shovel that fades out after `life` s and is gone for good */
interface Grain { x: number; y: number; vx: number; vy: number; m: number; kept: boolean; age: number; life: number }

export interface Snow {
  /** how much falls, 0 (none) to 3 (blizzard) */
  setAmount(level: number): void;
  /** take the shovel or put it down */
  shovel(on: boolean): void;
  holding(): boolean;
  /** how high the drift stands at its highest, px */
  depth(): number;
  stop(): void;
}

const rnd = (a: number, b: number) => a + Math.random() * (b - a);
const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));
const stillWanted = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

/** A row of values stretched or squeezed to `n` entries, linearly between the old ones. */
function resample(src: ArrayLike<number>, n: number): Float32Array {
  const out = new Float32Array(n);
  const m = src.length;
  if (!m) return out;
  for (let i = 0; i < n; i++) {
    const p = n > 1 ? (i * (m - 1)) / (n - 1) : 0;
    const j = Math.floor(p);
    const f = p - j;
    out[i] = src[j] * (1 - f) + (src[Math.min(m - 1, j + 1)] ?? src[j]) * f;
  }
  return out;
}

/** The drift as it was kept: units of snow per column, run-length coded ("units x run,..."). Anything
 *  else, the older column format included, is ignored. */
function load(): number[] {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) || 'null');
    if (!raw || raw.v !== 2 || raw.cell !== CELL || typeof raw.rle !== 'string') return [];
    const out: number[] = [];
    for (const part of raw.rle.split(',')) {
      const [v, n] = part.split('x').map(Number);
      if (!Number.isFinite(v) || !Number.isFinite(n) || n < 1 || out.length + n > 20000) return [];
      for (let i = 0; i < n; i++) out.push(Math.max(0, v));
    }
    return out;
  } catch { return []; }
}

function encode(masses: ArrayLike<number>): string {
  const parts: string[] = [];
  for (let i = 0; i < masses.length;) {
    let j = i + 1;
    while (j < masses.length && masses[j] === masses[i]) j++;
    parts.push(`${masses[i]}x${j - i}`);
    i = j;
  }
  return parts.join(',');
}

export function startSnow(host: HTMLElement, onChange: () => void): Snow {
  const canvas = document.createElement('canvas');
  canvas.className = 'wsn-snow';
  canvas.style.pointerEvents = 'none';
  host.appendChild(canvas);
  const ctx = canvas.getContext('2d')!;
  // the drift is drawn here, at full resolution, and copied over only when it has changed
  const layer = document.createElement('canvas');
  const lctx = layer.getContext('2d')!;

  let W = 0, H = 0, dpr = 1;
  let GW = 0, cap = 0;
  /** units of snow per column */
  let hu = new Int32Array(0);
  let ys = new Float32Array(0);
  let wake = new Uint8Array(0);
  let cur = new Uint8Array(0);
  let kept = load();
  let level = 0;
  let wind = 0, windTo = 0, windAt = 0;
  let still = stillWanted();
  let holding = false;
  let maxH = 0;
  let changed = true;
  let tall = false;
  let tick = 0;
  const flakes: Flake[] = [];
  const grains: Grain[] = [];
  const UNIT = CELL / FULL;

  const colOf = (x: number) => clamp(Math.floor(x / CELL), 0, GW - 1);
  /** how high column `c` stands, px */
  const colH = (c: number) => hu[c] * UNIT;
  const surface = (x: number) => (GW ? H - colH(colOf(x)) : H);

  /** Something happened in column `c`: it and the two columns on either side have to be looked at. */
  function wakeAround(c: number): void {
    for (let k = Math.max(0, c - 2); k <= Math.min(GW - 1, c + 2); k++) wake[k] = 1;
  }

  /** Snow units per column, as they are now. */
  function masses(): Float32Array {
    return Float32Array.from(hu);
  }

  /** Lay the given units per column on the floor. */
  function refill(m: ArrayLike<number>): void {
    for (let c = 0; c < GW; c++) hu[c] = clamp(Math.round(m[c] ?? 0), 0, cap);
    wake.fill(1);
    changed = true;
  }

  function size(): void {
    const r = canvas.getBoundingClientRect();
    if (r.width < 2 || r.height < 2) return;
    const ratio = window.devicePixelRatio || 1;
    const w = Math.round(r.width), h = Math.round(r.height);
    if (w === W && h === H && ratio === dpr) return;
    dpr = ratio;
    // the drift is stretched to the new width, so a resized window keeps all of it
    const before: ArrayLike<number> = GW ? masses() : kept;
    W = w; H = h;
    canvas.width = layer.width = Math.round(w * dpr);
    canvas.height = layer.height = Math.round(h * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    lctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    GW = Math.ceil(W / CELL);
    cap = Math.max(4, Math.ceil(Math.min(H * MAX_SHARE, MAX_RISE) / CELL)) * FULL;
    hu = new Int32Array(GW);
    ys = new Float32Array(GW);
    wake = new Uint8Array(GW);
    cur = new Uint8Array(GW);
    refill(resample(before, GW));
  }

  // ---- the sand ----
  /** Put `m` units down at column `c`: each unit lands a column or two to either side, then rolls
   *  downhill while the slope under it is steeper than the drift keeps; what does not fit under the
   *  ceiling is dropped. */
  function deposit(c: number, m: number): void {
    if (!GW) return;
    for (let u = Math.max(0, Math.round(m)); u > 0; u--) {
      let t = clamp(c + Math.round((Math.random() + Math.random() - 1) * 4), 0, GW - 1);
      for (let k = 0; k < 8; k++) {
        const l = t > 0 ? hu[t - 1] : Infinity, r = t < GW - 1 ? hu[t + 1] : Infinity;
        if (Math.min(l, r) >= hu[t] - REPOSE) break;
        t += l < r || (l === r && Math.random() < 0.5) ? -1 : 1;
      }
      if (hu[t] < cap) hu[t]++;
      wakeAround(t);
    }
    changed = true;
  }

  /** Column `c` gives snow to a neighbour that stands lower by more than the drift keeps, and a peak
   *  well above both its neighbours sheds a unit: the surface smooths out until it is at rest. */
  function relax(c: number): boolean {
    let moved = false;
    let s = Math.random() < 0.5 ? 1 : -1;
    for (let t = 0; t < 2; t++, s = -s) {
      const n = c + s;
      if (n < 0 || n >= GW) continue;
      const over = hu[c] - hu[n] - REPOSE;
      if (over <= 0) continue;
      // half the excess evens the two out; a big excess moves faster, so a spike goes in a few ticks
      const m = Math.min(Math.ceil(over / 2), 1 + (over >> 2));
      hu[c] -= m; hu[n] += m;
      moved = true;
      wakeAround(c); wakeAround(n);
    }
    if (c > 0 && c < GW - 1 && hu[c] - (hu[c - 1] + hu[c + 1]) / 2 >= 2) {
      const n = hu[c - 1] < hu[c + 1] || (hu[c - 1] === hu[c + 1] && Math.random() < 0.5) ? c - 1 : c + 1;
      hu[c]--; hu[n]++;
      moved = true;
      wakeAround(c); wakeAround(n);
    }
    return moved;
  }

  /** One tick of the whole drift: only the columns that were stirred last tick are looked at. */
  function step(): boolean {
    cur.set(wake);
    wake.fill(0);
    const lr = (tick++ & 1) === 0;
    let any = false;
    for (let k = 0; k < GW; k++) {
      const c = lr ? k : GW - 1 - k;
      if (cur[c] && relax(c)) any = true;
    }
    if (any) changed = true;
    return any;
  }

  function loosen(x: number, y: number, vx: number, vy: number, m: number, keep: boolean): void {
    if (grains.length >= GRAIN_LIMIT) { if (keep) deposit(colOf(x), m); return; }
    grains.push({ x, y, vx, vy, m, kept: keep, age: 0, life: keep ? 0 : rnd(0.4, 0.8) });
  }

  // ---- shake ----
  let lastX = window.screenX, lastY = window.screenY;
  let lastW = window.outerWidth, lastH = window.outerHeight;
  let wvx = 0, wvy = 0, creep = 0;
  const born = performance.now();

  /** The layer on top of the drift slides one column along `dir`, piling against the wall. */
  function slideTop(dir: number): void {
    for (let k = 0; k < GW; k++) {
      const c = dir > 0 ? GW - 1 - k : k;
      const to = c + dir;
      if (to < 0 || to >= GW || hu[c] <= 0) continue;
      const m = ((hu[c] - 1) % FULL) + 1;
      hu[c] -= m;
      wakeAround(c);
      deposit(to, m);
    }
  }

  function shake(real: number, now: number): void {
    const sx = window.screenX, sy = window.screenY;
    const ow = window.outerWidth, oh = window.outerHeight;
    const resized = ow !== lastW || oh !== lastH;
    const rawX = sx - lastX, rawY = sy - lastY;
    lastX = sx; lastY = sy; lastW = ow; lastH = oh;
    if (resized || now - born < SETTLE_MS) { wvx = wvy = 0; return; }
    const dt = Math.max(real, 0.008);
    const dx = clamp(rawX, -SHAKE_CLAMP, SHAKE_CLAMP), dy = clamp(rawY, -SHAKE_CLAMP, SHAKE_CLAMP);
    // the window's own speed, smoothed: the screen position only changes now and then
    wvx += (dx / dt - wvx) * 0.5;
    wvy += (dy / dt - wvy) * 0.5;
    const speed = Math.hypot(wvx, wvy);
    if (!dx && !dy && speed < 20) { wvx = wvy = 0; creep = 0; return; }
    // the falling flakes lag behind the walls a little and catch up: a push that fades, never a jump,
    // so a dragged window keeps its snow falling inside it; the light ones are pushed the most
    for (const f of flakes) {
      const k = PUSH * (2.2 / (f.r + 0.7));
      f.vx = clamp(f.vx - dx * k, -PUSH_MAX, PUSH_MAX);
      f.vy = clamp(f.vy - dy * k, -PUSH_MAX, PUSH_MAX);
    }
    for (const p of grains) if (p.kept) { p.x -= dx * 0.9; p.y -= dy * 0.9; }
    if (speed < SLIDE_MAX) {
      // dragged slowly: the top of the drift creeps toward the wall behind
      creep += (-dx * 0.9) / CELL;
      const n = Math.min(4, Math.floor(Math.abs(creep)));
      if (n) { const dir = Math.sign(creep); creep -= dir * n; for (let i = 0; i < n; i++) slideTop(dir); }
      return;
    }
    creep = 0;
    const s = Math.min(1, (speed - SLIDE_MAX) / FLING_RANGE);
    const chance = 0.35 + 0.65 * s;
    const vx0 = clamp(-wvx * 0.7, -1400, 1400), vy0 = clamp(-wvy * 0.7, -1400, 1400);
    for (let c = 0; c < GW; c++) {
      if (hu[c] <= 0 || Math.random() > chance) continue;
      const cells = 1 + Math.floor(s * 5 + Math.random());
      for (let k = 0; k < cells && hu[c] > 0; k++) {
        const m = ((hu[c] - 1) % FULL) + 1;
        const y = H - (hu[c] - m / 2) * UNIT;
        hu[c] -= m;
        loosen((c + Math.random()) * CELL, y, vx0 + rnd(-40, 40),
          vy0 - rnd(60, 200) * (0.3 + s), m, true);
      }
      wakeAround(c);
    }
    changed = true;
  }

  // ---- the shovel ----
  let lastPt: { x: number; y: number; t: number } | null = null;
  let svx = 0, svy = 0;
  let dirX = 1, dirY = 0;

  /** The blade at (x, y), its long axis (ax, ay): every cell it touches is thrown off the drift. */
  function stamp(x: number, y: number, ax: number, ay: number): void {
    const half = (BLADE_LEN - 2 * BLADE_R) / 2;
    const reach = BLADE_R + CELL * 0.6;
    const ex = Math.abs(ax) * half + reach, ey = Math.abs(ay) * half + reach;
    const c0 = clamp(Math.floor((x - ex) / CELL), 0, GW - 1), c1 = clamp(Math.floor((x + ex) / CELL), 0, GW - 1);
    // cells are counted up from the floor: cell k spans H - (k + 1) * CELL .. H - k * CELL
    const k0 = Math.max(0, Math.floor((H - y - ey) / CELL)), k1 = Math.floor((H - y + ey) / CELL);
    for (let c = c0; c <= c1; c++) {
      const cells = Math.ceil(hu[c] / FULL);
      let taken = 0;
      for (let k = k0; k <= k1 && k < cells; k++) {
        const cx = (c + 0.5) * CELL, cy = H - (k + 0.5) * CELL;
        const t = clamp((cx - x) * ax + (cy - y) * ay, -half, half);
        const ox = cx - (x + ax * t), oy = cy - (y + ay * t);
        if (ox * ox + oy * oy > reach * reach) continue;
        const m = Math.min(FULL, hu[c] - k * FULL);
        if (m <= 0) continue;
        taken += m;
        if (!still) {
          loosen(cx, cy, clamp(svx * 0.9, -1500, 1500) + rnd(-40, 40),
            clamp(svy * 0.9, -1500, 1500) - rnd(120, 280), m, false);
        }
      }
      // what stood above the blade drops down into the gap
      if (taken) { hu[c] -= taken; wakeAround(c); changed = true; }
    }
  }

  function dig(e: PointerEvent, first: boolean): void {
    const r = canvas.getBoundingClientRect();
    const x = e.clientX - r.left, y = e.clientY - r.top;
    const prev = first ? null : lastPt;
    const t = e.timeStamp;
    lastPt = { x, y, t };
    if (!GW) return;
    if (!prev) { stamp(x, y, -dirY, dirX); return; }
    const dx = x - prev.x, dy = y - prev.y;
    const len = Math.hypot(dx, dy);
    if (len < 0.01) return;
    // the speed of the hand, smoothed, and the way it points
    const dt = Math.max(0.004, (t - prev.t) / 1000);
    svx += (dx / dt - svx) * 0.35;
    svy += (dy / dt - svy) * 0.35;
    dirX += (dx / len - dirX) * 0.4;
    dirY += (dy / len - dirY) * 0.4;
    const dl = Math.hypot(dirX, dirY) || 1;
    dirX /= dl; dirY /= dl;
    // the path between the two events, no gaps and no zigzags
    const steps = Math.max(1, Math.ceil(len / PATH_STEP));
    for (let i = 1; i <= steps; i++) {
      const k = i / steps;
      stamp(prev.x + dx * k, prev.y + dy * k, -dirY, dirX);
    }
  }

  // the shovel digs only while the left button is down: moving it about in hand leaves the snow alone
  let digging = false;
  const onDown = (e: PointerEvent) => {
    if (!holding || e.button !== 0) return;
    digging = true;
    try { canvas.setPointerCapture(e.pointerId); } catch { /* the pointer is gone already */ }
    svx = svy = 0; dirX = 1; dirY = 0;
    dig(e, true);
  };
  const onMove = (e: PointerEvent) => {
    if (!holding || !digging || !(e.buttons & 1)) return;
    const list = e.getCoalescedEvents?.();
    if (list && list.length > 1) for (const c of list) dig(c, false);
    else dig(e, false);
  };
  const onUp = () => { digging = false; lastPt = null; };
  const onMenu = (e: Event) => { if (!holding) return; e.preventDefault(); setShovel(false); };
  const onKey = (e: KeyboardEvent) => { if (holding && e.key === 'Escape') { e.preventDefault(); setShovel(false); } };
  canvas.addEventListener('pointerdown', onDown);
  canvas.addEventListener('pointermove', onMove);
  canvas.addEventListener('pointerup', onUp);
  canvas.addEventListener('pointercancel', onUp);
  canvas.addEventListener('contextmenu', onMenu);
  document.addEventListener('keydown', onKey, true);

  function setShovel(on: boolean): void {
    if (on === holding) return;
    holding = on;
    digging = false;
    lastPt = null;
    canvas.style.pointerEvents = on ? 'auto' : 'none';
    canvas.style.cursor = on ? SHOVEL_CURSOR : '';
    onChange();
  }

  // ---- the frame ----
  function fall(dt: number, t: number): void {
    if (t > windAt) {
      windAt = t + rnd(3, 9);
      windTo = rnd(-1, 1) * WIND[level];
    }
    wind += (windTo - wind) * Math.min(1, dt * 0.7);
    const speedUp = level === 3 ? 1.6 : 1;
    const want = FLAKES[level];
    // up to a few new ones a frame, so the fall fills in rather than switching on
    for (let k = 0; k < 4 && flakes.length < want; k++) {
      flakes.push({
        x: rnd(0, W), y: -rnd(2, 20),
        r: rnd(1.5, 3), fall: rnd(24, 60), phase: rnd(0, 6.3), sway: rnd(0.8, 2), vx: 0, vy: 0,
      });
    }
    for (let k = 0; k < 3 && flakes.length > want; k++) flakes.pop();
    const fade = Math.exp(-PUSH_FADE * dt);
    for (let i = flakes.length - 1; i >= 0; i--) {
      const f = flakes[i];
      f.vx *= fade; f.vy *= fade;
      f.y += (f.fall * speedUp + f.vy) * dt;
      f.x += (wind + Math.sin(t * f.sway + f.phase) * 14 + f.vx) * dt;
      if (f.x < -10) f.x = W + 10;
      else if (f.x > W + 10) f.x = -10;
      // pushed out over the top: it falls in again from somewhere along it, not stuck in one line
      if (f.y < -40) { f.y = -rnd(2, 20); f.x = rnd(0, W); f.vy = 0; }
      if (f.y >= surface(f.x)) {
        deposit(colOf(f.x), f.r > 1.9 ? 2 : 1);
        flakes[i] = flakes[flakes.length - 1];
        flakes.pop();
      }
    }
  }

  function fly(dt: number): void {
    const drag = Math.exp(-0.5 * dt);
    for (let i = grains.length - 1; i >= 0; i--) {
      const p = grains[i];
      p.age += dt;
      p.vy += GRAVITY * (p.kept ? 1 : 0.35) * dt;
      p.vx *= drag; p.vy *= drag;
      p.x += p.vx * dt; p.y += p.vy * dt;
      let gone = false;
      if (p.kept) {
        // the window's walls and ceiling keep the knocked-loose snow in
        if (p.x < 0) { p.x = 0; p.vx = Math.abs(p.vx) * 0.4; }
        else if (p.x > W) { p.x = W; p.vx = -Math.abs(p.vx) * 0.4; }
        if (p.y < 0) { p.y = 0; p.vy = Math.abs(p.vy) * 0.3; }
        if (p.vy > 0 && p.y >= surface(p.x)) { deposit(colOf(p.x), p.m); gone = true; }
      } else if (p.age >= p.life || p.x < -12 || p.x > W + 12) {
        // the shovel's spray melts away in the air and never comes back to the drift
        gone = true;
      }
      if (gone) { grains[i] = grains[grains.length - 1]; grains.pop(); }
    }
  }

  /** Trace the outline of columns c0..c1 from the point already at column c0, smoothed through the midpoints. */
  function curve(c0: number, c1: number): void {
    for (let i = c0 + 1; i <= c1; i++) {
      const ax = (i - 0.5) * CELL, bx = (i + 0.5) * CELL;
      lctx.quadraticCurveTo(ax, ys[i - 1], (ax + bx) / 2, (ys[i - 1] + ys[i]) / 2);
    }
    lctx.lineTo((c1 + 0.5) * CELL, ys[c1]);
  }


  /** Measure the drift and draw it, full resolution, onto its own layer. */
  function paintGrid(): void {
    let hi = 0;
    for (let c = 0; c < GW; c++) {
      ys[c] = H - colH(c);
      if (hu[c] > hi) hi = hu[c];
    }
    // two passes of 1-2-1 take the corners off the outline
    for (let pass = 0; pass < 2; pass++) {
      let prev = ys[0];
      for (let c = 1; c < GW - 1; c++) {
        const here = ys[c];
        ys[c] = (prev + 2 * here + ys[c + 1]) / 4;
        prev = here;
      }
    }
    maxH = hi * UNIT;
    lctx.clearRect(0, 0, W, H);
    if (maxH <= 0.05) return;
    const grad = lctx.createLinearGradient(0, H - Math.max(maxH, 8), 0, H);
    grad.addColorStop(0, '#ffffff');
    grad.addColorStop(0.5, '#eef5fd');
    grad.addColorStop(1, '#b4d0ee');
    lctx.beginPath();
    lctx.moveTo(0, H);
    lctx.lineTo(0, ys[0]);
    lctx.lineTo(0.5 * CELL, ys[0]);
    curve(0, GW - 1);
    lctx.lineTo(W, ys[GW - 1]);
    lctx.lineTo(W, H);
    lctx.closePath();
    lctx.fillStyle = grad;
    lctx.shadowColor = 'rgba(150, 195, 240, 0.55)';
    lctx.shadowBlur = 6;
    lctx.shadowOffsetY = -1;
    lctx.fill();
    lctx.shadowBlur = 0;
    lctx.shadowOffsetY = 0;
    // a thin light line along the top, wherever there is snow (and one column of run-out each side)
    lctx.strokeStyle = 'rgba(255, 255, 255, 0.95)';
    lctx.lineWidth = 1.25;
    lctx.lineJoin = 'round';
    lctx.beginPath();
    for (let c = 0; c < GW;) {
      if (hu[c] <= 0) { c++; continue; }
      let e = c;
      while (e + 1 < GW && hu[e + 1] > 0) e++;
      const a = Math.max(0, c - 1), b = Math.min(GW - 1, e + 1);
      lctx.moveTo((a + 0.5) * CELL, ys[a]);
      curve(a, b);
      c = e + 1;
    }
    lctx.stroke();
    // a few fixed sparkles just under the surface
    lctx.fillStyle = 'rgba(255, 255, 255, 0.95)';
    lctx.beginPath();
    for (let c = 0; c < GW; c++) {
      if (hu[c] < 3) continue;
      const hsh = Math.imul(c + 1, 2654435761) >>> 0;
      if (hsh % 17 !== 0) continue;
      const sx = (c + 0.5) * CELL + ((hsh >>> 5) % 5) - 2;
      const sy = ys[c] + 3 + ((hsh >>> 9) % 7);
      if (sy > H - 1) continue;
      lctx.moveTo(sx + 0.9, sy);
      lctx.arc(sx, sy, 0.9, 0, 6.2832);
    }
    lctx.fill();
  }

  function draw(): void {
    ctx.clearRect(0, 0, W, H);
    if (maxH > 0.05) {
      ctx.save();
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.drawImage(layer, 0, 0);
      ctx.restore();
    }
    if (flakes.length) {
      ctx.fillStyle = 'rgba(255, 255, 255, 0.92)';
      ctx.beginPath();
      for (const f of flakes) { ctx.moveTo(f.x + f.r, f.y); ctx.arc(f.x, f.y, f.r, 0, 6.2832); }
      ctx.fill();
    }
    if (grains.length) {
      ctx.fillStyle = 'rgba(246, 251, 255, 0.97)';
      ctx.beginPath();
      for (const p of grains) {
        if (!p.kept) continue;
        const r = 1.5 + Math.sqrt(p.m) * 0.5;
        ctx.moveTo(p.x + r, p.y); ctx.arc(p.x, p.y, r, 0, 6.2832);
      }
      ctx.fill();
      for (const p of grains) {
        if (p.kept) continue;
        const r = 1.5 + Math.sqrt(p.m) * 0.5;
        ctx.globalAlpha = Math.max(0, 1 - p.age / p.life);
        ctx.beginPath();
        ctx.arc(p.x, p.y, r, 0, 6.2832);
        ctx.fill();
      }
      ctx.globalAlpha = 1;
    }
  }

  let raf = 0;
  let wait = 0;
  let last = performance.now();
  let acc = 0;
  /** The snow draws no more often than this, ms: a 144 or 180 Hz screen asked for every frame of
   *  the canvas at its own rate, two or three times the work for no snow anyone can tell apart. */
  const FRAME_MS = 1000 / 60 - 1.5;
  /** After a frame is drawn the next is not asked for until this has passed, ms. A frame asked for is one
   *  the page is put together for whether or not the snow draws in it, so on a 180 Hz screen asking
   *  at every refresh cost two whole frames for each one drawn. Under a 60 Hz refresh by enough
   *  that a late timer still makes it. */
  const REST_MS = 12;
  /** A flake landing moves the drift by a pixel: at rest it is drawn anew this often at most, ms,
   *  not on every frame. Its soft edge is the dearest thing here. */
  const DRIFT_MS = 100;
  let drawn = 0;
  let drifted = 0;
  const ask = () => { wait = 0; raf = requestAnimationFrame(frame); };
  function frame(now: number): void {
    raf = 0;
    // nobody sees the window (ui/ambient.ts): the snow holds still and asks for no frames at all
    // until it may run again. A user busy in it does see it: snow that stopped in the air on every
    // turn of the wheel and hung there for half a second after read as broken (4.15.1)
    if (document.hidden || ambientState() === 'off') {
      last = now;
      lastX = window.screenX; lastY = window.screenY; lastW = window.outerWidth; lastH = window.outerHeight;
      return;
    }
    if (now - drawn < FRAME_MS) { ask(); return; }
    drawn = now;
    wait = window.setTimeout(ask, REST_MS);
    if (!W) { size(); last = now; return; }
    const real = (now - last) / 1000;
    const dt = Math.min(0.05, Math.max(0.001, real));
    last = now;
    if (!still) {
      shake(real, now);
      fall(dt, now / 1000);
      fly(dt);
      acc += dt;
      for (let n = 0; n < 4 && acc >= TICK; n++, acc -= TICK) step();
      acc = Math.min(acc, TICK);
    } else {
      // with less motion asked for the drift still comes to rest after the shovel, at once
      for (let n = 0; n < 600 && step(); n++);
    }
    if (changed || grains.length || flakes.length) {
      // the shovel, a shake and a dragged window move all of it, and it follows them frame by frame
      const stirred = holding || still || grains.length > 0 || wvx !== 0 || wvy !== 0;
      if (changed && (stirred || now - drifted >= DRIFT_MS)) { paintGrid(); changed = false; drifted = now; }
      draw();
      const isTall = maxH >= SHOVEL_DEPTH;
      if (isTall !== tall) { tall = isTall; onChange(); }
    }
  }

  // ---- keeping the drift between runs ----
  function save(): void {
    if (!GW) return;
    const m = masses();
    const out = Array.from(m, (v) => Math.round(v));
    kept = out;
    try { localStorage.setItem(KEY, JSON.stringify({ v: 2, cell: CELL, rle: encode(out) })); } catch { /* full or private */ }
  }
  const saveTimer = window.setInterval(save, SAVE_EVERY_MS);
  addEventListener('beforeunload', save);

  const watch = new ResizeObserver(size);
  watch.observe(canvas);
  const motion = matchMedia('(prefers-reduced-motion: reduce)');
  const onMotion = () => {
    still = stillWanted();
    if (still) { flakes.length = 0; changed = true; }
  };
  motion.addEventListener('change', onMotion);
  size();
  raf = requestAnimationFrame(frame);
  const offAmbient = onAmbient((st) => {
    if (st !== 'off' && !raf && !wait) { last = performance.now(); raf = requestAnimationFrame(frame); }
  });

  return {
    setAmount(n: number): void { level = clamp(Math.round(n), 0, 3); windAt = 0; },
    shovel: setShovel,
    holding: () => holding,
    depth: () => maxH,
    stop(): void {
      cancelAnimationFrame(raf);
      clearTimeout(wait);
      offAmbient();
      clearInterval(saveTimer);
      save();
      removeEventListener('beforeunload', save);
      watch.disconnect();
      motion.removeEventListener('change', onMotion);
      document.removeEventListener('keydown', onKey, true);
      canvas.remove();
    },
  };
}
