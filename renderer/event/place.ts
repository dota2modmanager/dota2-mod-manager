/* The builder's slots as the event sees them (event/source.ts): a slot's id and the title of its
 * section. Where a hidden item goes is chosen by the event's Worker; this window only finds it. */
import type { CosmeticSlot } from '../catalog/types.ts';
import type { SlotRef } from './source.ts';

/** The name of a slot's section, as the builder titles it: Head, Weapon, Back... */
export const slotCat = (s: Pick<CosmeticSlot, 'slotLabel' | 'label'>): string => s.slotLabel || s.label || '';

/** The builder's slots for the event: every slot of a hero item, with its section's title. */
export const slotRefs = (slots: CosmeticSlot[]): SlotRef[] =>
  slots.filter((s) => s.slot.startsWith('item:')).map((s) => ({ slot: s.slot, cat: slotCat(s) }));
