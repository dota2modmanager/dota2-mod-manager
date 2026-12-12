/* Picking the hero to play in the Hero builder's grid (match mode's "Plan to play as", shell/MatchDialog.tsx):
 * what the grid shows meanwhile, and which id a hero's tile stands for. The player's own search and
 * "worn" chip are never written over: the grid is drawn from these rules while the choosing lasts,
 * and from the player's own again once it is over, so there is nothing to put back. */
import { heroKey, slotHeroes } from '../../shell/match-state.ts';

export interface HubNarrowing { search: string; installedOnly: boolean }

/** What the hub narrows its heroes by. While choosing, every hero is shown, narrowed only by what was
 * typed for the choosing: a player who had "worn" on would otherwise not find a hero with nothing on,
 * and planning one is meant to work. Their own two settings are left as they are. */
export function hubNarrowing(choosing: boolean, own: HubNarrowing, typed: string): HubNarrowing {
  return choosing ? { search: typed, installedOnly: false } : own;
}

/** Maximum heroes a "Plan to play as" list can hold (schema/match_hold.rs MAX_PLAN_HEROES). */
export const MAX_PLAN_HEROES = 5;

/** Append a hero to the plan list, deduplicating and capping at MAX_PLAN_HEROES. */
export function addPlannedHero(current: string[], id: string): string[] {
  const clean = heroKey(id);
  const list = current.map(heroKey);
  if (!clean || list.includes(clean) || list.length >= MAX_PLAN_HEROES) return list;
  return [...list, clean];
}

/** Remove one hero from the plan list. */
export function removePlannedHero(current: string[], id: string): string[] {
  const clean = heroKey(id);
  return current.map(heroKey).filter((h) => h !== clean);
}

/** The id match mode names a hero by (luna), from the builder slots the hub groups under it. It is
 * taken from the slot's own name, item:luna:head, the way the pause marks and the Rust hold read a slot
 * (shell/match-state.ts slotHeroes, schema/match_hold.rs slot_heroes): the hero a tile chooses is then
 * the one whose slots are left in the game, whatever the table's own ids look like. A slot of one hero
 * says it best, since one shared with another (item:axe+lina:weapon) names both; the table's ids come
 * after, for a slot whose name says nothing. Null when nothing names a hero. */
export function heroIdOf(slots: { slot?: string; heroIds?: string[] }[]): string | null {
  const named = slots.map((s) => slotHeroes(s.slot ?? ''));
  const one = named.find((h) => h.length === 1)?.[0];
  if (one) return one;
  const shared = named.find((h) => h.length > 1)?.[0];
  if (shared) return shared;
  const id = slots.find((s) => s.heroIds?.length)?.heroIds?.[0];
  return id ? heroKey(id) : null;
}
