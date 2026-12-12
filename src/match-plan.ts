/* "Plan to play as": the player names up to 5 heroes before Dota starts, and the game is built with
 * those heroes' looks and no other hero's, so a restart in the middle of the draft is not needed, and
 * a Dota that reports nothing can still be narrowed. It uses the same hold Restart & play uses
 * (matchPlanHeroes / matchHero, src/match-hold.ts), set by hand and built here, with Dota closed,
 * behind the same gate: Play waits while it builds.
 *
 * It ends the way a hero from Restart & play does: the player clears it, match mode goes off, Dota
 * closes, or the app starts with no Dota running (src/match-mode.ts). Where Dota's close or the app's
 * start ends it, the heroes are kept as matchPlanEnded, so the pill says the plan is over until the
 * player chooses again, or presses Play.
 *
 * The Tauri build's crates/mm-core/src/owner/owner_match_plan.rs, ported.
 */
import { t } from './i18n.ts';
import { MAX_PLAN_HEROES, isOn, storedTargets } from './match-hold.ts';
import { cleanHero } from './match-watch.ts';
import type { MatchCore } from './match-mode.ts';

/** "Plan to play as", and the note that a plan ended. */
export function createPlanner(core: MatchCore) {
  const { deps, w } = core;
  const { settings, diag } = deps;

  /** Plan up to 5 heroes, or with none clear the plan. The answer is the first step; the build runs on
   *  and the pill follows it in `step`. */
  const plan = (heroes: string[]) => core.serial(() => {
    if (!isOn(settings)) return core.answer(t('Матч-режим выключен'));
    const cleaned: string[] = [];
    for (const raw of heroes) {
      const id = cleanHero(raw);
      if (!id) return core.answer(t('Неизвестный герой'));
      if (!cleaned.includes(id)) cleaned.push(id);
    }
    if (cleaned.length > MAX_PLAN_HEROES) return core.answer(t('Можно выбрать не больше {0} героев', MAX_PLAN_HEROES));
    // the game holds its paks open while it runs: heroes are chosen with Dota closed
    if (deps.running()) return core.answer(t('Dota открыта: выбери героя, когда закроешь её'));
    const before = storedTargets(settings);
    const wasPlanned = settings.get('matchPlanned') === true;
    const same = before.length === cleaned.length && before.every((h, i) => h === cleaned[i]);
    // a restart or another plan is under way, or this is the exact plan already active
    if (w.step || (same && (!cleaned.length || wasPlanned))) return core.answer(core.snapshot());
    w.step = 'planning';
    w.owed = false;
    core.disarmRevert();
    settings.set('matchHero', null);
    settings.set('matchPlanHeroes', cleaned);
    settings.set('matchPlanned', cleaned.length > 0);
    settings.set('matchBuilding', cleaned.length > 0);
    settings.set('matchPlanEnded', null);
    diag(`match mode: plan to play as ${cleaned.length ? cleaned.join(', ') : 'no hero'}`);
    // told before the build can finish: the answer is the first step, and the pill follows the rest
    const told = core.tell();
    void build(cleaned, before, wasPlanned).catch((e) => { diag(`match mode: the plan's build failed: ${(e as Error).message}`); core.setStep(null); });
    return core.answer(told);
  });

  /** The build for the plan. A Dota started meanwhile keeps its paks, so nothing is written and the
   *  plan stays what it was. */
  async function build(heroes: string[], before: string[], wasPlanned: boolean) {
    if (deps.running()) {
      diag('match mode: Dota started before the plan was built, the plan stays as it was');
      settings.set('matchHero', wasPlanned ? null : before[0] ?? null);
      settings.set('matchPlanHeroes', wasPlanned ? before : []);
      settings.set('matchPlanned', wasPlanned && before.length > 0);
      settings.set('matchBuilding', false);
      core.setStep(null);
      return;
    }
    // false: the build ran too long, and the plan was let go with the step
    if (await core.buildForRestart(heroes, 'planning')) core.setStep(null);
  }

  /** match:plan's argument: null or [] to clear, one hero's id, or a list of up to 5. */
  function planArg(v: unknown) {
    if (v === null || v === undefined) return plan([]);
    if (typeof v === 'string') return plan([v]);
    if (Array.isArray(v) && v.every((x) => typeof x === 'string')) return plan(v);
    return Promise.resolve(core.answer(t('Неизвестный герой')));
  }

  /** The dialog's switch: while a plan is on, everyone else in stock looks. Kept, and the build made
   *  again while a plan is on; the stock look itself is not in this build yet. */
  const setStockOthers = (on: boolean) => core.serial(() => {
    const was = settings.get('matchPlanStockOthers') === true;
    if (w.step || was === on) return core.answer(core.snapshot());
    settings.set('matchPlanStockOthers', on);
    diag(`match mode: stock looks on others while planned ${on ? 'on' : 'off'}`);
    if (isOn(settings) && settings.get('matchPlanned') === true && storedTargets(settings).length) core.rebuild();
    return core.answer(core.tell());
  });

  /** The answer to Play while a restart or a plan's build is under way: a second start, or a pak
   *  written meanwhile, would collide with it. Null when neither is. */
  function restarting(): { error: string } | null {
    if (!w.step) return null;
    return { error: w.step === 'planning'
      ? t('Строится образ героя: подожди, пока он закончится')
      : t('Идёт перезапуск Dota: подожди, пока он закончится') };
  }

  /** The heroes' looks came off because Dota closed, or was not running when the app started: kept so
   *  the pill can say so. Not said with match mode off, which has nothing to say about a hero. */
  function ended(heroes: string[]) {
    settings.set('matchPlanned', false);
    if (isOn(settings) && heroes.length) settings.set('matchPlanEnded', heroes.length === 1 ? heroes[0] : heroes);
  }

  /** Match mode went off, or everything the app put into the game was removed: no plan, nothing ended. */
  function forget() {
    settings.set('matchPlanned', false);
    settings.set('matchPlanEnded', null);
  }

  /** Play was pressed from the app: the player has seen that the plan ended. */
  function played() {
    if (settings.get('matchPlanEnded') == null) return;
    settings.set('matchPlanEnded', null);
    core.tell();
  }

  return { planArg, setStockOthers, restarting, ended, forget, played };
}
