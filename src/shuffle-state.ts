/* The shuffle lists: which looks the player flagged, and whether they are being shuffled
 * (src/shuffle.ts rolls them). One settings object, by group: `slot:<slot>` is a category of looks
 * from the game, and `hero:item:axe:` is the looks saved for a hero in the Hero builder.
 *
 * A group keeps what it wore when its shuffle was switched on or last rolled. A look put on or taken
 * off by hand since then, from any screen, leaves it wearing something else, and that is how a hand
 * pick turns the shuffle off without every screen that picks having to know about shuffling.
 */
import { effectKey } from './item-builder.ts';
import type { LibRecord } from './types.ts';
import type { Settings } from './settings.ts';

/** One category's or one hero's list. */
export interface ShuffleGroup {
  /** the flagged looks: the game's item ids for a category, the saved looks' own ids for a hero */
  ids: string[];
  on: boolean;
  /** what the group wore when the shuffle was switched on or last rolled */
  last?: string;
}
/** Every list there is, by group id. */
export type ShuffleGroups = Record<string, ShuffleGroup>;

type Store = Pick<Settings, 'get' | 'set'>;
type Records = { list(): readonly LibRecord[] };

/** A category's group. */
export const slotGroup = (slot: string): string => `slot:${slot}`;

/** The category a group is for, or null when the id is no category's. The builder's slots are a hero's, not one. */
export function slotOfGroup(group: string): string | null {
  const m = /^slot:([a-z0-9_]+)$/.exec(group);
  return m && m[1] !== 'items' ? m[1] : null;
}

/** A hero's group, by the prefix of its slots: "item:axe:" (renderer/views/item-looks.ts heroKey). */
export const heroGroup = (hero: string): string => `hero:${hero}`;

/** The prefix of the hero's slots a group is for, or null when the id is no hero's. */
export function heroOfGroup(group: string): string | null {
  const m = /^hero:(item:[a-z0-9_+]+:)$/.exec(group);
  return m ? m[1] : null;
}

/** The group a look in this slot belongs to: its category's, or for a hero's item the hero's. */
export const groupOfSlot = (slot: string): string => (slot.startsWith('item:') ? heroGroup(slot.slice(0, slot.lastIndexOf(':') + 1)) : slotGroup(slot));

/** Whether this names a group there can be a list for. */
export const isGroup = (group: string): boolean => slotOfGroup(group) !== null || heroOfGroup(group) !== null;

/** A hero's items as one string to compare, in whatever order they come. */
export function signatureOf(items: readonly { slot?: string; itemId?: string; effectId?: string; targetItemId?: unknown }[]): string {
  return items.map((p) => [p.slot, p.itemId, effectKey(p.effectId), p.targetItemId || ''].join('|')).sort().join(';');
}

/** What the group wears now, as one string to compare; empty with nothing on. */
export function wornBy(records: Records, group: string): string {
  const on = records.list().filter((r) => r.categoryId === 'cosmetic' && r.enabled !== false);
  const hero = heroOfGroup(group);
  if (hero) return signatureOf(on.filter((r) => r.slot?.startsWith(hero) && r.itemId));
  const slot = slotOfGroup(group);
  const rec = on.find((r) => r.slot === slot);
  return rec?.itemId ? String(rec.itemId) : '';
}

/**
 * The equipped look as the group's list knows looks: a category's item, or the saved look a hero
 * wears. Empty with nothing equipped, and on a hero whose outfit was never saved.
 */
export function equippedIn(settings: Store, records: Records, group: string): string {
  const worn = wornBy(records, group);
  const hero = heroOfGroup(group);
  if (!hero || !worn) return worn;
  const saved = (settings.get('itemLooks') || []).find((l) => l.hero === hero && signatureOf(l.picks.filter((p) => p.slot.startsWith(hero))) === worn);
  return saved?.id ?? '';
}

/** A list without the saved looks the player has deleted since. A category's list is the roll's to check. */
export function withoutDeleted(settings: Store, group: string, ids: string[]): string[] {
  if (!heroOfGroup(group)) return ids;
  const saved = new Set((settings.get('itemLooks') || []).map((l) => l.id));
  return ids.filter((x) => saved.has(x));
}

/** The lists as kept, copied, with anything a hand-edited settings file got wrong left out. */
export function readGroups(settings: Store): ShuffleGroups {
  const out: ShuffleGroups = {};
  const kept = settings.get('shuffle');
  if (!kept || typeof kept !== 'object') return out;
  for (const [id, g] of Object.entries(kept as Record<string, Partial<ShuffleGroup> | null>)) {
    if (!isGroup(id) || !g || !Array.isArray(g.ids)) continue;
    out[id] = { ids: [...new Set(g.ids.filter((x): x is string => typeof x === 'string' && !!x))], on: g.on === true };
    if (typeof g.last === 'string') out[id].last = g.last;
  }
  return out;
}

/** The lists as given, kept. A group with no looks and no shuffle is not worth keeping. */
export function writeGroups(settings: Store, groups: ShuffleGroups): void {
  settings.set('shuffle', Object.fromEntries(Object.entries(groups).filter(([, g]) => g.ids.length || g.on)));
}

/** The lists, with every shuffle switched off whose look was changed by hand since it was last ours. */
export function currentGroups(settings: Store, records: Records): ShuffleGroups {
  const groups = readGroups(settings);
  let changed = false;
  for (const [id, g] of Object.entries(groups)) {
    const kept = withoutDeleted(settings, id, g.ids);
    if (kept.length !== g.ids.length) { g.ids = kept; changed = true; }
    if (!g.on || g.last === wornBy(records, id)) continue;
    g.on = false;
    delete g.last;
    changed = true;
  }
  if (changed) writeGroups(settings, groups);
  return groups;
}

/** Looks into a group's list, or out of it: one from its card, or all of them at once. */
export function setMember(settings: Store, records: Records, group: string, ids: string | string[], member: boolean): void {
  const groups = currentGroups(settings, records);
  const g = groups[group] ?? { ids: [], on: false };
  const given = new Set([ids].flat());
  g.ids = member ? [...new Set([...g.ids, ...given])] : g.ids.filter((x) => !given.has(x));
  // the switch shows off with fewer than two looks: left on here, the next look flagged would start it unasked
  if (g.ids.length < 2) { g.on = false; delete g.last; }
  groups[group] = g;
  writeGroups(settings, groups);
}

/** A group's shuffle switched on or off. The list stays either way. */
export function setSwitch(settings: Store, records: Records, group: string, on: boolean): void {
  const groups = currentGroups(settings, records);
  const g = groups[group] ?? { ids: [], on: false };
  g.on = on;
  if (on) g.last = wornBy(records, group); else delete g.last;
  groups[group] = g;
  writeGroups(settings, groups);
}
