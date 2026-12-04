/* The match mode pill in the status bar (renderer/shell/match-pill.ts) and the pause marks of the Hero
 * builder and a hero's window (renderer/shell/match-state.ts): what they say for each state Rust tells
 * (crates/mm-core/src/owner/owner_match.rs), and which slots they hold back. */
import test from 'node:test';
import assert from 'node:assert/strict';
import type { MatchState } from '../renderer/api/app.ts';

const g = globalThis as unknown as Record<string, unknown>;
g.window = { I18N_LANG: 'ru' };
g.L = (strings: TemplateStringsArray | string, ...values: unknown[]) => (typeof strings === 'string'
  ? strings
  : strings.reduce((out, part, i) => out + part + (i < values.length ? String(values[i]) : ''), ''));

const { pillModel, phaseWords, builtWords, switchClick, needsLaunchFlag, launchFlagState, clock, elapsed, waitLines, refreshButton } = await import('../renderer/shell/match-pill.ts');
const { slotHeroes, heldSlot, matchKey } = await import('../renderer/shell/match-state.ts');

const state = (over: Partial<MatchState> = {}): MatchState => ({
  on: false, pending: false, seen: false, listening: false, error: null, flag: null, restart: false, heard: false,
  phase: null, heroId: null, heroName: null, applied: null, appliedName: null, looks: 0, step: null,
  dotaRunning: false, silent: false, ...over,
});
/** match mode on and Dota running, as it is in a draft */
const draft = (over: Partial<MatchState> = {}): MatchState => state({
  on: true, seen: true, listening: true, dotaRunning: true, heard: true,
  phase: 'DOTA_GAMERULES_STATE_HERO_SELECTION', heroId: 'luna', heroName: 'Luna', looks: 2, ...over,
});

test('off and never turned on, the pill is the switch alone, and its click opens the dialog', () => {
  for (const s of [null, state()]) {
    const m = pillModel(s);
    assert.equal(m.on, false);
    assert.equal(m.text, '');
    assert.equal(m.chevron, false);
    assert.equal(m.explain, true);
    assert.match(m.title, /подробности/);
    assert.equal(m.action, null);
  }
});

test('off after it has been turned on once, the switch just turns it on, and says so', () => {
  const m = pillModel(state({ seen: true }));
  assert.equal(m.explain, false);
  assert.equal(m.title, 'Матч-режим: нажми, чтобы включить.');
  // on, the dialog is never what the switch opens
  assert.equal(pillModel(state({ on: true, seen: true })).explain, false);
  assert.equal(pillModel(state({ on: true })).explain, false);
});

test('switched off under a running Dota, the pill says the looks come back after it closes', () => {
  const m = pillModel(state({ on: false, seen: true, pending: true, dotaRunning: true }));
  assert.equal(m.on, false);
  assert.equal(m.text, 'Снятие паузы после закрытия Dota');
  assert.match(m.title, /образы вернутся, когда ты её закроешь/);
  assert.equal(m.pending, true);
  assert.equal(m.paused, false, 'no pause icon: this is the pause going away');
  assert.equal(m.chevron, true, 'the words open the dialog like the others');
  assert.equal(m.action, null);
  // hovering the switch still says what the switch does, not what the words say
  assert.equal(m.switchTitle, 'Матч-режим: нажми, чтобы включить.');
  // nothing owed, or never turned on: no words, as before
  assert.equal(pillModel(state({ seen: true })).text, '');
  assert.equal(pillModel(state({ seen: true })).switchTitle, undefined);
  assert.equal(pillModel(null).text, '');
  // turned on again under the same Dota: the pause that comes after it closes, as ever
  assert.equal(pillModel(state({ on: true, seen: true, pending: true, dotaRunning: true })).text, 'Пауза после закрытия Dota');
});

