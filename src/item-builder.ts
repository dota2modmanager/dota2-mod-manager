/* The item builder: a hero's stock item built from one of its wearables, with an effect on top.
 *
 * For each hero and slot the free cosmetics offer that hero's wearables. Picking one rewrites its
 * block in items_game under the stock item's id, name and prefab=default_item, drops the styles
 * and unlocks a free base item cannot use, adds the chosen particle effect to its visuals, and
 * lists the model and particles to copy out of the game's pak01 under the stock paths, so the
 * game draws the wearable where the stock item was. An arcana that swaps the whole hero brings its
 * hero model too, under the plain hero's. src/schema-service.ts applies it along with
 * the rest of the free cosmetics; src/schema.ts reads and merges the table.
 *
 * What the builder offers (slots, sets, effects) is src/item-builder-slots.ts and src/item-builder-sets.ts, re-exported here;
 * this file is what a pick writes.
 *
 * Written by h6rd (https://github.com/h6rd) in #117, developed further with TheFleece
 * (https://github.com/TheFleece).
 * Copyright (C) 2026 h6rd
 * Copyright (C) 2026 TheFleece
 * SPDX-License-Identifier: GPL-3.0-or-later
 * The additional terms in NOTICE apply: whoever carries this code keeps both names here and in
 * the credits of the program it goes into.
 */
import { t } from './i18n.ts';
import {
  findItem, itemFields, listItems, eachChild, blockBounds, stripKeyBlocks, inferredItemSlot,
  type SchemaItem,
} from './schema.ts';
import {
  canonicalItemSlot, isPersonaItem, itemHeroes, matchItemSlot,
} from './item-builder-slots.ts';
import { appendItemEffect, ITEM_EFFECTS, type ItemEffect } from './item-builder-effects.ts';
import { itemAssets, normalizeAssetPath, withoutStyles, wornSkin, type ItemAssets, type SummonModels } from './item-builder-assets.ts';
import { styleOf, withStyle } from './item-builder-styles.ts';
import { DONOR, donorAdditions, donorOf, withModifiers } from './item-builder-donor.ts';
import { UNUSUAL, unusualItemEffect } from './item-builder-unusual.ts';
import { KINETIC, picksGems, withKinetics } from './item-builder-kinetic.ts';
import type { VoiceCue } from './item-sounds.ts';

export { itemSlots, itemSlotsSteps, itemOptions } from './item-builder-slots.ts';
export { itemSets } from './item-builder-sets.ts';
export { itemEffects } from './item-builder-effects.ts';
export { gameAssetEntries, gameAssetEntriesSteps, summonModels } from './item-builder-assets.ts';
export type { SummonModels } from './item-builder-assets.ts';
export type { ItemSlot, AssetCopy } from './item-builder-slots.ts';
export type { ItemSet } from './item-builder-sets.ts';

// ---------- reading the game's own schema ----------

function setScalarField(blockText: string, key: string, value: string): string {
  const body = blockBounds(blockText, 0);
  let hit = null as { start: number; end: number } | null;
  eachChild(blockText, body, (c) => {
    if (!hit && !c.isBlock && c.key.toLowerCase() === key.toLowerCase()) hit = c;
  });
  const line = `"${key}"\t\t"${value}"`;
  if (hit) return blockText.slice(0, hit.start) + line + blockText.slice(hit.end);
  const close = blockText.lastIndexOf('}');
  return close === -1 ? blockText : `${blockText.slice(0, close)}\r\n\t${line}\r\n${blockText.slice(close)}`;
}

/** An item block with these visuals in place of its own, or added at its end where it has none. */
export function setVisualsBlock(blockText: string, visuals: string): string {
  const body = blockBounds(blockText, 0);
  let hit = null as { start: number; end: number } | null;
  eachChild(blockText, body, (c) => {
    if (!hit && c.isBlock && c.key.toLowerCase() === 'visuals') hit = c;
  });
  const clean = visuals.trim();
  if (hit) return blockText.slice(0, hit.start) + clean + blockText.slice(hit.end);
  const close = blockText.lastIndexOf('}');
  return close === -1 ? blockText : `${blockText.slice(0, close)}\r\n\t${clean}\r\n${blockText.slice(close)}`;
}

function itemEffectById(effectId: unknown): ItemEffect | null {
  const want = String(effectId || '').trim().toLowerCase();
  return ITEM_EFFECTS.find((e) => e.id === want) || null;
}

