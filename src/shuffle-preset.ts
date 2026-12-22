/* What a preset keeps of the shuffle, and what applying one does to it (src/presets-service.ts).
 *
 * A preset saves every list with its switch, a category's and a hero's. Applied, a category or hero
 * with a saved list gets both back; one the preset has a look for and no list has its shuffle
 * switched off and keeps the list it had; one the preset says nothing about loses its list. A preset
 * saved before presets kept looks changes no looks and touches no list. Shared files and links carry
 * none of it.
 */
import { currentGroups, groupOfSlot, isGroup, readGroups, withoutDeleted, wornBy, writeGroups, type ShuffleGroups } from './shuffle-state.ts';
import type { Library } from './library.ts';
import type { Settings } from './settings.ts';
import type { Preset } from './types.ts';

type Store = Pick<Settings, 'get' | 'set'>;
type Records = Pick<Library, 'list'>;
type Saved = NonNullable<Preset['shuffle']>;

/** The lists as a preset saves them: every category and hero that has one, with its switch. */
export function shuffleToSave(settings: Store, records: Records): Saved {
  const groups = Object.entries(currentGroups(settings, records)).filter(([, g]) => g.ids.length);
  return Object.fromEntries(groups.map(([id, g]) => [id, { ids: g.ids, on: g.on }]));
}

/** What a preset saved, with anything that is not a list left out, and with the settings any saved look deleted since. */
function savedBy(preset: Preset, settings?: Store): Saved {
  const out: Saved = {};
  if (!preset.shuffle || typeof preset.shuffle !== 'object') return out;
  for (const [id, g] of Object.entries(preset.shuffle)) {
    if (!isGroup(id) || !g || !Array.isArray(g.ids)) continue;
    let ids = g.ids.filter((x) => typeof x === 'string');
    if (settings) ids = withoutDeleted(settings, id, ids);
    if (ids.length) out[id] = { ids, on: g.on === true };
  }
  return out;
}

/** The lists and switches set to what the preset says. Called once its looks are on. */
export function applyShuffle(settings: Store, records: Records, preset: Preset): void {
  if (!Array.isArray(preset.picks)) return;
  const next: ShuffleGroups = {};
  for (const [id, g] of Object.entries(savedBy(preset, settings))) {
    next[id] = g.on ? { ids: g.ids, on: true, last: wornBy(records, id) } : { ids: g.ids, on: false };
  }
  const named = new Set(preset.picks.map((p) => groupOfSlot(p.slot)));
  // read as kept: the preset's looks have just gone on, and against them every shuffle looks changed by hand
  for (const [id, g] of Object.entries(readGroups(settings))) {
    if (!next[id] && named.has(id)) next[id] = { ids: g.ids, on: false };
  }
  writeGroups(settings, next);
}

const same = (a: string[], b: string[]) => a.length === b.length && a.every((x) => b.includes(x));

/** Whether the lists and switches are as this preset saved them, and nothing it did not save is shuffling. */
export function shuffleIsAs(settings: Store, records: Records, preset: Preset): boolean {
  const saved = savedBy(preset, settings);
  const now = currentGroups(settings, records);
  for (const [id, g] of Object.entries(saved)) {
    if (!now[id] || now[id].on !== g.on || !same(now[id].ids, g.ids)) return false;
  }
  return Object.entries(now).every(([id, g]) => !g.on || id in saved);
}

/** Whether the look in this slot is one the preset leaves to the shuffle, so which one is on says nothing. */
export const rotates = (preset: Preset, slot: string): boolean => savedBy(preset)[groupOfSlot(slot)]?.on === true;
