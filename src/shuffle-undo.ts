/* What goes back when the build of a look does not happen.
 *
 * A look goes on in two steps: the library is changed, and a build writes the game. A build that is
 * cancelled, or that fails under a shuffle, means the change did not happen, so what it did to the
 * lists and switches goes back too (src/shuffle-state.ts). Left alone, a cancelled ReShuffle put the
 * old look back under a shuffle that remembered the new one, which reads as a look picked by hand
 * and switches it off.
 *
 * The two ways back are not the same. Cancel puts the looks back itself, everything since the game
 * was last written (src/build-undo.ts), so only the lists and switches are put back here. Nothing
 * puts anything back for a build that fails: a look picked by hand is kept for the next build, and
 * a shuffle's own looks are put back here.
 */
import { currentGroups, groupOfSlot, readGroups, wornBy, writeGroups, type ShuffleGroups } from './shuffle-state.ts';
import type { Settings } from './settings.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

/** A group's list and switch as they were before Shuffle all, or null for no list at all. */
export type ListBefore = { ids: string[]; on: boolean } | null;

/** One group a roll changed, and how it was before. */
interface Change {
  group: string;
  /** the group's rows in My mods */
  rows: LibRecord[];
  /** what the roll put on */
  put: string;
  /** Shuffle all's. A roll by itself changes neither the list nor the switch. */
  list?: ListBefore;
}

/** What it is handed. */
export interface UndoDeps {
  settings: Pick<Settings, 'get' | 'set'>;
  library: Pick<Library, 'list' | 'find' | 'update' | 'removeRecord' | 'save'>;
  /** whether a build is running or asked for */
  busy: () => boolean;
  /** other looks may be on, and the lists may not be what the window last heard */
  tell: () => void;
  log: (msg: string) => void;
}

function rowsOf(library: UndoDeps['library'], group: string): LibRecord[] {
  return library.list().filter((r) => r.categoryId === 'cosmetic' && !!r.slot && groupOfSlot(r.slot) === group);
}

function putRows(library: UndoDeps['library'], group: string, rows: LibRecord[]): void {
  const had = new Set(rows.map((r) => r.id));
  for (const r of rowsOf(library, group)) if (!had.has(r.id)) library.removeRecord(r.id);
  for (const old of rows) {
    const rec = library.find(old.id);
    if (!rec) { library.list().push(structuredClone(old)); continue; }
    for (const key of Object.keys(rec)) if (!(key in old)) delete (rec as unknown as Record<string, unknown>)[key];
    Object.assign(rec, structuredClone(old));
  }
  library.save();
}

/** Keeps what to go back to while a build is on its way. */
export function createShuffleUndo({ settings, library, busy, tell, log }: UndoDeps) {
  // the lists and switches from before what the build under way is writing; null with no build
  let before: ShuffleGroups | null = null;
  // the lists the player has changed since that build started: a cancel leaves those as they are
  const theirs = new Set<string>();
  // what the rolls waiting on a build changed, in case it fails
  let rolls: Change[] = [];

  /** To be called each time `busy` changes. */
  function buildChanged(): void {
    // a look picked by hand is in the library by now and nobody has asked about its shuffle yet,
    // so the switches as kept are still the ones from before it
    if (busy()) { before ??= readGroups(settings); return; }
    before = null;
    theirs.clear();
  }

  /** Before a shuffle changes anything a build is going to write. */
  function mark(): void {
    before ??= currentGroups(settings, library);
  }

  /** After `mark`, when it turned out there is nothing to build. */
  function unmark(): void {
    if (!busy()) before = null;
  }

  /** The player changed a group's list or its switch. */
  function edited(group: string): void {
    if (before && busy()) theirs.add(group);
  }

  /**
   * Run a roll, keeping what it changes until its build has answered.
   * @param run  the roll, answering how many groups it changed
   * @param all  Shuffle all's group, with its list and switch from before it
   */
  function roll(run: () => number, all?: { group: string; list: ListBefore }): number {
    mark();
    const groups = readGroups(settings);
    const was = Object.keys(groups).filter((id) => groups[id].on)
      .map((group) => ({ group, worn: wornBy(library, group), rows: structuredClone(rowsOf(library, group)) }));
    let rolled = 0;
    try { rolled = run(); } finally { if (!rolled) unmark(); }
    for (const { group, worn, rows } of was) {
      const put = wornBy(library, group);
      if (put !== worn) rolls.push({ group, rows, put, ...(all?.group === group ? { list: all.list } : {}) });
    }
    return rolled;
  }

  /** A build's answer, passed on. One that failed takes the rolls waiting on it back with it. */
  async function carry<T extends { error?: string | null }>(build: Promise<T>): Promise<T> {
    const answer = await build;
    const waiting = rolls;
    rolls = [];
    if (!answer.error || !waiting.length) return answer;
    for (const change of waiting.reverse()) {
      // something else was equipped there since, which is not the shuffle's to take off
      if (wornBy(library, change.group) !== change.put) continue;
      putRows(library, change.group, change.rows);
      const groups = readGroups(settings);
      if (change.list === null) delete groups[change.group];
      else if (change.list) groups[change.group] = { ids: [...change.list.ids], on: change.list.on };
      const g = groups[change.group];
      if (g?.on) g.last = wornBy(library, change.group);
      writeGroups(settings, groups);
      log(`shuffle: the build failed, ${change.group} is as it was`);
    }
    tell();
    return answer;
  }

  /**
   * Run Cancel (src/build-undo.ts), which stops the build and puts the looks back, and put the lists
   * and switches back with them.
   */
  function cancelling<T extends { ok: boolean }>(cancel: () => T): T {
    // taken first: stopping the build is the first thing a cancel does, and that lets go of both
    const back = before;
    const kept = new Set(theirs);
    const out = cancel();
    if (!out.ok || !back) return out;
    rolls = [];
    const now = readGroups(settings);
    for (const id of kept) {
      if (now[id]) back[id] = { ...now[id] }; // a copy: `now` stays as kept, to be compared with below
      else delete back[id];
    }
    // whichever look came back is the one a shuffle that is on now remembers
    for (const [id, g] of Object.entries(back)) if (g.on) g.last = wornBy(library, id);
    // most cancels have nothing to do with a shuffle, and write nothing and tell nobody
    if (JSON.stringify(back) === JSON.stringify(now)) return out;
    writeGroups(settings, back);
    tell();
    return out;
  }

  return { buildChanged, mark, unmark, edited, roll, carry, cancelling };
}