/**
 * The effects of one pick as one string: ids in the order ITEM_EFFECTS lists them, each once,
 * comma separated, '' for none. A pick carries several (the window says "you can pick several"),
 * and this is how a record stores them and how two picks are told apart, so "fire,snow" and
 * "snow,fire" are the same pick.
 *
 * Another item's effect goes after them, as "from-<id>" (src/item-builder-donor.ts).
 *
 * A style other than the item's first goes last, as "style-2" (src/item-builder-styles.ts). It
 * rides in the same string so that a record, a preset and a shared link carry it as they carry the
 * effects, with nothing new to keep in step; the first style is no token at all, which keeps every
 * pick made before styles could be chosen the same pick.
 */
export function effectKey(effectIds: string | string[] | null | undefined): string {
  const ids = (Array.isArray(effectIds) ? effectIds : String(effectIds || '').split(','))
    .map((id) => String(id).trim().toLowerCase())
    .filter(Boolean);
  const want = new Set(ids.filter((id) => !/^style-\d+$/.test(id) && !DONOR.test(id) && !UNUSUAL.test(id)));
  const known = ITEM_EFFECTS.map((e) => e.id).filter((id) => want.has(id));
  // the game's effects by their number, after the builder's own (src/item-builder-unusual.ts)
  const unusual = [...new Set(ids.filter((id) => UNUSUAL.test(id)))].sort((a, b) => Number(UNUSUAL.exec(a)![1]) - Number(UNUSUAL.exec(b)![1]));
  // an id nobody offers stays in, at the end, so the build can say which one it did not know
  const unknown = [...want].filter((id) => !known.includes(id)).sort();
  const donor = ids.find((id) => DONOR.test(id));
  const style = styleOf(ids.join(','));
  return [...known, ...unusual, ...unknown, ...(donor ? [donor] : []), ...(style ? [`style-${style}`] : [])].join(',');
}

function setBlockId(blockText: string, id: string): string {
  return String(blockText).replace(/^\s*"\d+"/, `"${id}"`);
}

/** What an item keeps of its own when it wears another's block: what the game shows of it by name. */
const OWN_FIELDS = ['name', 'prefab', 'item_name', 'item_description', 'image_inventory', 'item_rarity'];

/**
 * A built block worn as another item of the same hero and slot (src/item-builder-everyone.ts): the
 * built visuals, under that item's id, its own name and picture, and the model path its block names.
 */
export function asItem(block: string, text: string, item: { id: string; start: number }, model: string | null): string {
  const own = itemFields(text, item);
  let out = setBlockId(block, item.id);
  for (const key of OWN_FIELDS) { const v = own.get(key); if (v) out = setScalarField(out, key, v); }
  return model ? setScalarField(out, 'model_player', model) : out;
}

function itemBlock(text: string, item: { start: number; end: number }): string {
  return text.slice(item.start, item.end);
}

/** The response criteria an item sets: a persona's voice item (src/item-builder-personas.ts PersonaLayout.voice). */
export function itemVoices(text: string, item: { start: number }): VoiceCue[] {
  const visuals = itemVisuals(text, item);
  return visuals ? itemAssets(text, visuals, itemHeroes(text, item)).voices : [];
}

/** The text of an item's "visuals" block, or null for an item without one. */
export function itemVisuals(text: string, item: { start: number }): string | null {
  let visuals = null as string | null;
  eachChild(text, blockBounds(text, item.start), (c) => {
    if (c.isBlock && c.key.toLowerCase() === 'visuals') visuals = text.slice(c.start, c.end);
  });
  return visuals;
}

function sameHeroes(a: string[], b: string[]): boolean {
  return a.length === b.length && a.every((h, i) => h === b[i]);
}

/** The stock default_item that matches a wearable by slot and by the hero(es) that can equip it. */
export function defaultItemForWearable(text: string, sourceId: string | number): SchemaItem | null {
  const source = findItem(text, sourceId);
  if (!source) throw new Error(t('items_game: предмет {0} не найден', sourceId));
  const sourceFields = itemFields(text, source);
  const sourceLite = listItems(text).find((i) => i.id === source.id) || null;
  if (sourceLite && isPersonaItem(sourceLite)) return null;
  const sourceSlot = canonicalItemSlot(sourceFields.get('item_slot') || inferredItemSlot(sourceLite));
  if (!sourceSlot) return null;
  const sourceMatchSlot = matchItemSlot(sourceSlot);
  const sourceHeroes = itemHeroes(text, source);
  const exact = listItems(text)
    .filter((i) => i.id !== source.id && canonicalItemSlot(inferredItemSlot(i)) === sourceSlot && i.prefab === 'default_item' && !isPersonaItem(i))
    .map((i) => ({ item: i, heroes: itemHeroes(text, i) }))
    .filter((x) => sameHeroes(x.heroes, sourceHeroes))
    .map((x) => x.item)
    .sort((a, b) => Number(a.id) - Number(b.id));
  if (exact.length) return exact[0];
  return listItems(text)
    .filter((i) => i.id !== source.id && matchItemSlot(inferredItemSlot(i)) === sourceMatchSlot && i.prefab === 'default_item' && !isPersonaItem(i))
    .map((i) => ({ item: i, heroes: itemHeroes(text, i) }))
    .filter((x) => sameHeroes(x.heroes, sourceHeroes))
    .map((x) => x.item)
    .sort((a, b) => Number(a.id) - Number(b.id))[0] || null;
}