test('the first time, the second click turns match mode on and the dialog stays open for what it now has to say', () => {
  const first = pillModel(state());
  // the first click only explains
  assert.deepEqual(switchClick(first, false), { turn: null, open: true });
  // the second turns it on and does not close the dialog
  assert.deepEqual(switchClick(first, true), { turn: true, open: true });
  // and what the dialog says then: the launch option, once Steam is known to lack it
  assert.equal(needsLaunchFlag(state({ flag: false })), false, 'off, nothing to say yet');
  assert.equal(needsLaunchFlag(state({ on: true, flag: false })), true, 'on, and the flag is missing from Steam');
  assert.equal(needsLaunchFlag(state({ on: true, flag: true })), false, 'on, and it is there');
  assert.equal(needsLaunchFlag(state({ on: true, flag: null })), false, 'Steam could not be read: no claim');
  assert.equal(needsLaunchFlag(null), false);
});

test('the dialog says whether the launch option is missing, detected, or not known', () => {
  assert.equal(launchFlagState(state({ on: true, flag: false })), 'missing');
  assert.equal(launchFlagState(state({ on: true, flag: true })), 'found', 'the answer a player waits for after adding it');
  assert.equal(launchFlagState(state({ on: true, flag: null })), null, 'Steam could not be read: nothing is claimed');
  assert.equal(launchFlagState(state({ on: false, flag: true })), null, 'off, the dialog only explains');
  assert.equal(launchFlagState(state({ on: false, flag: false })), null);
  assert.equal(launchFlagState(null), null);
  // adding it while the dialog is open moves the state from missing to found
  assert.deepEqual(
    [state({ on: true, flag: false }), state({ on: true, flag: true })].map(launchFlagState),
    ['missing', 'found'],
  );
});

test('after the first time one click turns match mode on or off and the dialog is left as it was', () => {
  const off = pillModel(state({ seen: true }));
  const on = pillModel(state({ on: true, seen: true }));
  assert.deepEqual(switchClick(off, false), { turn: true, open: false }, 'no dialog for a player who has seen it');
  assert.deepEqual(switchClick(off, true), { turn: true, open: true }, 'one the player opened stays');
  assert.deepEqual(switchClick(on, false), { turn: false, open: false });
  assert.deepEqual(switchClick(on, true), { turn: false, open: true });
});

test('on, the words say the looks are paused, with a pause beside them and an arrow to the dialog', () => {
  const m = pillModel(state({ on: true, listening: true }));
  assert.equal(m.on, true);
  assert.equal(m.text, 'Образы героев на паузе');
  assert.equal(m.paused, true);
  assert.equal(m.chevron, true);
  assert.equal(m.pending, false);
  assert.equal(m.action, null, 'nothing to press while Dota is closed');
  assert.equal(m.warn, null);
});

test('on with Dota running, the words say the pause comes after it closes, and no pause icon yet', () => {
  const m = pillModel(state({ on: true, pending: true }));
  assert.equal(m.text, 'Пауза после закрытия Dota');
  assert.equal(m.pending, true);
  assert.equal(m.paused, false);
  assert.match(m.title, /когда ты её закроешь/);
});

test('a file written under a running Dota offers the restart that makes Dota read it', () => {
  const m = pillModel(state({ on: true, pending: true, dotaRunning: true, restart: true }));
  assert.equal(m.action?.kind, 'restart');
  assert.equal(m.action?.label, 'Перезапустить и играть');
  assert.match(m.title, /прочитает его только при следующем запуске/);
  assert.equal(m.text, 'Пауза после закрытия Dota', 'and the pause still comes after Dota closes');
  // the file is there but Dota is closed: nothing to restart
  assert.equal(pillModel(state({ on: true, restart: true })).action, null);
});

test('a minute of silence from a running Dota is a warning icon that names the launch option', () => {
  const m = pillModel(state({ on: true, dotaRunning: true, silent: true }));
  assert.match(m.warn ?? '', /-gamestateintegration/);
  assert.equal(m.action, null);
  // but one that has posted is not silent
  assert.equal(pillModel(draft({ silent: true })).warn, null);
});

