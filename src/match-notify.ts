/* The heads-up of match mode (src/match-mode.ts): a system notification when Dota names the player's
 * hero in the draft and Restart & play would change what the game has, for a player who has Dota in
 * front of them and the app behind it. It restarts nothing by itself: its button opens
 * d2mm://restart-and-play, which brings the app forward and presses Restart & play there, so the app
 * asks as it always does; a click elsewhere opens d2mm://show-restart, which only puts that button in
 * focus (src/deep-links.ts).
 *
 * It is off until the player turns it on (settings matchNotify), shows once per match, and appears
 * only in hero selection and strategy time: a restart later costs game time. It stays until a little
 * after the player spawns, and is taken down sooner if the match is left, Dota closes, a restart
 * starts or it is switched off.
 *
 * The Tauri build's crates/mm-core/src/owner/owner_match_notify.rs, ported.
 */
import { t } from './i18n.ts';
import { heroDisplayName } from './hero-names.ts';
import { shortHero } from './match-gsi.ts';
import { heldCount, isOn, storedTargets } from './match-hold.ts';
import { offered, wanted } from './match-watch.ts';
import type { MatchCore } from './match-mode.ts';

/** What the notification's button opens: Restart & play pressed in the app. */
export const RESTART_LINK = 'd2mm://restart-and-play';
/** What a click elsewhere on it opens: Restart & play only put in focus. */
export const SHOW_LINK = 'd2mm://show-restart';

/** The heads-up over match mode's state: considered after each report, taken down when it is no longer due. */
export function createHeadsUp(core: MatchCore) {
  const { deps, w, ms } = core;
  const { settings, library, diag, notifier } = deps;
  const memory = w.headsUp;

  const words = (hero: string) => t('Выбран герой {0}. Открой приложение и нажми «Перезапустить и играть».', heroDisplayName(hero));

  /** The one on screen taken down, if there is one. */
  function hide() {
    if (memory.up === null) return;
    memory.up = null;
    notifier.hide();
  }

  function hideAfter(id: number, after: number) {
    setTimeout(() => { if (memory.up === id) hide(); }, after).unref?.();
  }

  /** What a report means for the one on screen: out of the match, in another one or past its end takes
   *  it down; the player spawning leaves it a little longer. */
  function follow() {
    const id = memory.up;
    if (id === null) return;
    const phase = w.last?.phase ?? null;
    const key = w.last?.matchId ?? '';
    const gone = !phase || phase.endsWith('POST_GAME') || memory.told !== key;
    const spawned = !!phase && (phase.endsWith('PRE_GAME') || phase.endsWith('GAME_IN_PROGRESS'));
    if (gone) { hide(); return; }
    if (spawned && !memory.ending) { memory.ending = true; hideAfter(id, ms.linger); }
  }

  /** A swap while it is on screen: renamed where it is, not shown again; a hero with nothing to restart for takes it down. */
  function rename() {
    const hero = shortHero(w.last);
    if (!hero || memory.up === null || memory.hero === hero) return;
    memory.hero = hero;
    const records = library.list();
    if (!offered(hero, storedTargets(settings), w.owed, heldCount(records, hero))) hide();
    else notifier.rename(words(hero));
  }

  /** A report changed something: the heads-up is shown if it is due, and not again for this match. */
  function consider() {
    follow();
    rename();
    const last = w.last;
    if (!last) return;
    const key = last.matchId ?? '';
    const hero = shortHero(last);
    const facts = {
      on: isOn(settings), notify: settings.get('matchNotify') === true, running: deps.running(), step: w.step,
      phase: last.phase, hero, applied: storedTargets(settings), pending: w.owed,
      others: hero ? heldCount(library.list(), hero) : 0, told: memory.told === key,
    };
    if (!hero || !wanted(facts)) return;
    // told whether or not the player sees it: with the app in front the pill is in view
    memory.told = key;
    memory.count += 1;
    memory.up = memory.count;
    memory.ending = false;
    memory.hero = hero;
    const id = memory.count;
    try {
      if (!notifier.show(t('Матч-режим'), words(hero), t('Перезапустить и играть'))) {
        memory.up = null;
        diag(`match: heads-up for ${hero} not shown, the app is in front`);
        return;
      }
      diag(`match: heads-up for ${hero} sent`);
      hideAfter(id, ms.headsUpMax);
    } catch (e) {
      memory.up = null;
      diag(`match: heads-up for ${hero} failed: ${(e as Error).message}`);
    }
  }

  /** The window is about to be told of a change: a restart under way, or match mode off, leaves nothing to offer. */
  function settle() {
    if (w.step || !isOn(settings)) hide();
  }

  /** Dota closed for good, not for Restart & play: the next match is a new one, even with no id. */
  function forget() {
    hide();
    memory.told = null;
  }

  /** The dialog's switch. Turning it on in the middle of a draft shows nothing at once. */
  function set(on: boolean) {
    settings.set('matchNotify', on);
    diag(`match: heads-up ${on ? 'on' : 'off'}`);
    if (!on) hide();
    return core.tell();
  }

  return { consider, settle, forget, set, hide };
}
