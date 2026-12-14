/**
 * What the game says about the items of the heroes a hero pack is about (src/mod-parts.ts): every
 * item of those heroes out of the table, each with the materials its model in pak01 draws, the game
 * files its visuals swap and the particles it creates, and the materials of the heroes' bodies,
 * which are never an item. From main's `crates/mm-core/src/install/mod_parts.rs`.
 */
import { iconFile, ICON_NAME } from './ability-icons.ts';
import { heroDisplayName } from './hero-names.ts';
import { canonicalHeroId, itemHeroes } from './item-builder-slots.ts';
import { itemVisuals } from './item-visuals.ts';
import { modelParticleEntries } from './model-particles.ts';
import { materialsDrawn } from './model-parts.ts';
import { references } from './resource.ts';
import { inferredItemSlot, listItems, toUtf8, type SchemaItem } from './schema-items.ts';
import type { VpkIndex } from './vpk-read.ts';

const norm = (p: string) => p.replace(/\\/g, '/').trim().toLowerCase();

/** `models/x.vmdl` as the pack holds it, `models/x.vmdl_c`. */
export const compiled = (model: string) => { const m = norm(model); return m.endsWith('_c') ? m : `${m}_c`; };

/** A model or a mesh, compiled: what draws, and so what can carry an item. */
export const isModel = (p: string) => p.endsWith('.vmdl_c') || p.endsWith('.vmesh_c');

/** `models/heroes/x/` of a model path, the folder a hero's body and stock items share. */
export function heroFolder(p: string): string | null {
  if (!p.startsWith('models/heroes/')) return null;
  const end = p.indexOf('/', 14);
  return end < 0 ? null : p.slice(0, end + 1);
}

/** A hero's body (or a persona's): `models/heroes/x/x.vmdl`, the file named after its folder. */
export function isBodyModel(file: string): boolean {
  const p = norm(file);
  const folder = heroFolder(p);
  if (!folder) return false;
  const stem = p.slice(folder.length).replace(/_c$/, '').replace(/\.vmdl$/, '');
  return !stem.includes('/') && folder.slice(0, -1).endsWith(`/${stem}`);
}

/** One item of the hero as the game's table has it. */
export interface Known { id: string; name: string; slot: string; image: string; hero: string; heroes: string[]; model: string }

const known = (i: SchemaItem, heroes: string[]): Known => ({
  id: i.id,
  name: toUtf8(i.name),
  slot: inferredItemSlot(i),
  image: i.image,
  hero: heroes.length ? heroDisplayName(canonicalHeroId(heroes[0])) : '',
  heroes,
  model: i.model ? compiled(i.model) : '',
});

/** Every material a model can be drawn with: its draw calls' and those of its other material sets
 *  (an item's styles), lowercased and without the `_c`. */
function materialsOf(model: Buffer): string[] {
  let out: string[];
  try { out = materialsDrawn(model); } catch { out = []; }
  let refs: string[] = [];
  try { refs = references(model); } catch { /* none */ }
  for (const r of refs) {
    const m = norm(r).replace(/_c$/, '');
    if (m.endsWith('.vmat') && !out.includes(m)) out.push(m);
  }
  return out;
}

/** A material of a hero's own folder that the game's table does not give an item: the body's. */
export const bodily = (m: string) => m.startsWith('materials/models/heroes/') || m.startsWith('models/heroes/');

/** The particles an item creates on its hero (`particle_create`), as `.vpcf` paths. */
function createsOf(table: string, id: string): string[] {
  const v = itemVisuals(table, id);
  if (!v) return [];
  return v.modifiers
    .filter((m) => m.type.toLowerCase() === 'particle_create')
    .map((m) => norm(m.modifier).replace(/_c$/, ''))
    .filter((m) => m.endsWith('.vpcf'));
}

/** The game files an item's visuals put its own in place of, as (the game's file, the item's): an
 *  ability's particle and an ability's icon. A pack made without the item table carries the item's
 *  file at the game's path. */
export function swapsOf(table: string, id: string): [string, string][] {
  const v = itemVisuals(table, id);
  if (!v) return [];
  const out: [string, string][] = [];
  for (const m of v.modifiers) {
    const asset = norm(m.asset), modifier = norm(m.modifier);
    if (!asset || !modifier || asset === modifier) continue;
    const type = m.type.toLowerCase();
    if (type === 'particle' && (asset.endsWith('.vpcf') || asset.endsWith('.vpcf_c'))) out.push([compiled(asset), compiled(modifier)]);
    else if (type === 'ability_icon' && ICON_NAME.test(asset) && ICON_NAME.test(modifier)) out.push([iconFile(asset), iconFile(modifier)]);
  }
  return out;
}

