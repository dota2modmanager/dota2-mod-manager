/* What the status bar's match mode pill says (shell/MatchPill.tsx), from the state Rust tells
 * (crates/mm-core/src/owner/owner_match.rs). Dota's own states are shown by name, so one nobody
 * expected is still seen. */
import type { MatchState } from '../api/app.ts';
import { heroName } from '../ui/hero-name.ts';
import { appliedIds, heroKey } from './match-state.ts';

/** Restart & play, or Force close when Dota did not close when asked. */
export interface PillAction {
  kind: 'restart' | 'force';
  label: string;
  title: string;
}

export interface PillModel {
  on: boolean;
  /** the words beside the switch; empty while match mode is off, unless the looks it put back wait for Dota to close */
  text: string;
  /** what hovering the words says */
  title: string;
  /** what hovering the switch says, where that is not what the words say: off, with the restore still owed */
  switchTitle?: string;
  /** the words open the dialog, and say so with an arrow */
  chevron: boolean;
  /** the looks are not paused yet: Dota is running and holds its files */
  pending: boolean;
  /** the looks are paused: a pause icon stands beside the words (not while every look is on) */
  paused: boolean;
  /** off, and never turned on: the first click opens the dialog that explains it, the next turns it on */
  explain: boolean;
  /** luna: the portrait beside the words, once Dota has named the hero */
  heroId: string | null;
  /** the game has this hero's looks and no other's: a tick beside the words */
  done: boolean;
  /** the plan for `heroId` ended with Dota's close: the portrait is drawn greyed, and fades to it */
  ended: boolean;
  /** Restart & play is under way: the switch waits */
  busy: boolean;
  /** something the player has to look at: a warning icon beside the words, and this as its tooltip */
  warn: string | null;
  /** the button after the words */
  action: PillAction | null;
}

const PREFIX = 'DOTA_GAMERULES_STATE_';

/** Dota's state in words. One this list does not know is shown as Dota named it. */
export function phaseWords(phase: string | null): string {
  switch (phase) {
    case null: return L`В меню`;
    case 'DOTA_GAMERULES_STATE_INIT':
    case 'DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD':
    case 'DOTA_GAMERULES_STATE_WAIT_FOR_MAP_TO_LOAD': return L`Загрузка`;
    case 'DOTA_GAMERULES_STATE_CUSTOM_GAME_SETUP': return L`Подготовка лобби`;
    case 'DOTA_GAMERULES_STATE_HERO_SELECTION': return L`Выбор героев`;
    case 'DOTA_GAMERULES_STATE_STRATEGY_TIME': return L`Стратегия`;
    case 'DOTA_GAMERULES_STATE_TEAM_SHOWCASE': return L`Показ команд`;
    case 'DOTA_GAMERULES_STATE_PRE_GAME': return L`До горна`;
    case 'DOTA_GAMERULES_STATE_GAME_IN_PROGRESS': return L`Идёт игра`;
    case 'DOTA_GAMERULES_STATE_POST_GAME': return L`Игра окончена`;
    case 'DOTA_GAMERULES_STATE_DISCONNECT': return L`Отключение`;
    default: return phase.startsWith(PREFIX) ? phase.slice(PREFIX.length).toLowerCase().replace(/_/g, ' ') : phase;
  }
}

const restart = (title: string): PillAction => ({ kind: 'restart', label: L`Перезапустить и играть`, title });

function appliedNamesOf(s: MatchState): string[] {
  if (s.appliedNames?.length) return s.appliedNames.map((n) => heroName(n));
  return s.appliedName ? [heroName(s.appliedName)] : [];
}

function endedNamesOf(s: MatchState): string[] {
  if (s.planEndedNames?.length) return s.planEndedNames.map((n) => heroName(n));
  return s.planEndedName ? [heroName(s.planEndedName)] : [];
}

/** First hero's name, with " +N" when more than one hero is planned (e.g. "Luna +2"). */
export function compactHeroNames(names: string[]): string {
  if (!names.length) return '';
  return names.length > 1 ? `${names[0]} +${names.length - 1}` : names[0];
}

/** `planNew`: "Plan to play as" is new to the player (shell/match-new.ts). Off, the switch then opens
 * the dialog that holds it before it turns match mode on, as it does the first time ever. */
