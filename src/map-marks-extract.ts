/* Where each ground mark goes, read off the map's entity lumps and world node (main's
 * looks/map_marks.rs extract_*): a brush's footprint out of its model's physics hulls (camps' spawn
 * boxes, no-ward zones, Roshan's pits), an entity's place (runes, Tormentors) and the carved-eye
 * markers of the cliffs' ward spots. The built map's lumps first, the default map's when it has none. */
import { readKv3, numberOf, type Kv3Block, type Kv3Node } from './kv3.ts';
import { resourceBlock } from './resource.ts';
import { itemsOf, member, textOf } from './map-entities.ts';
import { readEntry } from './highground-vmdl.ts';
import { entryPath, type VpkEntry, type VpkIndex } from './vpk.ts';

const f = Math.fround;
type V3 = [number, number, number];
type P2 = [number, number];

/** A footprint on the ground, in world XY. */
export interface MarkPolygon { name: string; points: P2[]; fallbackZ: number }
/** A point mark (a rune spawn, a Tormentor), in world units. */
export interface MarkSpot { name: string; pos: V3 }

/** A member by name, any case (binary lumps keep VolumeName, StartDisabled). */
function getCi(n: Kv3Node | undefined, key: string): Kv3Node | undefined {
  if (n?.kind !== 'object') return undefined;
  const low = key.toLowerCase();
  return n.members.get(key) ?? [...n.members].find(([k]) => k.toLowerCase() === low)?.[1];
}
const strCi = (n: Kv3Node | undefined, key: string) => textOf(getCi(n, key));

function readVec3(kv: Kv3Block, n: Kv3Node | undefined, def: V3): V3 {
  const vals = n?.kind === 'array' ? n.items.filter((x) => x.kind === 'number').map((x) => numberOf(kv, x as never))
    : n?.kind === 'string' ? n.value.split(/\s+/).filter(Boolean).map(Number).filter((x) => !Number.isNaN(x)) : [];
  return vals.length >= 3 ? [vals[0], vals[1], vals[2]] : def;
}

function isTruthy(kv: Kv3Block, n: Kv3Node | undefined): boolean {
  if (!n) return false;
  if (n.kind === 'other') return n.type === 13 || (n.type === 2 && !!n.value);
  if (n.kind === 'string') return ['1', 'true'].includes(n.value.trim().toLowerCase());
  return n.kind === 'number' && numberOf(kv, n) !== 0;
}

/** Source 2's entity transform: scale, then Rz(yaw) Ry(pitch) Rx(roll), then the origin. */
function transformPoint(p: V3, origin: V3, angles: V3, scales: V3): V3 {
  const [pitch, yaw, roll] = angles.map((a) => a * (Math.PI / 180));
  const [sp, cp, sy, cy, sr, cr] = [Math.sin(pitch), Math.cos(pitch), Math.sin(yaw), Math.cos(yaw), Math.sin(roll), Math.cos(roll)];
  const r = [[cy * cp, cy * sp * sr - sy * cr, cy * sp * cr + sy * sr], [sy * cp, sy * sp * sr + cy * cr, sy * sp * cr - cy * sr], [-sp, cp * sr, cp * cr]];
  const [x, y, z] = [p[0] * scales[0], p[1] * scales[1], p[2] * scales[2]];
  return [0, 1, 2].map((i) => f(r[i][0] * x + r[i][1] * y + r[i][2] * z + origin[i])) as V3;
}

/** The 2D convex hull, counter-clockwise (Andrew's monotone chain). */
export function convexHull2d(input: P2[]): P2[] {
  const sorted = [...input].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const pts: P2[] = [];
  for (const p of sorted) { const q = pts[pts.length - 1]; if (!q || !(Math.abs(p[0] - q[0]) < 1e-2 && Math.abs(p[1] - q[1]) < 1e-2)) pts.push(p); }
  if (pts.length <= 2) return pts;
  const cross = (o: P2, a: P2, b: P2) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const half = (list: P2[]) => {
    const out: P2[] = [];
    for (const p of list) { while (out.length >= 2 && cross(out[out.length - 2], out[out.length - 1], p) <= 1e-3) out.pop(); out.push(p); }
    out.pop();
    return out;
  };
  return [...half(pts), ...half([...pts].reverse())];
}

/** A polygon's area. */
export function polygonArea(pts: P2[]): number {
  if (pts.length < 3) return 0;
  let sum = 0;
  pts.forEach((a, i) => { const b = pts[(i + 1) % pts.length]; sum += a[0] * b[1] - b[0] * a[1]; });
  return 0.5 * Math.abs(sum);
}

