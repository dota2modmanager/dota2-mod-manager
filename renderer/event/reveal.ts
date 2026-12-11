/* The handing-over of a special prize (the site's gift code, the login prize): a full-window
 * overlay inside #app, over everything else, in three steps. The scene is drawn on one canvas.
 *
 *   1. A fir tree the height of the window. Shake it - hold and sweep the pointer back and forth,
 *      or click it quickly - and it sways on a spring driven by the pointer's speed (the crown
 *      bends more than the foot, the lights and baubles swing a beat late), snow shaking off the
 *      branches. Enough energy and a gift box drops out of the crown, bounces and settles.
 *   2. The gift. Pull a ribbon end (a little verlet rope each) until the bow gives way: the lid
 *      flies off, a column of light, confetti and sparks burst out of the box.
 *   3. The reward card rises out of the light: the manifest's preview and name, a rarity glow with
 *      turning rays, "Download now" (the shelf's own install path) or "Later". Closing sends the
 *      card flying toward the My mods tab.
 *
 * Only Esc and the cross close it, at any step; a click on the backdrop does nothing.
 * prefers-reduced-motion skips straight to the card with no animation. One overlay at a time.
 * The dev hook window.__mmReveal(id) opens it for any reward when localStorage['mm-dev-reveal']
 * === '1', so it can be tried without a code or a sign-in.
 */
import { ensureRewardMods, loginReward, rewardAtForId, rewardId, rewardMod, rewardName, syncLogin } from './rewards.ts';
import { toast } from '../ui/toast.ts';

// not finished; see the handover notes
const REVEAL_ON = false;

const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
const TAU = Math.PI * 2;
const rand = (a: number, b: number) => a + Math.random() * (b - a);
const clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(b, v));
const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const CONFETTI = ['#9fd4ff', '#5cb6ff', '#ff8f9c', '#ffd34d', '#6fd16f', '#c58bff', '#ffffff'];
const WARM = ['255,214,150', '255,180,100', '255,236,200', '255,150,90', '255,222,120'];
const BAUBLES: Array<[number, number, number]> = [[350, 70, 46], [44, 82, 55], [212, 66, 52], [0, 0, 84], [320, 52, 50], [160, 50, 38]];

type Phase = 'tree' | 'drop' | 'gift' | 'burst' | 'card';
type Kind = 'puff' | 'flake' | 'confetti' | 'spark';

interface Pt { x: number; y: number }
interface Particle {
  x: number; y: number; vx: number; vy: number; life: number; max: number;
  size: number; grow: number; color: string; rot: number; vr: number; ph: number; kind: Kind;
}
interface Flake { x: number; y: number; v: number; s: number; ph: number; l: number }
interface Node extends Pt { px: number; py: number }
interface Rope { pts: Node[]; grabbed: boolean; side: number }
/** Something hung on the tree: x from the axis, y in the picture; k how far it lags the crown. */
interface Orn { x: number; y: number; r: number; ph: number; k: number; c: number }
interface TreeArt {
  img: HTMLCanvasElement; ow: number; oh: number; ax: number; top: number; by: number; total: number;
  tips: Pt[]; baubles: Orn[]; swags: Pt[][]; lights: Array<Orn & { s: number; i: number }>;
}
interface Pal { l0: string; l1: string; r0: string; r1: string; t0: string; t1: string }

let open = false;
let current: HTMLElement | null = null;
let dispose: (() => void) | null = null;

const sprites = new Map<string, HTMLCanvasElement>();
/** A cached radial-gradient dot: the cheap way to draw soft snow and glows many times a frame. */
function sprite(key: string, size: number, stops: Array<[number, string]>): HTMLCanvasElement {
  const have = sprites.get(key);
  if (have) return have;
  const c = document.createElement('canvas');
  c.width = c.height = size;
  const g = c.getContext('2d')!;
  const gr = g.createRadialGradient(size / 2, size / 2, 0, size / 2, size / 2, size / 2);
  for (const [o, col] of stops) gr.addColorStop(o, col);
  g.fillStyle = gr; g.fillRect(0, 0, size, size);
  sprites.set(key, c);
  return c;
}
const soft = () => sprite('soft', 64, [[0, 'rgba(255,255,255,1)'], [0.4, 'rgba(255,255,255,0.45)'], [1, 'rgba(255,255,255,0)']]);
const glow = (rgb: string) => sprite(`g${rgb}`, 64, [[0, `rgba(${rgb},1)`], [0.18, `rgba(${rgb},0.6)`], [0.5, `rgba(${rgb},0.14)`], [1, `rgba(${rgb},0)`]]);

