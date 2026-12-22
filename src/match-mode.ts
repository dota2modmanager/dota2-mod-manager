/* Match mode: the item builder's looks narrowed to the player's own hero in a match, so every other
 * player keeps the cosmetics they chose (src/match-hold.ts). The switch and what Dota reports are in
 * the status bar (renderer/shell/MatchPill.tsx).
 *
 * Switched on, nothing changes: every look stays on. Dota reports the player's match to a listener
 * here (src/match-gsi.ts), so the status bar can name the hero picked in the draft. Dota reads its
 * paks only when it starts, so the narrowing needs a restart: Restart & play closes Dota, builds only
 * that hero's looks and starts Dota again, and the player reconnects. It runs only when the player
 * presses it. When Dota closes any other way, every look comes back.
 *
 * Dota holds its paks open while it runs, so a rebuild never happens then: the change is kept and the
 * build waits for Dota to close (onRunning), or for the next Play or start of the app (schemaPending).
 *
 * The Tauri build's crates/mm-core/src/owner/owner_match.rs, ported; the listener, Restart & play, the
 * plan and the heads-up are in src/match-listen.ts, -restart.ts, -plan.ts and -notify.ts.
 */
import { heroDisplayName } from './hero-names.ts';
import * as gsi from './match-gsi.ts';
import { heldCount, isOn, looksOf, storedTargets } from './match-hold.ts';
import { createPlanner } from './match-plan.ts';
import { createHeadsUp } from './match-notify.ts';
import { createListener } from './match-listen.ts';
import { createRestarter } from './match-restart.ts';
import { TIMINGS, endedHeroes, inMatch, newWatch, type MatchDeps, type Step, type Timings, type Watch } from './match-watch.ts';

/** What the pill and the dialog draw from (renderer/api/app.ts MatchState). */
export type MatchState = Record<string, unknown>;
type Answer = Record<string, unknown>;

/** What match-plan.ts, match-notify.ts and match-restart.ts share of the service. */
export interface MatchCore {
  deps: MatchDeps; w: Watch; ms: Timings; now: () => number;
  snapshot(): MatchState; tell(): MatchState; setStep(step: Step | null): void; answer(r: MatchState | string): Answer;
  rebuild(): void; disarmRevert(): boolean; buildForRestart(heroes: string[], step: Step): Promise<boolean>;
  serial<T>(fn: () => T | Promise<T>): Promise<T>; wait(ms: number): Promise<void>;
  setApplied(hero: string | null): void;
}

