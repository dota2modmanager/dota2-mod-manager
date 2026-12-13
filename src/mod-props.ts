/* A catalog mod of the world shown in 3D before it goes in: a ward, a creep, a tower, Roshan, an
 * ancient, the Tormentor, a courier, a pedestal or a tree set (the mod window's stage, beside the
 * heroes' of src/mod-look.ts). From main's models/mod_props.rs.
 *
 * The mod is unpacked as a hero mod is, and the models shown are the mod's own: the models it
 * brings. A mod that brings none recolours the game's, so the game's models of the category stand
 * in, read with the mod's files over them: the units of the category in the game's npc_units.txt,
 * or for a pedestal the loadout's. Each is exported in its idle where it has one, and dressed with
 * its materials' pictures, the mod's own in place of the game's.
 *
 * The models of one side that stand in one place go together (an ancient and its base): the window
 * shows one group as the body with the rest as its parts, the other groups beside it. The body
 * plays the effects the game gives its category (an ancient's ambience), the ones its model lists,
 * and the roots of those the mod brings at the game's paths, so a mod whose look is an effect (a
 * dragon drawn by the ancient's ambience) shows.
 */
import crypto from 'node:crypto';

import { blockBounds, eachChild } from './schema-kv.ts';
import { idleSequence, modelSequences } from './model-loadout.ts';

/** The catalog's categories this stage shows. */
export const PROPS = ['wards', 'creeps', 'towers', 'roshan', 'ancient', 'tormentor', 'couriers', 'pedestal', 'trees'] as const;

/** At most this many models on the stage: a mod of a whole creep set brings a dozen. */
export const MAX_MODELS = 6;

/** At most this many effects on the body: a tower mod brings a hundred and thirty. */
export const MAX_EFFECTS = 8;

/** At most this many paths are looked at, before the same model under several of them is put together. */
const MAX_LOOKED = 64;

/** The pedestal the hero loadout stands on. */
export const PEDESTAL = 'models/heroes/pedestal/loadout_pedestal_2023.vmdl';

/** Models the game stands with a category's own, in the same place: an ancient's base. */
const EXTRAS: Record<string, string[]> = { ancient: ['models/props_structures/dire_ancient_base001.vmdl'] };

/** The effects the game plays on a category's own, each on the side it is for. */
const EFFECTS: Record<string, string[]> = {
  ancient: ['particles/radiant_fx2/good_ancient001_ambient.vpcf', 'particles/dire_fx/bad_ancient_ambient.vpcf'],
};

/** The units whose models stand for a category in npc_units.txt, Radiant's first. */
const UNITS: Record<string, string[]> = {
  wards: ['npc_dota_observer_wards', 'npc_dota_sentry_wards'],
  creeps: ['npc_dota_creep_goodguys_melee', 'npc_dota_creep_goodguys_ranged', 'npc_dota_goodguys_siege', 'npc_dota_creep_badguys_melee', 'npc_dota_creep_badguys_ranged', 'npc_dota_badguys_siege'],
  towers: ['npc_dota_goodguys_tower1_mid', 'npc_dota_badguys_tower1_mid'],
  roshan: ['npc_dota_roshan'],
  ancient: ['npc_dota_goodguys_fort', 'npc_dota_badguys_fort'],
  tormentor: ['npc_dota_miniboss'],
  couriers: ['npc_dota_courier'],
};

/** The units of the game whose models stand for a category, none for a category of no unit. */
export const unitsOf = (category: string): string[] => UNITS[category] ?? [];

const plain = (p: string) => p.replace(/\\/g, '/').toLowerCase().replace(/_c$/, '');
const nameOf = (p: string) => p.split('/').pop()!.toLowerCase();

/** The side a path is for, by the words the game names its sides with; null for both. */
export function sideOf(p: string): 'dire' | 'radiant' | null {
  const name = nameOf(p);
  if (['bad_', 'dire', '_bad'].some((w) => name.includes(w))) return 'dire';
  if (['good_', 'radiant', '_good'].some((w) => name.includes(w))) return 'radiant';
  return null;
}

/** The models in groups of what stands in one place: for an ancient, each side's together, the first
 *  its ancient; for the rest, each model alone. */
export function groupsOf(category: string, models: string[]): string[][] {
  if (category !== 'ancient') return models.map((m) => [m]);
  const out: string[][] = [];
  for (const side of ['radiant', 'dire', null] as const) {
    // the ancient first, its base after it (a stable sort, as main's)
    const g = models.filter((m) => sideOf(m) === side).sort((a, b) => Number(a.includes('base')) - Number(b.includes('base')));
    if (g.length) out.push(g);
  }
  return out;
}

