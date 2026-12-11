/* Match mode's state for the whole window (crates/mm-core/src/owner/owner_match.rs): the status
 * bar's pill draws it, and the Hero builder's grid and a hero's window mark the looks it holds back
 * (catalog/screen/BuilderHub.tsx, catalog/builder/HeroModal.tsx). Asked for once and kept as Rust
 * tells it. */
import type { MatchState } from '../api/app.ts';

let current: MatchState | null = null;
const listeners = new Set<(s: MatchState) => void>();
let watching = false;

function set(s: MatchState): void {
  current = s;
  // the hero is chosen with Dota closed and match mode on; a state that says otherwise ends the choosing
  if (choosing && (!s.on || s.dotaRunning || s.step)) setChoosing(false);
  for (const cb of listeners) cb(s);
}

/** The player is picking the hero they will play, in the Hero builder's grid (dialog: "Plan to play
 * as"). The grid asks; their own filters on it are not touched (screen/choose.ts). */
let choosing = false;
const choosers = new Set<(on: boolean) => void>();

export const choosingNow = (): boolean => choosing;

export function onChoosing(cb: (on: boolean) => void): void {
  choosers.add(cb);
}

export function setChoosing(on: boolean): void {
  if (choosing === on) return;
  choosing = on;
  for (const cb of choosers) cb(on);
}

/** The state asked for again, with Steam's launch options read anew: when the window comes back in
 * front (the player may have edited them in Steam). */
export function refreshMatch(check = true): void {
  void window.api.match.state(check).then(set).catch(() => {});
}

/** The last state Rust told, or null before the first. */
export const matchNow = (): MatchState | null => current;

export function onMatch(cb: (s: MatchState) => void): void {
  listeners.add(cb);
}

/** Started once, after the window knows its language (shell/MatchPill.tsx). */
export function watchMatch(): void {
  if (watching) return;
  watching = true;
  refreshMatch(true);
  window.api.match.onChanged(set);
  const back = () => { if (current?.on) refreshMatch(true); };
  window.addEventListener('focus', back);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) back(); });
  // leaving the Hero builder's tab ends the choosing (core/router.ts says which tab is shown; a
  // category picked from the rail ends it in views/catalog.ts)
  document.addEventListener('mm:view', (e) => { if ((e as CustomEvent<string>).detail !== 'items') setChoosing(false); });
}

const short = (hero: string): string => hero.replace(/^npc_dota_hero_/, '');

/** A hero's id as a builder slot names it: npc_dota_hero_luna and luna are the same hero. */
export const heroKey = short;

/** Short hero ids the game is currently built for (up to 5 for a plan, 1 for Restart & play). */
export function appliedIds(s: MatchState | null): string[] {
  if (!s) return [];
  if (s.appliedHeroes?.length) return s.appliedHeroes.map(short);
  return s.applied ? [short(s.applied)] : [];
}

/** What the pause marks of the Hero builder and of a hero's window depend on: whether match mode is
 * on, and for which heroes the game is built. A screen draws again when this changes, and not for the
 * phase of a match or a report that says the same. */
export const matchKey = (s: MatchState): string => `${s.on}:${appliedIds(s).join(',')}`;

/** The heroes a builder slot dresses: item:luna:head is luna's, item:axe+lina:weapon both's, and
 * item::courier or hud nobody's (crates/mm-core/src/schema/match_hold.rs slot_heroes). */
export function slotHeroes(slot: string): string[] {
  const m = /^item:([^:]*):/.exec(slot);
  return m ? m[1].split('+').map(short).filter(Boolean) : [];
}

/** Whether the game keeps this slot's pick out: it is built for one or more heroes, and the slot
 * dresses none of them (match_hold.rs held). Outside a match every look is on. The pick stays on in
 * the app all the same. Switched off under a running Dota, the game still has its build until it
 * closes, so the heroes are still applied then and the pauses stay with them. */
export function heldSlot(slot: string, s: MatchState | null): boolean {
  const kept = appliedIds(s);
  if (!kept.length) return false;
  const heroes = slotHeroes(slot);
  return heroes.length > 0 && !heroes.some((h) => kept.includes(h));
}