/**
 * The visuals without the model swaps the built files already make: the hero's own model swapped
 * for an arcana's, and a stock item's model for another, where the pick puts that model under the
 * plain path, and a hero's other form swapped for the item's (hero_model_change) the same way, and
 * a summon's model put under the unit's. Each left in names a model only the paid item loads.
 *
 * The game wears an item's model only once it is loaded, and what a match loads is what the
 * server's own item table names: the stock paths. Joining a match the client loaded the paid
 * models with the hero, so the swaps worked; after a reconnect it did not, and the console said
 * "Attempting to set nonresident model 'models/items/earthshaker/es_cosmic/es_cosmic_totem.vmdl'
 * for item Def 459", the totem an ERROR model and the rest the plain hero (2026-10-18). Under the
 * stock paths the same files are loaded either way.
 *
 * A persona's switch to its own loadout ("persona") goes too: the persona is worn as the plain
 * hero (src/item-builder-personas.ts), and switched it would put on the persona's stock items,
 * which are not where the picks for its slots are. So does its size ("hero_scale"): online the
 * server draws the plain hero's ModelScale, and the base's body is compiled bigger to stand at
 * Valve's size there; with the item's size on top the young Invoker stood a third taller than that
 * in the hero screen and in "Try out" (Discord, 2026-11-12).
 * @param units  the heroes whose own model the pick puts under their path, and the summons whose
 *   model it puts under the unit's
 * @param stock  the stock models the pick puts another model under, as normalizeAssetPath writes them
 */
export function withoutFileSwaps(visuals: string, units: Set<string>, stock: Set<string>): string {
  const cut: { start: number; end: number }[] = [];
  const sizes: { start: number; end: number }[] = [];
  let persona = false;
  eachChild(visuals, blockBounds(visuals, 0), (c) => {
    if (!c.isBlock || !/^asset_modifier\d*$/i.test(c.key)) return;
    const fields = new Map<string, string>();
    eachChild(visuals, c.body, (f) => { if (!f.isBlock) fields.set(f.key.toLowerCase(), f.value); });
    const type = (fields.get('type') || '').toLowerCase();
    const asset = fields.get('asset') || '';
    if (type === 'hero_scale') sizes.push(c);
    if (type === 'persona') persona = true;
    if (type === 'persona' || (type === 'entity_model' && units.has(asset.toLowerCase()))
      || ((type === 'model' || type === 'hero_model_change') && stock.has(normalizeAssetPath(asset)))) cut.push(c);
  });
  if (persona) cut.push(...sizes);
  let out = visuals;
  for (const c of cut.sort((a, b) => b.start - a.start)) {
    let start = c.start;
    while (start > 0 && /[ \t\r\n]/.test(out[start - 1])) start--;
    out = out.slice(0, start) + out.slice(c.end);
  }
  return out;
}

/* Turn one paid wearable into the hero's stock item for that slot.
 *
 * The block stays the donor item almost verbatim: only the header is rewritten to the matching
 * default_item (id + name + prefab), styles/unlocks that cannot be used on a free base item are
 * dropped (the chosen style, if not the first, stays as the only one: src/item-builder-styles.ts),
 * and the chosen effect is inserted into visuals. assetCopies describe the stock-path overrides the
 * built VPK carries, and sounds and voices the soundevents it rewrites (src/item-sounds.ts).
 *
 * A model the VPK carries under a stock path is named by that path, not the paid item's: the stock
 * item's model_player, and no swap of the hero's model or of a stock model left in the visuals
 * (withoutFileSwaps says why). The particles keep the paid item's paths: the game loads a particle
 * when it is created, and a reconnect keeps them.
 * @param targetId  an explicit item to write it over: a selected same-slot wearable or a
 *   persona's host item (src/item-builder-personas.ts personaRecords); otherwise the default
 * @param summon  the plain models of the hero's summons (item-builder-assets.ts summonModels), for an
 *   item that swaps one; without it the swap stays in the table and shows in hero demo only
 * @param refit  the model another pick makes of this one's, to wear in its place where the game
 *   has it (src/item-builder-refits.ts)
 * @returns `own`: the stock path the item's model goes under, null when it wears none of its own;
 *   `added`: the systems of the effects asked for; `unplaced`: the slot has no stock model for it to go under, so only the table can put it on
 */
