/* Default ward and default courier on everyone (settings stockWards, stockCouriers): every paid ward
 * takes the game's Default Ward model, size and visuals, and every paid courier the Default Courier
 * (the donkey).
 *
 * The server sets a ward's or courier's model path from its own item table, so the client loads
 * whatever file sits at that path: the default model's bytes go under every model path each paid item
 * names (every style, ground and flying), and its `visuals` block is replaced with the default item's,
 * so client-side scale, particles, healthbar offsets and skins drop off.
 *
 * The Tauri build's crates/mm-core/src/item_builder/stock_props.rs, ported.
 */
import { blockBounds, eachChild } from './schema-kv.ts';
import { listItems, type SchemaItem, type SchemaPatch } from './schema.ts';
import { compiledAssetPath } from './item-builder-assets.ts';
import { entryAt, type VpkEntry } from './vpk.ts';

const MODIFIER_KEY = /^asset_modifier[0-9]*$/i;
const isSlot = (item: SchemaItem, slot: string) => item.prefab.toLowerCase() === slot || item.slot.toLowerCase() === slot;
const compiled = (p: string) => compiledAssetPath(p).toLowerCase();
const gameFile = (read: (p: string) => Buffer | null, at: string): VpkEntry | null => { const d = read(at); return d ? entryAt(at, d) : null; };
/** The same bytes under another path: the pak writes them once. */
const under = (path: string, en: VpkEntry): VpkEntry => ({ ...entryAt(path, Buffer.alloc(0)), data: en.data, crc: en.crc, preload: en.preload });
const trimJs = (s: string) => s.replace(/^[\t\n\v\f\r \xa0]+|[\t\n\v\f\r \xa0]+$/g, '');

interface Modifier { type: string; asset: string; modifier: string }

/** The last `visuals` child of the block starting at `start`, as its raw `"visuals" { ... }` text. */
export function visualsSlice(text: string, start: number): string | null {
  let found: string | null = null;
  eachChild(text, blockBounds(text, start), (c) => { if (c.isBlock && c.key.toLowerCase() === 'visuals') found = text.slice(c.start, c.end); });
  return found;
}

/** Every asset_modifier inside an item's visuals, every style's. */
function visualModifiers(text: string, start: number): Modifier[] {
  const out: Modifier[] = [];
  eachChild(text, blockBounds(text, start), (v) => {
    if (!v.isBlock || v.key.toLowerCase() !== 'visuals') return;
    eachChild(text, v.body, (c) => {
      if (!c.isBlock || !MODIFIER_KEY.test(c.key)) return;
      const m: Modifier = { type: '', asset: '', modifier: '' };
      eachChild(text, c.body, (f) => {
        if (f.isBlock) return;
        const k = f.key.toLowerCase();
        if (k === 'type' || k === 'asset' || k === 'modifier') m[k] = f.value;
      });
      out.push(m);
    });
  });
  return out;
}

/** An item block with any `visuals` child replaced by `defaultVisuals`, or that added where it has none. */
export function replaceVisuals(block: string, defaultVisuals: string): string {
  const spans: [number, number][] = [];
  eachChild(block, blockBounds(block, 0), (c) => { if (c.isBlock && c.key.toLowerCase() === 'visuals') spans.push([c.start, c.end]); });
  let stripped = block;
  for (const [a, b] of spans.reverse()) stripped = stripped.slice(0, a) + stripped.slice(b);
  const close = stripped.lastIndexOf('}');
  const at = close === -1 ? stripped.length : close;
  const head = stripped.slice(0, at).replace(/[\t\n\v\f\r \xa0]+$/, '');
  return `${head}\r\n\t\t\t${trimJs(defaultVisuals)}\r\n\t\t${stripped.slice(at)}`;
}

