/* Whole-map terrains built for an older map than the game's own (crates/mm-core/src/game/terrain_age.rs): the mark on
 * a catalog card and on a My mods row, and the one toast when the app switched some off.
 *
 * Such a terrain is the whole map as it was on the day it was built. Once Valve changes the map,
 * the old copy it keeps serving loses its trees, costs frames, and can get matchmaking refused
 * (issue #122). It stays installable: the mark says what it will do, and the author's next
 * build clears it. */
import { state } from './store.ts';
import { toast } from '../ui/toast.ts';

let asked = false;

const why = () => L`Ландшафт собран под карту старше той, что сейчас в игре. С ним могут пропасть деревья, упасть FPS и заблокироваться поиск матча, пока автор его не обновит.`;

/** The catalog's answer, as owner_mods.rs catalog:terrainAges sends it: per archive name, the
 * build date of the catalog's current upload and whether that upload is itself old. */
export interface Ages {
  mapAt?: number | null;
  ages?: Record<string, number | null>;
  stale?: Record<string, boolean>;
}

/** What the fix for a stale row is decided from: a slice of LibRecord, so the rule is testable. */
export interface StaleRec {
  staleMap?: boolean;
  categoryId?: string;
  fileRef?: string | null;
  generated?: { map?: unknown } | null;
}

export type StaleFix = 'update' | 'rebuild' | 'none' | 'awaiting' | null;

const CATALOG_BASE = 'base:catalog:';

/**
 * What can be done about a record the game's new map left behind:
 * 'update' — the author published a build for the new map, and the ordinary update brings it;
 * 'rebuild' — "Своя карта" can be built again on its saved settings (its catalog base, if any,
 * is refreshed by the build); 'none' — the catalog's current upload is still built for the old
 * map, or nothing is known of a newer one: the author has not updated yet; 'awaiting' — the
 * catalog's answer has not arrived; null — not a stale whole-map record.
 */
export function staleFixOf(rec: StaleRec, ages: Ages | null): StaleFix {
  if (!rec.staleMap) return null;
  const names = rec.generated?.map;
  // "Своя карта" keeps its settings as a list of names; a MapLooks record's `map` is a word
  const own = Array.isArray(names);
  if (!own && (rec.categoryId !== 'terrains' || !/\.zip$/i.test(rec.fileRef || ''))) return null;
  const file = own
    ? (names as unknown[]).find((n): n is string => typeof n === 'string' && n.startsWith(CATALOG_BASE))?.slice(CATALOG_BASE.length) ?? null
    : rec.fileRef || null;
  // one's own map on the game's map needs no news from the catalog: a rebuild fixes it
  if (own && !file) return 'rebuild';
  if (!ages) return 'awaiting';
  if (ages.stale?.[file!]) return 'none';
  // a current, not-old build of the archive: the fix brings it in
  if (typeof ages.ages?.[file!] === 'number') return own ? 'rebuild' : 'update';
  // nothing known of this archive (a materials pak has no map to date, a fetch may have failed):
  // one's own map can still be rebuilt, a catalog terrain has no newer build on offer
  return own ? 'rebuild' : 'none';
}

/** The same, against the store's answer; asks the catalog while a stale row waits on it. */
export function staleFix(rec: StaleRec): StaleFix {
  const fix = staleFixOf(rec, state.terrainAges);
  if (fix === 'awaiting') askCatalog();
  return fix;
}

/** What the stale pill on a My mods row says, per the fix on offer (views/library/rows.ts). */
export function staleTerrainText(rec: StaleRec): string {
  switch (staleFix(rec)) {
    case 'update': return L`Автор выложил сборку для новой карты. Открой метку, чтобы обновить ландшафт.`;
    case 'rebuild': return L`Карту можно пересобрать под новую. Открой метку, чтобы пересобрать с теми же настройками.`;
    case 'none': return L`Новой сборки пока нет: автор не обновил ландшафт под новую карту. Он остаётся выключенным.`;
    default: return why();
  }
}

/* Asked once, a few kilobytes per terrain archive. Until the answer comes, each whole-map card
 * holds its mark hidden, marked data-awaiting, and the answer shows or drops it in place: the
 * cards follow it through onTerrainAges (catalog/card/hooks.ts). Redrawing the grid instead would
 * replay every card's entrance, and the answer lands a moment after the terrains open, so the
 * whole grid came in twice. tools/sim waits for no [data-awaiting] to be left before it looks at
 * a screen. */
const listeners = new Set<() => void>();

/** A card follows the answer through here. */
export function onTerrainAges(fn: () => void): () => void {
  listeners.add(fn);
  return () => { listeners.delete(fn); };
}

function askCatalog(): void {
  if (asked) return;
  asked = true;
  const answer = (r: Ages | null) => {
    state.terrainAges = r || { stale: {} };
    for (const fn of listeners) fn();
  };
  window.api.catalog.terrainAges().then(answer).catch(() => answer(null));
}

/**
 * Whether a card carries the mark: null for anything but a whole-map terrain, 'stale' for one
 * built for an older map, and 'awaiting' until the answer arrives (asked here, once).
 */
export function terrainMark(categoryId: string, m: { file?: string } | null | undefined): 'stale' | 'awaiting' | null {
  if (categoryId !== 'terrains' || !m || !/\.zip$/i.test(m.file || '')) return null;
  if (!state.terrainAges) { askCatalog(); return 'awaiting'; }
  return state.terrainAges.stale?.[m.file || ''] ? 'stale' : null;
}

/** What the mark says when pointed at. */
export const staleTerrainWhy = (): string => why();

/**
 * Once per map the game has, main switches off the whole-map terrains older than it; this says
 * which. Called at start and after a game update, which is also when the catalog's marks may
 * have changed.
 */
export async function switchOffStaleTerrains(): Promise<string[]> {
  asked = false;
  state.terrainAges = null;
  try {
    const { names = [] } = await window.api.mods.switchOffStaleTerrains();
    if (names.length) {
      toast(L`Выключено: ${names.join(', ')}. Игра обновила карту, а этот ландшафт собран под прежнюю: с ним пропадают деревья и может не работать поиск матча.`, 'warn', 10000);
    }
    return names;
  } catch {
    return [];
  }
}
