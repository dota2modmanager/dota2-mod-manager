/* Hero pictures as Valve drew them, whatever the hero wears: the heroPortraitsStock setting.
 *
 * An arcana or a persona changes the hero's picture in the pick grid, the top bar and the scoreboard.
 * The game does it from the item's icon_replacement_hero modifier, and the item builder copies the
 * item's picture over the plain one as well (src/item-builder-assets.ts). Someone who wants the look
 * in the match but the grid they know asks for neither, so both go: the modifier out of every block,
 * the copies out of the files. The minimap's icon stays: it is the hero on the map, not a portrait.
 *
 * The Tauri build's crates/mm-core/src/schema/stock_portraits.rs, ported.
 */
import { blockBounds, eachChild } from './schema-kv.ts';
import type { SchemaPatch } from './schema.ts';
import type { FilesShared } from './schema-build.ts';
import { entryPath, type VpkEntry } from './vpk.ts';

/** A file the builder writes as the hero's picture: panorama/images/heroes/ and its selection folder,
 *  not its minimap icons. */
export function isPortrait(file: string): boolean {
  const p = file.toLowerCase().replace(/\\/g, '/');
  return p.startsWith('panorama/images/heroes/') && !p.startsWith('panorama/images/heroes/icons/');
}

/** An item block without the asset modifiers that swap the hero's picture. */
export function withoutPortraitSwaps(block: string): string {
  let visuals: [number, number] | null = null;
  eachChild(block, blockBounds(block, 0), (c) => { if (c.isBlock && c.key.toLowerCase() === 'visuals') visuals ??= c.body; });
  if (!visuals) return block;
  const cut: [number, number][] = [];
  eachChild(block, visuals, (c) => {
    // "asset_modifier" and "asset_modifier0".."N": the table has both
    if (!c.isBlock || !c.key.toLowerCase().startsWith('asset_modifier')) return;
    let swaps = false;
    eachChild(block, c.body, (f) => { if (!f.isBlock && f.key.toLowerCase() === 'type' && f.value.toLowerCase() === 'icon_replacement_hero') swaps = true; });
    if (swaps) cut.push([c.start, c.end]);
  });
  let out = block;
  for (const [a, b] of cut.reverse()) out = out.slice(0, a) + out.slice(b);
  return out;
}

/** The build with Valve's hero pictures kept: no block swaps them, no file covers them. */
export function keepStockPortraits<T extends { list: SchemaPatch[]; beneath: VpkEntry[]; filesShared?: FilesShared }>(built: T): T {
  const keep = (e: VpkEntry) => !isPortrait(entryPath(e));
  return {
    ...built,
    list: built.list.map((p) => ({ ...p, block: withoutPortraitSwaps(p.block), ...(p.assets ? { assets: p.assets.filter(keep) } : {}) })),
    beneath: built.beneath.filter(keep),
    // the picks' own pak, when the table is off, is made from these
    ...(built.filesShared ? { filesShared: { paths: built.filesShared.paths.filter((p) => !isPortrait(p)), entries: built.filesShared.entries.filter(keep) } } : {}),
  };
}