/** What the game says about the items of the heroes a pack is about. */
export interface Game {
  /** an item's material -> the item */
  byMaterial: Map<string, number>;
  /** a model path (`.vmdl_c`) -> the item it is the model of */
  byModel: Map<string, number>;
  /** materials of the heroes' bodies: never an item */
  body: Set<string>;
  items: Known[];
  /** a game file an item puts its own in place of -> the items that do, each with its own file */
  swaps: Map<string, [number, string][]>;
  /** a particle an item creates on the hero -> the items */
  creates: Map<string, number[]>;
  /** a hero folder -> the hero whose items are kept there */
  folderHero: Map<string, string>;
}

/** `v` added to the list `m` keeps under `k`. */
export const push = <K, V>(m: Map<K, V[]>, k: K, v: V) => { const a = m.get(k); if (a) a.push(v); else m.set(k, [v]); };

/** The heroes a pack's models belong to, as the table names them: the heroes of an item whose model
 *  it carries, and of the stock items kept in the folder of a body it carries. */
function heroesOf(table: string, all: SchemaItem[], paths: string[], heroesOfItem: (i: SchemaItem) => string[]): string[] {
  const models = new Set(paths.filter(isModel));
  const folders = new Set([...models].map(heroFolder).filter((f): f is string => !!f));
  const out: string[] = [];
  for (const i of all) {
    if (!i.model) continue;
    const m = compiled(i.model);
    const f = heroFolder(m);
    if (!models.has(m) && !(i.prefab === 'default_item' && f && folders.has(f))) continue;
    for (const h of heroesOfItem(i)) if (!out.includes(h)) out.push(h);
  }
  return out;
}

/** The items of the heroes a pack is about, read out of the table and the models of pak01. */
export function readGame(table: string, pak01: VpkIndex, paths: string[]): Game {
  const all = listItems(table);
  const cache = new Map<string, string[]>();
  const heroesOfItem = (i: SchemaItem) => {
    let hs = cache.get(i.id);
    if (!hs) { try { hs = itemHeroes(table, i); } catch { hs = []; } cache.set(i.id, hs); }
    return hs;
  };
  const heroes = heroesOf(table, all, paths, heroesOfItem);
  const game: Game = { byMaterial: new Map(), byModel: new Map(), body: new Set(), items: [], swaps: new Map(), creates: new Map(), folderHero: new Map() };
  // the bodies of the heroes, and of every hero folder the pack writes into (a persona's)
  const folders = heroes.map((h) => `models/heroes/${h.replace(/^npc_dota_hero_/, '')}/`);
  for (const p of paths) { const f = heroFolder(p); if (f) folders.push(f); }
  for (const folder of new Set(folders)) {
    const name = folder.slice(0, -1).split('/').pop();
    const b = pak01.read(`${folder}${name}.vmdl_c`);
    if (b) for (const m of materialsOf(b)) game.body.add(m);
  }
  const mine = all
    .filter((i) => i.model || i.hasVisuals)
    .filter((i) => heroesOfItem(i).some((h) => heroes.includes(h)));
  // stock items first: a material a paid item shares with the stock one is the stock one's
  const order = [...mine.filter((i) => i.prefab === 'default_item'), ...mine.filter((i) => i.prefab !== 'default_item')];
  for (const i of order) {
    const at = game.items.length;
    game.items.push(known(i, heroesOfItem(i)));
    if (i.prefab !== 'default_item' && i.hasVisuals) {
      for (const [theirs, own] of swapsOf(table, i.id)) push(game.swaps, theirs, [at, own]);
      for (const p of createsOf(table, i.id)) push(game.creates, p, at);
    }
    if (!i.model) continue;
    const model = compiled(i.model);
    if (!game.byModel.has(model)) game.byModel.set(model, at);
    const folder = heroFolder(model), h = game.items[at].heroes[0];
    if (folder && h && !game.folderHero.has(folder)) game.folderHero.set(folder, h);
    const bytes = pak01.read(model);
    if (!bytes) continue;
    if (i.prefab !== 'default_item') for (const l of modelParticleEntries(bytes)) push(game.creates, l.path, at);
    if (isBodyModel(model)) {
      // a persona's body is the hero, not an item on him
      for (const m of materialsOf(bytes)) game.body.add(m);
      continue;
    }
    for (const m of materialsOf(bytes)) if (!game.byMaterial.has(m)) game.byMaterial.set(m, at);
  }
  return game;
}