/** Small seeded generator: the tree looks the same each time it is redrawn after a resize. */
function seeded(seed: number): () => number {
  let a = seed;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** The tree body, drawn once into a picture: seven overlapping tiers, each a fan of branches whose
 *  needles are short strokes from a deep emerald at the trunk to a light green at the tips, with
 *  frost on the needle ends and snow along the upper side. The sway is done by shearing strips of
 *  this picture; the lights, baubles and star are drawn live on top. */
function renderTree(total: number, halfCap: number, dpr: number): TreeArt {
  const r = seeded(11);
  const rr = (a: number, b: number) => a + r() * (b - a);
  const trunkH = total * 0.07, T = total - trunkH;
  const maxHalf = Math.min(T * 0.34, halfCap);
  const pad = Math.ceil(T * 0.05) + 14;
  const ow = Math.ceil((maxHalf + pad) * 2), oh = Math.ceil(total + pad * 2);
  const img = document.createElement('canvas');
  img.width = Math.round(ow * dpr); img.height = Math.round(oh * dpr);
  const g = img.getContext('2d')!;
  g.scale(dpr, dpr);
  const ax = ow / 2, top = pad, by = pad + total;
  const fs = T / 700;
  const tips: Pt[] = [];
  const baubles: Orn[] = [];
  const hw = (f: number) => maxHalf * Math.pow(clamp(f, 0.02, 1), 0.92);

  // trunk, behind the lowest tier
  const tw = T * 0.05;
  const tg = g.createLinearGradient(ax - tw, 0, ax + tw, 0);
  tg.addColorStop(0, '#1f130b'); tg.addColorStop(0.45, '#5b3b26'); tg.addColorStop(1, '#26170d');
  g.fillStyle = tg;
  g.beginPath();
  g.moveTo(ax - tw * 0.5, top + T - trunkH * 0.5);
  g.lineTo(ax - tw * 0.8, by); g.lineTo(ax + tw * 0.8, by); g.lineTo(ax + tw * 0.5, top + T - trunkH * 0.5);
  g.closePath(); g.fill();
  g.strokeStyle = 'rgba(0,0,0,0.35)'; g.lineWidth = 1;
  for (let i = 0; i < 7; i++) {
    const bx = ax + rr(-tw * 0.6, tw * 0.6);
    g.beginPath(); g.moveTo(bx, by - rr(0, trunkH * 0.3)); g.lineTo(bx + rr(-2, 2), by - rr(trunkH * 0.4, trunkH * 0.9)); g.stroke();
  }

  const branch = (x0: number, y0: number, side: number, L: number, droop: number, bright: number) => {
    const cx = x0 + side * L * 0.5, cy = y0 - L * 0.07 + droop * 0.15;
    const x1 = x0 + side * L, y1 = y0 + droop;
    const P = (s: number): Pt => ({ x: (1 - s) * (1 - s) * x0 + 2 * s * (1 - s) * cx + s * s * x1, y: (1 - s) * (1 - s) * y0 + 2 * s * (1 - s) * cy + s * s * y1 });
    const D = (s: number): Pt => ({ x: 2 * (1 - s) * (cx - x0) + 2 * s * (x1 - cx), y: 2 * (1 - s) * (cy - y0) + 2 * s * (y1 - cy) });
    // the dark mass of the branch, so the depth inside the crown stays dark
    g.lineCap = 'round';
    g.strokeStyle = '#04150f'; g.lineWidth = L * 0.1 + 2;
    g.beginPath(); g.moveTo(x0, y0); g.quadraticCurveTo(cx, cy, x1, y1); g.stroke();
    const n = Math.max(8, Math.round(L / 2.4));
    const BANDS = 5;
    const paths: Path2D[] = [];
    for (let i = 0; i < BANDS * 2; i++) paths.push(new Path2D());
    const needle = T * 0.026;
    for (let i = 0; i < n; i++) {
      const s = (i + r()) / n;
      const p = P(s), d = D(s);
      const base = Math.atan2(d.y, d.x);
      for (let j = 0; j < 2; j++) {
        const a = base + rr(0.35, 1.35) * (r() < 0.5 ? -1 : 1);
        const len = needle * (0.55 + 0.7 * s) * rr(0.7, 1.2);
        const up = Math.sin(a) < 0 ? 1 : 0;
        paths[Math.min(BANDS - 1, Math.floor(s * BANDS)) * 2 + up]!.moveTo(p.x, p.y);
        paths[Math.min(BANDS - 1, Math.floor(s * BANDS)) * 2 + up]!.lineTo(p.x + Math.cos(a) * len, p.y + Math.sin(a) * len);
      }
    }
    g.lineWidth = 1.1 * fs + 0.5;
    for (let b = 0; b < BANDS; b++) {
      for (let up = 0; up < 2; up++) {
        const f = (b + 0.5) / BANDS;
        const l = 7 + 27 * Math.pow(f, 1.15) + bright * 4 + up * 8;
        g.strokeStyle = `hsl(${(166 - 26 * f).toFixed(0)} ${(52 + 8 * f).toFixed(0)}% ${l.toFixed(1)}%)`;
        g.stroke(paths[b * 2 + up]!);
      }
    }
    // frost on the needle ends, snow resting on top of the branch
    g.strokeStyle = 'rgba(214,236,250,0.5)'; g.lineWidth = 1;
    g.beginPath();
    for (let i = 0; i < 5; i++) {
      const s = rr(0.7, 1), p = P(s), a = rr(-2.6, -0.5);
      g.moveTo(p.x, p.y); g.lineTo(p.x + Math.cos(a) * needle * 0.7, p.y + Math.sin(a) * needle * 0.7);
    }
    g.stroke();
    if (r() < 0.8) {
      const s0 = rr(0.25, 0.65), s1 = Math.min(1, s0 + rr(0.15, 0.4));
      const lw = rr(2, 4.5) * fs + 1;
      for (const [col, wd, off] of [['rgba(226,240,252,0.8)', lw, 0.45], ['rgba(255,255,255,0.95)', lw * 0.4, 0.7]] as const) {
        g.strokeStyle = col; g.lineWidth = wd;
        g.beginPath();
        for (let k = 0; k <= 6; k++) {
          const p = P(lerp(s0, s1, k / 6));
          if (k === 0) g.moveTo(p.x, p.y - lw * off); else g.lineTo(p.x, p.y - lw * off);
        }
        g.stroke();
      }
    }
    const tip = P(0.92);
    tips.push(tip);
    if (r() < 0.05) {
      const rad = rr(0.011, 0.02) * T;
      baubles.push({ x: tip.x - ax, y: tip.y + rad * 1.9, r: rad, ph: r() * TAU, k: rr(0.6, 1.2), c: Math.floor(r() * BAUBLES.length) });
    }
  };

  const TIERS = 7, ROWS = 12;
  for (let k = TIERS - 1; k >= 0; k--) {
    const ty = k * 0.135 * T, bt = Math.min(T, ty + 0.235 * T);
    // the body of the tier, kept inside the needles
    const hb = hw(bt / T) * 0.8;
    const bg = g.createLinearGradient(0, top + ty, 0, top + bt);
    bg.addColorStop(0, '#0a2a1e'); bg.addColorStop(1, '#03120c');
    g.fillStyle = bg;
    g.beginPath(); g.moveTo(ax, top + ty); g.lineTo(ax + hb, top + bt); g.lineTo(ax - hb, top + bt); g.closePath(); g.fill();
    for (let row = 0; row <= ROWS; row++) {
      const f = row / ROWS;
      for (let dup = 0; dup < 2; dup++) {
        const y0 = top + ty + (bt - ty) * f + rr(-0.008, 0.008) * T;
        const half = hw((ty + (bt - ty) * (0.35 + 0.65 * f)) / T) * (dup ? 0.8 : 1);
        for (const side of [-1, 1]) {
          const L = half * rr(0.82, 1.1);
          branch(ax, y0, side, L, L * rr(0.2, 0.36), f);
        }
      }
      // a tuft coming toward the viewer, to fill the front of the crown
      const half = hw((ty + (bt - ty) * (0.35 + 0.65 * f)) / T);
      branch(ax + rr(-0.5, 0.5) * half * 0.6, top + ty + (bt - ty) * f, r() < 0.5 ? -1 : 1, half * 0.38, half * 0.34, f);
    }
  }
  // the leader at the very top
  g.strokeStyle = '#2f7a58'; g.lineWidth = 1.4 * fs + 0.6; g.lineCap = 'round';
  for (let i = 0; i < 9; i++) {
    const a = -Math.PI / 2 + rr(-0.5, 0.5), len = T * rr(0.025, 0.05);
    g.beginPath(); g.moveTo(ax, top + T * 0.02); g.lineTo(ax + Math.cos(a) * len, top + T * 0.02 + Math.sin(a) * len); g.stroke();
  }

  // garland: sagging swags across the crown; the lights are placed along them
  const swags: Pt[][] = [];
  const lights: TreeArt['lights'] = [];
  [0.2, 0.32, 0.44, 0.56, 0.68, 0.8, 0.9].forEach((f, li) => {
    const y = top + f * T, half = hw(f + 0.04) * 0.82, sag = T * 0.04;
    const pts = [{ x: -half, y }, { x: 0, y: y + sag * 0.5 }, { x: half, y }];
    for (let a = 0; a < 2; a++) {
      const A = pts[a]!, B = pts[a + 1]!;
      const arc: Pt[] = [];
      const N = 16;
      for (let i = 0; i <= N; i++) {
        const t = i / N;
        arc.push({ x: lerp(A.x, B.x, t), y: lerp(A.y, B.y, t) + Math.sin(t * Math.PI) * sag });
      }
      swags.push(arc);
      for (let i = 1; i < N; i += 2) {
        const p = arc[i]!;
        lights.push({ x: p.x, y: p.y + 2, r: rr(2.2, 3.2) * fs + 1, ph: r() * TAU, k: 0.5, c: (li + a + i) % WARM.length, s: swags.length - 1, i });
      }
    }
  });
  return { img, ow, oh, ax, top, by, total, tips, baubles, swags, lights };
}

/** Hand a reward over by its manifest id. With the animation off it is a toast and an immediate
 *  resolve; the shelf opens the card itself. Resolves when the overlay is closed. */
export async function showReveal(id: string, onInstall?: () => void): Promise<void> {
  if (!REVEAL_ON) {
    try { await ensureRewardMods(); } catch { /* the name falls back to the id */ }
    const mod = rewardMod(id);
    toast(L`Новый скин в коллекции: ${mod ? rewardName(mod) : id}`, 'ok');
    return;
  }
  return openReveal(id, onInstall);
}

/** The overlay itself, kept for the dev hook and for when the animation is turned back on. */
async function openReveal(id: string, onInstall?: () => void): Promise<void> {
  // an overlay whose loop died and was pulled out of the page must not lock the next one out
  if (open) {
    if (current?.isConnected) return;
    dispose?.();
    current?.remove();
    open = false;
  }
  open = true;
  try { await ensureRewardMods(); } catch { /* the name falls back to the id */ }
  const mod = rewardMod(id);
  const name = mod ? rewardName(mod) : id;
  const preview = mod?.preview ?? null;

  const host = document.getElementById('app') ?? document.body;
  const root = document.createElement('div');
  root.className = 'rv';
  root.setAttribute('role', 'dialog');
  root.setAttribute('aria-modal', 'true');
  root.innerHTML =
    `<canvas class="rv-fx"></canvas>`
    + `<button class="rv-x" type="button" aria-label="${L`Закрыть`}"><span class="ms">close</span></button>`
    + `<div class="rv-stage"></div>`;
  host.appendChild(root);
  current = root;

  const canvas = root.querySelector<HTMLCanvasElement>('.rv-fx')!;
  const ctx = canvas.getContext('2d')!;
  const stage = root.querySelector<HTMLDivElement>('.rv-stage')!;
  const xBtn = root.querySelector<HTMLButtonElement>('.rv-x')!;

  let w = 0, h = 0, dpr = 1;
  let needArt = true;
  let bg: HTMLCanvasElement | null = null;
  let mound: HTMLCanvasElement | null = null;
  let art: TreeArt | null = null;
  let cx = 0, baseY = 0;
  let resizeTimer = 0;
  const resize = () => {
    dpr = Math.min(2, window.devicePixelRatio || 1);
    w = root.clientWidth; h = root.clientHeight;
    canvas.width = Math.round(w * dpr); canvas.height = Math.round(h * dpr);
    canvas.style.width = `${w}px`; canvas.style.height = `${h}px`;
    needArt = true;
  };
  resize();
  const onResize = () => { window.clearTimeout(resizeTimer); resizeTimer = window.setTimeout(resize, 120); };
  window.addEventListener('resize', onResize);

  // ---- shared state ----
  let phase: Phase = still() ? 'card' : 'tree';
  let raf = 0;
  let last = performance.now();
  let time = 0;
  const particles: Particle[] = [];
  const flakes: Flake[] = [];
  let energy = 0;
  const NEED_ENERGY = 1100;
  // the tree's springs: theta is the bend, theta2 follows it a beat late (the lights' swing)
  let theta = 0, omega = 0, theta2 = 0, omega2 = 0;
  let dragging = false, lastX = 0;
  const ptr = { x: 0, y: 0 };
  let treeA = 1, dropT = 0;
  // the gift box: y is the ground contact of its front corner
  const box = { x: 0, y: 0, vy: 0, size: 0, fall: false, shown: false, sq: 0, sqv: 0, lidY: 0, lidX: 0, lidVy: 0, lidVx: 0, lidRot: 0, lidVr: 0, lidOn: true, a: 1 };
  let ropes: Rope[] = [];
  let grab: Rope | null = null;
  let loose = 0;
  let burstT = 0, cardT = 0, beam = 0;
  let hint: HTMLDivElement | null = null;
  let card: HTMLDivElement | null = null;
  let cardEl: HTMLDivElement | null = null;
  let tilt = { rx: 0, ry: 0 };
  let closed = false;
  let halted = false;
  let errors = 0;
  let resolveDone: () => void = () => {};
  const done = new Promise<void>((res) => { resolveDone = res; });

  const setHint = (text: string) => {
    if (!hint) { hint = document.createElement('div'); hint.className = 'rv-hint'; stage.appendChild(hint); }
    hint.textContent = text;
  };
  const clearHint = () => { hint?.remove(); hint = null; };

  // ---- the backdrop: night sky with a vignette, stars, a haze low down ----
  const buildBg = () => {
    const c = document.createElement('canvas');
    c.width = Math.round(w * dpr); c.height = Math.round(h * dpr);
    const g = c.getContext('2d')!;
    g.scale(dpr, dpr);
    const sky = g.createLinearGradient(0, 0, 0, h);
    sky.addColorStop(0, '#040916'); sky.addColorStop(0.55, '#0a1a33'); sky.addColorStop(1, '#13294a');
    g.fillStyle = sky; g.fillRect(0, 0, w, h);
    const halo = g.createRadialGradient(w / 2, h * 0.45, 0, w / 2, h * 0.45, h * 0.7);
    halo.addColorStop(0, 'rgba(70,120,190,0.2)'); halo.addColorStop(1, 'rgba(70,120,190,0)');
    g.fillStyle = halo; g.fillRect(0, 0, w, h);
    const rs = seeded(5);
    for (let i = 0; i < 90; i++) {
      g.globalAlpha = 0.25 + rs() * 0.6;
      g.fillStyle = '#dbe9ff';
      g.beginPath(); g.arc(rs() * w, rs() * h * 0.6, 0.4 + rs() * 0.9, 0, TAU); g.fill();
    }
    g.globalAlpha = 1;
    const haze = g.createLinearGradient(0, h * 0.7, 0, h);
    haze.addColorStop(0, 'rgba(150,185,230,0)'); haze.addColorStop(1, 'rgba(150,185,230,0.2)');
    g.fillStyle = haze; g.fillRect(0, h * 0.7, w, h * 0.3);
    const vg = g.createRadialGradient(w / 2, h * 0.48, Math.min(w, h) * 0.35, w / 2, h * 0.48, Math.max(w, h) * 0.8);
    vg.addColorStop(0, 'rgba(0,0,8,0)'); vg.addColorStop(1, 'rgba(0,0,8,0.7)');
    g.fillStyle = vg; g.fillRect(0, 0, w, h);
    bg = c;
  };

  /** The snowdrift the tree stands in, from many soft blobs; it stays through the gift step. */
  const buildMound = (half: number) => {
    const bw = Math.ceil(half * 2.7), bh = Math.ceil(h * 0.2);
    const c = document.createElement('canvas');
    c.width = Math.round(bw * dpr); c.height = Math.round(bh * dpr);
    const g = c.getContext('2d')!;
    g.scale(dpr, dpr);
    const rs = seeded(23);
    const blobs: Array<[number, number, number]> = [];
    for (let i = 0; i < 240; i++) {
      const u = rs() * 2 - 1;
      const peak = bh * 0.6 * (1 - Math.pow(Math.abs(u), 2.2));
      blobs.push([bw / 2 + u * bw * 0.48, bh - peak * (0.15 + rs() * 0.85), 14 + rs() * 30]);
    }
    blobs.sort((a, b) => a[1] - b[1]);
    for (const [x, y, rad] of blobs) {
      const low = clamp((y - bh * 0.4) / (bh * 0.6), 0, 1);
      const gr = g.createRadialGradient(x, y, 0, x, y, rad);
      gr.addColorStop(0, `rgba(${lerp(248, 190, low).toFixed(0)},${lerp(252, 214, low).toFixed(0)},255,0.95)`);
      gr.addColorStop(0.55, `rgba(${lerp(222, 160, low).toFixed(0)},${lerp(236, 190, low).toFixed(0)},250,0.6)`);
      gr.addColorStop(1, 'rgba(190,215,240,0)');
      g.fillStyle = gr; g.beginPath(); g.arc(x, y, rad, 0, TAU); g.fill();
    }
    g.fillStyle = '#fff';
    for (let i = 0; i < 40; i++) {
      g.globalAlpha = 0.4 + rs() * 0.5;
      g.fillRect(bw * (0.2 + rs() * 0.6), bh * (0.45 + rs() * 0.4), 1.4, 1.4);
    }
    mound = c;
  };

  const buildArt = () => {
    needArt = false;
    cx = w / 2; baseY = h * 0.9;
    art = renderTree(h * 0.75, w * 0.44, dpr);
    buildBg();
    buildMound(Math.min(h * 0.75 * 0.93 * 0.34, w * 0.44));
    box.size = Math.min(w, h) * 0.23;
    box.x = w / 2;
    flakes.length = 0;
    const layers = [{ n: w * h / 9000, s: [0.7, 1.4], v: [16, 26] }, { n: w * h / 14000, s: [1.3, 2.4], v: [30, 48] }, { n: w * h / 42000, s: [3, 5.5], v: [70, 110] }];
    layers.forEach((ly, l) => {
      for (let i = 0; i < ly.n; i++) {
        flakes.push({ x: rand(0, w), y: rand(0, h), v: rand(ly.v[0]!, ly.v[1]!), s: rand(ly.s[0]!, ly.s[1]!), ph: rand(0, TAU), l });
      }
    });
  };

  // ---- tree geometry: local picture point -> screen, with the bend ----
  const bendX = (hb: number) => theta * (art?.total ?? 0) * 0.42 * Math.pow(clamp(hb / (art?.total ?? 1), 0, 1), 1.7);
  const swingX = (hb: number, k: number) => (theta2 - theta) * (art?.total ?? 0) * 0.42 * Math.pow(clamp(hb / (art?.total ?? 1), 0, 1), 1.7) * k * 1.7;
  const toScreen = (lx: number, ly: number, k: number): Pt => {
    const a = art!;
    const hb = a.by - ly;
    return { x: cx + lx + bendX(hb) + swingX(hb, k), y: baseY - hb };
  };

  const emit = (kind: Kind, x: number, y: number, vx: number, vy: number, life: number, size: number, o: Partial<Particle> = {}) => {
    if (particles.length > 1100) return;
    particles.push({ x, y, vx, vy, life, max: life, size, grow: 0, color: '#fff', rot: 0, vr: 0, ph: rand(0, TAU), kind, ...o });
  };
  /** Snow coming off the branches: a soft cloud and a few flakes from random branch tips. */
  const shed = (n: number, power = 1) => {
    if (!art) return;
    for (let i = 0; i < n; i++) {
      const t = art.tips[Math.floor(Math.random() * art.tips.length)];
      if (!t) continue;
      const p = toScreen(t.x - art.ax, t.y, 0);
      emit('puff', p.x, p.y, rand(-30, 30) + omega * 160 * power, rand(-10, 20), rand(0.8, 1.5), rand(5, 10), { grow: rand(14, 28) });
      if (Math.random() < 0.7) emit('flake', p.x, p.y, rand(-40, 40) + omega * 120, rand(5, 40), rand(1.2, 2.6), rand(1.2, 3));
    }
  };
  const confetti = (n: number) => {
    const { e, hb } = geo();
    for (let i = 0; i < n; i++) {
      const a = rand(-Math.PI * 0.9, -Math.PI * 0.1), sp = rand(260, 760) * (box.size / 200);
      emit('confetti', box.x + rand(-e * 0.3, e * 0.3), box.y - hb - e * 0.5, Math.cos(a) * sp, Math.sin(a) * sp, rand(1.6, 2.8), rand(5, 10),
        { color: CONFETTI[i % CONFETTI.length]!, rot: rand(0, TAU), vr: rand(-9, 9) });
    }
  };
  const sparks = (n: number) => {
    const { e, hb } = geo();
    for (let i = 0; i < n; i++) {
      const a = rand(-Math.PI * 0.85, -Math.PI * 0.15), sp = rand(120, 520) * (box.size / 200);
      emit('spark', box.x + rand(-e * 0.4, e * 0.4), box.y - hb - e * 0.5, Math.cos(a) * sp, Math.sin(a) * sp, rand(0.7, 1.7), rand(8, 20), { color: WARM[i % WARM.length]! });
    }
  };

  // ---- the gift box geometry ----
  const geo = () => {
    const S = box.size, e = S * 0.56;
    return { S, e, hb: S * 0.62, hl: S * 0.2 };
  };
  const floorY = () => h * 0.89;
  const anchors = (): Pt[] => {
    const { e, hb, hl } = geo();
    const cw = 0.866 * e, fy = box.y - hb - hl;
    return [{ x: box.x - cw * 0.5, y: fy - 0.25 * e }, { x: box.x + cw * 0.5, y: fy - 0.25 * e }];
  };
  const ropeSeg = () => box.size * 0.93 / 9;

  const initRopes = () => {
    const seg = ropeSeg();
    ropes = anchors().map((a, k) => {
      const side = k === 0 ? -1 : 1;
      const pts: Node[] = [];
      for (let i = 0; i < 10; i++) {
        const x = a.x + side * i * 0.8, y = a.y + i * seg;
        pts.push({ x, y, px: x, py: y });
      }
      return { pts, grabbed: false, side };
    });
  };

  const ropeStep = (rope: Rope, a: Pt, dt: number, free: boolean) => {
    const seg = ropeSeg(), gy = box.y + box.size * 0.04, h2 = dt / 2;
    const pts = rope.pts;
    for (let sub = 0; sub < 2; sub++) {
      for (let i = free ? 0 : 1; i < pts.length; i++) {
        const p = pts[i]!;
        const vx = (p.x - p.px) * 0.985, vy = (p.y - p.py) * 0.985;
        p.px = p.x; p.py = p.y;
        p.x += vx + rope.side * 260 * h2 * h2; p.y += vy + 2400 * h2 * h2;
        if (p.y > gy) { p.y = gy; p.px = p.x - (p.x - p.px) * 0.8; }
      }
      for (let k = 0; k < 6; k++) {
        if (!free) { pts[0]!.x = a.x; pts[0]!.y = a.y; }
        for (let i = 0; i < pts.length - 1; i++) {
          const p = pts[i]!, q = pts[i + 1]!;
          const dx = q.x - p.x, dy = q.y - p.y;
          const d = Math.hypot(dx, dy) || 1;
          const diff = (d - seg) / d * 0.5;
          if (i === 0 && !free) { q.x -= dx * diff * 2; q.y -= dy * diff * 2; }
          else { p.x += dx * diff; p.y += dy * diff; q.x -= dx * diff; q.y -= dy * diff; }
        }
        if (rope.grabbed) { const e = pts[pts.length - 1]!; e.x = ptr.x; e.y = ptr.y; e.px = ptr.x; e.py = ptr.y; }
      }
    }
  };

  // ---- drawing: the tree ----
  const drawTree = () => {
    const a = art!;
    ctx.save();
    ctx.globalAlpha = treeA;
    const x0 = cx - a.ax, y0 = baseY - (a.by - 0);
    if (Math.abs(theta) < 0.0004 && Math.abs(theta2) < 0.0004) {
      ctx.drawImage(a.img, x0, y0 + 0, a.ow, a.oh);
    } else {
      // strips shifted by the bend at their height: the crown goes further than the foot
      const STRIP = 4;
      for (let sy = 0; sy < a.oh; sy += STRIP) {
        const sh = Math.min(STRIP, a.oh - sy);
        const hb = a.by - (sy + sh / 2);
        ctx.drawImage(a.img, 0, sy * dpr, a.img.width, (sh + 0.6) * dpr, x0 + bendX(hb), y0 + sy, a.ow, sh + 0.6);
      }
    }
    // garland wire
    ctx.strokeStyle = 'rgba(30,18,8,0.85)'; ctx.lineWidth = 1.3; ctx.lineJoin = 'round';
    for (const arc of a.swags) {
      ctx.beginPath();
      arc.forEach((p, i) => {
        const s = toScreen(p.x, p.y, 0.5);
        if (i === 0) ctx.moveTo(s.x, s.y); else ctx.lineTo(s.x, s.y);
      });
      ctx.stroke();
    }
    // baubles
    for (const b of a.baubles) {
      const s = toScreen(b.x, b.y, b.k);
      const [hue, sat, lit] = BAUBLES[b.c]!;
      bauble(s.x + Math.sin(time * 1.7 + b.ph) * 0.8, s.y, b.r, hue, sat, lit);
    }
    // lights, blinking, with a soft glow added over the needles
    ctx.globalCompositeOperation = 'lighter';
    for (const l of a.lights) {
      const s = toScreen(l.x, l.y, l.k);
      const tw = 0.55 + 0.45 * Math.sin(time * 2.3 + l.ph);
      const rgb = WARM[l.c]!;
      const sz = l.r * 7 * (0.7 + 0.5 * tw);
      ctx.globalAlpha = treeA * (0.45 + 0.55 * tw);
      ctx.drawImage(glow(rgb), s.x - sz, s.y - sz, sz * 2, sz * 2);
      ctx.globalAlpha = treeA;
      ctx.fillStyle = `rgba(255,248,230,${(0.6 + 0.4 * tw).toFixed(2)})`;
      ctx.beginPath(); ctx.arc(s.x, s.y, l.r * 0.55, 0, TAU); ctx.fill();
    }
    ctx.globalCompositeOperation = 'source-over';
    // the star on the leader
    const st = toScreen(0, a.top + a.total * 0.005, 1);
    star(st.x, st.y, a.total * 0.045, theta * 0.7 + (theta2 - theta) * 0.6);
    ctx.restore();
  };

  const bauble = (x: number, y: number, r: number, hue: number, sat: number, lit: number) => {
    ctx.fillStyle = '#d9b45a';
    ctx.fillRect(x - r * 0.22, y - r * 1.2, r * 0.44, r * 0.3);
    const gr = ctx.createRadialGradient(x - r * 0.35, y - r * 0.4, r * 0.1, x, y, r);
    gr.addColorStop(0, `hsl(${hue} ${sat}% ${Math.min(95, lit + 28)}%)`);
    gr.addColorStop(0.45, `hsl(${hue} ${sat}% ${lit}%)`);
    gr.addColorStop(1, `hsl(${hue} ${sat}% ${Math.max(6, lit - 26)}%)`);
    ctx.fillStyle = gr;
    ctx.beginPath(); ctx.arc(x, y, r, 0, TAU); ctx.fill();
    // light bounced up from the snow along the lower rim
    ctx.strokeStyle = `hsla(${(hue + 20) % 360},80%,72%,0.35)`; ctx.lineWidth = r * 0.16;
    ctx.beginPath(); ctx.arc(x, y, r * 0.84, 0.25, 1.45); ctx.stroke();
    ctx.fillStyle = 'rgba(255,255,255,0.88)';
    ctx.beginPath(); ctx.ellipse(x - r * 0.38, y - r * 0.42, r * 0.28, r * 0.16, -0.7, 0, TAU); ctx.fill();
    ctx.fillStyle = 'rgba(255,255,255,0.5)';
    ctx.beginPath(); ctx.arc(x + r * 0.32, y + r * 0.36, r * 0.07, 0, TAU); ctx.fill();
  };

  const star = (x: number, y: number, R: number, rot: number) => {
    const pulse = 0.78 + 0.22 * Math.sin(time * 2.4);
    ctx.save();
    ctx.translate(x, y); ctx.rotate(rot);
    ctx.globalCompositeOperation = 'lighter';
    const gs = R * 9 * pulse;
    ctx.globalAlpha *= 0.9;
    ctx.drawImage(glow('255,225,150'), -gs, -gs, gs * 2, gs * 2);
    for (let i = 0; i < 8; i++) {
      ctx.save();
      ctx.rotate(time * 0.12 + i * Math.PI / 4);
      const len = R * (i % 2 ? 2.6 : 4.2) * pulse;
      const lg = ctx.createLinearGradient(0, 0, len, 0);
      lg.addColorStop(0, 'rgba(255,240,200,0.55)'); lg.addColorStop(1, 'rgba(255,240,200,0)');
      ctx.fillStyle = lg;
      ctx.beginPath(); ctx.moveTo(0, -R * 0.07); ctx.lineTo(len, 0); ctx.lineTo(0, R * 0.07); ctx.closePath(); ctx.fill();
      ctx.restore();
    }
    ctx.globalCompositeOperation = 'source-over';
    const pts: Pt[] = [];
    for (let i = 0; i < 10; i++) {
      const a = -Math.PI / 2 + i * Math.PI / 5, rad = i % 2 ? R * 0.45 : R;
      pts.push({ x: Math.cos(a) * rad, y: Math.sin(a) * rad });
    }
    // two shades of facets give the star a fold down each arm
    for (let i = 0; i < 10; i++) {
      const p = pts[i]!, q = pts[(i + 1) % 10]!;
      ctx.fillStyle = i % 2 ? '#f2b53c' : '#ffe9a0';
      ctx.beginPath(); ctx.moveTo(0, 0); ctx.lineTo(p.x, p.y); ctx.lineTo(q.x, q.y); ctx.closePath(); ctx.fill();
    }
    ctx.strokeStyle = '#fff3c2'; ctx.lineWidth = 1; ctx.lineJoin = 'round';
    ctx.beginPath(); pts.forEach((p, i) => (i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y))); ctx.closePath(); ctx.stroke();
    ctx.restore();
  };

  // ---- drawing: the gift ----
  const PAL_BODY: Pal = { l0: '#0f3358', l1: '#0a2442', r0: '#2b73ad', r1: '#1b5588', t0: '#4d9fd9', t1: '#3a86c4' };
  const PAL_LID: Pal = { l0: '#143c68', l1: '#0d2c4f', r0: '#3380bd', r1: '#215f98', t0: '#5eaee6', t1: '#4695d2' };

  const flakeMark = (u: number, v: number, s: number) => {
    for (let i = 0; i < 3; i++) {
      const a = i * Math.PI / 3;
      ctx.moveTo(u - Math.cos(a) * s, v - Math.sin(a) * s); ctx.lineTo(u + Math.cos(a) * s, v + Math.sin(a) * s);
    }
  };
  /** Paper pattern and the satin ribbon, drawn in a face's own flat coordinates (u across, v up). */
  const pattern = (wp: number, hp: number, top: boolean) => {
    const rw = wp * 0.2;
    const step = wp * 0.24;
    ctx.strokeStyle = 'rgba(235,246,255,0.26)'; ctx.lineWidth = Math.max(1, wp * 0.008);
    ctx.beginPath();
    for (let v = step * 0.5, row = 0; v < hp; v += step * 0.8, row++) {
      for (let u = step * 0.5 + (row % 2) * step * 0.5; u < wp; u += step) {
        if (Math.abs(u - wp / 2) < rw * 0.8 || (top && Math.abs(v - hp / 2) < rw * 0.8)) continue;
        flakeMark(u, v, wp * 0.04);
      }
    }
    ctx.stroke();
    const sat = (x0: number, x1: number, vert: boolean) => {
      const g = vert ? ctx.createLinearGradient(x0, 0, x1, 0) : ctx.createLinearGradient(0, x0, 0, x1);
      g.addColorStop(0, '#7a0a20'); g.addColorStop(0.3, '#d8283c'); g.addColorStop(0.45, '#ff8392'); g.addColorStop(0.6, '#d8283c'); g.addColorStop(1, '#8a0f26');
      return g;
    };
    ctx.fillStyle = sat(wp / 2 - rw / 2, wp / 2 + rw / 2, true);
    ctx.fillRect(wp / 2 - rw / 2, 0, rw, hp);
    if (top) {
      ctx.fillStyle = sat(hp / 2 - rw / 2, hp / 2 + rw / 2, false);
      ctx.fillRect(0, hp / 2 - rw / 2, wp, rw);
    }
  };
  const face = (pts: Pt[], fill: CanvasGradient, tf: [number, number, number, number, number, number], wp: number, hp: number, top: boolean) => {
    ctx.beginPath();
    pts.forEach((p, i) => (i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y)));
    ctx.closePath();
    ctx.fillStyle = fill; ctx.fill();
    ctx.save();
    ctx.clip();
    ctx.transform(...tf);
    pattern(wp, hp, top);
    ctx.restore();
    ctx.strokeStyle = 'rgba(255,255,255,0.16)'; ctx.lineWidth = 1;
    ctx.stroke();
  };
  /** An isometric block whose front corner stands at (x, y): left and right faces and a top. */
  const cuboid = (x: number, y: number, e: number, hg: number, pal: Pal) => {
    const cw = 0.866 * e, ch = 0.5 * e, fy = y - hg;
    const lg = ctx.createLinearGradient(x - cw, 0, x, 0); lg.addColorStop(0, pal.l0); lg.addColorStop(1, pal.l1);
    face([{ x, y: fy }, { x: x - cw, y: fy - ch }, { x: x - cw, y: y - ch }, { x, y }], lg, [-0.866, -0.5, 0, -1, x, y], e, hg, false);
    const rg = ctx.createLinearGradient(x, 0, x + cw, 0); rg.addColorStop(0, pal.r1); rg.addColorStop(1, pal.r0);
    face([{ x, y: fy }, { x: x + cw, y: fy - ch }, { x: x + cw, y: y - ch }, { x, y }], rg, [0.866, -0.5, 0, -1, x, y], e, hg, false);
    const tg = ctx.createLinearGradient(0, fy - 2 * ch, 0, fy); tg.addColorStop(0, pal.t0); tg.addColorStop(1, pal.t1);
    face([{ x, y: fy }, { x: x + cw, y: fy - ch }, { x, y: fy - 2 * ch }, { x: x - cw, y: fy - ch }], tg, [0.866, -0.5, -0.866, -0.5, x, fy], e, e, true);
  };

  const loopShape = (a: number, L: number, W: number, hole: boolean) => {
    ctx.save();
    ctx.rotate(a);
    if (Math.cos(a) < 0) ctx.scale(1, -1);
    ctx.beginPath();
    ctx.moveTo(0, 0); ctx.bezierCurveTo(L * 0.3, -W * 1.05, L * 0.95, -W * 0.85, L, 0); ctx.bezierCurveTo(L * 0.95, W * 0.85, L * 0.3, W * 1.05, 0, 0);
    ctx.closePath();
    const gr = ctx.createLinearGradient(0, -W, 0, W);
    gr.addColorStop(0, '#ff7b8c'); gr.addColorStop(0.45, '#d8283c'); gr.addColorStop(1, '#8e0f27');
    ctx.fillStyle = gr; ctx.fill();
    if (hole) {
      ctx.beginPath();
      ctx.moveTo(L * 0.18, 0); ctx.bezierCurveTo(L * 0.35, -W * 0.55, L * 0.78, -W * 0.45, L * 0.86, 0); ctx.bezierCurveTo(L * 0.78, W * 0.45, L * 0.35, W * 0.55, L * 0.18, 0);
      ctx.fillStyle = 'rgba(60,4,14,0.55)'; ctx.fill();
    }
    ctx.strokeStyle = 'rgba(255,255,255,0.45)'; ctx.lineWidth = W * 0.12; ctx.lineCap = 'round';
    ctx.beginPath(); ctx.moveTo(L * 0.2, -W * 0.8); ctx.quadraticCurveTo(L * 0.55, -W * 1.0, L * 0.9, -W * 0.35); ctx.stroke();
    ctx.restore();
  };
  /** The bow: several loops and two short tails round a knot. Pulling the ends lengthens and
   *  droops the loops and shrinks the knot until it gives way. */
  const drawBow = (x: number, y: number, sc: number, lo: number) => {
    ctx.save();
    ctx.translate(x, y);
    const L = sc * (1 + 0.4 * lo), W = sc * 0.34;
    const wob = (i: number) => Math.sin(time * 3 + i) * 0.03 * (0.3 + lo);
    const spec: Array<[number, number, number, boolean]> = [
      [1.9, 0.62, 0.9, false], [1.24, 0.62, 0.9, false],
      [Math.PI - 0.28 - lo * 0.4, 0.78, 1, true], [0.28 + lo * 0.4, 0.78, 1, true],
      [-2.55 + lo * 0.5, 1, 1, true], [-0.59 - lo * 0.5, 1, 1, true],
      [-1.95 + lo * 0.3, 0.76, 0.8, true], [-1.19 - lo * 0.3, 0.76, 0.8, true],
    ];
    spec.forEach(([a, l, wd, hole], i) => loopShape(a + wob(i), L * l, W * wd * (hole ? 1 : 0.55), hole));
    const kr = sc * 0.2 * (1 - 0.3 * lo);
    const kg = ctx.createRadialGradient(-kr * 0.3, -kr * 0.3, kr * 0.1, 0, 0, kr);
    kg.addColorStop(0, '#ff9aa6'); kg.addColorStop(0.6, '#d8283c'); kg.addColorStop(1, '#7a0a20');
    ctx.fillStyle = kg;
    ctx.beginPath(); ctx.ellipse(0, 0, kr * 1.1, kr * 0.9, 0, 0, TAU); ctx.fill();
    ctx.restore();
  };

  const drawRope = (rope: Rope, alpha: number) => {
    const S = box.size, rw = S * 0.055;
    const n = rope.pts.length;
    const left: Pt[] = [], right: Pt[] = [];
    for (let i = 0; i < n; i++) {
      const p = rope.pts[i]!, q = rope.pts[Math.min(n - 1, i + 1)]!, o = rope.pts[Math.max(0, i - 1)]!;
      let dx = q.x - o.x, dy = q.y - o.y;
      const d = Math.hypot(dx, dy) || 1; dx /= d; dy /= d;
      const wd = rw * (0.9 + 0.25 * (i / (n - 1)));
      left.push({ x: p.x - dy * wd, y: p.y + dx * wd }); right.push({ x: p.x + dy * wd, y: p.y - dx * wd });
    }
    const end = rope.pts[n - 1]!, pre = rope.pts[n - 2]!;
    const ed = Math.hypot(end.x - pre.x, end.y - pre.y) || 1;
    const notch = { x: end.x - (end.x - pre.x) / ed * rw * 1.4, y: end.y - (end.y - pre.y) / ed * rw * 1.4 };
    ctx.save();
    ctx.globalAlpha = alpha;
    ctx.beginPath();
    left.forEach((p, i) => (i ? ctx.lineTo(p.x, p.y) : ctx.moveTo(p.x, p.y)));
    ctx.lineTo(left[n - 1]!.x + (end.x - pre.x) / ed * rw * 1.2, left[n - 1]!.y + (end.y - pre.y) / ed * rw * 1.2);
    ctx.lineTo(notch.x, notch.y);
    ctx.lineTo(right[n - 1]!.x + (end.x - pre.x) / ed * rw * 1.2, right[n - 1]!.y + (end.y - pre.y) / ed * rw * 1.2);
    for (let i = n - 1; i >= 0; i--) ctx.lineTo(right[i]!.x, right[i]!.y);
    ctx.closePath();
    ctx.fillStyle = '#d8283c'; ctx.fill();
    ctx.strokeStyle = '#7a0a20'; ctx.lineWidth = 1; ctx.stroke();
    ctx.strokeStyle = 'rgba(255,170,180,0.65)'; ctx.lineWidth = rw * 0.3; ctx.lineCap = 'round';
    ctx.beginPath();
    rope.pts.forEach((p, i) => (i ? ctx.lineTo(p.x - rw * 0.25, p.y) : ctx.moveTo(p.x - rw * 0.25, p.y)));
    ctx.stroke();
    if (phase === 'gift' && !rope.grabbed) {
      // a pulse on the end, so it is clear what can be pulled
      const k = 0.5 + 0.5 * Math.sin(time * 4);
      ctx.globalCompositeOperation = 'lighter';
      const gs = S * (0.12 + 0.05 * k);
      ctx.globalAlpha = alpha * (0.35 + 0.35 * k);
      ctx.drawImage(glow('255,200,210'), end.x - gs, end.y - gs, gs * 2, gs * 2);
    }
    ctx.restore();
  };

  const drawGift = () => {
    const { S, e, hb, hl } = geo();
    const x = box.x, y = box.y;
    ctx.save();
    ctx.globalAlpha = box.a;
    // contact shadow on the snow
    const sg = ctx.createRadialGradient(x, y - e * 0.45, 0, x, y - e * 0.45, e * 1.5);
    sg.addColorStop(0, 'rgba(10,20,40,0.55)'); sg.addColorStop(1, 'rgba(10,20,40,0)');
    ctx.save(); ctx.translate(x, y - e * 0.45); ctx.scale(1, 0.4); ctx.translate(-x, -(y - e * 0.45));
    ctx.fillStyle = sg; ctx.fillRect(x - e * 1.6, y - e * 2.2, e * 3.2, e * 3.4); ctx.restore();

    // squash and stretch about the ground contact
    const stretch = clamp(box.vy / (h * 5), -0.08, 0.14);
    ctx.save();
    ctx.translate(x, y);
    ctx.scale(1 + box.sq * 0.5 - stretch * 0.4, 1 - box.sq + stretch);
    ctx.translate(-x, -y);
    cuboid(x, y, e, hb, PAL_BODY);
    if (!box.lidOn) {
      // the open top: a dark mouth with the light coming out of it
      const cw = 0.866 * e, ch = 0.5 * e, fy = y - hb, k = 0.82;
      ctx.beginPath();
      ctx.moveTo(x, fy - ch * (1 - k)); ctx.lineTo(x + cw * k, fy - ch); ctx.lineTo(x, fy - 2 * ch + ch * (1 - k)); ctx.lineTo(x - cw * k, fy - ch);
      ctx.closePath();
      ctx.fillStyle = '#2b1204'; ctx.fill();
      ctx.globalCompositeOperation = 'lighter';
      const og = ctx.createRadialGradient(x, fy - ch, 0, x, fy - ch, e * 0.8);
      og.addColorStop(0, 'rgba(255,240,200,0.95)'); og.addColorStop(1, 'rgba(255,170,80,0)');
      ctx.fillStyle = og; ctx.fill();
      ctx.globalCompositeOperation = 'source-over';
    }
    ctx.restore();

    if (phase === 'gift' || phase === 'burst') for (const rope of ropes) drawRope(rope, phase === 'burst' ? Math.max(0, 1 - burstT * 1.5) : 1);

    if (box.lidOn || phase === 'burst') {
      const le = e * 1.07, ly = y - hb - box.lidY;
      const lcx = x + box.lidX, lcy = ly - hl * 0.5 - le * 0.5;
      ctx.save();
      if (phase === 'burst') ctx.globalAlpha = box.a * clamp(2.4 - burstT * 2.5, 0, 1);
      ctx.translate(lcx, lcy); ctx.rotate(box.lidRot); ctx.translate(-lcx, -lcy);
      cuboid(x + box.lidX, ly + e * 0.035, le, hl, PAL_LID);
      drawBow(x + box.lidX, ly - hl - le * 0.5 - le * 0.04, S * 0.2, loose);
      ctx.restore();
    }
    ctx.restore();
  };

  const drawBeam = () => {
    if (beam <= 0.01) return;
    const { e, hb } = geo();
    const ox = box.x, oy = box.y - hb - e * 0.5;
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';
    ctx.globalAlpha = beam;
    for (let i = 0; i < 3; i++) {
      const k = 1 - i * 0.28, fl = 0.8 + 0.2 * Math.sin(time * (7 + i * 3) + i);
      const bw = e * 0.9 * k;
      const gr = ctx.createLinearGradient(0, oy, 0, 0);
      gr.addColorStop(0, `rgba(255,236,190,${(0.85 * fl).toFixed(2)})`); gr.addColorStop(0.6, `rgba(255,214,150,${(0.3 * fl).toFixed(2)})`); gr.addColorStop(1, 'rgba(255,214,150,0)');
      ctx.fillStyle = gr;
      ctx.beginPath();
      ctx.moveTo(ox - bw * 0.5, oy); ctx.lineTo(ox - bw * (1.2 + i * 0.3), 0); ctx.lineTo(ox + bw * (1.2 + i * 0.3), 0); ctx.lineTo(ox + bw * 0.5, oy);
      ctx.closePath(); ctx.fill();
    }
    const gs = e * 3.2 * (0.9 + 0.1 * Math.sin(time * 9));
    ctx.drawImage(glow('255,225,170'), ox - gs, oy - gs, gs * 2, gs * 2);
    ctx.restore();
  };

  const drawParticles = (dt: number) => {
    const sf = soft();
    for (let i = particles.length - 1; i >= 0; i--) {
      const p = particles[i]!;
      p.life -= dt;
      if (p.life <= 0) { particles.splice(i, 1); continue; }
      const k = p.life / p.max;
      if (p.kind === 'puff') {
        p.vx -= p.vx * 1.6 * dt; p.vy += 30 * dt;
        p.x += p.vx * dt; p.y += p.vy * dt;
        const s = p.size + p.grow * (1 - k);
        ctx.globalAlpha = 0.34 * k;
        ctx.drawImage(sf, p.x - s, p.y - s, s * 2, s * 2);
      } else if (p.kind === 'flake') {
        p.vx -= p.vx * 1.2 * dt; p.vy = Math.min(70, p.vy + 40 * dt);
        p.x += (p.vx + Math.sin(time * 3 + p.ph) * 14) * dt; p.y += p.vy * dt;
        ctx.globalAlpha = Math.min(1, k * 2) * 0.85;
        ctx.drawImage(sf, p.x - p.size * 1.5, p.y - p.size * 1.5, p.size * 3, p.size * 3);
      } else if (p.kind === 'confetti') {
        p.vy += 480 * dt; p.vx -= p.vx * 0.6 * dt; p.vy -= p.vy * 0.7 * dt * (p.vy > 0 ? 1 : 0);
        p.x += p.vx * dt; p.y += p.vy * dt; p.rot += p.vr * dt;
        ctx.globalAlpha = Math.min(1, k * 2);
        ctx.fillStyle = p.color;
        ctx.save(); ctx.translate(p.x, p.y); ctx.rotate(p.rot);
        ctx.scale(1, Math.cos(p.ph + time * 9));
        ctx.fillRect(-p.size / 2, -p.size * 0.3, p.size, p.size * 0.6);
        ctx.restore();
      } else {
        p.vy += 140 * dt; p.vx -= p.vx * 1.2 * dt;
        p.x += p.vx * dt; p.y += p.vy * dt;
        const s = p.size * (0.5 + 0.7 * k) * (0.7 + 0.3 * Math.sin(time * 18 + p.ph));
        ctx.globalCompositeOperation = 'lighter';
        ctx.globalAlpha = Math.min(1, k * 2);
        ctx.drawImage(glow(p.color), p.x - s, p.y - s, s * 2, s * 2);
        ctx.globalCompositeOperation = 'source-over';
      }
    }
    ctx.globalAlpha = 1;
  };

  const drawFlakes = (dt: number, layer: number) => {
    const sf = soft();
    const al = [0.4, 0.65, 0.34][layer]!;
    for (const f of flakes) {
      if (f.l !== layer) continue;
      f.y += f.v * dt;
      f.x += (Math.sin(time * 0.8 + f.ph) * 10 + 5 * (layer + 1)) * dt;
      if (f.y > h + 8) { f.y = -8; f.x = rand(0, w); }
      if (f.x > w + 8) f.x = -8;
      ctx.globalAlpha = al;
      ctx.drawImage(sf, f.x - f.s * 1.5, f.y - f.s * 1.5, f.s * 3, f.s * 3);
    }
    ctx.globalAlpha = 1;
  };

  /** The shake meter: a thin glowing arc across the top that fills from the middle outward. */
  const drawEnergy = () => {
    const f = clamp(energy / NEED_ENERGY, 0, 1);
    const R = 700, cy = 36 - R, half = Math.asin(150 / R);
    ctx.save();
    ctx.lineCap = 'round';
    ctx.strokeStyle = 'rgba(159,212,255,0.16)'; ctx.lineWidth = 2;
    ctx.beginPath(); ctx.arc(w / 2, cy + R, R, Math.PI / 2 - half, Math.PI / 2 + half); ctx.stroke();
    if (f > 0.005) {
      const a = half * f;
      ctx.globalCompositeOperation = 'lighter';
      for (const [wd, al] of [[10, 0.12], [5, 0.25], [2, 0.95]] as const) {
        ctx.strokeStyle = `rgba(190,228,255,${al})`; ctx.lineWidth = wd;
        ctx.beginPath(); ctx.arc(w / 2, cy + R, R, Math.PI / 2 - a, Math.PI / 2 + a); ctx.stroke();
      }
    }
    ctx.restore();
  };

  // ---- the reward card ----
  const buildCard = () => {
    clearHint();
    card = document.createElement('div');
    card.className = 'rv-card-wrap';
    const pic = preview
      ? `<div class="rv-pic"><img src="${preview}" alt=""></div>`
      : `<div class="rv-pic"><span class="ms">card_giftcard</span></div>`;
    card.innerHTML =
      `<div class="rv-rays" aria-hidden="true"></div>`
      + `<div class="rv-card">`
      + `<div class="rv-card-title">${L`Новый скин в коллекции!`}</div>`
      + pic
      + `<div class="rv-name"></div>`
      + `<div class="rv-btns">`
      + `<button class="btn btn-primary rv-dl" type="button"><span class="ms">download</span>${L`Скачать сейчас`}</button>`
      + `<button class="btn rv-later" type="button">${L`Позже`}</button>`
      + `</div></div>`;
    card.querySelector('.rv-name')!.textContent = name;
    cardEl = card.querySelector<HTMLDivElement>('.rv-card');
    stage.appendChild(card);
    // the shelf's own install path; imported lazily so the shelf and this module never form a cycle
    const doInstall = onInstall ?? (() => {
      void import('../views/library/rewards.ts').then(({ installReward }) => {
        const at = rewardAtForId(id);
        if (at !== null) void installReward(at);
      });
    });
    card.querySelector('.rv-dl')!.addEventListener('click', () => { doInstall(); close(true); });
    card.querySelector('.rv-later')!.addEventListener('click', () => close(true));
    if (!still()) requestAnimationFrame(() => card?.classList.add('in'));
    else card.classList.add('in');
  };

  // ---- closing ----
  const finish = () => {
    root.remove();
    if (current === root) { current = null; dispose = null; open = false; }
    resolveDone();
  };
  const close = (fly: boolean) => {
    if (closed) return;
    closed = true;
    cancelAnimationFrame(raf);
    window.clearTimeout(resizeTimer);
    window.removeEventListener('resize', onResize);
    document.removeEventListener('keydown', onKey);
    if (fly && card && !still()) {
      const tab = document.querySelector<HTMLElement>('[data-view="library"]');
      const r = card.getBoundingClientRect();
      const tr = tab?.getBoundingClientRect();
      const dx = tr ? tr.left + tr.width / 2 - (r.left + r.width / 2) : window.innerWidth * 0.3;
      const dy = tr ? tr.top + tr.height / 2 - (r.top + r.height / 2) : -window.innerHeight * 0.4;
      card.style.setProperty('--fly-x', `${dx}px`);
      card.style.setProperty('--fly-y', `${dy}px`);
      card.classList.add('fly');
      root.classList.add('out');
      window.setTimeout(finish, 480);
    } else {
      root.classList.add('out');
      window.setTimeout(finish, still() ? 0 : 240);
    }
  };
  dispose = () => close(false);
  const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') { e.stopPropagation(); close(phase === 'card'); } };
  document.addEventListener('keydown', onKey);
  xBtn.addEventListener('click', () => close(phase === 'card'));

  // ---- pointer: shake the tree, then pull the ribbons. Nothing here closes the overlay. ----
  const local = (e: PointerEvent) => {
    const r = root.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  const capture = (e: PointerEvent) => {
    // a synthetic or already-finished pointer has nothing to capture; that must not throw
    try { root.setPointerCapture(e.pointerId); } catch { /* not an active pointer */ }
  };
  const onDown = (e: PointerEvent) => {
    if ((e.target as HTMLElement).closest('button')) return;
    const p = local(e);
    ptr.x = p.x; ptr.y = p.y;
    if (phase === 'tree') {
      dragging = true; lastX = p.x;
      omega += rand(-0.6, 0.6); energy += 55; shed(6);
      capture(e);
    } else if (phase === 'gift') {
      let best: Rope | null = null, bd = box.size * 0.3;
      for (const rope of ropes) {
        const end = rope.pts[rope.pts.length - 1]!;
        const d = Math.hypot(end.x - p.x, end.y - p.y);
        if (d < bd) { bd = d; best = rope; }
      }
      if (best) { best.grabbed = true; grab = best; capture(e); }
    }
  };
  const onMove = (e: PointerEvent) => {
    const p = local(e);
    ptr.x = p.x; ptr.y = p.y;
    if (phase === 'tree' && dragging) {
      const dx = p.x - lastX; lastX = p.x;
      omega += dx * 0.018;
      energy += Math.abs(dx);
      if (Math.abs(dx) > 2) shed(Math.min(3, Math.ceil(Math.abs(dx) / 14)));
    }
  };
  const onUp = (e: PointerEvent) => {
    dragging = false;
    if (grab) { grab.grabbed = false; grab = null; }
    try { if (root.hasPointerCapture(e.pointerId)) root.releasePointerCapture(e.pointerId); } catch { /* already released */ }
  };
  root.addEventListener('pointerdown', onDown);
  root.addEventListener('pointermove', onMove);
  root.addEventListener('pointerup', onUp);
  root.addEventListener('pointercancel', onUp);
  // keep the clicks and the mouse buttons inside the overlay: nothing underneath may react to them
  for (const type of ['click', 'mousedown', 'mouseup', 'pointerdown', 'pointerup', 'contextmenu'] as const) {
    root.addEventListener(type, (e) => e.stopPropagation());
  }

  // ---- the loop ----
  const toCard = () => { phase = 'card'; cardT = 0; if (!card) buildCard(); };
  const step = (now: number) => {
    const dt = clamp((now - last) / 1000, 0.001, 0.05);
    last = now; time += dt;
    // something may have emptied #app under us: put the overlay back rather than lose it
    if (!root.isConnected && !closed) host.appendChild(root);
    if (needArt) buildArt();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.globalAlpha = 1; ctx.globalCompositeOperation = 'source-over';
    ctx.drawImage(bg!, 0, 0, w, h);
    drawFlakes(dt, 0); drawFlakes(dt, 1);

    // the springs
    omega += (-theta * 60 - omega * 3.2) * dt; theta += omega * dt;
    if (Math.abs(theta) > 0.28) { theta = Math.sign(theta) * 0.28; omega *= -0.3; }
    omega2 += ((theta - theta2) * 220 - omega2 * 7) * dt; theta2 += omega2 * dt;

    if (phase === 'tree') {
      if (!dragging) energy = Math.max(0, energy - 18 * dt);
      if (energy >= NEED_ENERGY) {
        phase = 'drop'; dropT = 0; clearHint();
        box.fall = false; box.shown = false;
        shed(26, 1.5);
        const a = art!;
        for (let i = 0; i < 40; i++) {
          const p = toScreen((Math.random() - 0.5) * a.total * 0.3, a.top + a.total * rand(0.35, 0.7), 0);
          emit('spark', p.x, p.y, rand(-160, 160), rand(-200, 60), rand(0.7, 1.5), rand(10, 22), { color: WARM[i % WARM.length]! });
        }
      }
    } else if (phase === 'drop') {
      if (!box.fall && dropT > 0.3) {
        box.fall = true; box.shown = true;
        box.y = baseY - art!.total * 0.55; box.vy = 0; box.x = cx + bendX(art!.total * 0.55);
      }
      if (box.fall) {
        box.vy += h * 2.4 * dt; box.y += box.vy * dt;
        if (box.y >= floorY()) {
          box.y = floorY();
          if (box.vy > h * 0.22) {
            box.sq = Math.min(0.28, box.vy / (h * 3)); box.sqv = 0;
            box.vy = -box.vy * 0.36;
            for (let i = 0; i < 12; i++) emit('puff', box.x + rand(-60, 60), box.y, rand(-90, 90), rand(-40, 0), rand(0.7, 1.2), rand(6, 12), { grow: rand(14, 30) });
          } else { box.vy = 0; phase = 'gift'; initRopes(); setHint(L`Потяни за ленты`); }
        }
      }
    }
    if (phase !== 'tree') {
      dropT += dt;
      treeA = clamp(1 - (dropT - 0.45) / 1.2, 0, 1);
    }
    // the box's squash settles on its own spring
    box.sqv += (-400 * box.sq - 14 * box.sqv) * dt; box.sq += box.sqv * dt;

    if (phase === 'gift') {
      let target = 0;
      const an = anchors();
      ropes.forEach((rope, k) => {
        const a = an[k]!;
        ropeStep(rope, a, dt, false);
        if (rope.grabbed) {
          const need = box.size * 0.45;
          target = Math.max(target, clamp((Math.hypot(ptr.x - a.x, ptr.y - a.y) - ropeSeg() * 9) / need, 0, 1.2));
        }
      });
      loose += (target - loose) * Math.min(1, dt * 8);
      if (loose > 0.98 || target >= 1) {
        phase = 'burst'; burstT = 0; clearHint();
        if (grab) { grab.grabbed = false; grab = null; }
        box.lidOn = false; box.lidY = 0.001;
        box.lidVy = -box.size * 5.2; box.lidVx = box.size * 0.9; box.lidVr = 3.1;
        confetti(140); sparks(70);
      }
    } else if (phase === 'burst') {
      burstT += dt;
      beam = Math.min(1, burstT * 6);
      box.lidVy += box.size * 9 * dt;
      box.lidY -= box.lidVy * dt; box.lidX += box.lidVx * dt; box.lidRot += box.lidVr * dt;
      ropes.forEach((rope) => ropeStep(rope, { x: 0, y: 0 }, dt, true));
      if (Math.random() < dt * 90) sparks(1);
      if (burstT > 0.95) toCard();
    } else if (phase === 'card') {
      cardT += dt;
      box.a = clamp(1 - cardT / 0.9, 0, 1);
      beam = Math.max(0, beam - dt * 0.6) * (box.a > 0 ? 1 : 0.9);
      if (Math.random() < dt * 14) {
        const r = card?.getBoundingClientRect();
        if (r) emit('spark', r.left + rand(0, r.width), r.top + rand(0, r.height), rand(-10, 10), rand(-50, -15), rand(1, 2), rand(8, 14), { color: WARM[Math.floor(Math.random() * WARM.length)]! });
      }
    }

    if (mound) ctx.drawImage(mound, cx - mound.width / dpr / 2, h - mound.height / dpr, mound.width / dpr, mound.height / dpr);
    if (treeA > 0.01 && art) drawTree();
    if (phase === 'drop' && dropT < 0.5) {
      // the boom: a ring of light out of the crown
      const k = dropT / 0.5, a = art!;
      const c = toScreen(0, a.top + a.total * 0.5, 0), rad = a.total * (0.1 + 0.5 * k);
      ctx.globalCompositeOperation = 'lighter';
      ctx.globalAlpha = 1 - k;
      ctx.drawImage(glow('255,225,170'), c.x - rad, c.y - rad, rad * 2, rad * 2);
      ctx.globalCompositeOperation = 'source-over'; ctx.globalAlpha = 1;
    }
    if (box.shown && box.a > 0.01) drawGift();
    drawBeam();
    drawParticles(dt);
    drawFlakes(dt, 2);
    if (phase === 'tree') drawEnergy();

    // the card follows the pointer in 3D, with a sheen under it
    if (cardEl) {
      const r = cardEl.getBoundingClientRect();
      const nx = clamp((ptr.x - (r.left + r.width / 2)) / (w * 0.4), -1, 1);
      const ny = clamp((ptr.y - (r.top + r.height / 2)) / (h * 0.4), -1, 1);
      tilt = { rx: lerp(tilt.rx, -ny * 12, Math.min(1, dt * 8)), ry: lerp(tilt.ry, nx * 16, Math.min(1, dt * 8)) };
      cardEl.style.setProperty('--rx', `${tilt.rx.toFixed(2)}deg`);
      cardEl.style.setProperty('--ry', `${tilt.ry.toFixed(2)}deg`);
      cardEl.style.setProperty('--mx', `${(50 + nx * 40).toFixed(1)}%`);
      cardEl.style.setProperty('--my', `${(50 + ny * 40).toFixed(1)}%`);
    }
  };
  const frame = (now: number) => {
    raf = 0;
    try {
      step(now);
    } catch (err) {
      // a failing frame must never leave the overlay stuck or the open flag set: go to the card
      console.error('reveal frame failed', err);
      errors++;
      try { if (phase !== 'card') toCard(); } catch { /* the card itself failed */ }
      if (errors > 20) halted = true;
    }
    if (!closed && !halted) raf = requestAnimationFrame(frame);
  };

  // ---- start ----
  try {
    if (phase === 'tree') setHint(L`Потряси ёлку`);
    else { box.size = Math.min(w, h) * 0.23; box.x = w / 2; buildCard(); }
    // reduced motion: the card is already up, and nothing moves
    if (!still()) raf = requestAnimationFrame(frame);
  } catch (err) {
    console.error('reveal failed to start', err);
    close(false);
  }

  return done;
}

/** Wire the dev hook and the login prize: a real Discord sign-in during the event opens it once.
 *  Called once at boot, after the settings are in. */
export function initReveal(): void {
  try {
    if (localStorage.getItem('mm-dev-reveal') === '1') {
      // the dev hook opens the overlay even with the animation off, so it can be finished
      window.__mmReveal = (id: string) => { void openReveal(id); };
    }
  } catch { /* private mode */ }
  const check = () => {
    if (!syncLogin()) return;
    // the manifest may not be here yet at boot: the id comes from it, never from the code
    void ensureRewardMods().then(() => {
      const id = rewardId(loginReward());
      if (id) void showReveal(id);
    });
  };
  document.addEventListener('mm:account', check);
  check();
}
