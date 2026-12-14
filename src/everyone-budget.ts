/* How much of everybody's look (src/item-builder-everyone.ts) the game can take, and whose.
 *
 * The look on everybody puts one of the user's models under the path of every other item of a hero's
 * slot, so a big library writes thousands of paths over a few hundred models: 583 picks dressed 9,082
 * items under 9,706 paths (reported 2026-11-03). Past somewhere between 5,462 and 6,574 entries in the
 * mod folder's paks, the game started handing out wrong models: Skywrath Mage's Arcane Bolt and
 * Concussive Shot flew with a stranger's hands or chest on them (#414). It is the count and not any
 * one file, and not the pak: the same files spread over pak02 to pak05 broke the same way.
 *
 * So every hero the user built is dressed except those they leave out in Settings, and a hero goes in
 * whole or not at all, the one built most lately first, while the table's whole pak stays under a
 * budget a thousand entries short of the last count seen working. Those left out are named in
 * Settings, so a long list never breaks the game in silence.
 *
 * The Tauri build's crates/mm-core/src/item_builder/item_builder_everyone_budget.rs, with
 * budget_stock_patches and filter_stock_props from its schema_service.rs, ported.
 */
import { entryPath, type VpkEntry } from './vpk.ts';
import type { SchemaPatch } from './schema.ts';

/** Entries the mod folder's paks may hold with everybody's look in them: 5,462 was seen working. */
export const EVERYONE_ENTRY_BUDGET = 4500;

/** Entries the whole table pak (own picks, everybody's look and stock on everyone) may hold with
 *  default cosmetics on everyone. Stock on all 125 heroes made 9,826 entries and ran in hero demo with
 *  no wrong models: the #414 limit above hit only the user's own models. */
export const STOCK_ENTRY_BUDGET = 10_500;

const PREFIX = 'npc_dota_hero_';
const key = (en: VpkEntry) => entryPath(en).toLowerCase();

/** The heroes of the user's item builder picks (skywrath_mage), the one picked most lately first. A
 *  switched-off pick does not count; ties go by name. */
export function heroesByRecency(records: readonly { slot?: unknown; enabled?: unknown; installedAt?: unknown }[]): string[] {
  const last = new Map<string, number>();
  for (const r of records) {
    const slot = typeof r.slot === 'string' && r.slot.startsWith('item:') ? r.slot.slice(5) : null;
    const colon = slot ? slot.indexOf(':') : -1;
    if (!slot || colon <= 0 || r.enabled === false) continue;
    const hero = slot.slice(0, colon);
    const at = typeof r.installedAt === 'number' ? r.installedAt : 0;
    last.set(hero, Math.max(last.get(hero) ?? at, at));
  }
  return [...last].sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0)).map(([h]) => h);
}

/** What the budget kept and whom it left out. */
export interface Budgeted {
  patches: SchemaPatch[];
  /** heroes (skywrath_mage) that had something to dress and did not fit */
  left: string[];
}

/** Everybody's look as far as the budget goes: whole heroes in `order`, each taken only if the paths
 *  it adds fit beside those already in. `own` and `beneath` are the build's own files, in the pak
 *  whatever happens. A hero with something to dress that `order` does not name goes last, in the
 *  table's order. */
export function withinBudget(patches: [string, SchemaPatch][], own: readonly SchemaPatch[], beneath: readonly VpkEntry[], order: readonly string[], budget: number): Budgeted {
  // the table itself, and every file of the build's own
  const taken = new Set(['scripts/items/items_game.txt', ...own.flatMap((p) => p.assets || []).map(key), ...beneath.map(key)]);
  const byHero = new Map<string, SchemaPatch[]>();
  for (const [h, p] of patches) {
    const hero = h.startsWith(PREFIX) ? h.slice(PREFIX.length) : h;
    byHero.set(hero, [...(byHero.get(hero) ?? []), p]);
  }
  const rank = (h: string) => { const i = order.indexOf(h); return i === -1 ? Infinity : i; };
  // stable: the unnamed keep the table's order behind the named
  const sorted = [...byHero].sort((a, b) => (rank(a[0]) === rank(b[0]) ? 0 : rank(a[0]) < rank(b[0]) ? -1 : 1));
  const out: Budgeted = { patches: [], left: [] };
  for (const [hero, mine] of sorted) {
    const adds = new Set(mine.flatMap((p) => p.assets || []).map(key).filter((k) => !taken.has(k)));
    if (taken.size + adds.size > budget) { out.left.push(hero); continue; }
    for (const k of adds) taken.add(k);
    out.patches.push(...mine);
  }
  return out;
}

/** Stock patches and files already covered by own picks, the bases or everybody's look dropped, then
 *  whole heroes kept in `heroes` order while the pak stays within `budget`. */
export function budgetStockPatches(all: [string, SchemaPatch][], list: readonly SchemaPatch[], beneath: readonly VpkEntry[], heroes: readonly string[], budget: number): Budgeted {
  const ids = new Set(list.map((p) => String(p.id)));
  const paths = new Set([...list.flatMap((p) => p.assets || []), ...beneath].map(key));
  const left: [string, SchemaPatch][] = [];
  for (const [hero, p] of all) {
    if (ids.has(String(p.id))) continue;
    const assets = (p.assets || []).filter((e) => !paths.has(key(e)));
    if (assets.length) left.push([hero, { ...p, assets }]);
  }
  return withinBudget(left, list, beneath, heroes, budget);
}

/** Stock-prop patches whose id is already in `list` dropped, and any file whose path is in `list`,
 *  `beneath` or an earlier kept patch. A patch left with no file is kept: a visuals-only change (a skin
 *  or particles taken off) still applies. Answers the kept patches and how many wards and couriers. */
export function filterStockProps(patches: readonly SchemaPatch[], wardSplit: number, list: readonly SchemaPatch[], beneath: readonly VpkEntry[]): { kept: SchemaPatch[]; wards: number; couriers: number } {
  const ids = new Set(list.map((p) => String(p.id)));
  const paths = new Set([...list.flatMap((p) => p.assets || []), ...beneath].map(key));
  const kept: SchemaPatch[] = [];
  let wards = 0;
  let couriers = 0;
  patches.forEach((p, i) => {
    if (ids.has(String(p.id))) return;
    ids.add(String(p.id));
    const assets = (p.assets || []).filter((e) => { const k = key(e); if (paths.has(k)) return false; paths.add(k); return true; });
    if (i < wardSplit) wards++; else couriers++;
    kept.push({ ...p, assets });
  });
  return { kept, wards, couriers };
}
