/* Each hero's own pedestal in the item builder: the one the person chose for the hero (settings
 * `heroPedestals`, hero id to model), else the one an arcana or persona picked for it brings (its
 * `portrait_background_model`, in the style worn). Either is sewn into the hero's loadout animation
 * (src/loadout-pedestal.ts), never given through items_game.
 *
 * What happens to the game's own pedestal under it, which every hero stands on:
 *   - with the item table on, the hero's item says the pedestal is a model that draws nothing, for
 *     that hero alone (hideInTable);
 *   - without it, a file can only hide it for everybody: with `pedestalHideBase` on it is replaced
 *     by that empty model (heroes with no pedestal of their own stand on none), off the chosen
 *     pedestal stands over the game's.
 *
 * The Tauri build's crates/mm-core/src/item_builder/hero_pedestals.rs, ported.
 */
import { blockBounds, eachChild } from './schema-kv.ts';
import { itemHeroes } from './item-builder-slots.ts';
import { heroModelPath } from './item-builder-assets.ts';
import { findItem, listItems } from './schema-items.ts';
import { BASE_PEDESTAL, EMPTY_MODEL, LIFT_MAX, PARTICLE_BASE, pedestalParticle, sewIntoLoadout } from './loadout-pedestal.ts';
import { entryAt, entryPath, type VpkEntry } from './vpk.ts';
import type { SchemaPatch } from './schema.ts';

/** Where the pedestals' particles are written. */
const PARTICLES = 'particles/mm_pedestal';
/** Models in the pedestals' folder that are no pedestal: the block an effigy of Zeus is carved from. */
const NOT_PEDESTALS = ['models/heroes/pedestal/mesh/effigy_zeus_arcana.vmdl'];
/** The modifier that names an item's pedestal. */
const MODIFIER = 'portrait_background_model';

/** What the person asked for: each hero's pedestal, its height, and whether the game's own goes for
 *  everybody when the table is off. */
export interface PedestalAsk { chosen: Map<string, string>; hideBase: boolean; lifts: Map<string, number> }

/** A model path as the game names it, or null for one that is not a model. */
export function cleanModel(m: unknown): string | null {
  if (typeof m !== 'string') return null;
  const p = m.trim().replace(/\\/g, '/').toLowerCase().replace(/_c$/, '');
  return p.startsWith('models/') && p.endsWith('.vmdl') && !p.includes('..') && /^[a-z0-9_/.-]+$/.test(p) ? p : null;
}

/** What Settings asks for. */
export function pedestalAsk(settings: { get(key: string): unknown }): PedestalAsk {
  const byHero = (v: unknown) => Object.entries(v && typeof v === 'object' ? v : {}).map(([h, x]) => [h.toLowerCase(), x] as const);
  const chosen = new Map(byHero(settings.get('heroPedestals')).flatMap(([h, m]) => { const c = cleanModel(m); return c ? [[h, c] as const] : []; }));
  const lifts = new Map(byHero(settings.get('heroPedestalHeights'))
    .flatMap(([h, n]) => (typeof n === 'number' && Number.isFinite(n) ? [[h, Math.min(LIFT_MAX, Math.max(-LIFT_MAX, n))] as const] : [])));
  return { chosen, hideBase: settings.get('pedestalHideBase') === true, lifts };
}

/** One pedestal modifier: where its block starts and ends, its model, its style. */
interface Modifier { start: number; end: number; asset: string; style: string | null }

/** The item's pedestal modifiers in its visuals. */
function pedestalModifiers(block: string): Modifier[] {
  let visuals: [number, number] | null = null;
  eachChild(block, blockBounds(block, 0), (c) => { if (!visuals && c.isBlock && c.key.toLowerCase() === 'visuals') visuals = c.body; });
  if (!visuals) return [];
  const out: Modifier[] = [];
  eachChild(block, visuals, (c) => {
    if (!c.isBlock || c.key.toLowerCase() !== 'asset_modifier') return;
    const fields = new Map<string, string>();
    eachChild(block, c.body, (f) => { if (!f.isBlock) fields.set(f.key.toLowerCase(), f.value); });
    if (fields.get('type')?.toLowerCase() === MODIFIER) out.push({ start: c.start, end: c.end, asset: fields.get('asset') ?? '', style: fields.get('style') ?? null });
  });
  return out;
}

/** The first model of `mods` worn in `style` (or in every style) that draws something. */
const firstOfStyle = (mods: Modifier[], style: string) => mods
  .filter((m) => m.style === null || m.style.trim() === style)
  .map((m) => cleanModel(m.asset)).find((m): m is string => !!m && m !== EMPTY_MODEL) ?? null;

