/* What the user has done with mods in this app, for the profile page: which mods were installed,
 * switched on and were on when Dota was started from Play, how often a preset was applied, and the
 * hours played with mods on (main's app/usage_stats.rs).
 *
 * It stays on this machine. Nothing here is sent anywhere unless the person shows the hours on a
 * public profile (profile:syncStats), and the account is not part of it: the numbers are the
 * computer's, whoever signs in. One small file, `usage-stats.json` in userData, written whole.
 */
import fs from 'node:fs';
import path from 'node:path';
import { writeFileAtomic } from './atomic-file.ts';

const FILE = 'usage-stats.json';
const VERSION = 1;
/** The most mods the file keeps; the least recently touched go first. */
export const MAX_MODS = 2000;
const MAX_TEXT = 200;

/** The longest piece of play one write adds: a longer gap was a machine asleep. */
const PLAY_CHUNK_MAX_MS = 10 * 60_000;
const PLAY_GAP_MAX_MS = 5 * 60_000;
const PLAY_FLUSH_MS = 60_000;

/** Time with Dota open and a mod on, kept in memory and handed over a minute at a time. */
export class PlayClock {
  private at: number | null = null;
  private unsaved = 0;

  /** Whether the clock is counting (Dota was open at the last look). */
  running(): boolean { return this.at !== null; }

  /**
   * One look at the game: whether it is open, and whether a mod is on.
   * @returns the play to write now, when a minute has gathered or Dota has closed
   */
  tick(open: boolean, withMods: boolean, now: number): number | null {
    if (this.at !== null) {
      const gap = now - this.at;
      if (withMods && gap > 0 && gap <= PLAY_GAP_MAX_MS) this.unsaved += gap;
    }
    this.at = open ? now : null;
    const due = this.unsaved >= PLAY_FLUSH_MS || (!open && this.unsaved > 0);
    if (!due) return null;
    const ms = this.unsaved;
    this.unsaved = 0;
    return ms;
  }
}

/** What is counted. */
export type UsageEvent =
  | { kind: 'installed'; category: string; name: string }
  | { kind: 'enabled'; category: string; name: string }
  | { kind: 'launched'; on: [string, string][] }
  | { kind: 'presetApplied' }
  | { kind: 'played'; ms: number };

type Rec = Record<string, unknown>;

/** A mod's key in the file, or null for a look from the game or a record without a name. */
export function usageKey(category: string, name: string): string | null {
  const c = category.trim();
  const n = name.trim();
  return c && n && Buffer.byteLength(c) <= MAX_TEXT && Buffer.byteLength(n) <= MAX_TEXT && c !== 'cosmetic' ? `${c}/${n}` : null;
}

function read(file: string): Rec {
  try {
    const v = JSON.parse(fs.readFileSync(file, 'utf8'));
    return v && typeof v === 'object' && !Array.isArray(v) && v.version === VERSION ? v : {};
  } catch { return {}; }
}

const num = (m: Rec, k: string): number => {
  const n = m[k];
  return typeof n === 'number' && Number.isFinite(n) && n >= 0 ? n : 0;
};
const bump = (m: Rec, k: string) => { m[k] = num(m, k) + 1; };

function entry(mods: Record<string, Rec>, category: string, name: string, now: number): Rec | null {
  const k = usageKey(category, name);
  if (!k) return null;
  let e = mods[k];
  if (!e || typeof e !== 'object' || Array.isArray(e)) e = mods[k] = { categoryId: category.trim(), name: name.trim(), firstAt: now };
  e.lastAt = now;
  return e;
}

/** The list cut to MAX_MODS, the least recently touched dropped. */
export function trimMods(mods: Record<string, Rec>): void {
  const keys = Object.keys(mods);
  if (keys.length <= MAX_MODS) return;
  const byAge = keys.map((k) => [k, num(mods[k] ?? {}, 'lastAt')] as const).sort((a, b) => a[1] - b[1]);
  for (const [k] of byAge.slice(0, keys.length - MAX_MODS)) delete mods[k];
}