/** Each convex hull of a brush model's physics, as its points in the model's own space. */
function brushHulls(vmdl: Buffer): V3[][] {
  const phys = readKv3(resourceBlock(vmdl, 'PHYS').data);
  const out: V3[][] = [];
  for (const part of itemsOf(member(phys.root, 'm_parts'))) {
    for (const h of itemsOf(member(member(part, 'm_rnShape'), 'm_hulls'))) {
      const hull = member(h, 'm_Hull');
      if (!hull) continue;
      const blob = member(hull, 'm_VertexPositions');
      if (blob?.kind === 'blob' && blob.data.length >= 12) {
        const pts: V3[] = [];
        for (let i = 0; i + 12 <= blob.data.length; i += 12) pts.push([blob.data.readFloatLE(i), blob.data.readFloatLE(i + 4), blob.data.readFloatLE(i + 8)]);
        out.push(pts);
        continue;
      }
      const bounds = member(hull, 'm_Bounds');
      if (!bounds) continue;
      const lo = readVec3(phys, member(bounds, 'm_vMinBounds'), [0, 0, 0]).map(f), hi = readVec3(phys, member(bounds, 'm_vMaxBounds'), [0, 0, 0]).map(f);
      if (hi[0] > lo[0] && hi[1] > lo[1]) out.push([[lo[0], lo[1], lo[2]], [hi[0], lo[1], lo[2]], [hi[0], hi[1], lo[2]], [lo[0], hi[1], lo[2]]]);
    }
  }
  return out;
}

/** A brush entity's footprint: its hulls on the ground, one outline when they make one convex shape
 * between them (the two five-sided fountains). */
function brushFootprints(vmdl: Buffer, name: string, origin: V3, angles: V3, scales: V3): MarkPolygon[] {
  let polys: P2[][] = [];
  const all: P2[] = [];
  for (const pts of brushHulls(vmdl)) {
    const hull = convexHull2d(pts.map((p) => { const t = transformPoint(p, origin, angles, scales); return [t[0], t[1]] as P2; }));
    if (hull.length >= 3) { all.push(...hull); polys.push(hull); }
  }
  if (polys.length > 1) {
    const combined = convexHull2d(all);
    const sum = polys.reduce((a, p) => a + polygonArea(p), 0), comb = polygonArea(combined);
    if (comb > 0 && Math.abs(sum / comb - 1) <= 0.02) polys = [combined];
  }
  return polys.map((points) => ({ name, points, fallbackZ: f(origin[2]) }));
}

const compiledModel = (raw: string) => {
  const clean = raw.trim().replace(/^(resource_name:)+/, '').trim().replace(/^"+|"+$/g, '').replace(/\\/g, '/');
  return clean.toLowerCase().endsWith('_c') ? clean : `${clean}_c`;
};

/** Each lump's entities' values, with the block that holds them. */
function entitiesOf(lumps: Buffer[]): { kv: Kv3Block; v: Kv3Node }[] {
  const out: { kv: Kv3Block; v: Kv3Node }[] = [];
  for (const lump of lumps) {
    let kv: Kv3Block;
    try { kv = readKv3(resourceBlock(lump, 'DATA').data); } catch { continue; }
    for (const e of itemsOf(member(kv.root, 'm_entityKeyValues'))) { const v = member(member(e, 'keyValues3Data'), 'values'); if (v) out.push({ kv, v }); }
  }
  return out;
}

function footprintsOf(entries: VpkEntry[], defaultMap: VpkIndex, kv: Kv3Block, v: Kv3Node, label?: string): MarkPolygon[] {
  const model = strCi(v, 'model');
  if (!model) return [];
  const vmdl = readEntry(entries, defaultMap, compiledModel(model));
  if (!vmdl) return [];
  const name = label ?? (strCi(v, 'targetname') || model);
  return brushFootprints(vmdl, name, readVec3(kv, getCi(v, 'origin'), [0, 0, 0]), readVec3(kv, getCi(v, 'angles'), [0, 0, 0]), readVec3(kv, getCi(v, 'scales'), [1, 1, 1]));
}

/** The built map's lumps, else the default map's when the built ones give nothing. */
function withFallback<T>(entries: VpkEntry[], defaultMap: VpkIndex, extract: (lumps: Buffer[]) => T[]): T[] {
  const primary = entries.filter((e) => entryPath(e).endsWith('.vents_c')).map((e) => e.data);
  const found = extract(primary);
  if (found.length) return found;
  return extract([...defaultMap.paths()].filter((p) => p.toLowerCase().endsWith('.vents_c')).map((p) => defaultMap.read(p)).filter((b): b is Buffer => !!b));
}

