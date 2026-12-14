/**
 * A slot worn empty: the hero without his stock item there, asked for in Discord after 4.5.0 ("no
 * hands", as another changer does it), from main's #807.
 *
 * The window offers the slot's own stock item as the "Empty" card, and a stock item picked for its
 * own slot has nothing else to mean: the build then puts the model that draws nothing (the one the
 * pedestal is hidden with, src/loadout-pedestal.ts EMPTY_MODEL) under the stock model's path, and
 * the item keeps no visuals, so no particle of it is left hanging in the air.
 */
import { t } from './i18n.ts';
import { findItem, itemFields } from './schema.ts';
import { itemHeroes } from './item-builder-slots.ts';
import { setVisualsBlock } from './item-builder.ts';
import { EMPTY_MODEL } from './loadout-pedestal.ts';
import type { ItemAssets } from './item-builder-assets.ts';

/** The pick that empties the slot of stock item `itemId`; null when `itemId` is no stock item, or
 *  is put on another item's slot (`targetId`): a persona's own items are stock items too. */
export function emptySlotPatch(baseText: string, itemId: string, targetId?: string | null): ({ id: string; block: string; own: null; added: string[]; unplaced: false; kinetic: string[]; heroes: string[] } & ItemAssets) | null {
  if (targetId && targetId !== itemId) return null;
  const item = findItem(baseText, itemId);
  if (!item) return null;
  const fields = itemFields(baseText, item);
  if (fields.get('prefab') !== 'default_item') return null;
  const model = (fields.get('model_player') || '').trim();
  if (!model) throw new Error(t('У предмета {0} нет своей модели: в этом слоте нечего снимать', itemId));
  return {
    id: item.id, block: setVisualsBlock(item.text, '"visuals"\r\n{\r\n}'), own: null, added: [], unplaced: false, kinetic: [],
    heroes: itemHeroes(baseText, item),
    assetCopies: [{ from: EMPTY_MODEL, to: model }], sounds: [], voices: [], portraits: [], sprites: [],
  };
}
