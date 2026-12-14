/* What the map's world node (maps/dota/worldnodes/n0.vwnod_c) says of the static props that the
 * toolchain's export of the world leaves out, laid on the export before src/map-scene.ts makes its
 * light copy (main's looks/map_scene.rs instance_tints..hide_layers and looks/map_swaps.rs): each
 * copy's tint, the world layer each model sits on, and the materials it swaps in for one draw.
 */
import { readKv3, type Kv3Block, type Kv3Node } from './kv3.ts';
import { resourceBlock } from './resource.ts';
import { itemsOf, member, numOf, textOf } from './map-entities.ts';
import type { NativeMaterial } from './loadout-material.ts';

/** The toolchain's glTF JSON, read and rewritten in place as main reads it (serde_json's Value). */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type GltfJson = any;

/** The world node the map's static props are laid out in, inside the map's archive. */
export const WORLD_NODE = 'maps/dota/worldnodes/n0.vwnod_c';

/** A Source colour channel (0-1, sRGB) in linear light. */
export const toLinear = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
/** Rounded to 4 places, as main writes a tint. */
const r4 = (c: number) => Math.round(c * 10000) / 10000;

function block(vwnod: Buffer): Kv3Block | null {
  try { return readKv3(resourceBlock(vwnod, 'DATA').data); } catch { return null; }
}

/** A scene object's model as the export names its nodes: its file without .vmdl. */
function stem(o: Kv3Node): string | null {
  const p = textOf(member(o, 'm_renderableModel'));
  if (!p) return null;
  const file = p.split('/').pop()!;
  return file.endsWith('.vmdl') ? file.slice(0, -5) : file;
}

/**
 * Each copy's tint by the name the export gives its node, in the order the copies come: the map
 * paints one rock model in a dozen greys and greens in its world node (m_sceneObjects[].m_vTintColor,
 * 0-1, and each fragment of an aggregate, 0-255), and the export drops it. Linear and whole.
 */
export function instanceTints(vwnod: Buffer): Map<string, [number, number, number][]> {
  const out = new Map<string, [number, number, number][]>();
  const kv = block(vwnod);
  if (!kv) return out;
  const tint = (n: Kv3Node | undefined, scale: number): [number, number, number] => {
    const items = itemsOf(n);
    const c = (i: number) => { const v = numOf(kv, items[i]); return v === undefined ? 1 : Math.min(1, Math.max(0, v / scale)); };
    return [toLinear(c(0)), toLinear(c(1)), toLinear(c(2))];
  };
  const list = (s: string) => { let l = out.get(s); if (!l) out.set(s, (l = [])); return l; };
  for (const o of itemsOf(member(kv.root, 'm_sceneObjects'))) {
    const s = stem(o);
    if (s) list(s).push(tint(member(o, 'm_vTintColor'), 1));
  }
  for (const o of itemsOf(member(kv.root, 'm_aggregateSceneObjects'))) {
    const s = stem(o);
    if (!s) continue;
    const l = list(s);
    for (const m of itemsOf(member(o, 'm_aggregateMeshes'))) l.push(tint(member(m, 'm_vTintColor'), 255));
  }
  return out;
}

/** The tints on the export's nodes, in their extras (`tint`), the k-th node of a name taking the k-th tint of its model; white is left off. */
export function tintNodes(json: GltfJson, tints: Map<string, [number, number, number][]>): void {
  const seen = new Map<string, number>();
  for (const n of json.nodes ?? []) {
    if (typeof n?.name !== 'string') continue;
    const at = seen.get(n.name) ?? 0;
    seen.set(n.name, at + 1);
    const t = tints.get(n.name.split('.')[0])?.[at];
    if (!t || t.every((c) => c >= 0.999)) continue;
    n.extras = { ...(n.extras ?? {}), tint: t.map(r4) };
  }
}

/** The world layer each model of the world node sits on, by its name; the base layer's are left out. */
export function modelLayers(vwnod: Buffer): Map<string, string> {
  const out = new Map<string, string>();
  const kv = block(vwnod);
  if (!kv) return out;
  const names = itemsOf(member(kv.root, 'm_layerNames')).map((n) => textOf(n) ?? '');
  for (const list of ['m_sceneObjects', 'm_aggregateSceneObjects']) {
    for (const o of itemsOf(member(kv.root, list))) {
      const s = stem(o);
      const layer = numOf(kv, member(o, 'm_nLayer'));
      if (!s || layer === undefined || layer <= 0 || names[layer] === undefined) continue;
      out.set(s, names[layer]);
    }
  }
  return out;
}

