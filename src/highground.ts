/* The map's two grids, as main's looks/highground.rs reads them: Dota's navigation grid
 * (maps/dota.gnv: a cell's flags, bit 0 walkable) and its height grid (maps/dota.vhcg: a coarse
 * 128-unit grid whose subdivided cells hold a fine heightfield). Optimization reads them to keep the
 * props a hero walks around (src/map-walk.ts); the high-ground line traces its ramps on them.
 * The numbers are float32s, as in main, so a height lands where main's lands. */

const f = Math.fround;
/** The height grid's value for a cell with no ground. */
export const EMPTY_Z = -10_000;

/** Dota's navigation grid. */
export interface GridNav {
  cellSize: number;
  /** the grid's corners in world units: x0, y0, x1, y1 */
  bounds: [number, number, number, number];
  width: number;
  height: number;
  minX: number;
  minY: number;
  /** a cell's flags, or undefined off the grid */
  flagsAtCell(gx: number, gy: number): number | undefined;
  walkable(wx: number, wy: number): boolean;
}

/** The navigation grid out of maps/dota.gnv; throws on a file that is not one. */
export function parseGridNav(data: Buffer): GridNav {
  if (data.length < 32 || data.readUInt32LE(0) !== 0xfadebead) throw new Error('gnv: bad header');
  const cellSize = data.readFloatLE(4);
  const width = data.readInt32LE(16), height = data.readInt32LE(20);
  const minX = data.readInt32LE(24), minY = data.readInt32LE(28);
  if (!(cellSize > 0) || width <= 0 || height <= 0) throw new Error('gnv: invalid dimensions');
  if (data.length < 32 + width * height) throw new Error('gnv: truncated cell grid');
  const cells = data.subarray(32, 32 + width * height);
  const flagsAtCell = (gx: number, gy: number) => {
    const ix = gx - minX, iy = gy - minY;
    return ix < 0 || iy < 0 || ix >= width || iy >= height ? undefined : cells[iy * width + ix];
  };
  return {
    cellSize, width, height, minX, minY, flagsAtCell,
    bounds: [f(minX * cellSize), f(minY * cellSize), f((minX + width) * cellSize), f((minY + height) * cellSize)],
    walkable: (wx, wy) => ((flagsAtCell(Math.floor(f(wx / cellSize)), Math.floor(f(wy / cellSize))) ?? 0) & 1) !== 0,
  };
}

/** Dota's height grid. */
export interface HeightGrid {
  nx: number;
  ny: number;
  sub: number;
  cellSize: number;
  minX: number;
  minY: number;
  /** the ground's height at a point, bilinear on the fine grid; undefined off the terrain */
  heightAt(wx: number, wy: number): number | undefined;
  /** the highest ground within `r` of a point, sampled on a 5x5 grid */
  highestNear(wx: number, wy: number, r: number): number | undefined;
  /** the fine grid's step, and each coarse cell's index into `fine` (-1: flat or empty) */
  fineStep: number;
  fineIdx: Int32Array;
  fine: Float32Array;
}

