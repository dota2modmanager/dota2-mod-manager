/* What the Optimization window can take out of the game, group by group (main's looks/map_optimize.rs,
 * whose notes hold the measures behind each rule). Each group is a list of the game's compiled files
 * and what goes in place of each (src/map-optimize-files.ts):
 *
 * - a material becomes the game's dev/transparent, which draws nothing and casts no shadow;
 * - a particle becomes one silent particle, which starts, shows nothing and ends;
 * - a ground material (the map's terrain blends) keeps its pictures with its tints darker: dusk, or dark;
 * - a tree becomes a lighter tree: the lightest of its own kind (treesSimple), or of the whole map (trees).
 *
 * The window sets each kind of thing by a slider of steps, each step a group of its own: plants are
 * critters and grass, debris is stains, smallRocks and rocks, water is waterfalls and the river,
 * light is rays and fires. The groups the app wrote before the steps still open into all of theirs.
 * Both Roshan pits stay on every step, and props that block the way stay (src/map-walk.ts).
 *
 * The map's groups are read off the map in force each time (the materials, particles and models it
 * names); the others off pak01 by their folders. Nothing is added: every path is one the game has. */
import { PAUSE } from './steps.ts';
import { references } from './resource.ts';
import { mapParticleGroup } from './map-lights.ts';
import { mapWalkability, sharedBushModels, blocksPathing, isWalkableClutter, type MapWalk } from './map-walk.ts';
import { MATERIAL, PARTICLE, type Fill } from './map-optimize-files.ts';
import { aghanimFow, sharpFow, FOW_MATERIAL } from './map-fow.ts';
import { graphSteps, inUse } from './fx-in-use.ts';
import type { VpkIndex } from './vpk.ts';

/** Every group, in the order the window lists them; the trees' two last, the whole map's winning. */
export const GROUPS = ['critters', 'grass', 'stains', 'smallRocks', 'rocks', 'waterfalls', 'river', 'mapFx', 'rays', 'fires',
  'towerFx', 'courierFx', 'eventFx', 'weather', 'fowEdge', 'fowAghanim', 'treesSimple', 'trees', 'dusk', 'dark'] as const;
/** One of the steps. */
export type Group = (typeof GROUPS)[number];

/** How much of its colour a ground keeps in the dusk. */
export const DUSK = 0.65;
/** How much of its colour a ground keeps in the dark. */
export const DARK = 0.4;

/** The groups before the steps (or before rocks split), each the steps it covers. */
export const ALIASES: [string, Group[]][] = [
  ['plants', ['critters', 'grass']],
  ['debris', ['stains', 'smallRocks', 'rocks']],
  // records saved before smallRocks existed named "rocks" for the whole last step
  ['rocks', ['smallRocks', 'rocks']],
  ['water', ['waterfalls', 'river']],
  ['lights', ['rays', 'fires']],
];

/** Group names as the window or an older record sent them: each known group once, aliases opened out, in GROUPS' order. */
export function expand(names: Iterable<string>): Group[] {
  const want = new Set<string>();
  for (const n of names) {
    const alias = ALIASES.find(([a]) => a === n);
    if (alias) alias[1].forEach((g) => want.add(g));
    else if ((GROUPS as readonly string[]).includes(n)) want.add(n);
  }
  return GROUPS.filter((g) => want.has(g));
}

/** Each group's files, in GROUPS' order; a group with nothing on this map is empty. */
export type Plan = Map<Group, [string, Fill][]>;

const isNatureRock = (m: string) => m.startsWith('materials/models/props_nature/') && !m.includes('grass') && /(cliff|rock|boulder|stone)/.test(m);
/** Materials that build or rim the two Roshan pits, kept out of every group. */
export const isRoshanPit = (m: string) => ['props_nature/cliff_wall003', 'props_rock/crystal_01', 'props_debris/bad_sticks001'].some((x) => m.startsWith(`materials/models/${x}`));
/** Fences that block the way, kept out of smallRocks even without a navigation grid. */
export const isBlockingDebris = (m: string) => m.startsWith('materials/models/props_debris/wood_fence001');

