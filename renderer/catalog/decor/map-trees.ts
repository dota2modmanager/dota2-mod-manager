/* The map's trees in the Optimization window, as the builds leave them: each tree as it is, the
 * lightest of its kind (treesSimple), the lightest tree of the map (trees), or a tree set of the
 * game for Radiant or Dire (Trees from the game, map_looks_service.rs): the set's models in place of
 * the side's default models, wherever on the map those stand, as the set's pak does it.
 * The toolchain's world names each tree's node after its model (dire_tree004.dire_tree004_model);
 * the trees the map merged into one draw (agg_prop_...) have no model to go by, so they become a
 * lighter tree only when every tree does. Each tree node also brings its stump and its close-up
 * copy for the inspector, which the game shows only when they are called for: those never draw. */
import * as THREE from 'three';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { mergeMeshesAsync, tintOf } from './map-merge.ts';
import { tintPictures } from './map-tint.ts';

export type TreeMode = 'own' | 'kind' | 'map';
export type Side = 'radiant' | 'dire';
/** What a tree model becomes, by the model's name ("tree_pine_01"), as source paths; one left out keeps its own. */
export type Swaps = Record<string, string>;

/** A tree node's own model, by the node's name: "dire_tree004" of "dire_tree004.dire_tree004_model". */
export function treeModelOf(name: string): string | null {
  if (!name || /agg_prop/.test(name)) return null;
  const n = name.toLowerCase();
  if (n.includes('.')) return n.slice(0, n.indexOf('.'));
  // a tower, whose set swaps it as a tree's does: the Dire's parts are named without "_model"
  // ("dire_tower002dire_tower002") and the Radiant's base is a part of its own
  // ("radiant_tower002radiant_tower_base001"), so the window kept the Dire's own tower and the
  // Radiant's round base under the set's
  const tower = /^((?:radiant|dire)_tower\d+)(?=radiant_|dire_)/.exec(n);
  if (tower) return tower[1];
  // three takes the dot out of a node's name as it loads the map ("dire_tree004dire_tree004_model"),
  // and numbers a name it has seen; the tree's own part is its model's name twice, and a part of
  // another material keeps its number ("tree_oak_01b.tree_oak_01b_model.12", the blossom)
  return /^(.+?)\1_model\d*(?:_\d+)?$/.exec(n)?.[1] ?? null;
}

/** A stump or the inspector's close-up copy: parts of a tree node the map does not show. */
export const hiddenPart = (name: string): boolean => /_stump|_inspector/i.test(name);

export { stemOf } from './map-names.ts';

/** Radiant is the map's south-west half, Dire its north-east, split along the river's diagonal. */
export function sideAt(x: number, z: number, centre: THREE.Vector3): Side {
  return (x - centre.x) - (z - centre.z) > 0 ? 'dire' : 'radiant';
}

/** What a tree without a material of its own wears, one for all. */
const leaf = new THREE.MeshStandardMaterial({ color: 0x2c4a1e, roughness: 1, metalness: 0 });

/** A model of the game, or of a catalog mod ("mod:<file>|<model>"), as meshes ready to instance,
 * its stump and close-up copy left out. */
export async function modelParts(path: string, prepare: (m: THREE.Material) => void): Promise<THREE.Mesh[]> {
  const mod = /^mod:([^|]+)\|(.+)$/.exec(path);
  const bytes = await (mod ? window.api.decor.modModel(mod[1], mod[2]) : window.api.preview3d.model(path)).catch(() => null);
  if (!bytes) return [];
  const gltf = await new GLTFLoader().parseAsync(bytes.slice().buffer, '').catch(() => null);
  if (!gltf) return [];
  gltf.scene.updateMatrixWorld(true);
  const out: THREE.Mesh[] = [];
  gltf.scene.traverse((o) => { if ((o as THREE.Mesh).isMesh && !hiddenPart(o.name)) out.push(o as THREE.Mesh); });
  // a part whose material the toolchain could not find has none, and three draws it white: a leaf's green
  for (const p of out) if (!Array.isArray(p.material) && !(p.material.userData as { vmat?: unknown }).vmat) p.material = leaf;
  // its tint mask named as the map's own models have it (map_scene.rs prop_tint_mask): a set's
  // tower took the Dire's dark tint all over and stood black, where the game keeps it to the mask
  const mats = [...new Set(out.flatMap((p) => [p.material].flat()))];
  for (const m of mats) {
    const i = propTintMaskOf(m, gltf.parser.json as GltfJson);
    if (i !== null) m.userData.propTintMask = i;
  }
  mats.forEach(prepare);
  await Promise.all(mats.map((m) => tintPictures(m, gltf.parser)));
  return out;
}

