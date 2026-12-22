/* The shuffle lists as the window last heard them, one copy for everything that draws them: the
 * cards, the category's switch, the rail and the ReShuffle button.
 *
 * The app is asked when something that can change the answer has happened, and at no other time:
 * once when the window starts, when a look goes on or off (core/installed.ts), when a preset is
 * applied or a saved look deleted, and while something shuffles, when what ReShuffle waits for
 * changes (followApp). A change made through here brings the new lists back in its answer. */
import { useSyncExternalStore } from 'react';
import { invalidateView } from '../../core/router.ts';
import { toast } from '../../ui/toast.ts';
import { anyShuffling } from './rules.ts';
import type { ShuffleState } from '../../api/shuffle.ts';

let now: ShuffleState = { groups: {}, refusal: null };
let heard = false;
const listeners = new Set<() => void>();

function take(next: Pick<ShuffleState, 'groups' | 'refusal'>): void {
  heard = true;
  const state = { groups: next.groups, refusal: next.refusal };
  if (JSON.stringify(state) === JSON.stringify(now)) return;
  // the Presets tab says which preset is in use by these lists and switches, and it is kept as drawn
  if (JSON.stringify(state.groups) !== JSON.stringify(now.groups)) invalidateView('presets');
  now = state;
  for (const fn of listeners) fn();
}

function subscribe(fn: () => void): () => void {
  listeners.add(fn);
  return () => { listeners.delete(fn); };
}

/** The lists, for a component that draws them again when they change. */
export function useShuffle(): ShuffleState {
  return useSyncExternalStore(subscribe, () => now);
}

/** One answer out of the lists, for a component that draws again only when that answer changes. */
export function useShuffleOf<T>(read: (state: ShuffleState) => T): T {
  return useSyncExternalStore(subscribe, () => read(now));
}

/** Ask the app again. */
export async function refreshShuffle(): Promise<void> {
  try {
    take(await window.api.shuffle.state());
  } catch { /* asked again at the next change */ }
}

/** A look went on or off. It can have switched a shuffle off, if there is a list at all. */
export function looksMoved(): void {
  if (!heard || Object.keys(now.groups).length) void refreshShuffle();
}

let following = false;

/**
 * The first read, and what is asked again for from then on. Once for the window: the app's events
 * have no unsubscribe. `onRolled` is called when other looks have been put on.
 */
export function followApp(onRolled: () => void): void {
  if (following) return;
  following = true;
  void refreshShuffle();
  // with nothing shuffling there is no ReShuffle button, and nobody to tell that it can be pressed
  const again = () => { if (!heard || anyShuffling(now.groups)) void refreshShuffle(); };
  window.api.shuffle.onChanged((what) => {
    if (what === 'refusal') again();
    else if (what === 'lists') void refreshShuffle();
    else onRolled();
  });
  window.api.game.onRunning(again);
  window.api.match.onChanged(again);
  // the switch is painted again with every look at My mods, and says so each time
  let modsOff: unknown;
  document.addEventListener('mm:master', (e) => {
    const off = (e as CustomEvent).detail;
    if (off === modsOff) return;
    modsOff = off;
    again();
  });
}

type Answer = { error?: string; rolled?: number; cancelled?: true } & Partial<ShuffleState>;

/** One change asked of the app, and the lists as it answers them. Null when it was refused or failed, which is said. */
async function change(call: () => Promise<Answer>): Promise<Answer | null> {
  try {
    const r = await call();
    if (r.groups) take({ groups: r.groups, refusal: r.refusal ?? null });
    if (r.error) { toast(r.error, 'error'); return null; }
    return r;
  } catch (err) {
    toast(String((err as Error)?.message || err), 'error');
    return null;
  }
}

/** A look, or several, into a group's list or out of it. */
export const setFlagged = async (group: string, ids: string | string[], flagged: boolean): Promise<boolean> => !!await change(() => window.api.shuffle.member(group, ids, flagged));

/** A group's shuffle on or off. */
export const setShuffling = async (group: string, on: boolean): Promise<boolean> => !!await change(() => window.api.shuffle.setSwitch(group, on));

/** These looks into the group's list, and its shuffle on. With nothing equipped, one of them goes on as well. */
export async function shuffleAll(group: string, ids: string[]): Promise<void> {
  // one call: the list, the switch and the look go back together if the build is cancelled or fails
  const r = await change(() => window.api.shuffle.setSwitch(group, true, ids));
  if (r?.rolled) toast(L`Надеты другие образы`);
}

/** Other looks on now, on everything that is shuffling or on one group, and a word on how it went. */
export async function reshuffle(group?: string): Promise<void> {
  const r = await change(() => window.api.shuffle.roll(group));
  // a cancelled one is told by the build bar, where it was cancelled
  if (!r || r.cancelled) return;
  if (r.rolled) toast(L`Надеты другие образы`);
  else toast(L`Менять нечего`, 'warn');
}
