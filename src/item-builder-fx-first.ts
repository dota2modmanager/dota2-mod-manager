/**
 * An ability's effect picked in its ability effects slot goes over the one the hero's worn item gives
 * the same ability (main's #778 and #809). The game lets the worn item win: an immortal that replaces
 * the particle of Blade Fury keeps its own Blade Fury, whatever another immortal's effect the person
 * picked for that ability. So the build takes, out of every other patch and every game item that
 * replaces one of the things the picks replace, that replacement, and the pick is what the game shows.
 *
 * The same goes for an ability's icon and its sound: Rollermawster on Tinker's head kept its March
 * of the Machines icon and sound over the Interstellar Astrarium picked in the ability's effects
 * slot (Discord, after 4.5.0). Those are keyed `ability_icon:<ability>` and `sound:<event>`; a
 * particle by its own path.
 */
import { blockBounds, eachChild, listItems, type Bounds } from './schema.ts';
import type { SchemaPatch } from './schema-merge.ts';

/** A swap in a block: its text's span, and what it replaces. */
interface Swap { start: number; end: number; what: string }

/** The swaps an ability effects pick wins over, in a block's visuals. */
function swapsIn(block: string): Swap[] {
  let visuals: Bounds | null = null;
  eachChild(block, blockBounds(block, 0), (c) => { if (!visuals && c.isBlock && c.key.toLowerCase() === 'visuals') visuals = c.body; });
  if (!visuals) return [];
  const out: Swap[] = [];
  eachChild(block, visuals, (c) => {
    if (!c.isBlock || !/^asset_modifier\d*$/i.test(c.key)) return;
    let type = '';
    let asset = '';
    eachChild(block, c.body, (f) => {
      if (f.isBlock) return;
      if (f.key.toLowerCase() === 'type') type = f.value.toLowerCase();
      else if (f.key.toLowerCase() === 'asset') asset = f.value.trim().toLowerCase();
    });
    if (type === 'particle' && asset.endsWith('.vpcf')) out.push({ start: c.start, end: c.end, what: asset });
    else if ((type === 'ability_icon' || type === 'sound') && asset) out.push({ start: c.start, end: c.end, what: `${type}:${asset}` });
  });
  return out;
}

/** What an ability effects pick replaces: stock particles, abilities' icons and sounds. */
export function fxTaken(block: string): Set<string> {
  return new Set(swapsIn(block).map((s) => s.what));
}

/** The block without its swaps of these; null when it has none of them. */
export function withoutTaken(block: string, taken: Set<string>): string | null {
  const cut = swapsIn(block).filter((s) => taken.has(s.what));
  if (!cut.length) return null;
  let out = '';
  let at = 0;
  for (const s of cut) { out += block.slice(at, s.start); at = s.end; }
  return out + block.slice(at);
}

/**
 * The patches with what the ability effects picks replace taken out of every other one, and the
 * game's items that replace it too added, each without those swaps, so an item worn through the
 * game's own loadout gives it up as well. Each keeps the rest of its visuals: an immortal that also
 * changes another ability keeps that. Run before the picks are joined (item-builder-ability-fx.ts
 * mergeFxPatches), while each is still known for one.
 * @param isFx  whether a patch is an ability effects pick
 */
export function fxOverWorn(vanillaText: string, list: SchemaPatch[], isFx: (p: SchemaPatch) => boolean): SchemaPatch[] {
  const picks = list.filter(isFx);
  const taken = new Set(picks.flatMap((p) => [...fxTaken(p.block)]));
  if (!taken.size) return list;
  const skip = new Set(list.map((p) => String(p.id)));
  const out = list.map((p) => {
    if (isFx(p)) return p;
    const block = withoutTaken(p.block, taken);
    return block === null ? p : { ...p, block };
  });
  const source = picks[0].source;
  for (const it of listItems(vanillaText)) {
    if (!it.hasVisuals || skip.has(it.id) || it.prefab === 'default_item') continue;
    const block = withoutTaken(vanillaText.slice(it.start, it.end), taken);
    if (block !== null) out.push({ id: it.id, block, source });
  }
  return out;
}