/** Every paid ward in the game's Default Ward model and visuals. */
export function stockWards(text: string, read: (p: string) => Buffer | null): SchemaPatch[] {
  const items = listItems(text);
  const def = items.find((i) => i.baseitem && isSlot(i, 'ward'));
  const visuals = def && visualsSlice(text, def.start);
  if (!def || !visuals) return [];
  const entries = new Map<string, VpkEntry>();
  const byAsset = new Map<string, string>();
  let fallback: string | null = null;
  for (const m of visualModifiers(text, def.start)) {
    if (m.type.toLowerCase() !== 'entity_model' || !m.modifier) continue;
    const p = compiled(m.modifier);
    if (!entries.has(p)) {
      const en = gameFile(read, p);
      if (!en) return [];
      entries.set(p, en);
    }
    fallback ??= p;
    if (!byAsset.has(m.asset.toLowerCase())) byAsset.set(m.asset.toLowerCase(), p);
  }
  if (!fallback) return [];
  const source = `${def.name}: stock on everyone`;
  const out: SchemaPatch[] = [];
  for (const item of items) {
    if (item.baseitem || item.id === def.id || !isSlot(item, 'ward')) continue;
    const paths = new Map<string, VpkEntry>();
    for (const m of visualModifiers(text, item.start)) {
      if (m.type.toLowerCase() !== 'entity_model' || !m.modifier) continue;
      const p = compiled(m.modifier);
      if (entries.has(p) || paths.has(p)) continue;
      paths.set(p, entries.get(byAsset.get(m.asset.toLowerCase()) ?? '') ?? entries.get(fallback)!);
    }
    out.push({ id: item.id, block: replaceVisuals(text.slice(item.start, item.end), visuals), assets: [...paths].map(([p, en]) => under(p, en)), source });
  }
  return out;
}

/** The courier modifiers' kind: ground, flying, or not a courier's. */
const flyingOf = (type: string): boolean | null => {
  const t = type.toLowerCase();
  return t === 'courier' ? false : t === 'courier_flying' ? true : null;
};

/**
 * Every paid courier as the game's Default Courier, models and visuals. Each courier's modifiers tag
 * their team with `asset` (radiant or dire): a path used only for dire takes the dire donkey, one used
 * for radiant or shared by both teams (whatever the order) the radiant one.
 */
export function stockCouriers(text: string, read: (p: string) => Buffer | null): SchemaPatch[] {
  const items = listItems(text);
  const def = items.find((i) => i.baseitem && isSlot(i, 'courier'));
  const visuals = def && visualsSlice(text, def.start);
  if (!def || !visuals) return [];
  const entries = new Map<string, VpkEntry>();
  // "flying|dire" -> the default donkey's compiled path
  const byKind = new Map<string, string>();
  for (const m of visualModifiers(text, def.start)) {
    const flying = flyingOf(m.type);
    if (flying === null || !m.modifier) continue;
    const p = compiled(m.modifier);
    if (!entries.has(p)) {
      const en = gameFile(read, p);
      if (!en) return [];
      entries.set(p, en);
    }
    const k = `${flying}|${m.asset.toLowerCase() === 'dire'}`;
    if (!byKind.has(k)) byKind.set(k, p);
  }
  if (!byKind.has('false|false')) return [];
  const donkey = (flying: boolean, dire: boolean) =>
    entries.get(byKind.get(`${flying}|${dire}`) ?? byKind.get(`${flying}|false`) ?? byKind.get('false|false')!)!;
  const source = `${def.name}: stock on everyone`;
  const out: SchemaPatch[] = [];
  for (const item of items) {
    if (item.baseitem || item.id === def.id || !isSlot(item, 'courier')) continue;
    // path -> [flying, dire only]: a path both teams use stays radiant, even with dire first
    const paths = new Map<string, [boolean, boolean]>();
    for (const m of visualModifiers(text, item.start)) {
      const flying = flyingOf(m.type);
      if (flying === null || !m.modifier) continue;
      const p = compiled(m.modifier);
      if (entries.has(p)) continue;
      const dire = m.asset.toLowerCase() === 'dire';
      const had = paths.get(p);
      if (had) had[1] = had[1] && dire; else paths.set(p, [flying, dire]);
    }
    out.push({ id: item.id, block: replaceVisuals(text.slice(item.start, item.end), visuals), assets: [...paths].map(([p, [f, d]]) => under(p, donkey(f, d))), source });
  }
  return out;
}
