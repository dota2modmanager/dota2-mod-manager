/* One roll: every group that is shuffling gets another look from its list (src/shuffle-state.ts).
 * Only the library is changed here; writing the game is the caller's, once for all of them.
 */
import { randomInt } from 'node:crypto';

import { currentGroups, heroOfGroup, signatureOf, slotOfGroup, wornBy, writeGroups, type ShuffleGroup } from './shuffle-state.ts';
import type { Library } from './library.ts';
import type { Settings, StoredSettings } from './settings.ts';

type SavedLook = StoredSettings['itemLooks'][number];

/** What a roll is handed. */
export interface RollDeps {
  settings: Pick<Settings, 'get' | 'set'>;
  library: Pick<Library, 'list' | 'update' | 'removeRecord'>;
  /** the looks the installed game has for a category */
  options: (slot: string) => { id: string; name: string }[];
  /** a look put on a category that has none on (src/schema-cosmetics.ts pickCosmetic), nothing written */
  pick: (slot: string, itemId: string, name: string) => unknown;
  /** whether the item table is on: looks from the game go in through it, a hero's items do without */
  tableOn: () => boolean;
  /** the looks saved for a hero */
  looks: (hero: string) => SavedLook[];
  /** a saved look put on its hero (src/schema-cosmetics.ts wearLook), nothing written */
  wear: (hero: string, picks: SavedLook['picks']) => unknown;
  log: (msg: string) => void;
  /** 0 to n-1; a test hands its own */
  random?: (n: number) => number;
}

/** Another look on every group that is shuffling and can be, or with `only` on that one alone. Answers how many changed. */
export function rollAll(deps: RollDeps, only?: string): number {
  const groups = currentGroups(deps.settings, deps.library);
  let rolled = 0;
  for (const [id, group] of Object.entries(groups)) {
    if (!group.on || (only !== undefined && id !== only)) continue;
    const slot = slotOfGroup(id);
    const hero = heroOfGroup(id);
    try {
      if (slot ? rollSlot(deps, id, slot, group) : hero && rollHero(deps, id, hero, group)) rolled++;
    } catch (err) {
      deps.log(`shuffle: ${id} was not rolled: ${(err as Error)?.message || err}`);
    }
  }
  writeGroups(deps.settings, groups);
  return rolled;
}

function rollSlot(deps: RollDeps, id: string, slot: string, group: ShuffleGroup): boolean {
  if (!deps.tableOn()) { deps.log(`shuffle: ${id} skipped, the item table is off`); return false; }
  const names = new Map(deps.options(slot).map((o) => [o.id, o.name]));
  // a game that lists nothing for the category could not be read: the list is not emptied over that
  if (!names.size) { deps.log(`shuffle: ${id} skipped, the game lists no looks for it`); return false; }
  const kept = group.ids.filter((x) => names.has(x));
  if (kept.length !== group.ids.length) {
    deps.log(`shuffle: ${id} dropped ${group.ids.length - kept.length} look(s) the game no longer has`);
    group.ids = kept;
  }
  if (kept.length < 2) { deps.log(`shuffle: ${id} skipped, fewer than two looks in the list`); return false; }
  const worn = wornBy(deps.library, id);
  const pool = kept.filter((x) => x !== worn);
  const next = pool[(deps.random ?? randomInt)(pool.length)];
  putOn(deps, slot, next, names.get(next) as string);
  group.last = next;
  return true;
}

function rollHero(deps: RollDeps, id: string, hero: string, group: ShuffleGroup): boolean {
  // nothing equipped is nothing to leave out: a hero stripped by hand has had their shuffle switched off
  const worn = wornBy(deps.library, id);
  const looks = deps.looks(hero)
    .filter((l) => group.ids.includes(l.id))
    .map((l) => l.picks.filter((p) => p.slot.startsWith(hero)))
    // a look with nothing of this hero's in it would be worn as taking everything off
    .filter((picks) => picks.length);
  if (looks.length < 2) { deps.log(`shuffle: ${id} skipped, fewer than two looks in the list`); return false; }
  const pool = looks.filter((picks) => signatureOf(picks) !== worn);
  if (!pool.length) { deps.log(`shuffle: ${id} skipped, every look in the list is the one equipped`); return false; }
  deps.wear(hero, pool[(deps.random ?? randomInt)(pool.length)]);
  group.last = wornBy(deps.library, id);
  return true;
}

/* The category's one row is rewritten. Picked like any other look, every look a shuffle landed on
 * would stay in My mods as a row switched off. */
function putOn(deps: RollDeps, slot: string, itemId: string, name: string): void {
  const rows = deps.library.list().filter((r) => r.categoryId === 'cosmetic' && r.slot === slot);
  const live = rows.find((r) => r.enabled !== false);
  if (!live) { deps.pick(slot, itemId, name); return; }
  // a row switched off for the same look would now be that look twice
  for (const r of rows) if (r.id !== live.id && String(r.itemId) === itemId) deps.library.removeRecord(r.id);
  deps.library.update(live.id, { name, itemId, effectId: undefined, targetItemId: undefined });
}