/** The pedestal a built pick brings: its modifier for the style worn (a pick's block keeps the worn
 *  style as style 0, src/item-builder-styles.ts), not one that draws nothing. */
export function pedestalOfBlock(block: string): string | null {
  try { return firstOfStyle(pedestalModifiers(block), '0'); } catch { return null; }
}

/** The pedestal an item of the game's table brings worn in style `style`. For the 3D preview,
 *  which reads the game's own blocks. */
export function itemPedestal(text: string, itemId: string, style: number): string | null {
  const item = findItem(text, itemId);
  if (!item) return null;
  try { return firstOfStyle(pedestalModifiers(item.text), String(style)); } catch { return null; }
}

/** The heroes of an item block, by their ids (`juggernaut`). */
function heroesOf(block: string): string[] {
  try { return itemHeroes(block, { start: 0 }).map((h) => h.replace(/^npc_dota_hero_/, '')); } catch { return []; }
}

/** Each hero's pedestal: the one chosen, else the one a pick brings. `picks`: the built item picks' blocks. */
export function pedestals(chosen: ReadonlyMap<string, string>, picks: Iterable<string>): Map<string, string> {
  const out = new Map(chosen);
  for (const block of picks) {
    const model = pedestalOfBlock(block);
    if (!model) continue;
    for (const hero of heroesOf(block)) if (!out.has(hero)) out.set(hero, model);
  }
  return out;
}

/** The worn picks' blocks of a build, for `pedestals`. */
export const wornBlocks = (list: readonly SchemaPatch[]) => list.filter((p) => p.item === true).map((p) => p.block);

/**
 * The files that put each hero's pedestal on: the hero's model sewn (the one at its path in
 * `current`, the picks' build, else the game's), the particles it creates, and with `hideBase` the
 * game's pedestal made one that draws nothing. They go over any file of the same path.
 * @returns the files, and the heroes that got theirs
 */
export function pedestalFiles(all: ReadonlyMap<string, string>, lifts: ReadonlyMap<string, number>, current: (p: string) => Buffer | null,
  read: (p: string) => Buffer | null, hideBase: boolean, log: (msg: string) => void): { entries: VpkEntry[]; heroes: string[] } {
  const entries: VpkEntry[] = [], heroes: string[] = [], made = new Set<string>();
  const base = read(PARTICLE_BASE);
  for (const [hero, model] of all) {
    try {
      if (!base) throw new Error("the game's particle the pedestal is made from is not there");
      const at = `${heroModelPath({ read: (p) => read(p) }, `npc_dota_hero_${hero}`).replace(/\\/g, '/').toLowerCase()}_c`;
      const body = current(at) ?? read(at);
      if (!body) throw new Error(`${at} is not in the game`);
      const stem = (model.split('/').pop() ?? 'pedestal').replace(/\.vmdl$/, '');
      const sewn = sewIntoLoadout(body, (frames) => `${PARTICLES}/${hero}_${stem}_${frames}.vpcf`);
      if (!sewn) throw new Error(`${at} has no loadout clip to carry it`);
      for (const p of sewn.particles) {
        const path = `${p.path}_c`;
        if (made.has(path)) continue;
        made.add(path);
        entries.push(entryAt(path, pedestalParticle(base, model, p.seconds, lifts.get(hero) ?? 0)));
      }
      entries.push(entryAt(at, sewn.model));
      heroes.push(hero);
    } catch (err) {
      log(`pedestal: ${hero} left on the game's own: ${(err as Error).message}`);
    }
  }
  if (hideBase && entries.length) {
    const empty = read(`${EMPTY_MODEL}_c`);
    if (empty) entries.push(entryAt(`${BASE_PEDESTAL}_c`, empty));
    else log("pedestal: the empty model is not in the game, the game's pedestal stays");
  }
  return { entries, heroes };
}

/** `entries` with `over` in place of any of the same path, `over` first. */
export function putOver(entries: VpkEntry[], over: VpkEntry[]): VpkEntry[] {
  const paths = new Set(over.map((e) => entryPath(e).toLowerCase()));
  return [...over, ...entries.filter((e) => !paths.has(entryPath(e).toLowerCase()))];
}

/** An item block without pedestal modifiers of its own. */
export function withoutPedestals(block: string): string {
  let out = block;
  for (const m of pedestalModifiers(block).reverse()) out = out.slice(0, m.start) + out.slice(m.end);
  return out;
}

/** An item block whose pedestal is a model that draws nothing: its own pedestal modifiers out, one
 *  with the empty model in its visuals (a visuals block made when it has none). */