export function pillModel(s: MatchState | null, planNew = false): PillModel {
  const rest = { heroId: null, done: false, ended: false, busy: false, warn: null, action: null };
  if (!s?.on) {
    // the first time the switch explains itself; after that it just turns on
    const explain = !s?.seen || planNew;
    const off = explain ? L`Матч-режим: нажми, чтобы узнать подробности, нажми ещё раз, чтобы включить.` : L`Матч-режим: нажми, чтобы включить.`;
    // switched off under a running Dota, which holds its files: the game keeps the pause it has until it closes
    if (s?.pending) {
      return { ...rest, on: false, text: L`Снятие паузы после закрытия Dota`, chevron: true, pending: true, paused: false, explain,
        title: L`Dota открыта и держит свои файлы: образы вернутся, когда ты её закроешь.`, switchTitle: off };
    }
    return { ...rest, on: false, text: '', chevron: false, pending: false, paused: false, explain, title: off };
  }
  // every look is on, as with match mode off, until the player restarts for a hero; or a hero's
  // narrowing is still in the game and goes when Dota closes: what the pill says when Dota has nothing to add
  const base: PillModel = s.pending
    ? { ...rest, on: true, chevron: true, explain: false, pending: true, paused: false, text: L`Снятие паузы после закрытия Dota`,
        title: L`Dota открыта и держит свои файлы: образы вернутся, когда ты её закроешь.` }
    : { ...rest, on: true, chevron: true, explain: false, pending: false, paused: false, text: L`Жду твоего героя`,
        title: L`Образы всех героев остаются включёнными, пока ты не выберешь героя. Потом в игре будут образы только этого героя.` };

  // Restart & play's steps, while one runs
  const ids = appliedIds(s);
  const names = appliedNamesOf(s);
  const compact = compactHeroNames(names);
  const hero = compact || heroName(s.heroName || '');
  switch (s.step) {
    case 'closing':
      return { ...base, busy: true, paused: false, text: L`Закрываю Dota…`, title: L`Dota закрывается, чтобы применить образ ${hero}.` };
    case 'force':
      return { ...base, paused: false, warn: L`Dota не закрылась за 5 секунд.`, text: L`Dota не закрылась`, title: L`Dota не закрылась за 5 секунд.`,
        action: { kind: 'force', label: L`Закрыть принудительно`, title: L`Завершить Dota, как это делает диспетчер задач` } };
    case 'building':
      return { ...base, busy: true, paused: false, text: L`Применяю образ ${hero}…`, title: L`Применяю образ ${hero}, потом Dota запустится снова.` };
    case 'starting':
      return { ...base, busy: true, paused: false, text: L`Запускаю Dota…`, title: L`Когда Dota откроется, нажми «Переподключиться».` };
    case 'planning': {
      // heroes chosen with Dota closed are being built, or every hero is being put back: no Dota is started
      const full = names.length ? names.join(', ') : hero;
      return ids.length
        ? { ...base, heroId: ids[0], busy: true, paused: false, text: L`Применяю предметы ${hero}…`, title: L`Применяю предметы ${full}. Dota остаётся закрытой.` }
        : { ...base, busy: true, paused: false, text: L`Возвращаю всё на место…`, title: L`Предметы всех героев возвращаются в игру.` };
    }
    default:
      break;
  }

  // the plan that ended when Dota closed is told until the player chooses again or presses Play, whether or
  // not Dota has been started since, from Steam say: it is for the player who was not there to see it end
  const endedId = s.planEndedHeroes?.[0] || s.planEnded;
  const endedNames = endedNamesOf(s);
  let m: PillModel = endedId && endedNames.length && !s.pending && !ids.length
    ? { ...base, heroId: endedId, ended: true, text: L`План завершён`,
        title: L`План для ${endedNames.join(', ')} завершён. Выбери героя до следующего запуска Dota.` }
    : base;

  // detection that is not set up, or not heard: said by an icon or a button; the paused words stay true
  if (s.error) {
    m = { ...m, warn: s.error };
  } else if (s.restart && !s.heard) {
    // the file went in under a running Dota, which reads it only when it starts
    m = { ...m, title: L`Файл для Dota на месте, но она прочитает его только при следующем запуске.`,
      action: s.dotaRunning ? restart(L`Закрыть Dota и запустить её снова, чтобы она начала сообщать о матче. Затем нажми «Переподключиться».`) : null };
  } else if (s.silent && !s.heard) {
    m = { ...m, warn: L`Dota запущена, но не сообщает о матче. Нужен параметр «-gamestateintegration»: нажми, чтобы узнать, как его добавить.` };
  }

  // Dota has not named a hero yet
  if (!s.heard || !s.heroId || !s.heroName) {
    // but the game has one or more planned/restarted heroes' looks: show first hero (+N)
    if (ids.length && names.length && !s.pending) {
      const title = names.length > 1
        ? L`В игре образы ${names.join(', ')} и больше ничьи: у остальных героев их собственные предметы.`
        : L`В игре образ ${names[0]} и больше ничей: у остальных героев их собственные предметы.`;
      return { ...m, heroId: ids[0], paused: false, done: true, text: s.heard ? `${compact} · ${phaseWords(s.phase)}` : compact, title };
    }
    return s.heard ? { ...m, title: L`Dota на связи. Герой появится здесь, когда ты его выберешь.` } : m;
  }
  // Dota has named the hero
  const phase = phaseWords(s.phase);
  const named = heroName(s.heroName);
  const live: PillModel = { ...m, heroId: s.heroId, ended: false, text: `${named} · ${phase}` };
  // the game already has this hero's looks (alone or as part of a multi-hero plan)
  if (ids.includes(heroKey(s.heroId)) && !s.pending) {
    const title = names.length > 1
      ? L`В игре образы ${names.join(', ')} и больше ничьи: у остальных героев их собственные предметы.`
      : L`В игре образ ${named} и больше ничей: у остальных героев их собственные предметы.`;
    return { ...live, paused: false, done: true, action: null, title };
  }
  // no other hero's looks to pause, and none of a hero's still in the game: the game is right as it is
  if (!s.others && !ids.length && !s.pending) {
    return { ...live, action: null, title: L`Образов других героев нет, перезапуск не нужен.` };
  }
  const what = L`Закрыть Dota, применить образ ${named} и запустить её снова. Затем нажми «Переподключиться».`;
  return { ...live, title: L`Dota сообщила: ${named}, ${phase}.`, action: s.dotaRunning ? restart(what) : null };
}