/** The group a material of the map belongs to, if any. */
export function materialGroup(m: string): Group | null {
  if (isRoshanPit(m) || isBlockingDebris(m)) return null;
  if (/^materials\/(models\/props_wildlife\/|nature\/card_flowers)/.test(m)) return 'critters';
  if (isNatureRock(m)) return 'rocks';
  if (/^materials\/(models\/props_nature\/|nature\/card_grass)/.test(m) || m === 'materials/models/props_tree/tree_oak_leaves_08.vmat') return 'grass';
  if (/^materials\/overlays\/(blood|petals|leaves)/.test(m)) return 'stains';
  if (m.startsWith('materials/models/props_rock/')) return 'rocks';
  if (/^materials\/models\/(props_debris|props_bones|props_magic)\//.test(m)
    || /^materials\/models\/(props_teams\/(bannerbase|team_(diretide_)?banner)|promotional\/team_banner)/.test(m)
    || m.startsWith('materials/models/props_winter/present') || m === 'materials/models/props_structures/dead_fish.vmat') return 'smallRocks';
  if (/^materials\/models\/effects\/(waterfall|fountain_waterfall|liquid_pour)/.test(m)) return 'waterfalls';
  if (/^materials\/(models\/effects\/(riverflow|water_edges)|blends\/dire_lava)/.test(m)) return 'river';
  if (/lightrays/.test(m)) return 'rays';
  return null;
}

/** A building's destruction effect: kept whole, since a building falls through it. */
export const isDestruction = (p: string) => /_dest(ruction)?(_|.|$)/.test(p);

/** A tree's kind: its model's name without the numbers and letters of its variants (dire_tree004b is dire_tree). */
export function treeKind(model: string): string {
  let name = model.split('/').pop() ?? model;
  if (name.endsWith('_c')) name = name.slice(0, -2);
  if (name.endsWith('.vmdl')) name = name.slice(0, -5);
  return name.replace(/_?\d+[a-z]?\b|_?\d+[a-z]?(_|$)/g, '$1').replace(/_+$/, '');
}

/** The group of a particle of pak01 by its folder, if it is one the window takes out whole. */
export function pakParticleGroup(p: string): Group | null {
  if (!p.endsWith('.vpcf_c')) return null;
  if (p.startsWith('particles/base_attacks/ranged_tower_')) return 'towerFx';
  if (p.startsWith('particles/econ/courier/')) return 'courierFx';
  if (p.startsWith('particles/econ/events/')) return 'eventFx';
  if (p.startsWith('particles/rain_fx/')) return 'weather';
  return null;
}

/** How heavy a compiled model is to draw, by its bytes: its file and every mesh it names. */
export function modelWeight(pak: VpkIndex, path: string): number | null {
  const file = pak.read(path);
  if (!file) return null;
  let meshes = 0;
  let refs: string[] = [];
  try { refs = references(file); } catch { /* none */ }
  for (const r of refs.map((x) => x.toLowerCase()).filter((x) => x.endsWith('.vmesh') || x.endsWith('.vmesh_c'))) {
    meshes += pak.read(r.endsWith('_c') ? r : `${r}_c`)?.length ?? 0;
  }
  return file.length + meshes;
}

/** A tree the map stands, and not a stump, a sapling or a tree being cut. */
export const isTree = (m: string) => m.startsWith('models/props_tree/') && !/(stump|grow|cut|destr|fall|sapling)/.test(m);

/** The map's materials (its models' own among them), the particles it starts, and its models, in the order first named. */
export interface MapNames { mats: Set<string>; fx: Set<string>; models: string[] }

/** The names the map holds, read out of every file of it and its models' files in pak01; a pause after each stretch. */
export function* mapNamesSteps(map: VpkIndex, pak: VpkIndex): Generator<typeof PAUSE, MapNames> {
  const material = /materials\/[A-Za-z0-9_/.-]+?\.vmat/g, particle = /particles\/[A-Za-z0-9_/.-]+?\.vpcf/g, model = /models\/[A-Za-z0-9_/.-]+?\.vmdl/g;
  const out: MapNames = { mats: new Set(), fx: new Set(), models: [] };
  const seen = new Set<string>();
  let n = 0;
  for (const p of [...map.paths()]) {
    const text = map.read(p)?.toString('latin1') ?? '';
    for (const m of text.matchAll(material)) out.mats.add(m[0].toLowerCase());
    for (const m of text.matchAll(particle)) out.fx.add(m[0].toLowerCase());
    for (const m of text.matchAll(model)) {
      const l = m[0].toLowerCase();
      if (!seen.has(l)) { seen.add(l); out.models.push(l); }
    }
    if (++n % 100 === 0) yield PAUSE;
  }
  for (const m of out.models) {
    for (const x of pak.read(`${m}_c`)?.toString('latin1').matchAll(material) ?? []) out.mats.add(x[0].toLowerCase());
    if (++n % 200 === 0) yield PAUSE;
  }
  return out;
}

