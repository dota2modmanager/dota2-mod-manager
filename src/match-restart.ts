/* Restart & play (src/match-mode.ts): Dota closed, only the chosen heroes' looks built, Dota started
 * again, one step after the other with the pill told of each. A Dota that will not close is offered
 * Force close; a build that runs too long ends the restart without starting Dota on a half-written pak.
 *
 * The Tauri build's restart sequence in crates/mm-core/src/owner/owner_match.rs, ported.
 */
import { t } from './i18n.ts';
import { heroDisplayName } from './hero-names.ts';
import { shortHero } from './match-gsi.ts';
import { isOn, storedTargets } from './match-hold.ts';
import { restartHeroes, type Step } from './match-watch.ts';
import type { MatchCore } from './match-mode.ts';

/** Restart & play, Force close, and the wait for Dota to start again. */
export function createRestarter(core: MatchCore) {
  const { deps, w, ms, now, snapshot, tell, setStep, answer, disarmRevert, serial, wait, setApplied, rebuild } = core;
  const { settings, diag, send } = deps;
  const on = () => isOn(settings);
  const appliedHeroes = () => storedTargets(settings);
  const running = deps.running;
  const applied = () => appliedHeroes()[0] ?? null;

  /** The wait for Dota to show up begun: if it has not by then, the hero's looks are let go, so a Dota
   *  that never started does not leave one hero's looks on and every other hero's off. */
  function armRevert() {
    if (!applied() || running()) return;
    const gen = ++w.revertGen;
    w.revertAt = now() + ms.revert;
    tell();
    setTimeout(() => {
      if (w.revertGen !== gen || w.revertAt === null) return;
      w.revertAt = null;
      // it did start, only the watch has not told yet: that open is its to handle
      if (running()) { tell(); return; }
      diag('match mode: Dota did not start in time');
      release();
      tell();
    }, ms.revert).unref?.();
  }

  /** The hero's looks let go: nothing is on for any hero, the build as match mode first leaves it. */
  function release() {
    const heroes = appliedHeroes();
    if (heroes.length) { diag(`match mode: ${heroes.join(', ')}'s looks come off`); setApplied(null); }
    disarmRevert();
    rebuild();
  }

  const restart = (force: boolean) => serial(() => {
    if (!on()) return answer(t('Матч-режим выключен'));
    if (w.step && w.step !== 'force') return answer(snapshot());
    const kept = storedTargets(settings);
    const heroes = restartHeroes(settings, shortHero(w.last), kept, w.step !== null);
    w.step = 'closing';
    w.owed = false;
    disarmRevert();
    settings.set('matchBuilding', heroes.length > 0);
    if (!heroes.length && kept.length) settings.set('schemaPending', true);
    diag(`match mode: restart and play as ${heroes.length ? heroes.join(', ') : 'no hero'}${force ? ', Dota ended' : ''}`);
    void sequence(heroes, force).catch((e) => { diag(`match mode: the restart failed: ${(e as Error).message}`); setStep(null); });
    return answer(tell());
  });

  async function closesWithin(n: number): Promise<boolean> {
    const until = now() + n;
    while (await deps.isRunning()) {
      if (now() >= until) return false;
      await wait(ms.poll);
    }
    return true;
  }

  async function sequence(heroes: string[], force: boolean) {
    if (await deps.isRunning()) {
      setStep('closing');
      // a close within a minute of Play would read as a crash, and one told after the restart as the match ending
      deps.expectClose();
      w.ownClose = true;
      try { await deps.closeDota(force); } catch (e) { diag(`match mode: closing Dota: ${(e as Error).message}`); }
      w.closeUntil = now() + ms.close;
      tell();
      if (!(await closesWithin(ms.close))) {
        diag('match mode: Dota did not close');
        setStep('force');
        // Dota may have gone in the moment between giving up and this step
        if (!(await deps.isRunning()) && takeForce()) {
          diag('match mode: Dota closed as Force close was offered, the restart goes on');
          tell();
          await wait(ms.settle);
          await buildAndStart(heroes);
        }
        return;
      }
      await wait(ms.settle);
    }
    await buildAndStart(heroes);
  }

  /** The move out of "force" into the build: the game watch's late close and the sequence can both see it. */
  function takeForce() {
    if (w.step !== 'force') return false;
    w.step = 'building';
    return true;
  }

  async function buildAndStart(heroes: string[]) {
    if (heroes.length || settings.get('schemaPending') === true) {
      if (!(await buildForRestart(heroes, 'building'))) return;
    } else {
      settings.set('matchBuilding', false);
      diag('match mode: nothing to build');
    }
    setStep('starting');
    await deps.launch();
    setStep(null);
    armRevert();
  }

  async function buildForRestart(heroes: string[], step: Step): Promise<boolean> {
    setStep(step);
    const started = now();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const late = new Promise<'late'>((r) => { timer = setTimeout(() => r('late'), ms.build); });
    const out = await Promise.race([deps.build().catch((e: Error) => ({ error: e.message })), late]);
    clearTimeout(timer);
    if (out === 'late') {
      // Dota is not started under a pak that may still be written; the next Play or start builds every look
      deps.cancelBuilds();
      diag('match mode: the build ran too long, the restart ends here and Dota is not started');
      setApplied(null);
      w.owed = true;
      settings.set('schemaPending', true);
      setStep(null);
      return false;
    }
    const took = Math.max(0, Math.round(now() - started));
    const error = out.error ?? null;
    const nowApplied = appliedHeroes();
    if (nowApplied.length && error) {
      diag(`match mode: ${nowApplied.join(', ')}'s looks are not in the game, they come off`);
      setApplied(null);
      w.owed = true;
      settings.set('schemaPending', true);
    }
    settings.set('matchBuilding', false);
    diag(`match mode: built ${heroes.length ? heroes.join(', ') : 'no hero'} in ${took} ms${error ? `, ${error}` : ''}`);
    const names = heroes.map(heroDisplayName);
    send('match:built', { heroId: heroes[0] ?? null, heroName: names[0] ?? null, heroIds: heroes, heroNames: names, ms: took, error });
    return true;
  }

  /** Dota closed while the pill offered Force close: the restart goes on as if it had closed in time. */
  function finishLate(told: boolean) {
    if (told) diag('match mode: Dota closed');
    if (!takeForce()) return;
    diag('match mode: Dota closed late, the restart goes on');
    const heroes = appliedHeroes();
    tell();
    void wait(ms.settle).then(() => buildAndStart(heroes)).catch((e) => diag(`match mode: the restart failed: ${(e as Error).message}`));
  }

  return { restart, buildForRestart, finishLate };
}
