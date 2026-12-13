/* The trees and props of the map's world layers, put into the 3D view's copy of the map (main's
 * looks/map_layers.rs). The toolchain's export of the world takes the entities of default_ents
 * only, and the map keeps some of its trees in the layers of the two bases (103 trees round the
 * Radiant's base, 77 round the Dire's), which the game shows from the start: without them the bases
 * stood in clearings.
 *
 * Each copy is made of a copy of the same model the export already has (same model, skin and tint),
 * placed by its entity. The export places every entity's model by the entity's own transform in the
 * window's axes: x the game's y, y its z, z its x, in metres.
 */
import { itemsOf, lumpBlocks, member, numberIn, numOf, textOf } from './map-entities.ts';
import { toLinear, type GltfJson } from './map-world-node.ts';
import type { Kv3Block, Kv3Node } from './kv3.ts';

const INCH = 0.0254;
/** The entities placed with a model whose copies the layers bring. */
const CLASSES = ['ent_dota_tree', 'prop_dynamic_clientside'];

/** Rounded half away from zero, as Rust's f64::round: the places are keyed by it. */
const round = (x: number) => Math.sign(x) * Math.round(Math.abs(x));

/** One entity with a model: its file name without .vmdl, whether a layer brings its copies, its skin,
 *  tint (0-255 sRGB), place (inches), turn (pitch, yaw, roll in degrees) and size. */
export interface Placed { stem: string; copied: boolean; skin: number; tint: [number, number, number]; at: [number, number, number]; turn: [number, number, number]; size: [number, number, number] }

function numbers(kv: Kv3Block, n: Kv3Node | undefined): number[] {
  if (n?.kind === 'array') return n.items.map((i) => numOf(kv, i)).filter((v): v is number => v !== undefined);
  if (n?.kind === 'string') return n.value.split(/\s+/).filter(Boolean).map(Number).filter((v) => Number.isFinite(v));
  return [];
}

/** The entities with a model in each lump, by the lump's name (default_ents, world_layer_...). */
export function placed(lumps: Buffer[]): Map<string, Placed[]> {
  const out = new Map<string, Placed[]>();
  for (const kv of lumpBlocks(lumps)) {
    const name = textOf(member(kv.root, 'm_name')) ?? '';
    let list = out.get(name);
    if (!list) out.set(name, (list = []));
    for (const e of itemsOf(member(kv.root, 'm_entityKeyValues'))) {
      const v = member(member(e, 'keyValues3Data'), 'values');
      if (!v) continue;
      const cls = textOf(member(v, 'classname'));
      const model = textOf(member(v, 'model'))?.replace(/^(resource_name:)+/, '').trim();
      if (!model) continue;
      const file = model.split('/').pop()!;
      if (!file.endsWith('.vmdl') || file.length === 5) continue;
      const at = numbers(kv, member(v, 'origin'));
      if (at.length < 3) continue;
      const turn = numbers(kv, member(v, 'angles')), size = numbers(kv, member(v, 'scales')), tint = numbers(kv, member(v, 'rendercolor'));
      list.push({
        stem: file.slice(0, -5).toLowerCase(), copied: !!cls && CLASSES.includes(cls),
        skin: Math.trunc(numberIn(kv, member(v, 'skin')) ?? 0),
        tint: tint.length >= 3 ? [Math.trunc(tint[0]), Math.trunc(tint[1]), Math.trunc(tint[2])] : [255, 255, 255],
        at: [at[0], at[1], at[2]], turn: turn.length >= 3 ? [turn[0], turn[1], turn[2]] : [0, 0, 0], size: size.length >= 3 ? [size[0], size[1], size[2]] : [1, 1, 1],
      });
    }
  }
  return out;
}

type M4 = number[];

/** Column-major a × b. */
function mul(a: M4, b: M4): M4 {
  const o = new Array(16).fill(0);
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) { let s = 0; for (let k = 0; k < 4; k++) s += a[k * 4 + r] * b[c * 4 + k]; o[c * 4 + r] = s; }
  return o;
}

