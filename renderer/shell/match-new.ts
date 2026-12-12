/* Whether "Plan to play as" is still new to the player: a "New" tag beside its title in the match mode
 * dialog (shell/MatchDialog.tsx), and a dot on the status bar's pill (shell/MatchPill.tsx) that brings
 * the player to the dialog.
 *
 * It arrived after match mode did, and a setting that is added to a dialog nobody has a reason to open
 * is never found by reading a changelog. It is new until the player has opened the dialog once, which
 * is where it is. Kept per machine, in the window's own storage, as the Workshop's tags are
 * (views/studio-seen.ts): a lost key only means the tag comes back once. */
const KEY = 'matchPlanSeen';
const EVENT = 'mm:plan-seen';

const storage = (): Storage | null => { try { return localStorage; } catch { return null; } };

/** True until the player has opened the dialog that holds "Plan to play as". */
export const planIsNew = (): boolean => storage()?.getItem(KEY) !== '1';

/** The player has seen it: the tag and the dot are let go, wherever they are drawn. */
export function markPlanSeen(): void {
  if (!planIsNew()) return;
  try { storage()?.setItem(KEY, '1'); } catch { /* the tag comes back, nothing else */ }
  if (typeof document !== 'undefined') document.dispatchEvent(new CustomEvent(EVENT));
}

/** Calls back when the player has seen it; the returned function stops listening. */
export function onPlanSeen(callback: () => void): () => void {
  if (typeof document === 'undefined') return () => {};
  document.addEventListener(EVENT, callback);
  return () => document.removeEventListener(EVENT, callback);
}