export function withBaseHidden(block: string): string {
  const out = withoutPedestals(block);
  const modifier = `\n\t\t\t\t"asset_modifier"\n\t\t\t\t{\n\t\t\t\t\t"type"\t\t"${MODIFIER}"\n\t\t\t\t\t"asset"\t\t"${EMPTY_MODEL}"\n\t\t\t\t}`;
  const item = blockBounds(out, 0);
  let visuals: [number, number] | null = null;
  eachChild(out, item, (c) => { if (!visuals && c.isBlock && c.key.toLowerCase() === 'visuals') visuals = c.body; });
  const close = (visuals ?? item)[1] - 1;
  const put = visuals ? `${modifier}\n\t\t\t` : `\n\t\t\t"visuals"\n\t\t\t{${modifier}\n\t\t\t}\n\t\t`;
  return out.slice(0, close) + put + out.slice(close);
}

/** The free item a hero always wears, by id and block, for a hero with no pick in the table. */
export function defaultItem(text: string, hero: string): { id: string; block: string } | null {
  const want = `npc_dota_hero_${hero}`;
  const item = listItems(text).find((i) => i.prefab.toLowerCase() === 'default_item' && itemHeroes(text, i).includes(want));
  return item ? { id: item.id, block: text.slice(item.start, item.end) } : null;
}

/** The table with the game's pedestal hidden for each of `heroes`: the pedestals their items bring
 *  taken out (the sewn one is on), and the empty one on the hero's own item, the hero's free item
 *  when no pick is there. */
export function hideInTable(list: SchemaPatch[], text: string, heroes: string[]): SchemaPatch[] {
  const out = list.map((p) => ({ ...p }));
  for (const hero of heroes) {
    let own: SchemaPatch | null = null;
    for (const p of out) {
      const of = heroesOf(p.block);
      if (!of.includes(hero)) continue;
      p.block = withoutPedestals(p.block);
      if (!own && of.length === 1) own = p;
    }
    if (own) { own.block = withBaseHidden(own.block); continue; }
    const free = defaultItem(text, hero);
    if (!free) throw new Error(`${hero} has no free item to carry it`);
    out.push({ id: free.id, block: withBaseHidden(free.block), assets: [], source: 'pedestal' });
  }
  return out;
}

/** One pedestal the picker offers: its model, and the item of the game that brings it. */
export interface PedestalOption { model: string; itemId: string | null; name: string; image: string | null }

/** Every pedestal of the game: those the items bring (in each of their styles), then the plain ones
 *  in models/heroes/pedestal/ no item names. `paths` are pak01's. */
export function pedestalOptions(text: string, paths: Iterable<string>): PedestalOption[] {
  const out: PedestalOption[] = [], seen = new Set<string>();
  for (const i of listItems(text)) {
    const block = text.slice(i.start, i.end);
    // most items name no pedestal: look for the word before reading the block
    if (!block.toLowerCase().includes(MODIFIER)) continue;
    // an item with a pedestal for each style is told apart by the number of the style
    let own = 0;
    let mods: Modifier[] = [];
    try { mods = pedestalModifiers(block); } catch { /* a block the reader cannot follow offers none */ }
    for (const m of mods) {
      const model = cleanModel(m.asset);
      if (!model || model === EMPTY_MODEL || model === BASE_PEDESTAL || seen.has(model)) continue;
      seen.add(model);
      own++;
      out.push({ model, itemId: i.id, name: own > 1 ? `${i.name} ${own}` : i.name, image: i.image || null });
    }
  }
  const plain = new Set<string>();
  for (const p of paths) {
    if (!p.endsWith('_c')) continue;
    const m = cleanModel(p.slice(0, -2));
    if (m && m.startsWith('models/heroes/pedestal/') && m !== BASE_PEDESTAL && !NOT_PEDESTALS.includes(m) && !seen.has(m)) plain.add(m);
  }
  for (const model of [...plain].sort()) {
    out.push({ model, itemId: null, name: (model.split('/').pop() ?? model).replace(/\.vmdl$/, '').replace(/_/g, ' '), image: null });
  }
  return out;
}

/** What the 3D preview stands `hero` on: the pedestal chosen, else the one a pick worn brings
 *  (`worn`), else the game's own (`stage`, the showcase's) unless it is hidden; and how high. */
export function previewPedestal(ask: PedestalAsk, hero: string, worn: () => string | null, stage: string | null): { model: string | null; lift: number } {
  const short = hero.replace(/^npc_dota_hero_/, '');
  const own = ask.chosen.get(short) ?? worn();
  return own ? { model: own, lift: ask.lifts.get(short) ?? 0 } : { model: ask.hideBase ? null : stage ?? BASE_PEDESTAL, lift: 0 };
}