export function itemEffectPatch(baseText: string, itemId: string | number, effectIds: string | string[] | null | undefined, targetId?: string, summon?: SummonModels, refit?: string): { id: string; block: string; own: string | null; added: string[]; unplaced: boolean; kinetic: string[]; heroes: string[] } & ItemAssets {
  const source = findItem(baseText, itemId);
  if (!source) throw new Error(t('items_game: предмет {0} не найден', itemId));
  const target = targetId ? listItems(baseText).find((i) => i.id === targetId) || null : defaultItemForWearable(baseText, itemId);
  if (!target) throw new Error(t('items_game: default_item для предмета {0} не найден', itemId));
  const key = effectKey(effectIds);
  // several at once: the window offers them that way, and one unknown id refuses the whole pick
  const effects = key.split(',').filter((id) => id && !/^style-\d+$/.test(id) && !DONOR.test(id) && !KINETIC.test(id)).map((id) => {
    const effect = UNUSUAL.test(id) ? unusualItemEffect(baseText, id) : itemEffectById(id);
    if (!effect) throw new Error(t('items_game: эффект {0} не найден', id));
    return effect;
  });

  const sourceFields = itemFields(baseText, source);
  const targetFields = itemFields(baseText, target);
  const styled = withStyle(itemVisuals(baseText, source) || '"visuals"\r\n{\r\n}', styleOf(key));
  let visuals = styled.visuals;

  const assets = itemAssets(baseText, visuals, itemHeroes(baseText, source), summon);
  // a style with a model of its own wears that one in place of the item's
  const sourceModel = styled.model || sourceFields.get('model_player') || '';
  const targetModel = targetFields.get('model_player') || '';
  const underStock = !!sourceModel && !!targetModel && normalizeAssetPath(sourceModel) !== normalizeAssetPath(targetModel);
  // in its own material set: the stock item the server knows has none (Everglyph Goggles of the Crimson Witness, the plain goggles in set 1).
  // The refit too: Queen of Pain's Bloodfeather Frock under her arcana went in its first style whatever style was picked (2026-11-10)
  const skin = wornSkin(visuals) ? { skin: wornSkin(visuals) } : {};
  if (underStock) assets.assetCopies.unshift(...(refit ? [{ from: refit, to: targetModel, optional: true, ...skin }] : []), { from: sourceModel, to: targetModel, ...skin });

  const copiedHeroes = new Set(assets.assetCopies.flatMap((c) => ('hero' in c ? [c.hero] : 'unit' in c ? [c.unit] : [])));
  const copiedStock = new Set(assets.assetCopies.flatMap((c) => ('to' in c ? [normalizeAssetPath(c.to)] : [])));
  visuals = withoutFileSwaps(visuals, copiedHeroes, copiedStock);
  visuals = stripKeyBlocks(visuals, 'unlock');
  if (!styled.applied) visuals = withoutStyles(visuals);
  for (const effect of effects) visuals = appendItemEffect(visuals, effect);
  const donor = donorOf(key);
  if (donor) {
    const added = donorAdditions(baseText, visuals, donor);
    visuals = withModifiers(visuals, added);
    // the donor's swaps get their files as the item's own do: icons, particles, sounds (issue #534)
    const extra = itemAssets(baseText, `"visuals"\r\n{\r\n${added.join('\r\n')}\r\n}`, itemHeroes(baseText, source), summon);
    assets.assetCopies.push(...extra.assetCopies);
    assets.sounds.push(...extra.sounds);
  }

  const gems = picksGems(baseText, key);
  visuals = withKinetics(visuals, gems);

  let patched = setBlockId(itemBlock(baseText, source), target.id);
  patched = setScalarField(patched, 'name', targetFields.get('name') || target.name || target.id);
  patched = setScalarField(patched, 'prefab', 'default_item');
  // a persona's item names its own slot (head_persona_1), where the plain hero wears nothing
  if (targetId) patched = setScalarField(patched, 'item_slot', inferredItemSlot(target));
  // the stock path, which the pick's VPK fills with the item's model (withoutFileSwaps says why)
  if (underStock) patched = setScalarField(patched, 'model_player', targetModel);
  else if (styled.model) patched = setScalarField(patched, 'model_player', styled.model);
  patched = setVisualsBlock(patched, visuals);
  return { id: target.id, block: patched, own: underStock ? `${normalizeAssetPath(targetModel)}_c` : null, added: effects.map((e) => e.modifier), unplaced: !!sourceModel && !targetModel, kinetic: gems.flatMap((g) => g.activities.map((a) => a[1])), heroes: itemHeroes(baseText, source), ...assets };
}
