/* The map's overlays (F_OVERLAY: the rune's cracks, blood, the paths' edges, the Dire's stones) put
 * back where the map has them before src/map-scene.ts makes its light copy (main's
 * looks/map_overlays.rs).
 */
import type { GltfJson } from './map-world-node.ts';

/** How far the toolchain's export lifts an overlay off what it lies on, along each vertex's normal:
 *  1/2.54 of a metre, and only when it writes the materials too (Source2Viewer 20.1). The game draws an
 *  overlay where its vertices are; lifted, the Dire rune's pad drew over its cracks. */
const OVERLAY_LIFT = Math.fround(1 / 2.54);

/** The overlays' positions put back where the map has them, by POSITION accessor, packed tight. */
export function overlayPositions(json: GltfJson, bin: Buffer): Map<number, Buffer> {
  const accessors = json.accessors ?? [], views = json.bufferViews ?? [], materials = json.materials ?? [];
  const read = (a: number): [number, number, number][] | null => {
    const acc = accessors[a];
    if (!acc || acc.componentType !== 5126 || acc.type !== 'VEC3' || acc.sparse) return null;
    const view = views[acc.bufferView];
    if (!view || typeof acc.count !== 'number') return null;
    const off = (view.byteOffset ?? 0) + (acc.byteOffset ?? 0);
    const stride = view.byteStride > 0 ? view.byteStride : 12;
    const out: [number, number, number][] = [];
    for (let i = 0; i < acc.count; i++) {
      const s = off + i * stride;
      if (s + 12 > bin.length) return null;
      out.push([bin.readFloatLE(s), bin.readFloatLE(s + 4), bin.readFloatLE(s + 8)]);
    }
    return out;
  };
  const out = new Map<number, Buffer>();
  for (const mesh of json.meshes ?? []) {
    for (const p of mesh?.primitives ?? []) {
      const overlay = materials[p.material]?.extras?.vmat?.IntParams?.F_OVERLAY === 1;
      const pa = p.attributes?.POSITION, na = p.attributes?.NORMAL;
      if (typeof pa !== 'number' || typeof na !== 'number' || !overlay || out.has(pa)) continue;
      const ps = read(pa), ns = read(na);
      if (!ps || !ns || ps.length !== ns.length) continue;
      const data = Buffer.alloc(ps.length * 12);
      // in single precision, as main computes it, so the bytes are the same
      ps.forEach((v, i) => { for (let k = 0; k < 3; k++) data.writeFloatLE(Math.fround(v[k] - Math.fround(ns[i][k] * OVERLAY_LIFT)), i * 12 + k * 4); });
      out.set(pa, data);
    }
  }
  return out;
}

/** The smallest and largest x, y and z of positions packed tight (three floats each); null for none. */
export function bounds(data: Buffer): [number[], number[]] | null {
  if (!data.length) return null;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i + 12 <= data.length; i += 12) {
    for (let k = 0; k < 3; k++) { const v = data.readFloatLE(i + k * 4); lo[k] = Math.min(lo[k], v); hi[k] = Math.max(hi[k], v); }
  }
  return [lo, hi];
}