interface GltfJson { textures?: { source?: number }[]; images?: { name?: string; uri?: string }[] }

/** The texture of a model's export that is its material's tint mask (global_lit_simple.vfx under
 * F_TINT_MASK, g_tTintMask), by the picture's name, or null for a material without one. */
export function propTintMaskOf(m: THREE.Material, json: GltfJson): number | null {
  const vmat = (m.userData as { vmat?: { IntParams?: Record<string, number>; TextureParams?: Record<string, string> } }).vmat;
  const vtex = vmat?.IntParams?.F_TINT_MASK === 1 ? vmat.TextureParams?.g_tTintMask : undefined;
  if (!vtex) return null;
  const stem = (p: string) => (p.split('/').pop() ?? p).toLowerCase();
  const want = stem(vtex);
  const i = (json.textures ?? []).findIndex((t) => {
    const img = t.source === undefined ? undefined : json.images?.[t.source];
    return !!img?.name && stem(img.name) === want;
  });
  return i < 0 ? null : i;
}

/** `parts` once at each of `places`; `lifted`: stood on the ground when its middle is at its origin;
 * `tints`: the colour the map paints each place's copy in, linear, as the game paints whatever model
 * stands there (an entity's rendercolor). */
export function instanced(parts: THREE.Mesh[], places: THREE.Matrix4[], lifted: boolean, tints?: ([number, number, number] | undefined)[]): THREE.Group {
  const group = new THREE.Group();
  const low = parts.reduce((y, x) => Math.min(y, new THREE.Box3().setFromObject(x).min.y), Infinity);
  const lift = new THREE.Matrix4().makeTranslation(0, lifted && Number.isFinite(low) ? -low : 0, 0);
  const m4 = new THREE.Matrix4();
  for (const part of parts) {
    const inst = new THREE.InstancedMesh(part.geometry, part.material, places.length);
    // a model of the game with shapes to blend (some of its trees) draws them as the part has them:
    // an instanced copy has no weights of its own, and three cannot draw it without
    if (part.morphTargetInfluences) inst.morphTargetInfluences = [...part.morphTargetInfluences];
    places.forEach((a, i) => inst.setMatrixAt(i, m4.copy(a).multiply(lift).multiply(part.matrixWorld)));
    if (tints?.some(Boolean)) tints.forEach((t, i) => inst.setColorAt(i, t ? new THREE.Color(...t) : new THREE.Color(1, 1, 1)));
    inst.instanceMatrix.needsUpdate = true;
    inst.matrixAutoUpdate = false;
    inst.castShadow = true;
    inst.receiveShadow = true;
    group.add(inst);
  }
  return group;
}

export interface Trees {
  /** `mod`: a catalog mod's trees by the name of the game's tree each stands in for, which win.
   * Gives how many of the map's trees the trees picked stand in for, or null with none picked:
   * a whole map of another kind (a desert) grows trees of its own models, which a set leaves as
   * they are, in the game too. */
  show(mode: TreeMode, set: Swaps, mod?: Record<string, string>, oneSize?: boolean, bySide?: boolean): number | null;
}

