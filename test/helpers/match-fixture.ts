/* Match mode (src/match-mode.ts) over a game folder with nothing in it, a Dota that runs while the
 * fixture says so, and stand-ins for closing it, building and starting it. No test closes a real game
 * or takes a port the app or Dota may hold: the listener asks the system for one. The Tauri build's
 * crates/mm-core/src/owner/owner_match_tests.rs fixture, ported. */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { createMatchMode } from '../../src/match-mode.ts';
import { cfgPath } from '../../src/match-gsi.ts';
import type { MatchDeps, Timings } from '../../src/match-watch.ts';
import type { LibRecord } from '../../src/types.ts';

/** Short waits, so a test is over in moments; each test can stretch one. */
export const FAST: Partial<Timings> = {
  close: 150, revert: 250, build: 250, retry: 40, settle: 5, silent: 60_000, linger: 40, headsUpMax: 400, poll: 5,
};

export type Fixture = ReturnType<typeof fixture>;

export function fixture({ running = false, settings = {}, closes = true, timings = {}, game: withGame = true, build }: {
  running?: boolean; settings?: Record<string, unknown>;
  /** whether Dota closes when asked (Force close always ends it) */
  closes?: boolean;
  timings?: Partial<Timings>;
  game?: boolean;
  build?: () => Promise<{ error?: string }>;
} = {}) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-match-'));
  const game = path.join(root, 'game');
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  const store = new Map<string, unknown>(Object.entries({ ...(withGame ? { dotaGamePath: game } : {}), ...settings }));
  const records: LibRecord[] = [];
  const f = {
    root, game, store, records,
    dota: running,
    events: [] as { channel: string; value: Record<string, unknown> }[],
    closed: [] as boolean[],
    builds: 0, launches: 0, expected: 0, cancelled: 0,
    shown: [] as string[], renamed: [] as string[], hidden: 0,
    /** what the notifier answers: false as with the app in front */
    showing: true,
    log: [] as string[],
    setting: (k: string) => store.get(k) ?? null,
    told: (channel: string) => f.events.filter((e) => e.channel === channel),
    last: (channel = 'match:changed') => f.told(channel).at(-1)?.value,
    cfg: () => { try { return fs.readFileSync(cfgPath(game), 'utf8'); } catch { return null; } },
    pick: (slot: string, enabled = true) => {
      records.push({ id: slot, name: slot, categoryId: 'cosmetic', slot, itemId: '1', enabled, files: [] } as unknown as LibRecord);
    },
    /** Dota opens or closes, as the game watch tells it */
    set: (open: boolean) => { f.dota = open; mode.onRunning(open); },
    done: async () => { await mode.stop(); fs.rmSync(root, { recursive: true, force: true }); },
  };
  const deps: MatchDeps = {
    settings: { get: ((k: string) => store.get(k) ?? null) as never, set: ((k: string, v: unknown) => { store.set(k, v); }) as never },
    library: { list: () => records },
    diag: (m) => { f.log.push(m); },
    send: (channel, value) => { f.events.push({ channel, value: value as Record<string, unknown> }); },
    running: () => f.dota,
    isRunning: async () => f.dota,
    closeDota: async (force) => { f.closed.push(force); if (closes || force) f.dota = false; },
    build: build ?? (async () => { f.builds++; return {}; }),
    cancelBuilds: () => { f.cancelled++; },
    launch: async () => { f.launches++; },
    expectClose: () => { f.expected++; },
    launchFlag: () => true,
    notifier: {
      show: (title, body) => { if (f.showing) f.shown.push(body); return f.showing; },
      rename: (body) => { f.renamed.push(body); },
      hide: () => { f.hidden++; },
    },
    timings: { ...FAST, ...timings },
    ports: () => [0],
  };
  const mode = createMatchMode(deps);
  return Object.assign(f, { mode, deps });
}

/** A post as Dota sends it, to the port the listener got. */
export async function post(port: number, body: unknown): Promise<number> {
  const r = await fetch(`http://127.0.0.1:${port}/`, { method: 'POST', body: JSON.stringify(body), headers: { 'content-type': 'application/json' } });
  return r.status;
}

export const HERO_SELECTION = 'DOTA_GAMERULES_STATE_HERO_SELECTION';
export const STRATEGY = 'DOTA_GAMERULES_STATE_STRATEGY_TIME';
export const IN_PROGRESS = 'DOTA_GAMERULES_STATE_GAME_IN_PROGRESS';

export function report(token: string, hero: string, phase: string, matchId = '8012345678') {
  return {
    provider: { name: 'Dota 2', appid: 570 },
    map: { matchid: matchId, game_state: phase },
    hero: { id: 48, name: `npc_dota_hero_${hero}` },
    auth: { token },
  };
}

export const tick = (ms = 10) => new Promise((r) => setTimeout(r, ms));

/** Wait up to three seconds for `cond`. */
export async function waitFor(what: string, cond: () => boolean | Promise<boolean>): Promise<void> {
  const until = Date.now() + 3000;
  while (!(await cond())) {
    if (Date.now() > until) throw new Error(`gave up waiting for ${what}`);
    await tick();
  }
}

/** The port and token of a running listener. */
export function listening(f: Fixture): { port: number; token: string } {
  return { port: f.store.get('matchPort') as number, token: f.store.get('matchModeToken') as string };
}

/** Dota names `hero` in `phase`, and the report is taken in. */
export async function say(f: Fixture, hero: string, phase: string, matchId?: string) {
  const { port, token } = listening(f);
  await post(port, report(token, hero, phase, matchId));
  await waitFor(`${hero} in ${phase}`, async () => {
    const s = await f.mode.state(false);
    return s.heroId === hero && s.phase === phase;
  });
}
