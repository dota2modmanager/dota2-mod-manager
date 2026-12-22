/* What match mode keeps between Dota's posts, what it is handed, and the rules that need none of it
 * (src/match-mode.ts runs them). The Tauri build's owner_match.rs MatchWatch, with the pure halves
 * of owner_match_plan.rs and owner_match_notify.rs. */
import type { Listener, Report } from './match-gsi.ts';
import type { Settings } from './settings.ts';
import type { Library } from './library.ts';

/** Where Restart & play is; force: Dota did not close when asked; planning: a chosen hero is built. */
export type Step = 'closing' | 'force' | 'building' | 'starting' | 'planning';

/** How long each wait is (ms). The defaults are the app's; a test hands its own. */
export interface Timings {
  /** Dota's time to close when asked, before the pill offers to end it */
  close: number;
  /** Dota's time to show up after the app started it, before the hero's looks are let go */
  revert: number;
  /** the restart's build's time, before the restart is given up */
  build: number;
  /** the least time between two tries to set detection up again while the dialog is open */
  retry: number;
  /** after Dota is gone, before it is started again: Steam can still count it running */
  settle: number;
  /** a Dota that has run this long without a report is called silent */
  silent: number;
  /** how long the heads-up stays after the player spawns, and the longest it stays */
  linger: number;
  headsUpMax: number;
  /** how often a close is looked for */
  poll: number;
}

/** How long each wait lasts; a test makes them short. */
export const TIMINGS: Timings = {
  close: 5000, revert: 60_000, build: 5 * 60 * 1000, retry: 15_000, settle: 1500,
  // Dota reached its menu 64 and 94 seconds after Play on the machine this was built on
  silent: 180_000, linger: 20_000, headsUpMax: 3 * 60 * 1000, poll: 250,
};

/** What a heads-up notification can do (the window's side, src/main.ts). */
export interface Notifier {
  /** shown: false when the app is in front of the player, and it is not shown */
  show(title: string, body: string, button: string): boolean;
  rename(body: string): void;
  hide(): void;
}

/** What match mode is handed. */
export interface MatchDeps {
  settings: Pick<Settings, 'get' | 'set'>;
  library: Pick<Library, 'list'>;
  diag: (msg: string) => void;
  /** to the window */
  send: (channel: string, value: unknown) => void;
  /** whether Dota runs, as the game watch last saw it */
  running: () => boolean;
  /** whether Dota runs, asked of the system now */
  isRunning: () => Promise<boolean>;
  /** ask Dota to close, or end it */
  closeDota: (force: boolean) => Promise<void>;
  /** the item table and the picks built again (schemaService.refreshInBackground) */
  build: () => Promise<{ error?: string }>;
  cancelBuilds: () => void;
  /** Play, as the button does */
  launch: () => Promise<unknown>;
  /** the crash watch told that the next close is the app's own */
  expectClose: () => void;
  /** whether Steam starts Dota with -gamestateintegration, or null when Steam could not be read */
  launchFlag: () => boolean | null;
  notifier: Notifier;
  /** told of Dota opening and closing; `closed` answers whether a look changed and wants a build (src/shuffle.ts) */
  shuffle?: { opened(): void; closed(normal: boolean, midMatch: boolean): boolean };
  now?: () => number;
  timings?: Partial<Timings>;
  /** the ports to try, the one used last first (match-gsi.ts ports); a test asks for [0] */
  ports?: (last: number | null) => number[];
}

/** The heads-up's memory between reports. */
export interface HeadsUp {
  /** the match it was shown for (its id, empty when Dota sends none), until Dota closes */
  told: string | null;
  /** the number of the one on screen, so a late timer cannot take down a newer one */
  up: number | null;
  hero: string;
  /** the player spawned: its last seconds are running */
  ending: boolean;
  count: number;
}