/** The height grid out of maps/dota.vhcg; throws on a file that is not one. */
export function parseHeightGrid(data: Buffer): HeightGrid {
  if (data.length < 36 || data.toString('latin1', 0, 4) !== 'vhcg') throw new Error('vhcg: bad header');
  const header = data.readUInt32LE(8), nx = data.readUInt32LE(12), ny = data.readUInt32LE(16), sub = data.readUInt32LE(20);
  const cellSize = data.readFloatLE(24), minX = data.readFloatLE(28), minY = data.readFloatLE(32);
  if (header < 36 || !nx || !ny || sub < 2 || !(cellSize > 0)) throw new Error('vhcg: invalid header fields');
  const count = nx * ny, fineStart = header + count * 9;
  if (data.length < fineStart) throw new Error('vhcg: truncated coarse grid');
  const coarse = new Float32Array(count), fineIdx = new Int32Array(count);
  let cells = 0;
  for (let i = 0; i < count; i++) {
    const off = header + i * 9;
    coarse[i] = data.readFloatLE(off);
    fineIdx[i] = data[off + 8] ? cells++ : -1;
  }
  const floats = cells * sub * sub;
  if (data.length < fineStart + floats * 4) throw new Error('vhcg: truncated fine heightfield');
  const fine = new Float32Array(floats);
  for (let i = 0; i < floats; i++) fine[i] = data.readFloatLE(fineStart + i * 4);
  const step = f(cellSize / (sub - 1));
  const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
  const heightAt = (wx: number, wy: number): number | undefined => {
    const cx = Math.floor(f(f(wx - minX) / cellSize)), cy = Math.floor(f(f(wy - minY) / cellSize));
    if (cx < 0 || cy < 0 || cx >= nx || cy >= ny) return undefined;
    const idx = cy * nx + cx, fi = fineIdx[idx];
    if (fi < 0) return coarse[idx] > EMPTY_Z ? coarse[idx] : undefined;
    const lx = f(f(wx - f(minX + f(cx * cellSize))) / step), ly = f(f(wy - f(minY + f(cy * cellSize))) / step);
    const ix = clamp(Math.floor(lx), 0, sub - 2), iy = clamp(Math.floor(ly), 0, sub - 2);
    const fx = clamp(f(lx - ix), 0, 1), fy = clamp(f(ly - iy), 0, 1);
    const base = fi * sub * sub;
    const z00 = fine[base + iy * sub + ix], z10 = fine[base + iy * sub + ix + 1];
    const z01 = fine[base + (iy + 1) * sub + ix], z11 = fine[base + (iy + 1) * sub + ix + 1];
    if (z00 <= EMPTY_Z || z10 <= EMPTY_Z || z01 <= EMPTY_Z || z11 <= EMPTY_Z) return undefined;
    const lo = f(f(z00 * f(1 - fx)) + f(z10 * fx)), hi = f(f(z01 * f(1 - fx)) + f(z11 * fx));
    return f(f(lo * f(1 - fy)) + f(hi * fy));
  };
  return {
    nx, ny, sub, cellSize, minX, minY, heightAt, fineStep: step, fineIdx, fine,
    highestNear(wx, wy, r) {
      let best: number | undefined;
      for (let i = -2; i <= 2; i++) {
        for (let j = -2; j <= 2; j++) {
          const z = heightAt(f(wx + f(f(i * r) / 2)), f(wy + f(f(j * r) / 2)));
          if (z !== undefined) best = best === undefined ? z : Math.max(best, z);
        }
      }
      return best;
    },
  };
}

/* The high-ground line (main's highground.rs derive_edges): the walkable ramp contours where the
 * elevation tier switches, every 128 units and 32 below each plateau (z = 96, 224, 352, 480), where
 * high-ground vision and the uphill miss chance flip, traced by marching squares on the fine grid. */
const STEP_HEIGHT = 128, THRESHOLD_OFFSET = 32;
/** The elevations traced: river to low ground, low to high, high to the fountain, the cliffs. */
export const LEVELS = [1, 2, 3, 4].map((k) => k * STEP_HEIGHT - THRESHOLD_OFFSET);
/** Ramp-corner stubs shorter than one navigation cell are dropped. */
const MIN_POLYLINE_LEN = 64;
/** How far up and down the slope is tested for walkability, which leaves steep cliff walls out. */
const WALK_PROBE = 24;

/** One connected stretch of the high-ground line across a walkable ramp. */
export interface EdgeLine { zThreshold: number; points: [number, number, number][] }

/** A line's length on the ground. */
export const lineLength = (l: { points: number[][] }) => l.points.slice(1).reduce((a, p, i) => f(a + f(Math.hypot(p[0] - l.points[i][0], p[1] - l.points[i][1]))), 0);

type Seg = [[number, number, number], [number, number, number], number];
const CASES: Record<number, [number, number][]> = { 1: [[3, 0]], 14: [[3, 0]], 2: [[0, 1]], 13: [[0, 1]], 3: [[3, 1]], 12: [[3, 1]], 4: [[1, 2]], 11: [[1, 2]], 6: [[0, 2]], 9: [[0, 2]], 7: [[3, 2]], 8: [[3, 2]] };