test('detection that could not be set up is said by the warning, and the pause words stay', () => {
  const m = pillModel(state({ on: true, error: 'Порты заняты' }));
  assert.equal(m.warn, 'Порты заняты');
  assert.equal(m.text, 'Образы героев на паузе');
});

test('a hero named in the draft is shown with their phase, and offers Restart & play', () => {
  const m = pillModel(draft());
  assert.equal(m.heroId, 'luna');
  assert.equal(m.text, 'Luna · Выбор героев');
  assert.equal(m.action?.kind, 'restart');
  assert.match(m.action?.title ?? '', /применить образ Luna/);
  assert.equal(m.done, false);
  assert.equal(m.paused, true);
});

test('Dota on the menu, before a pick, has no hero and no button', () => {
  const m = pillModel(draft({ heroId: null, heroName: null, phase: null }));
  assert.equal(m.heroId, null);
  assert.equal(m.action, null);
  assert.match(m.title, /Герой появится здесь/);
});

test('once the game has the hero looks and no others, it says so and offers nothing', () => {
  const m = pillModel(draft({ applied: 'luna', appliedName: 'Luna' }));
  assert.equal(m.done, true);
  assert.equal(m.paused, false);
  assert.equal(m.action, null);
  assert.match(m.title, /больше ничей/);
});

test('after Restart & play the pill names the hero the game is built for, before Dota says anything', () => {
  // the Dota the restart started is still loading: nothing heard yet
  const loading = pillModel(state({ on: true, dotaRunning: true, applied: 'queenofpain', appliedName: 'Queen of Pain' }));
  assert.equal(loading.text, 'Queen of Pain');
  assert.equal(loading.heroId, 'queenofpain', 'with their portrait');
  assert.equal(loading.done, true);
  assert.equal(loading.paused, false, 'not "every hero is paused"');
  assert.match(loading.title, /В игре образ Queen of Pain и больше ничей/);
  // its menu: Dota is heard but names no hero
  const menu = pillModel(draft({ heroId: null, heroName: null, phase: null, applied: 'queenofpain', appliedName: 'Queen of Pain' }));
  assert.equal(menu.text, 'Queen of Pain · В меню');
  assert.equal(menu.done, true);
  // and the pause still owed is not a hero applied
  const owed = pillModel(state({ on: true, pending: true, dotaRunning: true, applied: 'queenofpain', appliedName: 'Queen of Pain' }));
  assert.equal(owed.done, false);
  assert.equal(owed.text, 'Пауза после закрытия Dota');
  // a Dota that names another hero is the swap: that hero, and the offer to restart for them
  const swapped = pillModel(draft({ applied: 'queenofpain', appliedName: 'Queen of Pain' }));
  assert.equal(swapped.heroId, 'luna');
  assert.equal(swapped.action?.kind, 'restart');
  // closed again, nothing applied: back to the paused words
  assert.equal(pillModel(state({ on: true })).text, 'Образы героев на паузе');
});

test('the Hero builder and a hero window draw again when match mode or the hero it is built for changes, and not for a phase', () => {
  const on = state({ on: true });
  assert.notEqual(matchKey(on), matchKey(state({ on: false })));
  assert.notEqual(matchKey(on), matchKey(state({ on: true, applied: 'queenofpain' })), 'Restart & play moved the pause');
  assert.equal(matchKey(state({ on: true, applied: 'queenofpain' })), matchKey(state({ on: true, applied: 'npc_dota_hero_queenofpain' })));
  assert.equal(matchKey(draft({ phase: 'DOTA_GAMERULES_STATE_HERO_SELECTION' })), matchKey(draft({ phase: 'DOTA_GAMERULES_STATE_STRATEGY_TIME', heard: true })));
});

