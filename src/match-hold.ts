/* Match mode's hold on the item builder's picks (src/match-mode.ts). Outside a match every look is on,
 * as with match mode off. Once the player has restarted for the hero they are in a match with, or
 * planned up to five heroes, the game gets those heroes' looks and no other hero's, so every other
 * player on a hero keeps the cosmetics they chose. When Dota closes, every look comes back.
 *
 * The library is not changed. A paused pick stays on in it, and its tick and the hero's looks say so;
 * only the copy of the records a build works from has it off, marked heldForMatch so the build keeps
 * what it made of it (src/schema-build.ts) and the hero's next match is quick to build. Turning match
 * mode off builds every pick again, and nothing has to be put back.
 *
 * A look that dresses no hero (a courier, wards, the HUD, the weather) is never held.
 *
 * The Tauri build's crates/mm-core/src/schema/match_hold.rs, ported.
 */
import { isItemPick } from './schema-build.ts';
import type { LibRecord } from './types.ts';
import type { Library } from './library.ts';

/** Maximum heroes in a "Plan to play as" list. */
export const MAX_PLAN_HEROES = 5;

type Read = { get(key: string): unknown };

/** Whether match mode is on (settings matchMode). */
export const isOn = (settings: Read): boolean => settings.get('matchMode') === true;

const short = (hero: string) => (hero.startsWith('npc_dota_hero_') ? hero.slice('npc_dota_hero_'.length) : hero);

/** The heroes stored as the active narrowing, whether match mode is on or not: the planned list
 *  (matchPlanHeroes, up to 5) or Restart & play's single matchHero. */
export function storedTargets(settings: Read): string[] {
  const out: string[] = [];
  const planned = settings.get('matchPlanHeroes');
  if (Array.isArray(planned)) {
    for (const h of planned) {
      if (typeof h !== 'string') continue;
      const id = short(h.trim());
      if (id && !out.includes(id)) out.push(id);
      if (out.length === MAX_PLAN_HEROES) break;
    }
  }
  if (out.length) return out;
  const one = settings.get('matchHero');
  const id = typeof one === 'string' ? short(one.trim()) : '';
  return id ? [id] : [];
}

/** The heroes the build is narrowed to. Empty with match mode off, or on with no hero applied. */
export const targets = (settings: Read): string[] => (isOn(settings) ? storedTargets(settings) : []);

/** The heroes a builder slot dresses: item:luna:head is luna's, item:axe+lina:weapon both's, and a slot
 *  of no hero (item::courier, hud) nobody's. */
export function slotHeroes(slot: string | null | undefined): string[] {
  const rest = String(slot || '').startsWith('item:') ? String(slot).slice(5) : null;
  if (rest === null) return [];
  const colon = rest.indexOf(':');
  if (colon < 0) return [];
  return rest.slice(0, colon).split('+').map(short).filter(Boolean);
}

/** Whether match mode leaves this record out of the build, for these targets (none: nothing held). */
export function held(rec: LibRecord, kept: readonly string[]): boolean {
  if (!kept.length || !isItemPick(rec) || rec.enabled === false) return false;
  const heroes = slotHeroes(rec.slot);
  return heroes.length > 0 && !heroes.some((h) => kept.includes(h));
}

/** How many records a restart for `hero` would leave out: the looks of every other hero that are on. */
export const heldCount = (records: readonly LibRecord[], hero: string): number =>
  records.filter((r) => held(r, [short(hero)])).length;

/** The builder's picks that dress this hero and are on. */
export const looksOf = (records: readonly LibRecord[], hero: string): number =>
  records.filter((r) => isItemPick(r) && r.enabled !== false && slotHeroes(r.slot).includes(hero)).length;

/** The records as a build sees them: the held picks off, and marked. The library's own are untouched. */
export function asBuilt<T extends LibRecord>(records: readonly T[], settings: Read): T[] {
  const kept = targets(settings);
  if (!kept.length) return [...records];
  return records.map((r) => (held(r, kept) ? { ...r, enabled: false, heldForMatch: true } : r));
}

/** What a build reads of the library: the records as built (asBuilt), while writes go to the library
 *  itself as ever. The library's own records are never changed by a match. */
export function buildingView(library: Pick<Library, 'list' | 'add' | 'update' | 'removeRecord'>, settings: Read): Pick<Library, 'list' | 'add' | 'update' | 'removeRecord'> {
  return {
    list: () => asBuilt(library.list(), settings),
    add: (rec) => library.add(rec),
    update: (id, patch) => library.update(id, patch),
    removeRecord: (id) => library.removeRecord(id),
  };
}
