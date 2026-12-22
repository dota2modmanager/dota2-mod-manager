/**
 * A pick put into its hero's body, and its effects put on that body.
 *
 * A slot whose stock item has no model (all five of Morphling's, Templar Assassin's weapon, Arc
 * Warden's head, Tidehunter's head and back, Brewmaster's head) has no path for a pick to go under,
 * so the pick's mesh is carried inside the body. Until this, it went in bare: Morphling's Blade of
 * Tears came without its blades, which are its `particle_create`, and an effect picked for Arc
 * Warden's Orbuculum Equinox did not show (Discord, 2026-12-17 to 2026-12-21, item table off).
 *
 * The body lists them among its own particles (src/model-particles.ts), the way a wearable under a
 * stock path carries them:
 *  - the item's `particle_create`s, and the ambients its own model lists, which do not come along
 *    with its mesh. They hang on the item's points, and those came along in its mesh's data;
 *  - an effect the person added is copied to spread over the item alone: boxes from the item's own
 *    vertices go into the body as a hitbox set of that pick (src/model-hitboxes.ts), and the copy
 *    reads that set and no other (src/particle-surface.ts), so it does not cover the whole hero.
 * The Rust build did the same (item_in_body.rs, #730 and #739, gone with 5.0.0).
 */
import { itemFields } from './schema.ts';
import { normalizeAssetPath } from './item-builder-assets.ts';
import { itemHeroes } from './item-builder-slots.ts';
import { withSkin } from './model-skin.ts';
import { mergedModel } from './model-merge.ts';
import { modelParticleEntries, withMoreParticles } from './model-particles.ts';
import { surfaceBoxes, withHitboxSets } from './model-hitboxes.ts';
import { surfaceSystem } from './particle-surface.ts';
import { crc32, type VpkEntry } from './vpk.ts';

/** A path as the compiled file's. */
const compiled = (p: string) => `${p.replace(/_c$/i, '')}_c`.toLowerCase();

/** A pick whose slot's stock item has no model, kept for after the other picks (src/item-files.ts). */
export interface Unplaced {
  block: string; source: string; skin: number; extras: string[];
  /** its `particle_create`s, the added ones among them */
  systems?: string[];
  /** the ones the person added, lowercased */
  added?: string[];
  /** pickToken of it */
  token?: string;
}

/**
 * The model of a pick whose slot's stock item has none put into its hero's body: the body, morphs
 * and all, with the pick's second models beside it and its effects on it (sewnEffects). Null where
 * the pick is not one hero's or the body will not take it.
 * @param current  a file as the build has it so far, else the game's
 * @returns the body, whether every second model and every effect came along, and the effects' copies
 */
export function unplacedInto(pick: Unplaced, current: (at: string) => Buffer | null | undefined, bodyAt: (hero: string) => string | null): { at: string; model: Buffer; extras: boolean; effects: boolean; entries: VpkEntry[] } | null {
  const model = normalizeAssetPath(itemFields(pick.block, { start: 0 }).get('model_player'));
  const heroes = itemHeroes(pick.block, { start: 0 });
  if (!model || heroes.length !== 1) return null;
  const [item, at] = [current(compiled(model)), bodyAt(heroes[0])];
  const body = at && current(at);
  if (!item || !at || !body) return null;
  const worn = (pick.skin && withSkin(item, pick.skin)) || item;
  let made: Buffer | null = null;
  try { made = mergedModel(body, worn); } catch { /* a model this cannot read stays out, and the window says so */ }
  if (!made) return null;
  let extras = true;
  for (const extra of pick.extras) {
    const file = current(compiled(extra));
    const x = (file && pick.skin ? withSkin(file, pick.skin) : null) ?? file ?? null;
    let joined: Buffer | null = null;
    try { joined = x ? mergedModel(made, x) : null; } catch { /* left out, as one it cannot join */ }
    if (joined) made = joined; else extras = false;
  }
  let sewn: SewnEffects | null = null;
  try { sewn = sewnEffects(made, worn, pick.systems ?? [], new Set(pick.added), pick.token ?? pickToken(model, heroes[0]), current); } catch { /* bare, and the window says so */ }
  return { at, model: sewn?.model ?? made, extras, effects: !!sewn, entries: sewn?.entries ?? [] };
}

/** A pick's own name for its set and its effects' copies: its item and slot, as 8 hex digits. */
export function pickToken(id: string | number, slot: string): string {
  return (crc32(Buffer.from(`${id}\0${slot.toLowerCase()}`)) >>> 0).toString(16).padStart(8, '0');
}

/** What sewing a pick's effects made: the body, and the copies to put in the pak beside it. */
export interface SewnEffects { model: Buffer; entries: VpkEntry[] }

/**
 * `body`, which carries `item` already, with the item's effects on it. The body as it is when there
 * are none; null where they could not be put on (a body whose key values this cannot change, an
 * added effect with no vertices of the item to spread over), and the window then says so.
 * @param item  the item's model, in the set it is worn in
 * @param systems  its `particle_create`s, the added ones among them
 * @param added  the ones the person added, lowercased
 * @param read  a file of the game, or one the build made
 */
export function sewnEffects(body: Buffer, item: Buffer, systems: string[], added: Set<string>, token: string, read: (p: string) => Buffer | null | undefined): SewnEffects | null {
  const all: string[] = [];
  for (const s of [...modelParticleEntries(item).map((l) => l.path), ...systems]) {
    if (!all.some((a) => a.toLowerCase() === s.toLowerCase())) all.push(s);
  }
  if (!all.length) return { model: body, entries: [] };
  const scope = { set: `mm_surface_${token}`, dir: `particles/mm_surface/${token}/` };
  const entries: VpkEntry[] = [];
  const roots: string[] = [];
  let spread = false;
  for (const s of all) {
    // an effect that hangs on points rather than the model's surface goes on as it is
    const copy = added.has(s.toLowerCase()) ? surfaceSystem(read, s, scope) : null;
    if (copy) { entries.push(...copy.entries); spread = true; }
    roots.push(copy?.root ?? s);
  }
  let model: Buffer | null = body;
  if (spread) {
    let boxes: ReturnType<typeof surfaceBoxes> = [];
    try { boxes = surfaceBoxes(item); } catch { /* none: the copy would pile up at the body's origin */ }
    model = boxes.length ? withHitboxSets(body, [scope.set], boxes) : null;
  }
  const out = model && withMoreParticles(model, roots);
  return out ? { model: out, entries } : null;
}
