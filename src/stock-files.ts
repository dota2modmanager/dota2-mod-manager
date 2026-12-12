/* The game's default cosmetics on every hero without the item table (safe mode): files alone, for the
 * picks' pak (src/item-files-service.ts). Each paid item keeps its line in the game's table, so the
 * game still loads its own paths; those paths get the default's files instead. Its models and model
 * swaps become the default model they replace, its particle swaps the default particle, its snapshots
 * the default snapshot, and the effects it adds become an empty particle. Paths a default item or any
 * item's `asset` uses are the game's own and are never written: a paid item's effect that is also the
 * default's (Terrorblade's sword glow) stays, and the shared null particle is not touched.
 *
 * The Tauri build's crates/mm-core/src/schema/stock_files.rs, ported.
 */
import { stockOnEveryone } from './item-builder-everyone.ts';
import { isPersonaItem, itemHeroes } from './item-builder-slots.ts';
import { listItems } from './schema.ts';
import { entryAt, entryPath, type VpkEntry } from './vpk.ts';

/** The effect put where a paid item adds one of its own. */
const EMPTY_PARTICLE = 'particles/dev/empty_particle.vpcf_c';
const MODIFIER = /"asset_modifier\d*"\s*\{([^{}]*)\}/gi;
const FIELDS = /"([a-z_]+)"\s+"([^"]*)"/gi;

/** What stockFiles made, with counts for the log. */
export interface StockFiles { entries: VpkEntry[]; models: number; effectsOff: number; effectsSwapped: number }

function field(block: string, key: string): string | null {
  for (const m of block.matchAll(FIELDS)) if (m[1].toLowerCase() === key) return m[2].toLowerCase().replace(/\\/g, '/');
  return null;
}
const compiled = (p: string) => (p.endsWith('_c') ? p : `${p}_c`);

/** The default look of every hero in `heroes` (short names) as files over the paid items' paths, none
 *  of them in `taken` (lowercase paths the picks already fill). */
export function stockFiles(text: string, read: (p: string) => Buffer | null, heroes: string[], taken: ReadonlySet<string>): StockFiles {
  const out: StockFiles = { entries: [], models: 0, effectsOff: 0, effectsSwapped: 0 };
  if (!heroes.length) return out;
  const seen = new Set(taken);
  // the models: each paid item's model is the hero's default model of its slot
  for (const [, p] of stockOnEveryone(text, read, heroes)) {
    for (const a of p.assets || []) {
      const k = entryPath(a).toLowerCase();
      if (seen.has(k)) continue;
      seen.add(k);
      out.models++;
      out.entries.push(a);
    }
  }
  const items = listItems(text);
  // the game's own paths: what the default items create, and what any item swaps away from
  const own = new Set<string>();
  for (const i of items) {
    for (const c of text.slice(i.start, i.end).matchAll(MODIFIER)) {
      const a = field(c[1], 'asset');
      if (a) own.add(compiled(a));
      const m = i.prefab === 'default_item' ? field(c[1], 'modifier') : null;
      if (m) own.add(compiled(m));
    }
  }
  const empty = read(EMPTY_PARTICLE);
  if (!empty) return out;
  const wanted = new Set(heroes);
  const copies = new Map<string, Buffer | null>();
  const copy = (p: string | null) => {
    if (!p) return null;
    if (!copies.has(p)) copies.set(p, read(p));
    return copies.get(p)!;
  };
  for (const item of items) {
    if (item.prefab === 'default_item' || item.prefab === 'bundle' || isPersonaItem(item)) continue;
    if (!itemHeroes(text, item).some((h) => wanted.has(h.replace(/^npc_dota_hero_/, '')))) continue;
    for (const c of text.slice(item.start, item.end).matchAll(MODIFIER)) {
      const type = field(c[1], 'type');
      const m = field(c[1], 'modifier');
      if (!type || !m) continue;
      const to = compiled(m);
      if (own.has(to) || seen.has(to)) continue;
      const asset = field(c[1], 'asset');
      const from = asset ? compiled(asset) : null;
      let data: Buffer | null = null;
      if (type === 'particle_create' && m.startsWith('particles/econ/')) {
        out.effectsOff++;
        data = empty;
      } else if (type === 'particle' && (m.startsWith('particles/econ/') || m.startsWith('particles/units/heroes/'))) {
        out.effectsSwapped++;
        data = copy(from) ?? empty;
      } else if (type === 'particle_snapshot' && m.startsWith('particles/models/items/')) {
        data = copy(from);
        if (data) out.effectsSwapped++;
      } else if ((type === 'model' || type === 'entity_model' || type === 'hero_model_change') && m.startsWith('models/items/')) {
        data = copy(from);
        if (data) out.models++;
      }
      if (data) {
        seen.add(to);
        out.entries.push(entryAt(to, data));
      }
    }
  }
  return out;
}
