/* What the item table carries beyond the user's own picks, from the Match options in Settings: the
 * user's look on everybody playing the hero (everyoneWearsMine, but the heroes left out), the game's
 * default cosmetics on everyone else (stockLookOn, or a plan's "everyone else in stock looks"), and the
 * default ward and courier in place of every paid one (stockWards, stockCouriers). Each takes what the
 * ones before it left free, within the game's budget of entries (src/everyone-budget.ts).
 *
 * Without the table (safe mode) only the stock look can be had: as files in the picks' pak
 * (src/stock-files.ts). Wards and couriers need their blocks changed, so they need the table.
 *
 * The Tauri build's Inputs and make_in in crates/mm-core/src/schema/schema_service.rs, ported.
 */
import { everyoneWearsByHero, heroesInTable, stockOnEveryone } from './item-builder-everyone.ts';
import { budgetStockPatches, EVERYONE_ENTRY_BUDGET, filterStockProps, heroesByRecency, STOCK_ENTRY_BUDGET, withinBudget } from './everyone-budget.ts';
import { isOn, storedTargets } from './match-hold.ts';
import { stockCouriers, stockWards } from './stock-props.ts';
import { stockFiles } from './stock-files.ts';
import { keepStockPortraits } from './stock-portraits.ts';
import type { SchemaPatch } from './schema.ts';
import type { VpkEntry } from './vpk.ts';

type Read = { get(key: string): unknown };
type Records = readonly { slot?: unknown; enabled?: unknown; installedAt?: unknown }[];

const heroSet = (v: unknown) => new Set(Array.isArray(v) ? v.filter((h): h is string => typeof h === 'string') : []);

/** Whether the stock look runs, and which heroes it skips. Normally Settings' stockLookOn and
 *  stockLookExcluded; while a plan is on with matchPlanStockOthers, it runs with only the planned
 *  heroes left out, so even the user's dressed heroes who are not planned show stock. */
export function stockLookInputs(settings: Read): { on: boolean; excluded: Set<string> } {
  if (isOn(settings) && settings.get('matchPlanned') === true && settings.get('matchPlanStockOthers') === true) {
    const planned = storedTargets(settings);
    if (planned.length) return { on: true, excluded: new Set(planned) };
  }
  return { on: settings.get('stockLookOn') === true, excluded: heroSet(settings.get('stockLookExcluded')) };
}

/** The picks' build with Valve's hero pictures kept when Settings asks (heroPortraitsStock): first,
 *  before either path uses it, as the Tauri build does. */
export function portraitsAsAsked<T extends Parameters<typeof keepStockPortraits>[0]>(settings: Read, built: T): T {
  return settings.get('heroPortraitsStock') === true ? keepStockPortraits(built) : built;
}

/** What the table carries: the own patches and the extras after them, and whom each budget left out
 *  (null when that extra is off, for the setting to be left as it is). */
export function tableExtras({ settings, records, text, own, beneath, read, log }: {
  settings: Read; records: Records; text: string; own: SchemaPatch[]; beneath: VpkEntry[];
  read: (p: string) => Buffer | null; log: (msg: string) => void;
}): { list: SchemaPatch[]; everyoneLeft: string[] | null; stockLeft: string[] | null } {
  const list = [...own];
  let everyoneLeft: string[] | null = null;
  let stockLeft: string[] | null = null;
  // every other player of the hero in the user's look, the hero built most lately first
  if (settings.get('everyoneWearsMine') === true) {
    const excluded = heroSet(settings.get('everyoneExcluded'));
    const heroes = heroesByRecency(records).filter((h) => !excluded.has(h));
    const kept = heroes.length ? withinBudget(everyoneWearsByHero(text, own, beneath, read, heroes), own, beneath, heroes, EVERYONE_ENTRY_BUDGET) : { patches: [], left: [] };
    if (kept.left.length) log(`schema: my look on everyone left out ${kept.left.length} hero(es) to stay under the game's limit: ${kept.left.join(', ')}`);
    list.push(...kept.patches);
    everyoneLeft = kept.left;
  }
  // every other hero in the game's default items, yielding to own picks and everyone above
  const stock = stockLookInputs(settings);
  if (stock.on) {
    const heroes = heroesInTable(text).filter((h) => !stock.excluded.has(h));
    const kept = heroes.length ? budgetStockPatches(stockOnEveryone(text, read, heroes), list, beneath, heroes, STOCK_ENTRY_BUDGET) : { patches: [], left: [] };
    if (kept.left.length) log(`schema: default cosmetics on everyone left out ${kept.left.length} hero(es) to stay under the game's limit: ${kept.left.join(', ')}`);
    list.push(...kept.patches);
    stockLeft = kept.left;
  }
  // every paid ward and courier as the game's default, yielding to what is above
  const wards = settings.get('stockWards') === true;
  const couriers = settings.get('stockCouriers') === true;
  if (wards || couriers) {
    const w = wards ? stockWards(text, read) : [];
    const c = couriers ? stockCouriers(text, read) : [];
    const { kept, wards: nw, couriers: nc } = filterStockProps([...w, ...c], w.length, list, beneath);
    log(`schema: default props added ${nw} ward(s), ${nc} courier(s), ${kept.reduce((n, p) => n + (p.assets?.length ?? 0), 0)} model(s)`);
    list.push(...kept);
  }
  return { list, everyoneLeft, stockLeft };
}

/** Without the table: the stock look's files for the picks' pak, given the paths the picks fill; null
 *  when the stock look is off. */
export function safeModeStock(settings: Read, text: () => string, read: (p: string) => Buffer | null, log: (msg: string) => void): ((taken: ReadonlySet<string>) => VpkEntry[]) | null {
  const stock = stockLookInputs(settings);
  if (!stock.on) return null;
  return (taken) => {
    const heroes = heroesInTable(text()).filter((h) => !stock.excluded.has(h));
    const made = stockFiles(text(), read, heroes, taken);
    log(`item files: default cosmetics on ${heroes.length} heroes without the table: ${made.models} models, ${made.effectsOff} effects off, ${made.effectsSwapped} effects swapped`);
    return made.entries;
  };
}

let lastTable: { text: string; heroes: string[] } | null = null;
/** The heroes of a table, worked out once per table read (heroesInTable walks all 26,000 items). */
export function heroesOfTable(base: { text: string } | null): string[] {
  if (!base) return [];
  if (lastTable?.text !== base.text) lastTable = { text: base.text, heroes: heroesInTable(base.text) };
  return lastTable.heroes;
}