/** The inverse of an affine matrix (column-major), or null when it has none. */
function inverse(m: M4): M4 | null {
  const a = (r: number, c: number) => m[c * 4 + r];
  const det = a(0, 0) * (a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1)) - a(0, 1) * (a(1, 0) * a(2, 2) - a(1, 2) * a(2, 0)) + a(0, 2) * (a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0));
  if (Math.abs(det) < 1e-12) return null;
  const i = new Array(16).fill(0);
  const set = (r: number, c: number, v: number) => { i[c * 4 + r] = v / det; };
  set(0, 0, a(1, 1) * a(2, 2) - a(1, 2) * a(2, 1)); set(0, 1, a(0, 2) * a(2, 1) - a(0, 1) * a(2, 2)); set(0, 2, a(0, 1) * a(1, 2) - a(0, 2) * a(1, 1));
  set(1, 0, a(1, 2) * a(2, 0) - a(1, 0) * a(2, 2)); set(1, 1, a(0, 0) * a(2, 2) - a(0, 2) * a(2, 0)); set(1, 2, a(0, 2) * a(1, 0) - a(0, 0) * a(1, 2));
  set(2, 0, a(1, 0) * a(2, 1) - a(1, 1) * a(2, 0)); set(2, 1, a(0, 1) * a(2, 0) - a(0, 0) * a(2, 1)); set(2, 2, a(0, 0) * a(1, 1) - a(0, 1) * a(1, 0));
  for (let r = 0; r < 3; r++) { let s = 0; for (let k = 0; k < 3; k++) s += i[k * 4 + r] * m[12 + k]; i[12 + r] = -s; }
  i[15] = 1;
  return i;
}

/** Where the export puts an entity's model: the game's axes to the window's after the entity's own
 *  place, turn (yaw about z, then pitch, then roll, as Source turns) and size. */
export function placement(p: Placed): M4 {
  const [pitch, yaw, roll] = p.turn.map((d) => (d * Math.PI) / 180);
  const [sp, cp, sy, cy, sr, cr] = [Math.sin(pitch), Math.cos(pitch), Math.sin(yaw), Math.cos(yaw), Math.sin(roll), Math.cos(roll)];
  const r = [
    [cy * cp, cy * sp * sr - sy * cr, cy * sp * cr + sy * sr],
    [sy * cp, sy * sp * sr + cy * cr, sy * sp * cr - cy * sr],
    [-sp, cp * sr, cp * cr],
  ];
  const g = new Array(16).fill(0);
  for (let c = 0; c < 3; c++) for (let row = 0; row < 3; row++) g[c * 4 + row] = r[row][c] * p.size[c];
  [g[12], g[13], g[14]] = p.at;
  g[15] = 1;
  const A = [0, 0, INCH, 0, INCH, 0, 0, 0, 0, INCH, 0, 0, 0, 0, 0, 1];
  const back = [0, 1 / INCH, 0, 0, 0, 0, 1 / INCH, 0, 1 / INCH, 0, 0, 0, 0, 0, 0, 1];
  return mul(mul(A, g), back);
}

const matrixOf = (n: GltfJson): M4 | null => (Array.isArray(n?.matrix) && n.matrix.length === 16 && n.matrix.every((x: unknown) => typeof x === 'number') ? n.matrix : null);

/** The export's nodes with a mesh by where they stand (whole inches of the game's x and y). */
function places(nodes: GltfJson[]): Map<string, number[]> {
  const out = new Map<string, number[]>();
  nodes.forEach((n, i) => {
    if (n?.mesh === undefined) return;
    const m = matrixOf(n);
    if (!m) return;
    const key = `${round(m[14] / INCH)},${round(m[12] / INCH)}`;
    let l = out.get(key);
    if (!l) out.set(key, (l = []));
    l.push(i);
  });
  return out;
}
const placeKey = (p: Placed) => `${round(p.at[0])},${round(p.at[1])}`;
const keysOf = (p: Placed) => [`${p.stem}|${p.skin}|${p.tint.join(',')}`, `${p.stem}|${p.skin}`, p.stem];
const once = (tint: [number, number, number]) => tint.map((c) => toLinear(c / 255));
const r4 = (c: number) => Math.round(c * 10000) / 10000;

/** The copies of the layers' entities added to the export: each made of the nodes the export made for
 *  an entity of the same model in `defaults`, placed where the layer's entity stands. How many got one. */