/** Match mode over the app's services: the channels' answers, and what the game watch and Play tell it. */
export function createMatchMode(deps: MatchDeps) {
  const { settings, library, diag, send, running } = deps;
  const now = deps.now ?? Date.now;
  const ms: Timings = { ...TIMINGS, ...deps.timings };
  const w = newWatch();
  const wait = (n: number) => new Promise<void>((r) => setTimeout(r, n));
  // the switch, Restart & play and a plan decide what match mode does next: one at a time
  let chain: Promise<unknown> = Promise.resolve();
  const serial = <T>(fn: () => T | Promise<T>): Promise<T> => {
    const run = chain.then(fn, fn);
    chain = run.then(() => {}, () => {});
    return run;
  };

  const on = () => isOn(settings);
  const appliedHeroes = () => storedTargets(settings);
  const applied = () => appliedHeroes()[0] ?? null;
  const setApplied = (hero: string | null) => {
    settings.set('matchHero', hero);
    settings.set('matchPlanHeroes', []);
    if (!hero) { settings.set('matchBuilding', false); settings.set('matchPlanned', false); }
  };
  const name = (h: string | null) => (h ? heroDisplayName(h) : null);

  /** A post at all means Dota read the file: a restart is no longer owed. True when it says something new. */
  const take = (r: gsi.Report) => {
    w.restart = false;
    w.inMatch = inMatch(r);
    const changed = !w.last || !gsi.sameMatch(w.last, r);
    w.last = r;
    return changed;
  };
  /** Dota closed: what it said of the match is over. */
  const closed = () => {
    const changed = !!w.last || w.restart;
    w.last = null;
    w.restart = false;
    return changed;
  };

  function snapshot(): MatchState {
    const t0 = now();
    const run = running();
    if (!run) w.dotaSince = null; else if (w.dotaSince === null) w.dotaSince = t0;
    const heroId = gsi.shortHero(w.last);
    const records = library.list();
    const heroes = appliedHeroes();
    const ended = endedHeroes(settings);
    return {
      on: on(), pending: w.owed, seen: settings.get('matchNoticeSeen') === true,
      listening: on() && !!w.listener && !w.error, error: w.error, flag: w.flag, restart: w.restart,
      heard: !!w.last, phase: w.last?.phase ?? null, heroId, heroName: name(heroId),
      applied: heroes[0] ?? null, appliedName: name(heroes[0] ?? null),
      planEnded: ended[0] ?? null, planEndedName: name(ended[0] ?? null),
      looks: heroId ? looksOf(records, heroId) : 0, others: heroId ? heldCount(records, heroId) : 0,
      step: w.step, now: t0, closeAt: w.step === 'closing' ? w.closeUntil : null, revertAt: w.revertAt,
      dotaRunning: run, silent: run && !w.last && w.dotaSince !== null && t0 - w.dotaSince >= ms.silent,
      // "Plan to play as" and the heads-up
      appliedHeroes: heroes, appliedNames: heroes.map(heroDisplayName), planned: settings.get('matchPlanned') === true,
      planEndedHeroes: ended, planEndedNames: ended.map(heroDisplayName), planStockOthers: settings.get('matchPlanStockOthers') === true,
      schemaPatch: settings.get('schemaPatch') === true, notify: settings.get('matchNotify') === true,
    };
  }

  function tell(): MatchState {
    headsUp.settle();
    const s = snapshot();
    send('match:changed', s);
    return s;
  }
  const setStep = (step: Step | null) => { w.step = step; tell(); };
  /** { ok: true, ...state }, or { error }. */
  const answer = (r: MatchState | string): Answer => (typeof r === 'string' ? { error: r } : { ok: true, ...r });

  /** The wait over, or no longer wanted: a timer still running finds its number outdated. */
  const disarmRevert = () => { w.revertGen++; const was = w.revertAt !== null; w.revertAt = null; return was; };

  /** The looks built again for what match mode now holds back: at once with Dota closed, else when it
   *  closes. schemaPending has the next Play and the next start build it, should the app close first. */
  function rebuild() {
    if (running()) {
      w.owed = true;
      settings.set('schemaPending', true);
      diag('match mode: the looks are built again once Dota closes');
    } else {
      w.owed = false;
      void deps.build();
    }
  }

  function took(r: gsi.Report) {
    if (!take(r)) return;
    diag(gsi.logLine(r));
    tell();
    headsUp.consider();
  }
  const { setUp, retrySetUp, stop } = createListener({ deps, w, ms, now, onReport: took });

  const refreshFlag = () => { w.flag = deps.launchFlag(); };

  async function state(check: boolean): Promise<MatchState> {
    // true: the dialog opening, or the window coming back to the front, reads Steam's options again
    if (check) { refreshFlag(); await retrySetUp(); }
    return snapshot();
  }

  /** Everything match mode keeps outside the settings let go of: the listener, the file in the game,
   *  what Dota said. `keepHero`: the running game still has that hero's build, kept until Dota closes. */
  async function takeDown(keepHero: boolean) {
    await stop();
    const game = settings.get('dotaGamePath');
    if (game) {
      try { if (gsi.removeCfg(game)) diag('match mode: removed the file for Dota'); } catch (e) { diag(`match mode: the file for Dota stayed: ${(e as Error).message}`); }
    }
    settings.set('matchMode', false);
    if (!keepHero) { settings.set('matchHero', null); settings.set('matchPlanHeroes', []); }
    settings.set('matchBuilding', false);
    planner.forget();
    w.error = null;
    w.inMatch = false;
    disarmRevert();
    closed();
  }

  const setEnabled = (want: boolean) => serial(async () => {
    // a restart under way is not interrupted; one waiting on a Dota that would not close is let go of by switching off
    if (w.step && (w.step !== 'force' || want)) return answer(snapshot());
    if (w.step) { w.step = null; w.ownClose = false; }
    const narrowed = !!applied();
    // a running Dota still has the narrowed build until it closes: the hero stays what the game has
    const inGame = narrowed && settings.get('matchBuilding') !== true && running();
    if (want) {
      settings.set('matchMode', true);
      settings.set('matchNoticeSeen', true);
      await setUp();
      refreshFlag();
    } else {
      await takeDown(inGame);
    }
    diag(`match mode: ${want ? 'on' : 'off'}`);
    if (!want && narrowed) rebuild();
    return answer(tell());
  });

  /** "Remove everything the app put into the game" ran: the file goes, match mode goes off, the window is told. */
  async function removedEverything() {
    await takeDown(false);
    w.owed = false;
    tell();
  }

  /** Dota opened or closed, as the game watch saw it. Every close but Restart & play's own puts the build
   *  back to no hero's looks: quitting mid-match looks the same as a crash, and nobody should be left in
   *  the player's looks. */
  function onRunning(open: boolean) {
    if (open) {
      deps.shuffle?.opened();
      w.dotaSince = now();
      w.ownClose = false;
      disarmRevert();
      if (on()) {
        tell();
        // three minutes without a report from a running Dota is called silent: told when it is
        setTimeout(() => { if (on()) tell(); }, ms.silent + 500).unref?.();
      }
      return;
    }
    const { step } = w;
    const own = w.ownClose;
    const owed = w.owed;
    w.ownClose = false;
    w.owed = false;
    const told = closed();
    // asked before the returns below, so that Restart & play's close ends what was seen open too
    const rolled = deps.shuffle?.closed(!own && !step, on() && w.inMatch) ?? false;
    if (step === 'force') { finishLate(told); return; }
    // Restart & play's own close: the sequence builds and starts the game itself
    if (own || step) return;
    disarmRevert();
    headsUp.forget();
    let build = owed || rolled;
    const heroes = appliedHeroes();
    if (heroes.length) {
      diag(`match mode: Dota closed, ${heroes.join(', ')}'s looks come off`);
      setApplied(null);
      planner.ended(heroes);
      build = true;
    }
    if (told) diag('match mode: Dota closed');
    if (build) void deps.build();
    if (told || build) tell();
  }

  /** At the app's start: with match mode on, the listener opened and the file put right; a hero kept from
   *  a match Dota is no longer open for is let go, since whether that match ended cannot be known. */
  async function start() {
    // asked of the system: the game watch has not answered yet this early
    const live = await deps.isRunning();
    if (!on()) {
      // switched off under a running Dota, and the app closed before it did
      if (applied()) {
        if (live) w.owed = true;
        else { setApplied(null); void deps.build(); }
      }
      return;
    }
    await setUp();
    refreshFlag();
    const heroes = appliedHeroes();
    if (heroes.length && settings.get('matchBuilding') === true) {
      diag(`match mode: the restart for ${heroes.join(', ')} was cut short, ${heroes.join(', ')}'s looks come off`);
      setApplied(null);
      rebuild();
      return;
    }
    if (heroes.length && !live) {
      setApplied(null);
      planner.ended(heroes);
      void deps.build();
    }
  }

  const core: MatchCore = {
    deps, w, ms, now, snapshot, tell, setStep, answer, rebuild, disarmRevert, serial, wait, setApplied,
    buildForRestart: (heroes, step) => restarter.buildForRestart(heroes, step),
  };
  const restarter = createRestarter(core);
  const { restart, finishLate } = restarter;
  const planner = createPlanner(core);
  const headsUp = createHeadsUp(core);

  return {
    state, setEnabled, restart, onRunning, start, removedEverything,
    plan: planner.planArg, setPlanStock: planner.setStockOthers, setNotify: headsUp.set,
    /** the answer to Play while a restart or a plan's build is under way, else null */
    restarting: planner.restarting,
    /** Play was pressed from the app */
    played: planner.played,
    /** the app is closing: the listener let go of */
    stop,
  };
}

/** What src/ipc-match.ts and src/main.ts are handed. */
export type MatchMode = ReturnType<typeof createMatchMode>;