/** Folders whose walkable clutter a map may carry unlisted (a seasonal terrain's), and the group it goes to. */
function autoClutterFolder(m: string): Group | null {
  if (/^materials\/models\/props_(foliage|garden)\//.test(m)) return 'grass';
  if (/^materials\/models\/props_(winter|frostivus|diretide|carnival|farm)\//.test(m)) return 'smallRocks';
  return null;
}

/** A material's group on the map: materialGroup with the navigation grid's say and what play wears. */
export function resolvedGroup(m: string, walk: MapWalk | null): Group | null {
  const group = materialGroup(m);
  if (!walk) return group;
  if ((group === 'grass' || group === 'smallRocks') && walk.protectedMats.has(m)) return null;
  const st = walk.stats.get(m);
  if (group === 'smallRocks' && st && blocksPathing(st)) return null;
  if (!group && !isRoshanPit(m) && !isBlockingDebris(m) && !walk.protectedMats.has(m)) {
    const cand = autoClutterFolder(m);
    if (cand && st && isWalkableClutter(st)) return cand;
  }
  return group;
}

const byPath = (a: [string, unknown], b: [string, unknown]) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0);
/** The lightest of a list of models by weight, then by path. */
const lightest = (list: [string, number][]) => [...list].sort((a, b) => a[1] - b[1] || byPath(a, b))[0]?.[0];

/** Each group's files on `map`, with what goes in place of each; `pakDir` keys the particle graph. */
export function* planSteps(map: VpkIndex, pak: VpkIndex, pakDir: string, names?: MapNames): Generator<typeof PAUSE, Plan> {
  const { mats, fx, models } = names ?? (yield* mapNamesSteps(map, pak));
  const walk = mapWalkability(map, pak);
  yield PAUSE;
  const out: Plan = new Map(GROUPS.map((g) => [g, []]));
  const add = (g: Group, p: string, f: Fill) => out.get(g)!.push([p, f]);
  for (const m of mats) {
    const g = resolvedGroup(m, walk);
    if (g && pak.has(`${m}_c`)) add(g, `${m}_c`, MATERIAL);
  }
  out.get('grass')!.push(...sharedBushModels(map, pak));
  yield PAUSE;
  // a building's fall is what its destruction effect shows: silent, a tower just vanished
  for (const f of fx) if (!isDestruction(f) && pak.has(`${f}_c`) && !pakParticleGroup(`${f}_c`)) add(mapParticleGroup(f), `${f}_c`, PARTICLE);
  for (const p of pak.paths()) { const g = pakParticleGroup(p); if (g) add(g, p, PARTICLE); }
  yield PAUSE;
  // every tree of the map as the lightest of its kind, or as the lightest of them all
  const trees: [string, number][] = [];
  for (const m of models.filter(isTree)) { const w = modelWeight(pak, `${m}_c`); if (w !== null) trees.push([`${m}_c`, w]); }
  const light = lightest(trees);
  if (light) for (const [p] of trees) if (p !== light) add('trees', p, { kind: 'model', from: light });
  const kinds = new Map<string, [string, number][]>();
  for (const t of trees) { const k = treeKind(t[0]); kinds.set(k, [...(kinds.get(k) ?? []), t]); }
  for (const list of kinds.values()) {
    const l = lightest(list);
    for (const [p] of list) if (p !== l) add('treesSimple', p, { kind: 'model', from: l });
  }
  // the ground: the map's terrain blends, lava left as it burns
  for (const m of [...mats].sort().filter((x) => x.startsWith('materials/blends/') && !x.includes('lava'))) {
    if (!pak.has(`${m}_c`)) continue;
    add('dusk', `${m}_c`, { kind: 'darken', k: DUSK });
    add('dark', `${m}_c`, { kind: 'darken', k: DARK });
  }
  // the fog of war's edge, sharp: one material of the game's, whatever the map
  try { add('fowEdge', FOW_MATERIAL, { kind: 'bytes', data: sharpFow(pak) }); } catch { /* not this version of the game */ }
  // The second fog step overwrites the sharp edge at the same path, like dark over dusk.
  try { add('fowAghanim', FOW_MATERIAL, { kind: 'bytes', data: aghanimFow(pak) }); } catch { /* unavailable in this build */ }
  for (const [g, list] of out) {
    list.sort(byPath);
    out.set(g, list.filter((x, i) => i === 0 || x[0] !== list[i - 1][0]));
  }
  yield* spareSteps(out, pak, pakDir, new Set());
  return out;
}

/** The particles of the plan something that plays uses taken back out of it (src/fx-in-use.ts): the
 * game's own effects and swaps, and `more`, the particles the user's installed mods bring and name. */
export function* spareSteps(plan: Plan, pak: VpkIndex, pakDir: string, more: Set<string>): Generator<typeof PAUSE, void> {
  const silenced = new Set<string>();
  for (const list of plan.values()) for (const [p, f] of list) if (f.kind === 'particle') silenced.add(p.toLowerCase());
  if (!silenced.size) return;
  const used = inUse(yield* graphSteps(pak, pakDir), silenced, more);
  if (!used.size) return;
  for (const [g, list] of plan) plan.set(g, list.filter(([p, f]) => f.kind !== 'particle' || !used.has(p.toLowerCase())));
}
