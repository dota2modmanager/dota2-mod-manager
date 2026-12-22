/* Lines on the ground as flat ribbons that hug the terrain (main's looks/highground.rs
 * build_ribbon_mesh and build_polylines_ribbon): the high-ground line, and every ground mark's
 * outline (src/map-marks.ts). World units, Z up; float32 as main computes them. */
import type { EdgeLine, HeightGrid } from './highground.ts';

const f = Math.fround;

/** The high-ground ribbon's half-width (12 units wide), and how far above the ground it floats. */
export const RIBBON_HALF_WIDTH = 6;
const RIBBON_Z_LIFT = 8;
/** How far around a ribbon point the highest ground is looked for: stair steps and props rise above
 * the coarse height grid, and a ribbon at the grid's height hid under them in game (2026-12-10). */
const RIBBON_CLEAR_RADIUS = 40;
/** The river's water surface on the default map: a mark on the river bed would sit under it. */
export const RIVER_WATER_Z = 16;

/** A ribbon's triangles. */
export interface RibbonMesh { positions: [number, number, number][]; uvs: [number, number][]; indices: number[]; min: number[]; max: number[] }
/** An open or closed line to lay as a ribbon (a closed one does not repeat its first point). */
export interface RibbonPolyline { points: [number, number][]; fallbackZ: number; closed: boolean }
/** A mark layer's ribbon: its half-width, lift, how far around it the highest ground is looked for,
 * and the longest segment before one is cut so a straight border hugs a slope (0: never). */
export interface RibbonStyle { halfWidth: number; zLift: number; clearRadius: number; maxSegmentLen: number }

const hyp = (x: number, y: number) => f(Math.hypot(x, y));
const fract = (x: number) => f(x - Math.floor(x));

function subdivide(pts: [number, number][], closed: boolean, maxLen: number): [number, number][] {
  const clean: [number, number][] = [];
  for (const p of pts) { const q = clean[clean.length - 1]; if (!q || hyp(p[0] - q[0], p[1] - q[1]) > f(1e-3)) clean.push(p); }
  if (closed && clean.length > 1) {
    const [a, b] = [clean[0], clean[clean.length - 1]];
    if (hyp(a[0] - b[0], a[1] - b[1]) <= f(1e-3)) clean.pop();
  }
  if (maxLen <= 0 || clean.length < 2) return clean;
  const out: [number, number][] = [];
  const count = closed ? clean.length : clean.length - 1;
  for (let i = 0; i < count; i++) {
    const a = clean[i], b = clean[(i + 1) % clean.length];
    out.push(a);
    const steps = Math.max(1, Math.ceil(f(hyp(b[0] - a[0], b[1] - a[1]) / maxLen)));
    for (let s = 1; s < steps; s++) { const t = f(s / steps); out.push([f(a[0] + f(f(b[0] - a[0]) * t)), f(a[1] + f(f(b[1] - a[1]) * t))]); }
  }
  if (!closed) out.push(clean[clean.length - 1]);
  return out;
}

/** Two triangles of a quad, each turned to face up even on a tight bend (Source 2 meshes face +Z). */
function upwardQuad(pos: RibbonMesh['positions'], idx: number[], a: number, b: number, c: number, d: number): void {
  for (const [i0, i1, i2] of [[a, b, c], [b, d, c]]) {
    const [p0, p1, p2] = [pos[i0], pos[i1], pos[i2]];
    const cross = f(f(f(p1[0] - p0[0]) * f(p2[1] - p0[1])) - f(f(p1[1] - p0[1]) * f(p2[0] - p0[0])));
    idx.push(...(cross >= 0 ? [i0, i1, i2] : [i0, i2, i1]));
  }
}

function finish(positions: RibbonMesh['positions'], uvs: RibbonMesh['uvs'], indices: number[]): RibbonMesh {
  const min = [Infinity, Infinity, Infinity], max = [-Infinity, -Infinity, -Infinity];
  for (const p of positions) for (let k = 0; k < 3; k++) { min[k] = Math.min(min[k], p[k]); max[k] = Math.max(max[k], p[k]); }
  return positions.length ? { positions, uvs, indices, min, max } : { positions, uvs, indices, min: [0, 0, 0], max: [0, 0, 0] };
}

