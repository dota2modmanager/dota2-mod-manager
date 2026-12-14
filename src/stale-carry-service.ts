/* The catalog's patch marks (src/patch-impact.ts) for the mod window, and the old interface files
 * they point at cut out of the mods that are on (src/stale-interface.ts): at start, once the
 * comparison is fetched, and after each install from the copy kept. Not while Dota or Steam holds
 * the game: the next start looks again. What it did reaches the window as a patch's repair does. */
import { errorText } from './error-text.ts';
import { fetchText } from './net.ts';
import { impactStore, patchMarks, PI_URL, type Impact, type PatchMark } from './patch-impact.ts';
import { clientVersion } from './patch-watch.ts';
import { carryStale } from './stale-interface.ts';
import { readAppState, steamWork } from './steam-appstate.ts';
import type { Catalog } from './catalog.ts';
import type { PatchRepair } from './game-repair.ts';
import type { Installer } from './installer.ts';
import type { Library } from './library.ts';
import type { Settings } from './settings.ts';

/** The answer `catalog:patchImpact` gives. */
export interface MarksAnswer { marks: Record<string, PatchMark>; last?: number | null; error?: string | null }

/**
 * @param deps.isRunning  whether Dota is open
 * @param deps.fetch      the comparison's text, from the network
 */
export function createStaleCarry({ userData, catalog, installer, library, settings, diag, isRunning, fetch = (url) => fetchText(url), steamBusy, now = Date.now }: {
  userData: string;
  catalog: Pick<Catalog, 'load'>;
  installer: Installer;
  library: Library;
  settings: Pick<Settings, 'get'>;
  diag: (msg: string) => void;
  isRunning: () => Promise<boolean>;
  fetch?: (url: string) => Promise<string>;
  steamBusy?: (game: string) => unknown;
  now?: () => number;
}) {
  const store = impactStore(userData);
  const busy = steamBusy ?? ((game: string) => steamWork(readAppState(game)));
  let fetched = false;

  /** The marks, from the file as published now (`fresh`, once a session) or the copy kept last time. */
  async function marks(fresh: boolean): Promise<MarksAnswer> {
    try {
      let impact: Impact | null = null;
      let error: string | null = null;
      if (fresh && !fetched) {
        try { impact = store.store(await fetch(PI_URL)); fetched = true; } catch (err) { error = errorText(err); }
      }
      impact ??= store.load();
      if (!impact) return { marks: {}, error };
      const c = await catalog.load();
      const data = (c.mods as { modsData?: unknown } | undefined)?.modsData ?? c.mods;
      return { marks: patchMarks(data, impact), last: impact.last?.build ?? null, error };
    } catch (err) {
      return { marks: {}, error: errorText(err) };
    }
  }

  /** The old interface files out of the marked mods; the repair's note for the window when anything changed. */
  async function carry(answer: MarksAnswer): Promise<PatchRepair | null> {
    if (!Object.keys(answer.marks).length || await isRunning()) return null;
    const game = settings.get('dotaGamePath');
    if (!game || busy(game)) return null;
    const done = carryStale({ installer, library, game, marks: answer.marks, diag });
    const mods = [...done.carried, ...done.off];
    if (!mods.length) return null;
    return { state: 'done', healed: [], error: null, at: now(), touched: { build: clientVersion(game), mods, off: done.off, carried: done.carried } };
  }

  return {
    marks,
    /** At start: the comparison fetched, and the mods put on after a patch that changed their files cut. */
    atStart: async () => carry(await marks(true)),
    /** After an install: from the copy kept. */
    afterInstall: async () => carry(await marks(false)),
  };
}

/** The service, as the app hands it around. */
export type StaleCarry = ReturnType<typeof createStaleCarry>;