/** The neutral camps' spawn boxes: the trigger volumes their spawners name. */
export function extractCampBorders(entries: VpkEntry[], defaultMap: VpkIndex): MarkPolygon[] {
  return withFallback(entries, defaultMap, (lumps) => {
    const ents = entitiesOf(lumps);
    const vols = new Set(ents.filter(({ v }) => strCi(v, 'classname') === 'npc_dota_neutral_spawner').map(({ v }) => strCi(v, 'volumename')).filter((x): x is string => !!x));
    return ents.flatMap(({ kv, v }) => {
      if (strCi(v, 'classname') !== 'trigger_multiple' || isTruthy(kv, getCi(v, 'startdisabled'))) return [];
      const tn = strCi(v, 'targetname') ?? '';
      const camp = vols.size ? vols.has(tn) : tn.toLowerCase().includes('neutralcamp');
      return camp ? footprintsOf(entries, defaultMap, kv, v, tn) : [];
    });
  });
}

/** Every brush of one class that does not start disabled (trigger_no_wards, trigger_boss_attackable). */
export function extractBrushClass(entries: VpkEntry[], defaultMap: VpkIndex, cls: string): MarkPolygon[] {
  return withFallback(entries, defaultMap, (lumps) => entitiesOf(lumps).flatMap(({ kv, v }) =>
    strCi(v, 'classname')?.toLowerCase() === cls.toLowerCase() && !isTruthy(kv, getCi(v, 'startdisabled')) ? footprintsOf(entries, defaultMap, kv, v) : []));
}

function spotsOf(lumps: Buffer[], dedup: number, matches: (cn: string, tn: string) => boolean): MarkSpot[] {
  const out: MarkSpot[] = [];
  for (const { kv, v } of entitiesOf(lumps)) {
    const cn = strCi(v, 'classname');
    if (!cn || isTruthy(kv, getCi(v, 'startdisabled')) || isTruthy(kv, getCi(v, 'disabled'))) continue;
    const tn = strCi(v, 'targetname') ?? '';
    if (!matches(cn, tn)) continue;
    const pos = readVec3(kv, getCi(v, 'origin'), [0, 0, 0]).map(f) as V3;
    if (!out.some((s) => f(Math.hypot(f(s.pos[0] - pos[0]), f(s.pos[1] - pos[1]))) < dedup)) out.push({ name: tn || cn, pos });
  }
  return out;
}

/** The rune spawners, power and water in the river and bounty in the jungle. */
export const extractRuneSpots = (entries: VpkEntry[], defaultMap: VpkIndex) =>
  withFallback(entries, defaultMap, (lumps) => spotsOf(lumps, 16, (cn) => cn.toLowerCase().startsWith('dota_item_rune_spawner')));

/** The Tormentor's pads: its spawners, and the start points named miniboss_location. */
export const extractTormentors = (entries: VpkEntry[], defaultMap: VpkIndex) =>
  withFallback(entries, defaultMap, (lumps) => spotsOf(lumps, 64, (cn, tn) => cn.toLowerCase() === 'npc_dota_miniboss_spawner'
    || (cn.toLowerCase() === 'info_player_start_dota' && tn.toLowerCase().includes('miniboss_location'))));

function wardSpotsOf(vwnod: Buffer): V3[] {
  const kv = readKv3(resourceBlock(vwnod, 'DATA').data);
  const layers = itemsOf(member(kv.root, 'm_layerNames')).map(textOf);
  const idx = itemsOf(member(kv.root, 'm_sceneObjectLayerIndices'));
  const out: V3[] = [];
  itemsOf(member(kv.root, 'm_sceneObjects')).forEach((o, i) => {
    if (!textOf(member(o, 'm_renderableModel'))?.toLowerCase().includes('wardspot')) return;
    const li = idx[i]?.kind === 'number' ? Math.trunc(numberOf(kv, idx[i] as never)) : undefined;
    if (li !== undefined && layers[li]?.toLowerCase().includes('destruction')) return;
    const tf = itemsOf(member(o, 'm_vTransform'));
    const flat = (tf.length === 3 && itemsOf(tf[0]).length ? tf.flatMap(itemsOf) : tf).filter((x) => x.kind === 'number').map((x) => numberOf(kv, x as never));
    if (flat.length < 12) return;
    const pos: V3 = [f(flat[3]), f(flat[7]), f(flat[11])];
    if (!out.some((w) => f(Math.hypot(f(w[0] - pos[0]), f(w[1] - pos[1]))) < 16)) out.push(pos);
  });
  return out;
}

/** The cliffs' ward spots: the carved-eye markers the world node stands. */
export function extractWardSpots(entries: VpkEntry[], defaultMap: VpkIndex): V3[] {
  const own = entries.find((e) => entryPath(e) === 'maps/dota/worldnodes/n0.vwnod_c');
  if (own) { const s = wardSpotsOf(own.data); if (s.length) return s; }
  const def = defaultMap.read('maps/dota/worldnodes/n0.vwnod_c');
  return def ? wardSpotsOf(def) : [];
}