/** Count one event in userData's file. Throws when it cannot be written. */
export function recordUsage(userData: string, now: number, event: UsageEvent): void {
  const file = path.join(userData, FILE);
  const all = read(file);
  all.version = VERSION;
  if (num(all, 'since') === 0) all.since = now;
  const mods: Record<string, Rec> = all.mods && typeof all.mods === 'object' && !Array.isArray(all.mods) ? all.mods as Record<string, Rec> : {};
  delete all.mods;
  switch (event.kind) {
    case 'installed': {
      const e = entry(mods, event.category, event.name, now);
      if (e) bump(e, 'installs');
      bump(all, 'installs');
      break;
    }
    case 'enabled': {
      const e = entry(mods, event.category, event.name, now);
      if (e) bump(e, 'enables');
      break;
    }
    case 'launched':
      for (const [c, n] of event.on) {
        const e = entry(mods, c, n, now);
        if (e) bump(e, 'launches');
      }
      bump(all, 'launches');
      all.lastLaunchAt = now;
      break;
    case 'presetApplied': bump(all, 'presetsApplied'); break;
    case 'played':
      all.playedMs = num(all, 'playedMs') + Math.min(Math.max(event.ms, 0), PLAY_CHUNK_MAX_MS);
      break;
  }
  trimMods(mods);
  all.mods = mods;
  writeFileAtomic(file, JSON.stringify(all));
}

/** The mods that are on in the library, as (category, name), the game's own looks left out. */
export function enabledMods(installed: readonly unknown[]): [string, string][] {
  const out: [string, string][] = [];
  for (const r of installed as Rec[]) {
    if (!r || r.enabled === false || typeof r.categoryId !== 'string' || typeof r.name !== 'string') continue;
    if (usageKey(r.categoryId, r.name)) out.push([r.categoryId, r.name]);
  }
  return out;
}

const score = (e: Rec) => num(e, 'launches') * 3 + num(e, 'enables') * 2 + num(e, 'installs');

/** What the profile page draws: the totals, the hours, and the mods by how much they were used. */
export function usageSnapshot(userData: string) {
  const all = read(path.join(userData, FILE));
  const kept = all.mods && typeof all.mods === 'object' && !Array.isArray(all.mods) ? Object.values(all.mods as Record<string, unknown>) : [];
  const mods = kept.filter((e): e is Rec => !!e && typeof e === 'object' && !Array.isArray(e)).map((e) => ({
    categoryId: e.categoryId ?? null, name: e.name ?? null,
    installs: num(e, 'installs'), enables: num(e, 'enables'), launches: num(e, 'launches'),
    firstAt: num(e, 'firstAt'), lastAt: num(e, 'lastAt'), score: score(e),
  }));
  mods.sort((a, b) => b.score - a.score || b.lastAt - a.lastAt);
  const at = (k: string) => (typeof all[k] === 'number' ? all[k] as number : null);
  return {
    since: at('since'),
    installs: num(all, 'installs'),
    launches: num(all, 'launches'),
    lastLaunchAt: at('lastLaunchAt'),
    presetsApplied: num(all, 'presetsApplied'),
    playedHours: num(all, 'playedMs') / 3_600_000,
    mods,
  };
}

/**
 * The counter the channels hand their events to, after the action counted has worked. A count
 * that cannot be written is said in the log and the action's answer stays as it was.
 * @param userData where `usage-stats.json` is kept
 */
export function createUsage({ userData, log = () => {}, now = Date.now }: { userData: string; log?: (line: string) => void; now?: () => number }) {
  const count = (event: UsageEvent): void => {
    try { recordUsage(userData, now(), event); } catch (err) { log(`usage stats: ${(err as Error).message}`); }
  };
  return {
    count,
    /** Dota started from Play: every mod that is on now. */
    launched: (installed: readonly unknown[]) => count({ kind: 'launched', on: enabledMods(installed) }),
    /** What profile:stats answers. */
    snapshot: () => usageSnapshot(userData),
  };
}