const TOWER_MODEL = /^(?:radiant|dire)_tower\d+$/;
const SIDE_MODEL: Record<Side, string> = { radiant: 'tree_pine_01', dire: 'dire_tree004' };
const SIDE_PATH: Record<Side, string> = {
  radiant: 'models/props_tree/tree_pine_01.vmdl',
  dire: 'models/props_tree/dire_tree004.vmdl',
};

/** Effective tree model stem after `trees:by-side`: wrong-side trees move to their side's default
 * stem so the preview draws that side's mod or default tree; towers and merged trees stay untouched. */
export function treeModelForSide(model: string | null, side: Side, bySide: boolean): { model: string | null; shifted: boolean } {
  if (!bySide || !model || TOWER_MODEL.test(model)) return { model, shifted: false };
  const isDire = model.includes('dire_');
  if ((side === 'dire') === isDire) return { model, shifted: false };
  return { model: SIDE_MODEL[side], shifted: true };
}

interface Place { at: THREE.Matrix4; model: string | null; side: Side; tint?: [number, number, number] }

/**
 * The trees of the map set up for switching: `kind` maps each tree model to the lightest of its
 * kind, `pathOf` each tree model's name to its model, `everyTo` is the tree every tree becomes.
 * What replaces them is instanced, one instance at each tree's place, loaded the first time it is
 * asked for.
 */
