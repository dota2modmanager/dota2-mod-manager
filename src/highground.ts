/* The map's two grids, as main's looks/highground.rs reads them: Dota's navigation grid
 * (maps/dota.gnv: a cell's flags, bit 0 walkable) and its height grid (maps/dota.vhcg: a coarse
 * 128-unit grid whose subdivided cells hold a fine heightfield). Optimization reads them to keep the
 * props a hero walks around (src/map-walk.ts); the high-ground line traces its ramps on them.
 * The numbers are float32s, as in main, so a height lands where main's lands. */

const f = Math.fround;
const EMPTY_Z = -10_000;

/** Dota's navigation grid. */
export interface GridNav {
  cellSize: number;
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
    nx, ny, sub, cellSize, minX, minY, heightAt,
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
