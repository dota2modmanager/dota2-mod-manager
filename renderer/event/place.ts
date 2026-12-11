/* Where a hidden item goes: a slot of another hero in the item builder. Chosen when a round is
 * counted (event/source.ts), by the one who counts: the voters never learn the place. */
import type { CosmeticSlot, HeroAttribute } from '../catalog/types.ts';
import type { Place } from './source.ts';

/** a slot with fewer items than this has nowhere to hide one */
const MIN_OPTIONS = 4;

/** The name of a slot's section, as the builder titles it: Head, Weapon, Back... */
export const slotCat = (s: Pick<CosmeticSlot, 'slotLabel' | 'label'>): string => s.slotLabel || s.label || '';
const heroOf = (s: CosmeticSlot): string => s.heroLabel || s.heroIds?.[0] || '';

/** Whether a slot can hold a hidden item: a persona's slot and an ability effects slot are not for it. */
const roomy = (s: CosmeticSlot): boolean => !s.persona && !s.abilityFx && s.options.length >= MIN_OPTIONS && !!heroOf(s);

/** `place` for a list of the builder's slots: any slot of a hero other than the item's own, and of no hero or slot taken already. */
export function placeIn(slots: CosmeticSlot[], attrs: Record<string, HeroAttribute>, rand: () => number = Math.random): Place {
  return (from, taken) => {
    const src = slots.find((s) => s.slot === from);
    if (!src) return null;
    const fromHero = heroOf(src);
    const pool = slots.filter((s) => roomy(s) && heroOf(s) !== fromHero && !taken.heroes.includes(heroOf(s)) && !taken.slots.includes(s.slot));
    if (!pool.length) return null;
    const to = pool[Math.floor(rand() * pool.length)];
    return { to: to.slot, toHero: heroOf(to), toAttr: attrs[to.heroIds?.[0] || ''] || '', fromCat: slotCat(src), fromHero };
  };
}

/** The sections a keeper can put under watch: the ones most heroes have, up to twelve. */
export function watchable(slots: CosmeticSlot[]): string[] {
  const heroes = new Map<string, Set<string>>();
  for (const s of slots) {
    const cat = slotCat(s);
    if (!cat || s.persona || s.abilityFx) continue;
    if (!heroes.has(cat)) heroes.set(cat, new Set());
    heroes.get(cat)!.add(heroOf(s));
  }
  return [...heroes.entries()].filter(([, set]) => set.size >= 10)
    .sort((a, b) => b[1].size - a[1].size || a[0].localeCompare(b[0])).slice(0, 12).map(([cat]) => cat);
}
