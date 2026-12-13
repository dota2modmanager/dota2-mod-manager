/* The hunt for the mod that closes Dota right after Play (src/bisect-service.ts). With no new mods
 * to point at, the answer left is to halve the mods that are on: every run says which half the
 * culprit is in, and the pool shrinks until one mod is left. The machine is pure: it only says what
 * to switch. Kept in settings between runs of the app, so a hunt survives a restart. From main's
 * `crates/mm-core/src/game/game_watch.rs` (`Bisect`). */

/** A hunt in flight, in the shape kept in settings ("bisect"). */
export interface Bisect {
  /** every mod that was on when the hunt started; "restore" gives exactly these back */
  original: string[];
  /** the mods the culprit can still be */
  pool: string[];
  /** the half of the pool left on for the run being tried */
  on: string[];
  step: number;
  /** the culprit, once a run left one mod: it is off and every other mod is back on */
  found: string | null;
}

/** What one step switches: these ids off, these on (library records). */
export interface BisectStep { on: string[]; off: string[] }

/** The first half of a list, rounded up, so the pool shrinks on every answer, a crash that keeps the tried half included. */
const half = (pool: string[]) => pool.slice(0, Math.ceil(pool.length / 2));

/** A hunt over these enabled mods (library order), or null when there are not two to split. */
export function startBisect(enabled: string[]): { state: Bisect; step: BisectStep } | null {
  if (enabled.length < 2) return null;
  const on = half(enabled);
  // everything was on already, so the first step only switches the other half off
  return { state: { original: [...enabled], pool: [...enabled], on, step: 1, found: null }, step: { on: [], off: enabled.filter((id) => !on.includes(id)) } };
}

/** The hunt over: the mods it started with back on, nothing off. */
export const restoreStep = (b: Bisect): BisectStep => ({ on: [...b.original], off: [] });

/** The run this state set up came back: `crashed` is whether Dota closed early again. The answer is
 *  the next state (null: the hunt gave up) and what to switch for it. */
export function bisectOutcome(b: Bisect, crashed: boolean): { state: Bisect | null; step: BisectStep } {
  // the hunt is over and the mods stand as its last step left them: nothing to switch
  if (b.found !== null) return { state: b, step: { on: [], off: [] } };
  const pool = crashed ? [...b.on] : b.pool.filter((id) => !b.on.includes(id));
  if (pool.length === 1) {
    // one mod left to blame: it goes off and everything else comes back on
    const found = pool[0];
    return { state: { ...b, pool, found }, step: { on: b.original.filter((id) => id !== found), off: [found] } };
  }
  // nothing left to blame, mods were switched behind the hunt's back: give up and hand back what it started with
  if (!pool.length) return { state: null, step: restoreStep(b) };
  const on = half(pool);
  return { state: { ...b, pool, on, step: b.step + 1 }, step: { on, off: b.original.filter((id) => !on.includes(id)) } };
}

const ids = (v: unknown): string[] | null => (Array.isArray(v) ? v.map(String) : null);

/** The shape kept in settings back. Anything else (a hand-edited settings file, an older app) reads
 *  as no hunt at all: a state that could never end would switch the user's mods around forever. */
export function bisectFromJson(v: unknown): Bisect | null {
  if (!v || typeof v !== 'object') return null;
  const o = v as Record<string, unknown>;
  const original = ids(o.original), pool = ids(o.pool), on = ids(o.on);
  const step = Number(o.step);
  if (!original || !pool || !on || !(step >= 1)) return null;
  const found = o.found === undefined || o.found === null ? null : String(o.found);
  if (found === null && pool.length < 2) return null;
  if (found !== null && pool.length !== 1) return null;
  return { original, pool, on, step: Math.floor(step), found };
}