export function addLayerCopies(json: GltfJson, defaults: Placed[], layers: Placed[]): number {
  const nodes: GltfJson[] = json.nodes;
  if (!Array.isArray(nodes)) return 0;
  const byPlace = places(nodes);
  const templates = new Map<string, [GltfJson, M4][]>();
  for (const p of defaults) {
    const keys = keysOf(p);
    if (keys.every((k) => templates.has(k))) continue;
    const back = inverse(placement(p));
    if (!back) continue;
    const prefix = `${p.stem}.`;
    const parts: [GltfJson, M4][] = (byPlace.get(placeKey(p)) ?? []).flatMap((i) => {
      const n = nodes[i], m = matrixOf(n);
      if (typeof n?.name !== 'string' || !n.name.toLowerCase().startsWith(prefix) || !m) return [];
      const copy = structuredClone(n);
      delete copy.matrix;
      return [[copy, mul(back, m)] as [GltfJson, M4]];
    });
    if (!parts.length) continue;
    for (const k of keys) if (!templates.has(k)) templates.set(k, parts);
  }
  const added: GltfJson[] = [];
  let n = 0;
  for (const p of layers) {
    const parts = keysOf(p).map((k) => templates.get(k)).find(Boolean);
    if (!parts) continue;
    // an export that took the layers in already has the entity
    const had = (byPlace.get(placeKey(p)) ?? []).some((i) => typeof nodes[i]?.name === 'string' && nodes[i].name.toLowerCase().startsWith(`${p.stem}.`));
    if (had) continue;
    const place = placement(p);
    for (const [node, local] of parts) {
      const copy = structuredClone(node);
      copy.matrix = mul(place, local).map((x) => Math.round(x * 1e6) / 1e6);
      // the copy wears its own entity's tint, not the one of the entity it was made from
      if (p.tint.some((c) => c !== 255) || copy.extras?.tint !== undefined) copy.extras = { ...(copy.extras ?? {}), tint: once(p.tint).map(r4) };
      added.push(copy);
    }
    n++;
  }
  if (!added.length) return n;
  const first = nodes.length;
  nodes.push(...added);
  const roots = json.scenes?.[json.scene ?? 0]?.nodes;
  if (Array.isArray(roots)) for (let i = first; i < first + added.length; i++) roots.push(i);
  return n;
}

/** Each tinted entity's copy given its own tint, and the export's colours of the materials an
 *  entity's model wears made its tint once linear: the export took rendercolor to linear twice. */
export function entityTints(json: GltfJson, list: Placed[]): number {
  const nodes: GltfJson[] = json.nodes;
  if (!Array.isArray(nodes)) return 0;
  const byPlace = places(nodes);
  const factor = (m: number): number[] | null => {
    const f = json.materials?.[m]?.pbrMetallicRoughness?.baseColorFactor;
    if (!Array.isArray(f)) return null;
    const c = f.slice(0, 3).filter((x: unknown) => typeof x === 'number');
    return c.length === 3 ? c : null;
  };
  const copies: [number, number[]][] = [];
  const want = new Map<number, number[][]>();
  for (const p of list) {
    const o = once(p.tint), prefix = `${p.stem}.`, tinted = p.tint.some((c) => c !== 255);
    for (const i of byPlace.get(placeKey(p)) ?? []) {
      const n = nodes[i];
      if (typeof n?.name !== 'string' || !n.name.toLowerCase().startsWith(prefix) || typeof n.mesh !== 'number') continue;
      const mats: number[] = (json.meshes?.[n.mesh]?.primitives ?? []).map((x: GltfJson) => x?.material).filter((x: unknown) => typeof x === 'number');
      const coloured = mats.some((m) => factor(m)?.some((c) => Math.abs(c - 1) > 1e-3));
      if (tinted || coloured) copies.push([i, o]);
      if (tinted) for (const m of mats) { const l = want.get(m) ?? []; l.push(o); want.set(m, l); }
    }
  }
  let mended = 0;
  for (const [m, tints] of want) {
    const got = factor(m);
    if (!got) continue;
    // only a colour that is one of its entities' tints taken twice: a material's own colour stays
    const o = tints.find((t) => [0, 1, 2].every((k) => Math.abs(got[k] - toLinear(t[k])) < 2e-3));
    if (!o) continue;
    const f = json.materials[m].pbrMetallicRoughness.baseColorFactor;
    for (let k = 0; k < 3; k++) f[k] = Math.round(o[k] * 1e6) / 1e6;
    mended++;
  }
  for (const [i, t] of copies) nodes[i].extras = { ...(nodes[i].extras ?? {}), tint: t.map(r4) };
  return mended;
}

/** The copies of the world layers the map starts with on (every world_layer_ lump not in `hidden`)
 *  added to the export, from the map's entity lumps. How many entities. */
export function addLayers(json: GltfJson, lumps: Buffer[], hidden: Set<string>): number {
  const all = placed(lumps);
  const names = [...all.keys()].sort();
  const defaults = names.filter((k) => !k.startsWith('world_layer_')).flatMap((k) => all.get(k)!);
  // the entities' tints first, so the layers' copies take the mended materials
  entityTints(json, defaults);
  const layers = names.filter((k) => k.startsWith('world_layer_') && !hidden.has(k)).flatMap((k) => all.get(k)!.filter((p) => p.copied));
  return addLayerCopies(json, defaults.filter((p) => p.copied), layers);
}