/** Every walkable high-ground line of the map. */
export function deriveEdges(vhcg: HeightGrid, gnv: GridNav): EdgeLine[] {
  const [gx0, gy0, gx1, gy1] = gnv.bounds;
  const { sub, fine, fineStep: step, cellSize } = vhcg;
  const segs: Seg[] = [];
  for (let cy = 0; cy < vhcg.ny; cy++) {
    const by = f(vhcg.minY + f(cy * cellSize));
    if (f(by + cellSize) < gy0 || by > gy1) continue;
    for (let cx = 0; cx < vhcg.nx; cx++) {
      const fi = vhcg.fineIdx[cy * vhcg.nx + cx];
      if (fi < 0) continue;
      const bx = f(vhcg.minX + f(cx * cellSize));
      if (f(bx + cellSize) < gx0 || bx > gx1) continue;
      const base = fi * sub * sub;
      for (let iy = 0; iy < sub - 1; iy++) {
        const y0 = f(by + f(iy * step)), y1 = f(y0 + step);
        for (let ix = 0; ix < sub - 1; ix++) {
          const z00 = fine[base + iy * sub + ix], z10 = fine[base + iy * sub + ix + 1];
          const z11 = fine[base + (iy + 1) * sub + ix + 1], z01 = fine[base + (iy + 1) * sub + ix];
          if (z00 <= EMPTY_Z || z10 <= EMPTY_Z || z11 <= EMPTY_Z || z01 <= EMPTY_Z) continue;
          const zMin = Math.min(z00, z10, z11, z01), zMax = Math.max(z00, z10, z11, z01);
          const x0 = f(bx + f(ix * step)), x1 = f(x0 + step);
          const gx = f(f(f(z10 - z00) + f(z11 - z01)) * 0.5), gy = f(f(f(z01 - z00) + f(z11 - z10)) * 0.5);
          const glen = Math.max(f(Math.hypot(gx, gy)), f(1e-6));
          const nxu = f(gx / glen), nyu = f(gy / glen);
          const center = f(0.25 * f(f(f(z00 + z10) + z11) + z01));
          for (const t of LEVELS) {
            if (t <= zMin || t > zMax) continue;
            const mask = (z00 >= t ? 1 : 0) | (z10 >= t ? 2 : 0) | (z11 >= t ? 4 : 0) | (z01 >= t ? 8 : 0);
            if (mask === 0 || mask === 15) continue;
            const interp = (a: number, b: number, za: number, zb: number) => {
              const d = f(zb - za);
              return Math.abs(d) < f(1e-6) ? f(0.5 * f(a + b)) : f(a + f(f(b - a) * Math.min(1, Math.max(0, f(f(t - za) / d)))));
            };
            const edge = (e: number): [number, number] => (e === 0 ? [interp(x0, x1, z00, z10), y0] : e === 1 ? [x1, interp(y0, y1, z10, z11)]
              : e === 2 ? [interp(x0, x1, z01, z11), y1] : [x0, interp(y0, y1, z00, z01)]);
            const pairs = mask === 5 ? (center >= t ? [[3, 2], [0, 1]] : [[3, 0], [1, 2]])
              : mask === 10 ? (center >= t ? [[3, 0], [1, 2]] : [[3, 2], [0, 1]]) : CASES[mask] ?? [];
            for (const [e0, e1] of pairs) {
              const p0 = edge(e0), p1 = edge(e1);
              const mx = f(0.5 * f(p0[0] + p1[0])), my = f(0.5 * f(p0[1] + p1[1]));
              // walkable across the ramp, up and down, so the cliff walls between plateaus are left out
              if (gnv.walkable(mx, my) && gnv.walkable(f(mx + f(nxu * WALK_PROBE)), f(my + f(nyu * WALK_PROBE)))
                && gnv.walkable(f(mx - f(nxu * WALK_PROBE)), f(my - f(nyu * WALK_PROBE)))) segs.push([[p0[0], p0[1], t], [p1[0], p1[1], t], t]);
            }
          }
        }
      }
    }
  }
  return chainSegments(segs);
}

const ptKey = (p: number[]) => `${Math.round(f(p[0] * 4))},${Math.round(f(p[1] * 4))},${Math.round(p[2])}`;

/** The segments joined end to end into lines. */
function chainSegments(segs: Seg[]): EdgeLine[] {
  const adj = new Map<string, [number, 0 | 1][]>();
  const at = (k: string) => { let v = adj.get(k); if (!v) adj.set(k, (v = [])); return v; };
  segs.forEach(([a, b], i) => { at(ptKey(a)).push([i, 0]); at(ptKey(b)).push([i, 1]); });
  const used = new Array<boolean>(segs.length).fill(false);
  const out: EdgeLine[] = [];
  const next = (p: number[]) => adj.get(ptKey(p))?.find(([j]) => !used[j]);
  for (let i = 0; i < segs.length; i++) {
    if (used[i]) continue;
    used[i] = true;
    const pts = [segs[i][0], segs[i][1]];
    for (let n = next(pts[pts.length - 1]); n; n = next(pts[pts.length - 1])) { used[n[0]] = true; pts.push(n[1] === 0 ? segs[n[0]][1] : segs[n[0]][0]); }
    for (let n = next(pts[0]); n; n = next(pts[0])) { used[n[0]] = true; pts.unshift(n[1] === 0 ? segs[n[0]][1] : segs[n[0]][0]); }
    const line = { zThreshold: segs[i][2], points: pts };
    if (lineLength(line) >= MIN_POLYLINE_LEN) out.push(line);
  }
  return out;
}