test('a hero with nothing equipped needs no restart, unless the pause is still owed', () => {
  const quiet = pillModel(draft({ looks: 0 }));
  assert.equal(quiet.action, null);
  assert.match(quiet.title, /ничего не надето, перезапуск не нужен/);
  // match mode went on under a running Dota: the game still holds everyone's looks
  const owed = pillModel(draft({ looks: 0, pending: true }));
  assert.equal(owed.action?.kind, 'restart');
  assert.match(owed.action?.title ?? '', /поставит на паузу образы всех героев/);
  // and a game that holds another hero's looks needs the restart too, for them to come off
  assert.equal(pillModel(draft({ looks: 0, applied: 'axe', appliedName: 'Axe' })).action?.kind, 'restart');
});

test('Restart & play shows each step and holds the switch, and asks to end a Dota that will not close', () => {
  for (const [step, words] of [['closing', 'Закрываю Dota…'], ['building', 'Применяю образ Luna…'], ['starting', 'Запускаю Dota…']] as const) {
    const m = pillModel(draft({ step, applied: 'luna', appliedName: 'Luna' }));
    assert.equal(m.text, words);
    assert.equal(m.busy, true);
    assert.equal(m.action, null, 'no second press while it runs');
  }
  const stuck = pillModel(draft({ step: 'force', applied: 'luna', appliedName: 'Luna' }));
  assert.equal(stuck.action?.kind, 'force');
  assert.equal(stuck.busy, false);
  assert.match(stuck.warn ?? '', /5 секунд/);
});

test('Dota states are shown in words, and one nobody listed as Dota named it', () => {
  assert.equal(phaseWords(null), 'В меню');
  assert.equal(phaseWords('DOTA_GAMERULES_STATE_HERO_SELECTION'), 'Выбор героев');
  assert.equal(phaseWords('DOTA_GAMERULES_STATE_STRATEGY_TIME'), 'Стратегия');
  assert.equal(phaseWords('DOTA_GAMERULES_STATE_SOMETHING_NEW'), 'something new');
  assert.equal(phaseWords('weird'), 'weird');
});

test('the toast after a build names the hero and the seconds', () => {
  assert.equal(builtWords({ heroName: 'Luna', ms: 2450 }), 'Образ Luna применён за 2.5 с');
});

test('a slot names its heroes as the Rust hold does (schema/match_hold.rs)', () => {
  assert.deepEqual(slotHeroes('item:luna:head'), ['luna']);
  assert.deepEqual(slotHeroes('item:axe+lina:weapon'), ['axe', 'lina']);
  assert.deepEqual(slotHeroes('item:npc_dota_hero_axe:head'), ['axe']);
  assert.deepEqual(slotHeroes('item::courier'), []);
  assert.deepEqual(slotHeroes('hud'), []);
});

test('a hero look is held while match mode is on, and a look of no hero never is', () => {
  const on = state({ on: true });
  assert.equal(heldSlot('item:axe:head', null), false);
  assert.equal(heldSlot('item:axe:head', state()), false);
  assert.equal(heldSlot('item:axe:head', on), true);
  assert.equal(heldSlot('item:luna+axe:weapon', on), true);
  assert.equal(heldSlot('item::courier', on), false);
  assert.equal(heldSlot('hud', on), false);
});

test('the hero the game is built for is not held, and every other hero still is (match_hold.rs held)', () => {
  const luna = state({ on: true, applied: 'luna' });
  assert.equal(heldSlot('item:luna:head', luna), false, 'the hero played');
  assert.equal(heldSlot('item:luna+axe:weapon', luna), false, 'an item of hers that another hero shares');
  assert.equal(heldSlot('item:axe:head', luna), true);
  assert.equal(heldSlot('item::courier', luna), false);
  // a name the way the game spells it
  assert.equal(heldSlot('item:luna:head', state({ on: true, applied: 'npc_dota_hero_luna' })), false);
  // off, whoever was applied, holds nothing
  assert.equal(heldSlot('item:axe:head', state({ on: false, applied: 'luna' })), false);
});