/** The export's nodes whose model sits on a world layer in `hidden` left without their mesh. */
export function hideLayers(json: GltfJson, layers: Map<string, string>, hidden: Set<string>): void {
  for (const n of json.nodes ?? []) {
    if (typeof n?.name !== 'string') continue;
    const l = layers.get(n.name.split('.')[0]);
    if (l !== undefined && hidden.has(l)) delete n.mesh;
  }
}

/** One draw of one copy that the world node paints with a material of its own (m_materialOverrides). */
export interface MaterialSwap { model: string; copy: number; draw: number; material: string }

/** The world node's material swaps; a swap on a sub-object (an aggregate's fragment) is left out. */
export function materialSwaps(vwnod: Buffer): MaterialSwap[] {
  const kv = block(vwnod);
  if (!kv) return [];
  const objects = itemsOf(member(kv.root, 'm_sceneObjects'));
  const out: MaterialSwap[] = [];
  for (const s of itemsOf(member(kv.root, 'm_materialOverrides'))) {
    const at = numOf(kv, member(s, 'm_nSceneObjectIndex')), draw = numOf(kv, member(s, 'm_nDrawCallIndex'));
    if (at === undefined || draw === undefined || (numOf(kv, member(s, 'm_nSubSceneObject')) ?? 0) !== 0 || at < 0 || draw < 0) continue;
    const material = textOf(member(s, 'm_pMaterial'));
    const o = objects[Math.trunc(at)];
    const model = o ? stem(o) : null;
    if (!material || !model) continue;
    const copy = objects.slice(0, Math.trunc(at)).filter((x) => stem(x) === model).length;
    out.push({ model, copy, draw: Math.trunc(draw), material });
  }
  return out;
}

/** The material at `path` as the toolchain's export carries it (extras.vmat). */
export function vmatJson(path: string, m: NativeMaterial): GltfJson {
  return {
    Name: path, ShaderName: m.shader,
    IntParams: Object.fromEntries(Object.entries(m.ints).map(([k, v]) => [k, Math.trunc(v)])),
    FloatParams: m.floats, VectorParams: m.vectors,
    TextureParams: Object.fromEntries(Object.entries(m.textures).map(([k, v]) => [k, v.split('/').pop()])),
  };
}

/**
 * The swaps laid on the export: the copy's draw takes a material of its own, the model's with
 * extras.vmat the swap's (`materials`: vmat path to its vmat and the uri of its colour picture). The
 * copy's mesh is copied first, so the model's other copies keep theirs.
 */
export function swapMaterials(json: GltfJson, swaps: MaterialSwap[], materials: Map<string, [GltfJson, string]>): void {
  const push = (key: string, v: GltfJson) => { (json[key] ??= []).push(v); return json[key].length - 1; };
  for (const s of swaps) {
    const got = materials.get(s.material);
    if (!got) continue;
    const [vmat, uri] = got;
    const seen = new Map<string, number>();
    const found: number[] = [];
    (json.nodes ?? []).forEach((n: GltfJson, i: number) => {
      if (typeof n?.name !== 'string') return;
      const k = seen.get(n.name) ?? 0;
      if (n.name.split('.')[0] === s.model && k === s.copy) found.push(i);
      seen.set(n.name, k + 1);
    });
    for (const node of found) {
      const mesh = json.nodes[node].mesh;
      if (typeof mesh !== 'number') continue;
      const copy = structuredClone(json.meshes[mesh]);
      const old = copy?.primitives?.[s.draw]?.material;
      if (typeof old !== 'number' || !json.materials?.[old]) continue;
      const material = structuredClone(json.materials[old]);
      const colour: string = vmat?.TextureParams?.g_tColor ?? '';
      const image = push('images', { uri, name: colour.split('/').pop() });
      push('textures', { source: image });
      const label = s.material.split('/').pop()!;
      material.name = label.endsWith('.vmat') ? label.slice(0, -5) : label;
      material.extras = { ...(material.extras ?? {}), vmat };
      copy.primitives[s.draw].material = push('materials', material);
      json.nodes[node].mesh = push('meshes', copy);
    }
  }
}
