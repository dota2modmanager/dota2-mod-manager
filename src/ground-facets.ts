/* The map's ground as flat triangles, the "low poly" look (main's looks/ground_facets.rs): each ground
 * picture is laid under a mesh of triangles and every triangle is filled with the average colour of
 * the picture under it, so grass stays green and paths brown, only in facets. The mesh is a grid
 * whose points are moved a little at random; the points on one edge are the points on the opposite
 * edge, so the picture still tiles across the map as the game repeats it. Each triangle is shaded a
 * little lighter or darker on top of its average, which is what makes the facets read on flat ground.
 *
 * The random sequence is main's 64-bit xorshift, in BigInt, so the same picture gives the same
 * facets here as in main's build.
 */
import { decodePng, encodePng } from './png-strip.ts';

/** How big the facets are. */
export type Facets = 'large' | 'small';
type Pt = [number, number];
type Tri = [Pt, Pt, Pt];

/** Facets out of the window's word for them, or null. */
export const parseFacets = (s: unknown): Facets | null => (s === 'large' || s === 'small' ? s : null);
const cellsOf = (f: Facets) => (f === 'large' ? 3 : 6);

/** The ground's look as the window and the record name it: "tint:rrggbb", "facets:small". */
export interface GroundStyle { tint: [number, number, number] | null; facets: Facets | null }

/** "rrggbb" as a colour; white is no tint at all. */
export function tintOf(hex: string): [number, number, number] | null {
  if (!/^[0-9a-fA-F]{6}$/.test(hex)) return null;
  const c: [number, number, number] = [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16)) as [number, number, number];
  return c.every((x) => x === 255) ? null : c;
}

/** The style out of the record's names; anything malformed is left out. */
export function styleOf(names: Iterable<string>): GroundStyle {
  const s: GroundStyle = { tint: null, facets: null };
  for (const n of names) {
    if (n.startsWith('tint:')) s.tint = tintOf(n.slice(5));
    else if (n.startsWith('facets:')) s.facets = parseFacets(n.slice(7));
  }
  return s;
}

/** A tint as the material's colour factor: sRGB to linear, as the game's tint vectors are. */
export const tintFactor = (c: [number, number, number]) => c.map((x) => { const s = x / 255; return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4; }) as [number, number, number];

const U64 = (1n << 64n) - 1n;

/** A small fixed random sequence: the same picture gives the same facets every build. */
export class Rng {
  private s: bigint;
  constructor(seed: bigint) { this.s = seed & U64; }
  /** The next number in [0, 1). */
  next(): number {
    let s = this.s;
    s ^= (s << 13n) & U64;
    s ^= s >> 7n;
    s ^= (s << 17n) & U64;
    this.s = s;
    return Number(s >> 11n) / 2 ** 53;
  }
}

/** The grid's points, `n + 1` a side, moved by up to a third of a cell; the last row and column are the first again, one picture on. */
export function points(n: number, rng: Rng): Pt[][] {
  const base: Pt[][] = Array.from({ length: n }, () => Array.from({ length: n }, () => [0, 0] as Pt));
  for (const row of base) for (let i = 0; i < n; i++) row[i] = [(rng.next() - 0.5) * 0.66, (rng.next() - 0.5) * 0.66];
  return Array.from({ length: n + 1 }, (_, y) => Array.from({ length: n + 1 }, (_, x) => {
    const [dx, dy] = base[y % n][x % n];
    return [x + dx, y + dy] as Pt;
  }));
}

/** The triangles of the grid, two a cell, the diagonals alternating. */
export function triangles(n: number, rng: Rng): Tri[] {
  const p = points(n, rng);
  const out: Tri[] = [];
  for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
    const [a, b, c, d] = [p[y][x], p[y][x + 1], p[y + 1][x + 1], p[y + 1][x]];
    if ((x + y) % 2 === 0) out.push([a, b, c], [a, c, d]);
    else out.push([a, b, d], [b, c, d]);
  }
  return out;
}

const edge = (a: Pt, b: Pt, p: Pt) => (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
function inside(t: Tri, p: Pt): boolean {
  const [e0, e1, e2] = [edge(t[0], t[1], p), edge(t[1], t[2], p), edge(t[2], t[0], p)];
  return (e0 >= 0 && e1 >= 0 && e2 >= 0) || (e0 <= 0 && e1 <= 0 && e2 <= 0);
}
const mod = (a: number, n: number) => ((a % n) + n) % n;

/** Which triangle each pixel of a `w` x `h` picture is in, tested against its own cell's and its neighbours', wrapped. */
export function owners(w: number, h: number, n: number, tris: Tri[]): Uint32Array {
  const out = new Uint32Array(w * h);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    const p: Pt = [((x + 0.5) * n) / w, ((y + 0.5) * n) / h];
    const cx = Math.floor(p[0]), cy = Math.floor(p[1]);
    let found = -1;
    look: for (let dy = -1; dy <= 1; dy++) for (let dx = -1; dx <= 1; dx++) {
      const gx = cx + dx, gy = cy + dy, wx = mod(gx, n), wy = mod(gy, n);
      // the neighbour's triangles, moved to where it sits by this pixel
      const sx = gx - wx, sy = gy - wy, cell = (wy * n + wx) * 2;
      for (let k = 0; k < 2; k++) {
        const t = tris[cell + k];
        if (inside([[t[0][0] + sx, t[0][1] + sy], [t[1][0] + sx, t[1][1] + sy], [t[2][0] + sx, t[2][1] + sy]], p)) { found = cell + k; break look; }
      }
    }
    out[y * w + x] = found >= 0 ? found : (mod(cy, n) * n + mod(cx, n)) * 2;
  }
  return out;
}

/**
 * A ground picture (PNG) as flat triangles of its own colours, the same size, as PNG, opaque: the
 * build compiles it as a colour that keeps no alpha, so the game blends the layers by their painted
 * weights alone, and the 3D view gets the same picture. Throws on a picture that will not read.
 */
export function facetPng(png: Buffer, facets: Facets): Buffer {
  const got = decodePng(png);
  if (!got) throw new Error('not a picture');
  const { rgba, width: w, height: h } = got;
  if (!w || !h) throw new Error('empty picture');
  const n = cellsOf(facets);
  // seeded by the picture's size and first bytes: another picture, other facets
  let seed = 0x9e3779b97f4a7c15n ^ BigInt(((w * 31 + h) >>> 0));
  for (const b of rgba.subarray(0, 64)) seed = (((seed << 5n) | (seed >> 59n)) & U64) ^ BigInt(b);
  const rng = new Rng(seed | 1n);
  const tris = triangles(n, rng);
  const own = owners(w, h, n, tris);
  const sum = tris.map(() => [0, 0, 0, 0]);
  own.forEach((t, i) => { const s = sum[t]; for (let c = 0; c < 3; c++) s[c] += rgba[i * 4 + c]; s[3] += 1; });
  // each facet a little lighter or darker, as if lit from one side
  const shade = tris.map(() => 0.74 + rng.next() * 0.4);
  const out = Buffer.from(rgba);
  own.forEach((t, i) => {
    const s = sum[t];
    if (!s[3]) return;
    for (let c = 0; c < 3; c++) out[i * 4 + c] = Math.min(255, Math.max(0, Math.round((s[c] / s[3]) * shade[t])));
    out[i * 4 + 3] = 255;
  });
  return encodePng(w, h, out);
}
