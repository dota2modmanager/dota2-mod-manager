/* Which of the map's props a hero walks through, read off its navigation grid (main's
 * looks/map_optimize.rs map_walkability; the measures behind each rule are in its notes): props a
 * hero can walk through are clutter Optimization may take; props that block the way stay, and so
 * does every material a tower, building, shop, fountain, cuttable tree or other piece of play wears.
 * Also the world node's bush models that share their leaves with cuttable oaks (shared_bush_models). */
import { readKv3, type Kv3Block, type Kv3Node } from './kv3.ts';
import { resourceBlock, references } from './resource.ts';
import { entities, itemsOf, member, numOf, textOf } from './map-entities.ts';
import { parseGridNav, parseHeightGrid, type HeightGrid } from './highground.ts';
import { hideModelMaterial, SHARED_BUSH_MATERIAL, type Fill } from './map-optimize-files.ts';
import type { VpkIndex } from './vpk.ts';

/** Minimum share (%) of ground-level in-bounds instances on walkable cells for a `smallRocks`
 * material to stay hidden rather than be kept as an obstacle. */
export const WALKABLE_MIN_PCT = 50;
/** Minimum walkable share (%) to take an unlisted decorative-folder material as clutter (with at
 * least one instance whose whole 3x3 is walkable). */
export const AUTO_CLUTTER_MIN_PCT = 60;
/** Higher than this above the ground is overhead ambience (Dire's chains), not an obstacle. */
const GROUND_Z_MARGIN = 180;
/** The navigation grid's flags for the void out of bounds, skipped. */
const GNV_OOB_VOID = 0x14;

/** Walkability counts for one material's placed instances. */
export interface WalkStats { inBounds: number; walkable: number; all3x3: number; groundTotal: number; groundWalkable: number }

/** At ground level inside the playable area, and blocking the way on more than half its instances. */
export const blocksPathing = (s: WalkStats) => s.groundTotal > 0 && s.groundWalkable * 100 < s.groundTotal * WALKABLE_MIN_PCT;

/** Clearly walkable in playable space, and not only perched along cliff corners. */
export const isWalkableClutter = (s: WalkStats) =>
  s.inBounds > 0 && s.walkable * 100 >= s.inBounds * AUTO_CLUTTER_MIN_PCT && s.all3x3 > 0 && !blocksPathing(s);

/** Each placed material's walkability, and the materials a piece of play wears. */
export interface MapWalk { stats: Map<string, WalkStats>; protectedMats: Set<string> }

const MAT = /materials\/[A-Za-z0-9_/.-]+?\.vmat/g;
const plain = (m: string) => { const l = m.toLowerCase(); return l.endsWith('_c') ? l.slice(0, -2) : l; };

function* kvOf(map: VpkIndex, ext: string): Generator<Kv3Block> {
  for (const p of [...map.paths()].filter((x) => x.endsWith(ext))) {
    const b = map.read(p);
    if (!b) continue;
    try { yield readKv3(resourceBlock(b, 'DATA').data); } catch { /* not readable */ }
  }
}

function vec3(kv: Kv3Block, n: Kv3Node | undefined): [number, number, number] | undefined {
  if (n?.kind === 'array' && n.items.length >= 3) {
    const v = n.items.slice(0, 3).map((x) => numOf(kv, x));
    return v.every((x) => x !== undefined) ? (v as [number, number, number]) : undefined;
  }
  if (n?.kind === 'string') {
    const v = n.value.split(/\s+/).filter(Boolean).map(Number).filter((x) => !Number.isNaN(x));
    return v.length >= 3 ? [v[0], v[1], v[2]] : undefined;
  }
  return undefined;
}

function transformXyz(kv: Kv3Block, tf: Kv3Node): [number, number, number] | undefined {
  const items = itemsOf(tf);
  const v = items.length === 3 && itemsOf(items[0]).length
    ? items.map((r) => numOf(kv, itemsOf(r)[3]))
    : items.length >= 12 ? [3, 7, 11].map((i) => numOf(kv, items[i])) : [];
  return v.length === 3 && v.every((x) => x !== undefined) ? (v as [number, number, number]) : undefined;
}

/** A clientside prop that is a structure or marker of the map rather than clutter. */
const PROTECTED_PROP = /(secretshop|logo_|statue|neutral_stash|fountain|tower|barracks|ancient|outpost|portal|shrine|lantern_of_sight|divine_sentinel|roshans_banner)/;

/** Walkability of every placed prop material on `map`, and every material a piece of play wears;
 * null when the map has no maps/dota.gnv. */