/** What a click on the status bar's switch does, and whether the dialog is open afterwards.
 *
 * Off, and never turned on, the first click opens the dialog that explains the mode and the second
 * turns it on. The dialog stays open then: with match mode on it has more to say, the launch option
 * Dota needs, and a player who saw it close would never see that. Every other click just turns the mode
 * on or off and leaves the dialog as it was.
 *
 * `turn` is what to switch match mode to, or null for a click that only opens the dialog. */
export function switchClick(m: Pick<PillModel, 'on' | 'explain'>, open: boolean): { turn: boolean | null; open: boolean } {
  if (m.on || !m.explain) return { turn: !m.on, open };
  return open ? { turn: true, open: true } : { turn: null, open: true };
}

/** Whether the dialog tells the player to add the launch option Dota needs to report the match: match
 * mode is on and Steam's launch options are known to lack it. Not before it is on, and not when Steam
 * could not be read, since nothing is known then. */
export const needsLaunchFlag = (s: MatchState | null): boolean => launchFlagState(s) === 'missing';

/** What the dialog says of the launch option Dota needs to report the match, once match mode is on:
 * 'missing' (Steam's launch options lack it: the dialog tells the player to add it), 'found' (they
 * have it: the dialog says so, which is the answer the player is waiting for after adding it), or null
 * (off, or Steam could not be read, when nothing is known and nothing is claimed). */
export function launchFlagState(s: MatchState | null): 'missing' | 'found' | null {
  if (!s?.on || s.flag === null || s.flag === undefined) return null;
  return s.flag ? 'found' : 'missing';
}

/** What the dialog's launch option section shows. With match mode off it is there all the same, so a
 * player sees what turning it on adds: the flag and why, out of reach and with no word on whether Steam
 * has it ('off'; nothing is read before match mode is on). On, it is launchFlagState's answer, and with
 * Steam unreadable (null) there is no section. */
export function flagSection(s: MatchState | null): 'off' | 'missing' | 'found' | null {
  return s?.on ? launchFlagState(s) : 'off';
}

const mmss = (s: number): string => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;

/** Minutes and seconds left of a wait, 0:27: a started second counts. */
export const clock = (ms: number): string => mmss(Math.max(0, Math.ceil(ms / 1000)));


/** The waits the dialog counts down, each in words, or null when it is not being waited for. `now` is
 * the app's clock in ms (the state carries it, so the window's own clock is never compared with it). */
export interface WaitLines {
  /** Dota has been asked to close; Force close is offered when this runs out */
  close: string | null;
  /** Dota was started or restarted and has not shown up; the hero's looks are let go when this runs out */
  revert: string | null;
}

export function waitLines(s: MatchState | null, now: number): WaitLines {
  if (!s?.on) return { close: null, revert: null };
  const left = (at: number | null | undefined): string | null => (at === null || at === undefined ? null : clock(at - now));
  return {
    close: s.step === 'closing' ? left(s.closeAt) && L`Жду, пока Dota закроется, принудительное закрытие через ${left(s.closeAt)}` : null,
    revert: left(s.revertAt) && L`Вернётся на паузу через ${left(s.revertAt)}`,
  };
}

/** The toast after a Restart & play or plan build. A build that failed says nothing here: Dota starts all the same. */
export function builtWords(b: { heroName: string; heroNames?: string[]; ms: number }): string {
  const seconds = (b.ms / 1000).toFixed(1);
  const names = b.heroNames?.length ? b.heroNames.map((n) => heroName(n)) : [heroName(b.heroName)];
  if (names.length > 1) return L`Образы ${compactHeroNames(names)} применены за ${seconds} с`;
  return L`Образ ${names[0]} применён за ${seconds} с`;
}
