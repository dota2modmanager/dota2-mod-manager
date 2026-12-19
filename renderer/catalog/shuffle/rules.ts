/* What the window makes of the shuffle lists (src/shuffle.ts keeps them): which looks are flagged,
 * and which categories and heroes are really shuffling. */
import type { ShuffleState } from '../../api/shuffle.ts';

type Groups = ShuffleState['groups'];

/** A shuffle takes two looks: with one it would put the same look on every time. */
export const ENOUGH = 2;

/** The group a category's list is kept under. */
export const groupOf = (slot: string): string => `slot:${slot}`;

/** The group a hero's list of saved looks is kept under; `hero` is the prefix of its slots, "item:axe:". */
export const heroGroupOf = (hero: string): string => `hero:${hero}`;

/** Whether a look of this slot can be flagged by itself: a hero's items are shuffled as saved looks. */
export const canShuffle = (slot: string): boolean => slot !== 'items' && !slot.startsWith('item:');

/** Whether this look is in the group's list. */
export const inList = (groups: Groups, group: string, id: string): boolean => !!groups[group]?.ids.includes(id);

/** How many looks the group's list has. */
export const listed = (groups: Groups, group: string): number => groups[group]?.ids.length ?? 0;

/** Whether the group gets another look when Dota closes: its switch on, and enough looks to pick from. */
export function shuffling(groups: Groups, group: string): boolean {
  const g = groups[group];
  return !!g && g.on && g.ids.length >= ENOUGH;
}

/**
 * The looks that are on, as one string: it changes exactly when a shuffle can have been switched off
 * by hand. The same things src/shuffle-state.ts compares, so a hero's item with another effect counts.
 */
export function wornSignature(records: readonly { categoryId?: string; enabled?: boolean; slot?: string; itemId?: unknown; effectId?: unknown; targetItemId?: unknown }[]): string {
  return records
    .filter((r) => r.categoryId === 'cosmetic' && r.enabled !== false)
    .map((r) => [r.slot, r.itemId, r.effectId || '', r.targetItemId || ''].join('|'))
    .sort()
    .join(';');
}

/** Whether anything at all is shuffling: the ReShuffle button is there only then. */
export const anyShuffling = (groups: Groups): boolean => Object.values(groups).some((g) => g.on && g.ids.length >= ENOUGH);
