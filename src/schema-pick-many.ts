/* What the item builder's hero window chose on several of a hero's slots, put on with one press and
 * one write of the game (renderer/views/item-hero.ts). The window used to keep one slot's choice, so
 * each item took its own press and its own build. Unlike a saved look (src/schema-cosmetics.ts
 * wearLook), the hero's other slots keep what they have. */
import { t } from './i18n.ts';
import { createReplacementValidator, type ReplacementValidator } from './item-replacement.ts';
import type { LibRecord } from './types.ts';

/** A slot's choice: itemId '' takes the slot's pick off, the stock item back. */
export interface SlotPick { slot: string; itemId: string; name?: string; effectId?: string; targetItemId?: string }

/** The one pick at a time this builds on, from src/schema-cosmetics.ts. */
interface Deps {
  pickCosmetic: (slot: string, itemId: string, name: string, effectId: string, opts: { write: false; targetItemId?: string; replacementValidator?: ReplacementValidator }) => unknown;
  recordFor: (slot: string) => LibRecord | null;
  removeRecord: (id: string) => unknown;
  vanilla: () => string;
  refresh: () => unknown;
}

/**
 * Every replacement is checked before anything changes, so one the game cannot take leaves the
 * hero as it was. A slot that is not this hero's is skipped and counted.
 * @param hero  the prefix of the hero's slots, "item:axe:"
 */
export const pickManyOf = ({ pickCosmetic, recordFor, removeRecord, vanilla, refresh }: Deps) =>
  (hero: string, picks: SlotPick[], { write = true } = {}): { applied: number; picks: number } => {
    if (!/^item:[a-z0-9_+]+:$/.test(String(hero || '')) || !Array.isArray(picks)) throw new Error(t('Образ не найден'));
    const wear = picks.filter((p) => p && typeof p.slot === 'string' && p.slot.startsWith(hero) && /^[a-z0-9_]+$/.test(p.slot.slice(hero.length)) && /^\d*$/.test(String(p.itemId)));
    let replacementValidator: ReplacementValidator | undefined;
    for (const p of wear) {
      if (!p.itemId || !p.targetItemId) continue;
      replacementValidator ??= createReplacementValidator(vanilla());
      replacementValidator(p.slot, p.itemId, p.targetItemId);
    }
    for (const p of wear) {
      if (!p.itemId) {
        // a pick has no files of its own (src/schema-cosmetics.ts adds it with none): its row is all there is to take off
        const live = recordFor(p.slot);
        if (live) removeRecord(live.id);
        continue;
      }
      pickCosmetic(p.slot, p.itemId, p.name || p.itemId, p.effectId || '', { write: false, targetItemId: p.targetItemId, replacementValidator });
    }
    if (write) refresh();
    return { applied: wear.length, picks: picks.length };
  };