/** The categories whose units play no effect on the stage: the Tormentor's shield needs the game's
 *  own points and ground round its pit, and drew a blot of light on the stage. */
export const noEffects = (category: string) => category === 'tormentor';

/** An effect the game plays when something happens to the unit, not while it stands. */
function reaction(p: string): boolean {
  const name = nameOf(p);
  return ['_hit', '_impact', '_death', '_destroy', '_destruction', '_spawn', '_attack', '_explode', '_explosion', '_break'].some((w) => name.includes(w));
}

/**
 * The effects to play on a body: the game's for its category and the roots of those the mod brings
 * at the game's own paths (`gameHas`), each on the body's side or on both; at most MAX_EFFECTS.
 * @param named the particles a particle names, to tell a root from a child
 */
export function effectsFor(category: string, body: string, modPaths: Iterable<string>, gameHas: (p: string) => boolean, named: (p: string) => string[]): string[] {
  // a body of neither side (the Tormentor) stands on Radiant's: both at once drew one white blot
  const side = sideOf(body) ?? 'radiant';
  const fits = (p: string) => { const s = sideOf(p); return (s === null || s === side) && !reaction(p); };
  const out = (EFFECTS[category] ?? []).filter(fits);
  const brought = [...modPaths].map(plain).filter((p) => p.startsWith('particles/') && p.endsWith('.vpcf') && gameHas(`${p}_c`));
  const children = new Set(brought.flatMap(named).map(plain));
  for (const p of brought) {
    if (out.length >= MAX_EFFECTS) break;
    if (!children.has(p) && fits(p) && !out.includes(p)) out.push(p);
  }
  return out.slice(0, MAX_EFFECTS);
}

/** The "Model" of each of these units in npc_units.txt, in their order, each once. */
export function unitModels(npcUnits: string, units: string[]): string[] {
  const out: string[] = [];
  for (const unit of units) {
    const key = `"${unit}"`;
    const at = npcUnits.indexOf(key);
    if (at < 0) continue;
    let model: string | null = null;
    try {
      eachChild(npcUnits, blockBounds(npcUnits, at + key.length), (c) => {
        if (model === null && !c.isBlock && c.key.toLowerCase() === 'model') model = c.value;
      });
    } catch { continue; }
    const m = model ? plain(model) : null;
    if (m?.endsWith('.vmdl') && !out.includes(m)) out.push(m);
  }
  return out;
}

/** A model of a mod the stage does not draw: the pieces a building falls into, its broken states, a death, an effect's. */
function shown(model: string): boolean {
  const name = nameOf(model);
  return !['_death', 'destruction', 'debris', '_broken', 'shard', '_fx', '_gib', '_lod', '_dest'].some((w) => name.includes(w));
}

/** The models a mod brings that the stage shows, as plain paths. */
export function modModels(paths: Iterable<string>): string[] {
  const own = [...new Set([...paths].map(plain).filter((p) => p.startsWith('models/') && p.endsWith('.vmdl') && shown(p)))];
  // sorted as main sorts them, by bytes, so the first group is the same in both builds
  return own.sort((a, b) => (a < b ? -1 : a > b ? 1 : 0)).slice(0, MAX_LOOKED);
}

/** Each model once, at most MAX_MODELS: a mod puts one model under every path the game has for it
 *  (a tower's six, a courier's four), and two paths are one model when `read` gives the same bytes. */
export function distinct(models: string[], read: (p: string) => Buffer | null): string[] {
  const seen = new Set<string>();
  return models.filter((m) => {
    const b = read(`${m}_c`);
    if (!b) return true;
    const h = crypto.createHash('sha1').update(b).digest('hex');
    if (seen.has(h)) return false;
    seen.add(h);
    return true;
  }).slice(0, MAX_MODELS);
}

/** What the stage stands for a mod: its own models, else the category's in the game. */
export function modelsFor(category: string, modPaths: Iterable<string>, npcUnits: string | null): string[] {
  const own = modModels(modPaths);
  if (own.length) return own;
  if (category === 'pedestal') return [PEDESTAL];
  return [...(npcUnits ? unitModels(npcUnits, unitsOf(category)) : []), ...(EXTRAS[category] ?? [])];
}

/** The animation a model is shown in: its idle, else its first, else none. */
export function clipOf(model: Buffer | null): string | null {
  const seqs = modelSequences(model);
  return idleSequence(seqs) ?? seqs[0]?.name ?? null;
}
