/* The hide-and-seek in the item builder (views/item-builder.ts, catalog/builder/SlotPane.tsx).
 *
 * A hidden item is taken out of the slot it came from and stands in another hero's slot as a card
 * like any other, at a place fixed by its id and never first. Nothing is changed in the catalog or
 * the game's files: the builder only draws it there. Whoever wears it keeps wearing it.
 *
 * A keeper finds it with a click on the card. A prankster votes, from the foot of an item's
 * window, for what to hide next round.
 */
import { pickedIn } from '../core/installed.ts';
import { toast } from '../ui/toast.ts';
import { cosmeticName } from '../ui/cosmetic-name.ts';
import { eventToday } from '../ui/season.ts';
import type { CosmeticOption, CosmeticSlot } from '../catalog/types.ts';
import { eventSource, VOTES, type EventState, type Stash } from './source.ts';

const PREFIX = 'stash:';
export const stashId = (stash: string): string => PREFIX + stash;
export const isStashId = (id: string): boolean => id.startsWith(PREFIX);

/** The event as the builder sees it, or null when no event runs. */
export const eventNow = (): EventState | null => (eventToday('winter') ? eventSource().state() : null);

const hash = (s: string): number => [...s].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7);

/** The slot's items as they stand while things are hidden: what was taken out is gone, what was hidden here is in. */
export function withStashes(slot: string, options: CosmeticOption[], from: (slot: string) => CosmeticSlot | null): CosmeticOption[] {
  const ev = eventNow();
  const open = ev?.stashes.filter((t) => !t.found) ?? [];
  if (!open.length) return options;
  const wearing = pickedIn(slot)?.itemId;
  const gone = new Set(open.filter((t) => t.from === slot && t.itemId !== wearing).map((t) => t.itemId));
  const list = gone.size ? options.filter((o) => !gone.has(o.id)) : options.slice();
  for (const t of open) {
    if (t.to !== slot) continue;
    const orig = from(t.from)?.options.find((o) => o.id === t.itemId);
    // only what a card of any other item shows: no styles, notes or effect flag to tell it by
    const card: CosmeticOption = { id: stashId(t.id), name: t.name, tags: [], rarity: orig?.rarity, date: orig?.date };
    // a fixed place by its id, and never the first card
    const at = list.length > 1 ? 1 + (hash(t.id) % (list.length - 1)) : list.length;
    list.splice(at, 0, card);
  }
  return list;
}

/** The hidden item a card stands for, or null for an ordinary card. */
export function stashOf(id: string): Stash | null {
  if (!isStashId(id)) return null;
  return eventNow()?.stashes.find((t) => stashId(t.id) === id && !t.found) ?? null;
}

/** A keeper's click on a hidden card: found, back in its own place for everybody. Redraws on success. */
export async function seizeItem(id: string, redraw: () => void): Promise<void> {
  const t = stashOf(id);
  if (!t) return;
  const r = await eventSource().seize(t.id);
  if (!r.ok) {
    if (r.why === 'signin') toast(L`Войди через Discord, чтобы искать`, 'warn');
    else if (r.why === 'offline') toast(L`Сервер ивента не отвечает, попробуй позже`, 'warn');
    redraw();
    return;
  }
  toast(L`Нашёл! «${cosmeticName(t.name)}» вернулся на место у всех · +${r.points}`, 'ok', 6000);
  redraw();
}

export interface HideVote { label: string; icon: string; on: boolean; off: boolean }

/** The prankster's button under an item: the vote to hide it. Undefined where it does not belong:
 *  another side, no item, the stock or an empty slot, a persona or ability effects slot, an item hidden already. */
export function hideVote(data: CosmeticSlot, itemId: string, emptyId: string): HideVote | undefined {
  const ev = eventNow();
  if (ev?.side !== 'pranksters' || !itemId || itemId === emptyId || isStashId(itemId) || data.persona || data.abilityFx) return undefined;
  if (ev.stashes.some((t) => t.itemId === itemId && !t.found)) return undefined;
  const mine = ev.round.myVotes.includes(itemId);
  if (mine) return { label: L`Снять голос`, icon: 'undo', on: true, off: false };
  const spent = ev.round.myVotes.length >= VOTES;
  return spent
    ? { label: L`Голоса потрачены`, icon: 'how_to_vote', on: false, off: true }
    : { label: L`Голос: спрятать`, icon: 'visibility_off', on: false, off: false };
}

/** Cast or take back the vote for an item of a slot; redraws once the Worker has answered. */
export async function castHide(data: CosmeticSlot, itemId: string, name: string, redraw: () => void): Promise<void> {
  const r = await eventSource().vote(itemId, name, data.slot);
  if (!r.ok && r.why === 'spent') toast(L`Голоса потрачены: сними один из них`, 'warn');
  else if (!r.ok && r.why !== 'side') toast(L`Голос не принят: сервер ивента не отвечает`, 'warn');
  redraw();
}