const timed = (over: Partial<MatchState> = {}): MatchState => state({ on: true, seen: true, listening: true, now: 1_000_000, ...over });

test('a wait is told as minutes and seconds, and never below zero', () => {
  assert.equal(clock(27_000), '0:27');
  assert.equal(clock(26_100), '0:27', 'a started second counts');
  assert.equal(clock(180_000), '3:00');
  assert.equal(clock(65_000), '1:05');
  assert.equal(clock(-5_000), '0:00');
});

test('the dialog counts down the wait for Dota to start, under the button that gives it up', () => {
  const s = timed({ applied: 'luna', appliedName: 'Luna', revertAt: 1_027_000 });
  assert.equal(waitLines(s, 1_000_000).revert, 'Вернётся на паузу через 0:27');
  assert.equal(waitLines(s, 1_020_000).revert, 'Вернётся на паузу через 0:07');
  assert.equal(refreshButton(s), 'enabled');
  // no wait under way: no line
  assert.equal(waitLines(timed({ applied: 'luna' }), 1_000_000).revert, null);
});

test('the dialog counts down to Force close only while Dota is asked to close', () => {
  const closing = timed({ step: 'closing', applied: 'luna', closeAt: 1_005_000 });
  assert.equal(waitLines(closing, 1_001_000).close, 'Жду, пока Dota закроется, принудительное закрытие через 0:04');
  assert.equal(refreshButton(closing), 'disabled', 'no giving up from under a restart');
  assert.equal(waitLines({ ...closing, step: 'force' }, 1_001_000).close, null);
  assert.equal(waitLines({ ...closing, step: 'building' }, 1_001_000).close, null);
});

test('a stopwatch counts the seconds gone, and a countdown the seconds left', () => {
  assert.equal(elapsed(26_900), '0:26', 'a second counts once it is over');
  assert.equal(elapsed(65_000), '1:05');
  assert.equal(elapsed(-3_000), '0:00');
});

test('the restart line is there all the time: the stopwatch while it runs, then what the last one took', () => {
  const running = timed({ restartAt: 1_000_000 - 12_500 });
  assert.equal(waitLines(running, 1_000_000).restart, 'Перезапуск идёт: 0:12');
  const done = timed({ lastRestart: { result: 'done', ms: 38_400 } });
  assert.equal(waitLines(done, 1_000_000).restart, 'Последний перезапуск: 0:38');
  assert.equal(waitLines(timed({ lastRestart: { result: 'noStart', ms: 0 } }), 0).restart, 'Последний перезапуск: Dota не запустилась');
  assert.equal(waitLines(timed({ lastRestart: { result: 'unfinished', ms: 0 } }), 0).restart, 'Последний перезапуск: не завершён');
  // one under way wins over the one before it; no restart yet says nothing
  assert.equal(waitLines(timed({ restartAt: 999_000, lastRestart: { result: 'done', ms: 5_000 } }), 1_000_000).restart, 'Перезапуск идёт: 0:01');
  assert.equal(waitLines(timed(), 0).restart, null);
});

test('with match mode off nothing is counted and there is no button', () => {
  const off = state({ now: 1_000_000, revertAt: 1_027_000, closeAt: 1_005_000, restartAt: 990_000, lastRestart: { result: 'done', ms: 1 }, applied: 'luna' });
  assert.deepEqual(waitLines(off, 1_000_000), { close: null, revert: null, restart: null });
  assert.equal(refreshButton(off), 'hidden');
  assert.equal(waitLines(null, 0).revert, null);
  assert.equal(refreshButton(null), 'hidden');
  // on, but no hero's looks to give up: the button stays, so the section does not come and go
  assert.equal(refreshButton(timed()), 'disabled');
});
