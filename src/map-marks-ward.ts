/* A cliff ward spot's outline (main's looks/map_marks_ward.rs): the walkable cliff top around the
 * carved-eye marker where a ward may stand (the navigation grid's walkable bit set, its no-ward bit
 * clear, at the top's height), flood-filled and traced round its outer edge; the height grid's flat
 * top when there is no navigation grid, and a circle when neither gives a closed region. */
import type { GridNav, HeightGrid } from './highground.ts';
import type { RibbonPolyline } from './highground-ribbon.ts';

const f = Math.fround;
const CLIFF_HEIGHT_TOL = 24, VHCG_FLAT_TOL = 8, MAX_GNV_CELLS = 25, MAX_VHCG_CELLS = 64;
/** A ward spot's circle when its cliff top cannot be traced. */
export const WARD_SPOT_RADIUS = 64;
/** The sides of a ward spot's circle. */
export const WARD_SPOT_SEGMENTS = 24;

type Cell = [number, number];
const key = (c: Cell) => `${c[0]},${c[1]}`;
const byCell = (a: Cell, b: Cell) => a[0] - b[0] || a[1] - b[1];

/** A closed circle round a point. */
export function circlePolyline(center: number[], radius: number, segments: number): RibbonPolyline {
  const n = Math.max(8, segments);
  const points = Array.from({ length: n }, (_, k): [number, number] => {
    const a = f(f(k * f(2 * Math.PI)) / n);
    return [f(center[0] + f(radius * f(Math.cos(a)))), f(center[1] + f(radius * f(Math.sin(a))))];
  });
  return { points, fallbackZ: center[2], closed: true };
}

function floodFill(seeds: Cell[], max: number, ok: (x: number, y: number) => boolean): Cell[] | null {
  if (!seeds.length || seeds.length > max) return null;
  const visited = new Map(seeds.map((s) => [key(s), s] as const));
  const queue = [...visited.values()].sort(byCell);
  while (queue.length) {
    const [x, y] = queue.shift()!;
    for (const n of [[x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]] as Cell[]) {
      if (visited.has(key(n)) || !ok(n[0], n[1])) continue;
      visited.set(key(n), n);
      if (visited.size > max) return null;
      queue.push(n);
    }
  }
  return [...visited.values()].sort(byCell);
}

/** The outer counter-clockwise edge of filled cells, its straight runs as single sides. */
function traceBoundary(cells: Cell[], step: number, ox: number, oy: number): [number, number][] {
  const filled = new Set(cells.map(key));
  const edges = new Map<string, { at: Cell; to: Cell[] }>();
  const add = (a: Cell, b: Cell) => { const k = key(a); let e = edges.get(k); if (!e) edges.set(k, (e = { at: a, to: [] })); e.to.push(b); };
  for (const [gx, gy] of cells) {
    for (const [nb, a, b] of [[[gx, gy - 1], [gx, gy], [gx + 1, gy]], [[gx + 1, gy], [gx + 1, gy], [gx + 1, gy + 1]],
      [[gx, gy + 1], [gx + 1, gy + 1], [gx, gy + 1]], [[gx - 1, gy], [gx, gy + 1], [gx, gy]]] as Cell[][]) if (!filled.has(key(nb))) add(a, b);
  }
  const ordered = [...edges.values()].sort((a, b) => byCell(a.at, b.at));
  let best: Cell[] = [], bestArea = 0;
  for (let start = ordered.find((e) => e.to.length); start; start = ordered.find((e) => e.to.length)) {
    let prev = start.at, cur = start.to.shift()!;
    const pts: Cell[] = [start.at];
    while (key(cur) !== key(start.at)) {
      pts.push(cur);
      const [dx, dy] = [cur[0] - prev[0], cur[1] - prev[1]];
      const cands = edges.get(key(cur))?.to;
      if (!cands?.length) break;
      // the rightmost turn at a diagonal pinch, so an outer loop does not cross into a hole
      const rank = (c: Cell) => { const u = [c[0] - cur[0], c[1] - cur[1]]; return u[0] === dy && u[1] === -dx ? 0 : u[0] === dx && u[1] === dy ? 1 : 2; };
      let pick = 0;
      cands.forEach((c, i) => { if (rank(c) < rank(cands[pick])) pick = i; });
      prev = cur;
      cur = cands.splice(pick, 1)[0];
    }
    const area2 = pts.reduce((s, a, i) => { const b = pts[(i + 1) % pts.length]; return s + a[0] * b[1] - b[0] * a[1]; }, 0);
    if (area2 > bestArea) { bestArea = area2; best = pts; }
  }
  const n = best.length;
  return best.flatMap((b, i) => {
    const a = best[(i + n - 1) % n], c = best[(i + 1) % n];
    const cross = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
    return cross !== 0 ? [[f(ox + f(b[0] * step)), f(oy + f(b[1] * step))] as [number, number]] : [];
  });
}

/** A ward spot's wardable cliff-top outline. */
export function wardSpotOutline(pos: number[], gnv: GridNav | null, vhcg: HeightGrid): RibbonPolyline {
  const topZ = vhcg.heightAt(pos[0], pos[1]) ?? pos[2];
  const seeds = (ox: number, oy: number, step: number, ok: (x: number, y: number) => boolean) => {
    const s: Cell[] = [];
    for (const dx of [-1, 1]) for (const dy of [-1, 1]) {
      const c: Cell = [Math.floor(f(f(f(pos[0] + dx) - ox) / step)), Math.floor(f(f(f(pos[1] + dy) - oy) / step))];
      if (ok(c[0], c[1]) && !s.some((x) => key(x) === key(c))) s.push(c);
    }
    return s;
  };
  if (gnv) {
    const cell = gnv.cellSize;
    const ok = (gx: number, gy: number) => {
      const fl = gnv.flagsAtCell(gx, gy);
      if (fl === undefined || !(fl & 0x01) || fl & 0x10) return false;
      const z = vhcg.heightAt(f(f(gx + 0.5) * cell), f(f(gy + 0.5) * cell));
      return z === undefined || Math.abs(f(z - topZ)) <= CLIFF_HEIGHT_TOL;
    };
    const cells = floodFill(seeds(0, 0, cell, ok), MAX_GNV_CELLS, ok);
    const points = cells ? traceBoundary(cells, cell, 0, 0) : [];
    if (points.length >= 3) return { points, fallbackZ: topZ, closed: true };
  }
  const step = vhcg.fineStep;
  if (step > 0) {
    const ok = (ix: number, iy: number) => {
      const x0 = f(vhcg.minX + f(ix * step)), y0 = f(vhcg.minY + f(iy * step));
      return [[x0, y0], [f(x0 + step), y0], [x0, f(y0 + step)], [f(x0 + step), f(y0 + step)]]
        .every(([x, y]) => { const z = vhcg.heightAt(x, y); return z !== undefined && Math.abs(f(z - topZ)) <= VHCG_FLAT_TOL; });
    };
    const cells = floodFill(seeds(vhcg.minX, vhcg.minY, step, ok), MAX_VHCG_CELLS, ok);
    const points = cells ? traceBoundary(cells, step, vhcg.minX, vhcg.minY) : [];
    if (points.length >= 3) return { points, fallbackZ: topZ, closed: true };
  }
  return circlePolyline(pos, WARD_SPOT_RADIUS, WARD_SPOT_SEGMENTS);
}
