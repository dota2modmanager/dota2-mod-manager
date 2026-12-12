/* The drawing helpers and the painted tree of the handing-over (reveal.ts): sprites, seeded
 * randomness, the tree picture with its lights and baubles, and the small maths and types
 * the scene shares. Kept apart so the scene itself stays one readable file. */
export const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
export const TAU = Math.PI * 2;
export const rand = (a: number, b: number) => a + Math.random() * (b - a);
export const clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(b, v));
export const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
export const CONFETTI = ['#9fd4ff', '#5cb6ff', '#ff8f9c', '#ffd34d', '#6fd16f', '#c58bff', '#ffffff'];
export const WARM = ['255,214,150', '255,180,100', '255,236,200', '255,150,90', '255,222,120'];
export const BAUBLES: Array<[number, number, number]> = [[350, 70, 46], [44, 82, 55], [212, 66, 52], [0, 0, 84], [320, 52, 50], [160, 50, 38]];

export type Phase = 'tree' | 'drop' | 'gift' | 'burst' | 'card';
export type Kind = 'puff' | 'flake' | 'confetti' | 'spark';

export interface Pt { x: number; y: number }
export interface Particle {
  x: number; y: number; vx: number; vy: number; life: number; max: number;
  size: number; grow: number; color: string; rot: number; vr: number; ph: number; kind: Kind;
}
export interface Flake { x: number; y: number; v: number; s: number; ph: number; l: number }
export interface Node extends Pt { px: number; py: number }
export interface Rope { pts: Node[]; grabbed: boolean; side: number }
/** Something hung on the tree: x from the axis, y in the picture; k how far it lags the crown. */
export interface Orn { x: number; y: number; r: number; ph: number; k: number; c: number }
export interface TreeArt {
  img: HTMLCanvasElement; ow: number; oh: number; ax: number; top: number; by: number; total: number;
  tips: Pt[]; baubles: Orn[]; swags: Pt[][]; lights: Array<Orn & { s: number; i: number }>;
}
export interface Pal { l0: string; l1: string; r0: string; r1: string; t0: string; t1: string }


export const sprites = new Map<string, HTMLCanvasElement>();
/** A cached radial-gradient dot: the cheap way to draw soft snow and glows many times a frame. */
export function sprite(key: string, size: number, stops: Array<[number, string]>): HTMLCanvasElement {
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
export const soft = () => sprite('soft', 64, [[0, 'rgba(255,255,255,1)'], [0.4, 'rgba(255,255,255,0.45)'], [1, 'rgba(255,255,255,0)']]);
export const glow = (rgb: string) => sprite(`g${rgb}`, 64, [[0, `rgba(${rgb},1)`], [0.18, `rgba(${rgb},0.6)`], [0.5, `rgba(${rgb},0.14)`], [1, `rgba(${rgb},0)`]]);

/** Small seeded generator: the tree looks the same each time it is redrawn after a resize. */
export function seeded(seed: number): () => number {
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
export function renderTree(total: number, halfCap: number, dpr: number): TreeArt {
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