export async function mapTrees(scene: THREE.Scene, trees: THREE.Mesh[], kind: Map<string, string>, pathOf: Map<string, string>, everyTo: string | undefined,
  centre: THREE.Vector3, prepare: (m: THREE.Material) => void, changed: () => void): Promise<Trees> {
  const AGG = ' merged';
  const modelOf = (t: THREE.Mesh) => treeModelOf(t.name) ?? treeModelOf(t.parent?.name ?? '');
  const sideOf = (t: THREE.Mesh) => sideAt(t.matrixWorld.elements[12], t.matrixWorld.elements[14], centre);
  const places = new Map<string, Place>();
  for (const t of trees) {
    const e = t.matrixWorld.elements;
    const key = [12, 13, 14].map((k) => Math.round(e[k] * 4)).join('|');
    // an instance cannot turn its faces round as a mirrored object does: a mirrored tree is
    // mirrored back on one axis, which a tree does not show
    const at = t.matrixWorld.clone();
    if (at.determinant() < 0) at.multiply(new THREE.Matrix4().makeScale(-1, 1, 1));
    const was = places.get(key);
    if (!was) places.set(key, { at, model: modelOf(t), side: sideOf(t), tint: tintOf(t) });
    else was.tint ??= tintOf(t);
  }
  // the trees drawn as one mesh per model, side and material: they swap together anyway
  const own = await mergeMeshesAsync(trees, (t) => `${modelOf(t) ?? AGG}|${sideOf(t)}`, scene);
  // what replaces trees, by the model and the places it was built for
  const built = new Map<string, THREE.Group | null>();
  let mode: TreeMode = 'own';
  let set: Swaps = {};
  let mod: Record<string, string> = {};

  let oneSize = false;
  let bySide = false;

  /** what the tree at a place becomes now, or null for itself */
  // with every tree the same size a tree left as it is changes too: the map built with the switch
  // sets the size and turn of every tree entity, whatever its model (map_build.rs one_size_trees)
  const targetOf = (p: { model: string | null; side: Side }): string | null => {
    const { model, shifted } = treeModelForSide(p.model, p.side, bySide);
    return (model ? mod[model] ?? set[model] : undefined)
      ?? (mode === 'map' ? everyTo ?? null : mode === 'kind' && model ? kind.get(model) ?? null : null)
      ?? (shifted && model ? pathOf.get(model) ?? SIDE_PATH[p.side] : null)
      ?? (oneSize && model ? pathOf.get(model) ?? null : null);
  };
  // a tree's place scales its model by the map's unit and the tree's own size, 1 for six trees in
  // seven (the map's lump, 2026-11-28): the middle one is a tree at its model's size
  const scaleOf = (m: THREE.Matrix4) => new THREE.Vector3(m.elements[0], m.elements[1], m.elements[2]).length();
  const sizes = [...places.values()].map((p) => scaleOf(p.at)).sort((a, b) => a - b);
  const unit = sizes[Math.floor(sizes.length / 2)] ?? 0;
  // and straight, as the map built with the switch has it (angles 0): no turn about the up axis
  // and no lean. A place keeps the export's own turn of the model into the map's axes, which is
  // what nearly every tree has once its turn is off: the most common lean is no lean.
  const leanOf = (m: THREE.Matrix4) => {
    const e = new THREE.Euler().setFromQuaternion(new THREE.Quaternion().setFromRotationMatrix(new THREE.Matrix4().extractRotation(m)), 'YXZ');
    return [Math.round(THREE.MathUtils.radToDeg(e.x)), Math.round(THREE.MathUtils.radToDeg(e.z))];
  };
  const leans = new Map<string, number>();
  for (const p of places.values()) { const key = leanOf(p.at).join(); leans.set(key, (leans.get(key) ?? 0) + 1); }
  const upright = ([...leans].sort((a, b) => b[1] - a[1])[0]?.[0] ?? '0,0').split(',').map((d) => THREE.MathUtils.degToRad(Number(d)));
  const fullSize = (m: THREE.Matrix4) => {
    if (!(scaleOf(m) > 0 && unit > 0)) return m;
    const at = new THREE.Vector3(), turn = new THREE.Quaternion(), size = new THREE.Vector3();
    m.decompose(at, turn, size);
    const straight = new THREE.Quaternion().setFromEuler(new THREE.Euler(upright[0], 0, upright[1], 'YXZ'));
    const k = unit / scaleOf(m);
    return new THREE.Matrix4().compose(at, straight, size.multiplyScalar(k));
  };

  const apply = () => {
    // each model asked for now, with the places it stands at
    const by = new Map<string, Place[]>();
    for (const p of places.values()) {
      const to = targetOf(p);
      if (to) by.set(to, [...(by.get(to) ?? []), p]);
    }
    const keyOf = (to: string) => `${to}#${by.get(to)?.length ?? 0}${oneSize ? '#one' : ''}${bySide ? '#side' : ''}`;
    const wanted = new Map([...by.keys()].map((to) => [keyOf(to), to]));
    for (const [key, g] of built) if (g) g.visible = wanted.has(key);
    for (const [key, to] of wanted) {
      if (built.has(key)) continue;
      built.set(key, null);
      // every tree at its model's own size, as the map built with it (map_build.rs one_size_trees)
      const list = by.get(to) ?? [];
      const at = list.map((p) => (oneSize ? fullSize(p.at) : p.at));
      void modelParts(to, prepare).then((parts) => {
        if (!parts.length) return;
        // in the tint of the tree it stands in for, as the game paints it
        const g = instanced(parts, at, true, list.map((p) => p.tint));
        built.set(key, g);
        scene.add(g);
        apply();
      });
    }
    for (const [key, meshes] of own) {
      const [model, side] = key.split('|') as [string, Side];
      const to = targetOf({ model: model === AGG ? null : model, side });
      const ready = !!to && !!built.get(keyOf(to));
      for (const t of meshes) t.visible = !ready;
    }
    changed();
  };

  return {
    show(nextMode, nextSet, nextMod, nextOneSize, nextBySide) {
      mode = nextMode; set = nextSet; mod = nextMod ?? {}; oneSize = !!nextOneSize; bySide = !!nextBySide; apply();
      // a tower set swaps a tower by the same table: it is not a tree
      const tree = (model: string) => !TOWER_MODEL.test(model);
      if (![...Object.keys(set), ...Object.keys(mod)].some(tree)) return null;
      return [...places.values()].filter((p) => {
        const m = treeModelForSide(p.model, p.side, bySide).model;
        return m && tree(m) && (mod[m] ?? set[m]);
      }).length;
    },
  };
}