/** What is kept between Dota's posts. */
export interface Watch {
  listener: Listener | null;
  /** a listener is being opened: a second switch meanwhile must not open another */
  opening: boolean;
  /** why detection is not set up: the listener could not open, or the file could not be written */
  error: string | null;
  /** the file changed while Dota was open: Dota reads it at its next start */
  restart: boolean;
  /** the last report, while Dota is open */
  last: Report | null;
  /** the last report was of a match still being played; kept over a close, since a crash ends no match */
  inMatch: boolean;
  step: Step | null;
  /** a build that waits for Dota to close: the pak is open in the game until then */
  owed: boolean;
  /** Restart & play asked Dota to close and the game watch has not told of it yet */
  ownClose: boolean;
  dotaSince: number | null;
  closeUntil: number | null;
  /** when the hero's looks are let go if Dota has not started; a timer acts only while revertGen is its own */
  revertAt: number | null;
  revertGen: number;
  flag: boolean | null;
  retryAt: number | null;
  headsUp: HeadsUp;
}

/** Nothing heard, nothing under way. */
export const newWatch = (): Watch => ({
  listener: null, opening: false, error: null, restart: false, last: null, inMatch: false, step: null, owed: false, ownClose: false,
  dotaSince: null, closeUntil: null, revertAt: null, revertGen: 0, flag: null, retryAt: null,
  headsUp: { told: null, up: null, hero: '', ending: false, count: 0 },
});

/** The hero as the build names it (luna, not npc_dota_hero_luna), or null for what is no hero's id. */
export function cleanHero(hero: string): string | null {
  const h = hero.trim().replace(/^npc_dota_hero_/, '');
  return h && h.length <= 48 && /^[a-z0-9_]+$/.test(h) ? h : null;
}

/** The heroes whose plan ended when Dota closed (a single one is kept as a string). */
export function endedHeroes(settings: Pick<Settings, 'get'>): string[] {
  const v = settings.get('matchPlanEnded');
  if (typeof v === 'string') return v ? [v] : [];
  return Array.isArray(v) ? v.filter((s): s is string => typeof s === 'string' && !!s) : [];
}

/** The heroes a Restart & play is for. Force close is the same restart again, so what it was for
 *  stays; planned heroes stay while Dota reports none. Once Dota names a hero, Restart & play narrows
 *  to that single matchHero, replacing any plan. The settings are set to match. */
export function restartHeroes(settings: Pick<Settings, 'get' | 'set'>, reported: string | null, kept: string[], forced: boolean): string[] {
  const planned = settings.get('matchPlanned') === true;
  let heroes: string[] = [];
  let keepPlan = false;
  if (reported) heroes = [reported];
  else if (planned && kept.length) { heroes = [...kept]; keepPlan = true; } else if (forced) heroes = [...kept];
  settings.set('matchHero', keepPlan ? null : heroes[0] ?? null);
  settings.set('matchPlanHeroes', keepPlan ? heroes : []);
  settings.set('matchPlanned', keepPlan);
  if (heroes.length) settings.set('matchPlanEnded', null);
  return heroes;
}

/** Whether a report is of a match the player is still in: one Dota gave a real id, and not over yet. The
 *  menu has no phase, and a game of the player's own such as Hero Demo has no id, or a zero one. */
export function inMatch(r: Report): boolean {
  return !!r.phase && !r.phase.endsWith('POST_GAME') && !!r.matchId && r.matchId !== '0';
}

/** The phases a hero is picked and changed in. */
export const DRAFT = ['DOTA_GAMERULES_STATE_HERO_SELECTION', 'DOTA_GAMERULES_STATE_STRATEGY_TIME'];

/** The status bar's rule for offering Restart & play for this hero (renderer/shell/match-pill.ts). */
export function offered(hero: string, applied: readonly string[], pending: boolean, others: number): boolean {
  // the game has this hero's looks (alone or as part of a plan)
  const hasIt = applied.includes(hero) && !pending;
  // no other hero's looks to pause, and none of a hero's still in the game: it is right as it is
  const nothingToChange = others === 0 && applied.length === 0 && !pending;
  return !hasIt && !nothingToChange;
}

/** What decides whether the heads-up is shown. */
export interface Facts {
  on: boolean; notify: boolean; running: boolean; step: Step | null; phase: string | null; hero: string | null;
  applied: readonly string[]; pending: boolean; others: number; told: boolean;
}

/** Whether the heads-up is shown now: the pill's rule, with the draft, the switch and once a match on top. */
export function wanted(f: Facts): boolean {
  if (!f.hero) return false;
  const inDraft = !!f.phase && DRAFT.includes(f.phase);
  return f.on && f.notify && f.running && !f.step && inDraft && !f.told && offered(f.hero, f.applied, f.pending, f.others);
}