export function mapWalkability(map: VpkIndex, pak: VpkIndex): MapWalk | null {
  const raw = map.read('maps/dota.gnv');
  if (!raw) return null;
  let gnv;
  try { gnv = parseGridNav(raw); } catch { return null; }
  let vhcg: HeightGrid | null = null;
  try { const h = map.read('maps/dota.vhcg'); vhcg = h ? parseHeightGrid(h) : null; } catch { vhcg = null; }
  const cache = new Map<string, string[]>();
  const modelMats = (model: string) => {
    let v = cache.get(model);
    if (v) return v;
    const b = map.read(`${model}_c`) ?? pak.read(`${model}_c`);
    v = b ? [...new Set([...b.toString('latin1').matchAll(MAT)].map((m) => m[0].toLowerCase()))].sort() : [];
    cache.set(model, v);
    return v;
  };
  const out: MapWalk = { stats: new Map(), protectedMats: new Set() };
  const f = Math.fround;
  const walk = (gx: number, gy: number) => ((gnv.flagsAtCell(gx, gy) ?? 0) & 1) !== 0;
  const record = (mats: string[], [x, y, z]: [number, number, number]) => {
    const gx = Math.floor(f(f(x) / gnv.cellSize)), gy = Math.floor(f(f(y) / gnv.cellSize));
    const flags = gnv.flagsAtCell(gx, gy);
    if (flags === undefined || flags === GNV_OOB_VOID) return;
    const w = (flags & 1) !== 0;
    const all3 = w && [-1, 0, 1].every((dx) => [-1, 0, 1].every((dy) => walk(gx + dx, gy + dy)));
    const gz = vhcg ? vhcg.heightAt(f(x), f(y)) ?? vhcg.highestNear(f(x), f(y), 128) : undefined;
    const atGround = vhcg ? gz !== undefined && f(z) <= f(gz + GROUND_Z_MARGIN) : true;
    for (const m of mats) {
      let st = out.stats.get(m);
      if (!st) out.stats.set(m, (st = { inBounds: 0, walkable: 0, all3x3: 0, groundTotal: 0, groundWalkable: 0 }));
      st.inBounds++;
      if (w) st.walkable++;
      if (all3) st.all3x3++;
      if (atGround) { st.groundTotal++; if (w) st.groundWalkable++; }
    }
  };
  for (const kv of kvOf(map, '.vwnod_c')) {
    for (const o of itemsOf(member(kv.root, 'm_sceneObjects'))) {
      const m = textOf(member(o, 'm_renderableModel'));
      const at = m && member(o, 'm_vTransform') ? transformXyz(kv, member(o, 'm_vTransform')!) : undefined;
      if (m && at) record(modelMats(plain(m)), at);
    }
    for (const o of itemsOf(member(kv.root, 'm_aggregateSceneObjects'))) {
      const m = textOf(member(o, 'm_renderableModel'));
      const fts = itemsOf(member(o, 'm_fragmentTransforms'));
      if (!m || !fts.length) continue;
      const mats = modelMats(plain(m));
      for (const ft of fts) { const at = transformXyz(kv, ft); if (at) record(mats, at); }
    }
  }
  for (const { kv, values } of entities(lumpsOf(map))) {
    const cls = textOf(member(values, 'classname')) ?? '';
    const rawM = textOf(member(values, 'model'));
    if (rawM === undefined) continue;
    const m = plain(rawM.replace(/^(resource_name:)+/, '').trim());
    if (!m.endsWith('.vmdl')) continue;
    const mats = modelMats(m);
    const clutter = cls === 'ambient_creatures' || (cls === 'prop_dynamic_clientside' && !PROTECTED_PROP.test(m));
    if (!clutter) {
      if (!cls.startsWith('trigger_')) for (const x of mats) out.protectedMats.add(x);
      continue;
    }
    const at = vec3(kv, member(values, 'origin'));
    if (at) record(mats, at);
  }
  return out;
}

/** The map's entity lumps, as files. */
export function lumpsOf(map: VpkIndex): Buffer[] {
  return [...map.paths()].filter((p) => p.endsWith('.vents_c')).map((p) => map.read(p)).filter((b): b is Buffer => !!b);
}

/** Models the map stands as cuttable trees (ent_dota_tree), in every entity lump. */
function treeEntityModels(map: VpkIndex): Set<string> {
  const out = new Set<string>();
  for (const { values } of entities(lumpsOf(map))) {
    if (textOf(member(values, 'classname')) !== 'ent_dota_tree') continue;
    const m = textOf(member(values, 'model'));
    if (m && plain(m)) out.add(plain(m));
  }
  return out;
}

/** The world node's bush models (aggregates, or props_nature scene objects, never a tree's) that wear
 * SHARED_BUSH_MATERIAL, rewritten to wear the transparent one with their draw calls kept. */
export function sharedBushModels(map: VpkIndex, pak: VpkIndex): [string, Fill][] {
  const trees = treeEntityModels(map);
  const candidates = new Set<string>();
  for (const kv of kvOf(map, '.vwnod_c')) {
    for (const o of itemsOf(member(kv.root, 'm_aggregateSceneObjects'))) {
      const m = textOf(member(o, 'm_renderableModel'));
      if (m) candidates.add(plain(m));
    }
    for (const o of itemsOf(member(kv.root, 'm_sceneObjects'))) {
      const m = textOf(member(o, 'm_renderableModel'));
      if (m && plain(m).startsWith('models/props_nature/')) candidates.add(plain(m));
    }
  }
  const out: [string, Fill][] = [];
  for (const m of [...candidates].sort()) {
    if (m.startsWith('models/props_tree/') || trees.has(m)) continue;
    const bytes = map.read(`${m}_c`) ?? pak.read(`${m}_c`);
    if (!bytes) continue;
    let refs: string[];
    try { refs = references(bytes); } catch { continue; }
    if (!refs.some((r) => r.toLowerCase() === SHARED_BUSH_MATERIAL)) continue;
    const next = hideModelMaterial(bytes, SHARED_BUSH_MATERIAL);
    if (!next.equals(bytes)) out.push([`${m}_c`, { kind: 'bytes', data: next }]);
  }
  return out;
}