/** Open or closed lines (rectangles, polygons, circles) as one ribbon with mitred corners, never under the river's water. */
export function buildPolylinesRibbon(lines: RibbonPolyline[], vhcg: HeightGrid, style: RibbonStyle): RibbonMesh {
  const positions: RibbonMesh['positions'] = [], uvs: RibbonMesh['uvs'] = [], indices: number[] = [];
  const w = style.halfWidth, floor = f(RIVER_WATER_Z + style.zLift);
  const zAt = (x: number, y: number, fb: number) => Math.max(f((vhcg.highestNear(x, y, style.clearRadius) ?? fb) + style.zLift), floor);
  for (const line of lines) {
    const pts = subdivide(line.points, line.closed, style.maxSegmentLen);
    const n = pts.length;
    if ((line.closed && n < 3) || (!line.closed && n < 2)) continue;
    const base = positions.length;
    let dist = 0;
    for (let i = 0; i < n; i++) {
      const p = pts[i];
      if (i > 0) dist = f(dist + hyp(p[0] - pts[i - 1][0], p[1] - pts[i - 1][1]));
      let ox: number, oy: number;
      if (!line.closed && (i === 0 || i + 1 === n)) {
        const [dx, dy] = i === 0 ? [f(pts[1][0] - p[0]), f(pts[1][1] - p[1])] : [f(p[0] - pts[i - 1][0]), f(p[1] - pts[i - 1][1])];
        const l = Math.max(hyp(dx, dy), f(1e-6));
        [ox, oy] = [f(f(-dy / l) * w), f(f(dx / l) * w)];
      } else {
        const prev = pts[(i + n - 1) % n], next = pts[(i + 1) % n];
        const [ax, ay] = [f(p[0] - prev[0]), f(p[1] - prev[1])], al = Math.max(hyp(ax, ay), f(1e-6));
        const [bx, by] = [f(next[0] - p[0]), f(next[1] - p[1])], bl = Math.max(hyp(bx, by), f(1e-6));
        const [nax, nay, nbx, nby] = [f(-ay / al), f(ax / al), f(-by / bl), f(bx / bl)];
        const [mx, my] = [f(nax + nbx), f(nay + nby)], ml = hyp(mx, my);
        if (ml < f(1e-4)) [ox, oy] = [f(nax * w), f(nay * w)];
        else {
          const [ux, uy] = [f(mx / ml), f(my / ml)];
          const miter = f(w / Math.max(f(f(ux * nax) + f(uy * nay)), 0.5));
          [ox, oy] = [f(ux * miter), f(uy * miter)];
        }
      }
      const [lx, ly, rx, ry] = [f(p[0] + ox), f(p[1] + oy), f(p[0] - ox), f(p[1] - oy)];
      const u = fract(f(dist / 64));
      positions.push([lx, ly, zAt(lx, ly, line.fallbackZ)], [rx, ry, zAt(rx, ry, line.fallbackZ)]);
      uvs.push([u, 0.25], [u, 0.75]);
      if (i > 0) { const a = base + (i - 1) * 2; upwardQuad(positions, indices, a, a + 1, a + 2, a + 3); }
    }
    if (line.closed) {
      // the first pair again at the closing distance, so the texture runs on across the seam
      dist = f(dist + hyp(pts[0][0] - pts[n - 1][0], pts[0][1] - pts[n - 1][1]));
      const u = fract(f(dist / 64));
      positions.push([...positions[base]], [...positions[base + 1]]);
      uvs.push([u, 0.25], [u, 0.75]);
      const a = base + (n - 1) * 2;
      upwardQuad(positions, indices, a, a + 1, a + 2, a + 3);
    }
  }
  return finish(positions, uvs, indices);
}

/** Each high-ground line as a ribbon, its edges at the highest ground around them so it clears the stair steps. */
export function buildRibbonMesh(lines: EdgeLine[], vhcg: HeightGrid, halfWidth: number): RibbonMesh {
  const positions: RibbonMesh['positions'] = [], uvs: RibbonMesh['uvs'] = [], indices: number[] = [];
  for (const line of lines) {
    const pts = line.points;
    if (pts.length < 2) continue;
    const base = positions.length;
    let dist = 0;
    pts.forEach((p, i) => {
      if (i > 0) dist = f(dist + hyp(p[0] - pts[i - 1][0], p[1] - pts[i - 1][1]));
      let tx: number, ty: number;
      if (i === 0) [tx, ty] = [f(pts[1][0] - p[0]), f(pts[1][1] - p[1])];
      else if (i + 1 === pts.length) [tx, ty] = [f(p[0] - pts[i - 1][0]), f(p[1] - pts[i - 1][1])];
      else {
        const [ax, ay] = [f(p[0] - pts[i - 1][0]), f(p[1] - pts[i - 1][1])], al = Math.max(hyp(ax, ay), f(1e-6));
        const [bx, by] = [f(pts[i + 1][0] - p[0]), f(pts[i + 1][1] - p[1])], bl = Math.max(hyp(bx, by), f(1e-6));
        [tx, ty] = [f(f(ax / al) + f(bx / bl)), f(f(ay / al) + f(by / bl))];
      }
      const tl = Math.max(hyp(tx, ty), f(1e-6));
      const [px, py] = [f(-ty / tl), f(tx / tl)];
      const [lx, ly, rx, ry] = [f(p[0] + f(px * halfWidth)), f(p[1] + f(py * halfWidth)), f(p[0] - f(px * halfWidth)), f(p[1] - f(py * halfWidth))];
      const z = (x: number, y: number) => f((vhcg.highestNear(x, y, RIBBON_CLEAR_RADIUS) ?? line.zThreshold) + RIBBON_Z_LIFT);
      const u = fract(f(dist / 64));
      positions.push([lx, ly, z(lx, ly)], [rx, ry, z(rx, ry)]);
      uvs.push([u, 0.25], [u, 0.75]);
      if (i > 0) { const a = base + (i - 1) * 2; upwardQuad(positions, indices, a, a + 1, a + 2, a + 3); }
    });
  }
  return finish(positions, uvs, indices);
}
