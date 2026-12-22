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

const { pillModel, phaseWords, builtWords, compactHeroNames, switchClick, needsLaunchFlag, launchFlagState, flagSection, clock, waitLines } = await import('../renderer/shell/match-pill.ts');
const { slotHeroes, heldSlot, matchKey, appliedIds } = await import('../renderer/shell/match-state.ts');

const state = (over: Partial<MatchState> = {}): MatchState => ({
  on: false, pending: false, seen: false, listening: false, error: null, flag: null, restart: false, heard: false,
  phase: null, heroId: null, heroName: null, applied: null, appliedName: null, planEnded: null, planEndedName: null,
  looks: 0, others: 0, step: null, dotaRunning: false, silent: false, ...over,
}) as MatchState;
/** match mode on and Dota running, as it is in a draft */
const draft = (over: Partial<MatchState> = {}): MatchState => state({
  on: true, seen: true, listening: true, dotaRunning: true, heard: true,
  phase: 'DOTA_GAMERULES_STATE_HERO_SELECTION', heroId: 'luna', heroName: 'Luna', looks: 2, others: 1, ...over,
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
  // turned on again under the same Dota, with a hero's narrowing still in the game: it comes off when Dota closes
  assert.equal(pillModel(state({ on: true, seen: true, pending: true, dotaRunning: true })).text, 'Снятие паузы после закрытия Dota');
});

test('while "Plan to play as" is new, an off pill opens the dialog first, and the click after that turns it on', () => {
  // a player who has long had match mode off would otherwise never open the dialog that holds it
  const seen = pillModel(state({ seen: true }), true);
  assert.equal(seen.explain, true);
  assert.equal(seen.title, 'Матч-режим: нажми, чтобы узнать подробности, нажми ещё раз, чтобы включить.');
  assert.deepEqual(switchClick(seen, false), { turn: null, open: true });
  assert.deepEqual(switchClick(seen, true), { turn: true, open: true });
  // once the dialog has been opened it is not new, and the pill turns match mode on at a click again
  assert.equal(pillModel(state({ seen: true }), false).explain, false);
  assert.deepEqual(switchClick(pillModel(state({ seen: true }), false), false), { turn: true, open: false });
  // on, a click on the switch turns it off whatever is new: the dialog opens from the words
  const on = pillModel(state({ on: true, seen: true }), true);
  assert.equal(on.explain, false);
  assert.deepEqual(switchClick(on, false), { turn: false, open: false });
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

test('the launch option section is there with match mode off, out of reach and saying nothing of Steam', () => {
  for (const s of [null, state(), state({ flag: true }), state({ flag: false })]) {
    assert.equal(flagSection(s), 'off', 'a player sees what match mode adds before turning it on');
  }
  assert.equal(flagSection(state({ on: true, flag: false })), 'missing');
  assert.equal(flagSection(state({ on: true, flag: true })), 'found');
  assert.equal(flagSection(state({ on: true, flag: null })), null, 'on and Steam unreadable: no section, as before');
});

test('after the first time one click turns match mode on or off and the dialog is left as it was', () => {
  const off = pillModel(state({ seen: true }));
  const on = pillModel(state({ on: true, seen: true }));
  assert.deepEqual(switchClick(off, false), { turn: true, open: false }, 'no dialog for a player who has seen it');
  assert.deepEqual(switchClick(off, true), { turn: true, open: true }, 'one the player opened stays');
  assert.deepEqual(switchClick(on, false), { turn: false, open: false });
  assert.deepEqual(switchClick(on, true), { turn: false, open: true });
});

test('on, outside a match, the words wait for the hero: every look is on, so no pause icon, and an arrow to the dialog', () => {
  const m = pillModel(state({ on: true, listening: true }));
  assert.equal(m.on, true);
  assert.equal(m.text, 'Жду твоего героя');
  assert.match(m.title, /остаются включёнными/);
  assert.equal(m.paused, false);
  assert.equal(m.chevron, true);
  assert.equal(m.pending, false);
  assert.equal(m.action, null, 'nothing to press while Dota is closed');
  assert.equal(m.warn, null);
});

test('on with a hero still narrowing the game under a running Dota, the words say the looks come back after it closes', () => {
  const m = pillModel(state({ on: true, pending: true }));
  assert.equal(m.text, 'Снятие паузы после закрытия Dota');
  assert.equal(m.pending, true);
  assert.equal(m.paused, false);
  assert.match(m.title, /образы вернутся, когда ты её закроешь/);
});

test('a file written under a running Dota offers the restart that makes Dota read it', () => {
  const m = pillModel(state({ on: true, pending: true, dotaRunning: true, restart: true }));
  assert.equal(m.action?.kind, 'restart');
  assert.equal(m.action?.label, 'Перезапустить и играть');
  assert.match(m.title, /прочитает его только при следующем запуске/);
  assert.equal(m.text, 'Снятие паузы после закрытия Dota', 'and the looks still come back after Dota closes');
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

test('detection that could not be set up is said by the warning, and the waiting words stay', () => {
  const m = pillModel(state({ on: true, error: 'Порты заняты' }));
  assert.equal(m.warn, 'Порты заняты');
  assert.equal(m.text, 'Жду твоего героя');
});

test('a hero named in the draft is shown with their phase, and offers Restart & play', () => {
  const m = pillModel(draft());
  assert.equal(m.heroId, 'luna');
  assert.equal(m.text, 'Luna · Выбор героев');
  assert.equal(m.action?.kind, 'restart');
  assert.match(m.action?.title ?? '', /применить образ Luna/);
  assert.equal(m.done, false);
  assert.equal(m.paused, false, 'nothing is paused until the restart');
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
  assert.equal(owed.text, 'Снятие паузы после закрытия Dota');
  // a Dota that names another hero is the swap: that hero, and the offer to restart for them
  const swapped = pillModel(draft({ applied: 'queenofpain', appliedName: 'Queen of Pain' }));
  assert.equal(swapped.heroId, 'luna');
  assert.equal(swapped.action?.kind, 'restart');
  // closed again, nothing applied: back to the waiting words
  assert.equal(pillModel(state({ on: true })).text, 'Жду твоего героя');
});

test('the Hero builder and a hero window draw again when match mode or the hero it is built for changes, and not for a phase', () => {
  const on = state({ on: true });
  assert.notEqual(matchKey(on), matchKey(state({ on: false })));
  assert.notEqual(matchKey(on), matchKey(state({ on: true, applied: 'queenofpain' })), 'Restart & play moved the pause');
  assert.equal(matchKey(state({ on: true, applied: 'queenofpain' })), matchKey(state({ on: true, applied: 'npc_dota_hero_queenofpain' })));
  assert.equal(matchKey(draft({ phase: 'DOTA_GAMERULES_STATE_HERO_SELECTION' })), matchKey(draft({ phase: 'DOTA_GAMERULES_STATE_STRATEGY_TIME', heard: true })));
});

test('a restart is offered only when it would change what the game has', () => {
  // no other hero's looks are on, and none of a hero's is in the game: nothing to pause
  const quiet = pillModel(draft({ others: 0 }));
  assert.equal(quiet.action, null);
  assert.match(quiet.title, /Образов других героев нет/);
  // a hero with nothing of their own equipped still needs it when other heroes' looks are on
  assert.equal(pillModel(draft({ looks: 0, others: 2 })).action?.kind, 'restart');
  // a looks of the previous hero is in the game: the restart for this one takes it out
  assert.equal(pillModel(draft({ others: 0, applied: 'axe', appliedName: 'Axe' })).action?.kind, 'restart');
  // and so does a narrowing that is still owed to come off
  assert.equal(pillModel(draft({ others: 0, pending: true })).action?.kind, 'restart');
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

/** match mode on, Dota closed, and the plan for Luna ended with its close */
const ended = (over: Partial<MatchState> = {}): MatchState => state({
  on: true, seen: true, listening: true, planEnded: 'luna', planEndedName: 'Luna', ...over,
});

test('a plan that ended with Dota closing is told, with the hero greyed, until the player chooses or presses Play', () => {
  const m = pillModel(ended());
  assert.equal(m.text, 'План завершён');
  assert.equal(m.heroId, 'luna', 'her portrait stays, and the pill draws it greyed');
  assert.equal(m.ended, true);
  assert.equal(m.done, false, 'no tick: the game no longer has her');
  assert.equal(m.paused, false);
  assert.equal(m.chevron, true, 'the words still open the dialog, where the hero is chosen again');
  assert.match(m.title, /^План для Luna завершён\. Выбери героя/, 'true whether Dota closed while the app was open or before it started');
  // a Dota started from Steam, and one that is listening, change nothing about it
  assert.equal(pillModel(ended({ dotaRunning: true })).text, 'План завершён');
  assert.equal(pillModel(ended({ dotaRunning: true, heard: true, phase: null })).ended, true);
});

test('the note that a plan ended gives way to a hero Dota names, a hero applied, a pause owed, and match mode off', () => {
  // Dota names a hero: the hero is shown, in colour, and no restart is hidden by the note
  const named = pillModel(ended({ dotaRunning: true, heard: true, phase: 'DOTA_GAMERULES_STATE_HERO_SELECTION', heroId: 'axe', heroName: 'Axe', looks: 1, others: 1 }));
  assert.equal(named.text, 'Axe · Выбор героев');
  assert.equal(named.ended, false);
  assert.equal(named.heroId, 'axe');
  assert.equal(named.action?.kind, 'restart');
  // a hero is applied again (chosen or restarted for): the note is not drawn over it
  const applied = pillModel(ended({ applied: 'axe', appliedName: 'Axe' }));
  assert.equal(applied.text, 'Axe');
  assert.equal(applied.ended, false);
  // the looks are still to come off under a running Dota: that is what the pill says
  assert.equal(pillModel(ended({ pending: true, dotaRunning: true })).ended, false);
  // off, there is nothing to say about a hero
  assert.equal(pillModel(ended({ on: false })).ended, false);
  assert.equal(pillModel(state()).ended, false);
});

test('a hero chosen with Dota closed is shown while it is built, and so is putting every hero back', () => {
  const building = pillModel(state({ on: true, seen: true, step: 'planning', applied: 'luna', appliedName: 'Luna' }));
  assert.equal(building.text, 'Применяю предметы Luna…');
  assert.equal(building.busy, true);
  assert.equal(building.heroId, 'luna');
  assert.equal(building.action, null);
  assert.match(building.title, /Dota остаётся закрытой/, 'no Dota is started by a choice');
  const back = pillModel(state({ on: true, seen: true, step: 'planning' }));
  assert.equal(back.text, 'Возвращаю всё на место…');
  assert.equal(back.busy, true);
});

test('a hero chosen before Dota starts is shown like one a restart applied, and a report of another offers the restart', () => {
  const chosen = pillModel(state({ on: true, seen: true, applied: 'luna', appliedName: 'Luna' }));
  assert.equal(chosen.text, 'Luna');
  assert.equal(chosen.done, true);
  assert.equal(chosen.ended, false);
  // the one Dota names is the one chosen: nothing to restart for
  assert.equal(pillModel(draft({ applied: 'luna', appliedName: 'Luna' })).action, null);
  // another: the restart is offered, as it is for any hero the game was not built for
  assert.equal(pillModel(draft({ heroId: 'axe', heroName: 'Axe', applied: 'luna', appliedName: 'Luna' })).action?.kind, 'restart');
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

test('no look is held outside a match, whether match mode is on or off', () => {
  for (const s of [null, state(), state({ on: true })]) {
    assert.equal(heldSlot('item:axe:head', s), false);
    assert.equal(heldSlot('item:luna+axe:weapon', s), false);
  }
});

test('a look of no hero is never held', () => {
  const luna = state({ on: true, applied: 'luna' });
  assert.equal(heldSlot('item::courier', luna), false);
  assert.equal(heldSlot('hud', luna), false);
});

test('the hero the game is built for is not held, and every other hero still is (match_hold.rs held)', () => {
  const luna = state({ on: true, applied: 'luna' });
  assert.equal(heldSlot('item:luna:head', luna), false, 'the hero played');
  assert.equal(heldSlot('item:luna+axe:weapon', luna), false, 'an item of hers that another hero shares');
  assert.equal(heldSlot('item:axe:head', luna), true);
  assert.equal(heldSlot('item::courier', luna), false);
  // a name the way the game spells it
  assert.equal(heldSlot('item:luna:head', state({ on: true, applied: 'npc_dota_hero_luna' })), false);
  // switched off under a running Dota that still has her build: the pauses stay until it closes
  assert.equal(heldSlot('item:axe:head', state({ on: false, applied: 'luna', pending: true })), true);
  assert.equal(heldSlot('item:luna:head', state({ on: false, applied: 'luna', pending: true })), false);
  // and with no hero applied (the game's build is every look), off holds nothing
  assert.equal(heldSlot('item:axe:head', state({ on: false })), false);
});

const timed = (over: Partial<MatchState> = {}): MatchState => state({ on: true, seen: true, listening: true, now: 1_000_000, ...over });

test('a wait is told as minutes and seconds, and never below zero', () => {
  assert.equal(clock(27_000), '0:27');
  assert.equal(clock(26_100), '0:27', 'a started second counts');
  assert.equal(clock(180_000), '3:00');
  assert.equal(clock(65_000), '1:05');
  assert.equal(clock(-5_000), '0:00');
});

test('the dialog counts down the wait for Dota to start', () => {
  const s = timed({ applied: 'luna', appliedName: 'Luna', revertAt: 1_027_000 });
  assert.equal(waitLines(s, 1_000_000).revert, 'Вернётся на паузу через 0:27');
  assert.equal(waitLines(s, 1_020_000).revert, 'Вернётся на паузу через 0:07');
  // no wait under way: no line
  assert.equal(waitLines(timed({ applied: 'luna' }), 1_000_000).revert, null);
});

test('the dialog counts down to Force close only while Dota is asked to close', () => {
  const closing = timed({ step: 'closing', applied: 'luna', closeAt: 1_005_000 });
  assert.equal(waitLines(closing, 1_001_000).close, 'Жду, пока Dota закроется, принудительное закрытие через 0:04');
  assert.equal(waitLines({ ...closing, step: 'force' }, 1_001_000).close, null);
  assert.equal(waitLines({ ...closing, step: 'building' }, 1_001_000).close, null);
});

test('with match mode off nothing is counted', () => {
  const off = state({ now: 1_000_000, revertAt: 1_027_000, closeAt: 1_005_000, applied: 'luna' });
  assert.deepEqual(waitLines(off, 1_000_000), { close: null, revert: null });
  assert.equal(waitLines(null, 0).revert, null);
});

test('multi-hero plan shows first hero +N on the pill, covers every planned hero in draft, and holds only others', () => {
  assert.equal(compactHeroNames([]), '');
  assert.equal(compactHeroNames(['Luna']), 'Luna');
  assert.equal(compactHeroNames(['Luna', 'Axe', 'Lina']), 'Luna +2');

  const multi = state({
    on: true, seen: true, listening: true, planned: true,
    applied: 'luna', appliedName: 'Luna',
    appliedHeroes: ['luna', 'axe', 'lina'], appliedNames: ['Luna', 'Axe', 'Lina'],
  });
  // status bar pill before Dota starts
  const idle = pillModel(multi);
  assert.equal(idle.text, 'Luna +2');
  assert.equal(idle.heroId, 'luna');
  assert.equal(idle.done, true);
  assert.match(idle.title, /Luna, Axe, Lina/);

  // status bar pill while building the multi-hero plan
  const building = pillModel({ ...multi, step: 'planning' });
  assert.equal(building.text, 'Применяю предметы Luna +2…');
  assert.match(building.title, /Luna, Axe, Lina/);
  assert.equal(building.busy, true);

  // status bar pill on Dota menu
  const menu = pillModel({ ...multi, dotaRunning: true, heard: true, phase: null });
  assert.equal(menu.text, 'Luna +2 · В меню');
  assert.equal(menu.done, true);

  // picking any hero in the plan in draft needs no restart
  const gotAxe = pillModel(draft({
    heroId: 'axe', heroName: 'Axe',
    applied: 'luna', appliedName: 'Luna',
    appliedHeroes: ['luna', 'axe', 'lina'], appliedNames: ['Luna', 'Axe', 'Lina'],
  }));
  assert.equal(gotAxe.done, true);
  assert.equal(gotAxe.action, null);
  assert.equal(gotAxe.text, 'Axe · Выбор героев');

  // picking a hero outside the plan still offers Restart & play
  const gotPudge = pillModel(draft({
    heroId: 'pudge', heroName: 'Pudge',
    applied: 'luna', appliedName: 'Luna',
    appliedHeroes: ['luna', 'axe', 'lina'], appliedNames: ['Luna', 'Axe', 'Lina'],
  }));
  assert.equal(gotPudge.done, false);
  assert.equal(gotPudge.action?.kind, 'restart');

  // heldSlot keeps all 3 planned heroes (and slots shared with them) and holds every other hero
  assert.deepEqual(appliedIds(multi), ['luna', 'axe', 'lina']);
  assert.equal(heldSlot('item:luna:head', multi), false);
  assert.equal(heldSlot('item:axe:weapon', multi), false);
  assert.equal(heldSlot('item:lina:shoulder', multi), false);
  assert.equal(heldSlot('item:pudge+axe:weapon', multi), false);
  assert.equal(heldSlot('item:pudge:head', multi), true);
  assert.equal(heldSlot('item::courier', multi), false);

  // matchKey changes when the planned list changes
  assert.notEqual(
    matchKey(multi),
    matchKey({ ...multi, appliedHeroes: ['luna', 'axe'], appliedNames: ['Luna', 'Axe'] }),
  );

  // builtWords for multiple heroes
  assert.equal(builtWords({ heroName: 'Luna', heroNames: ['Luna', 'Axe', 'Lina'], ms: 2450 }), 'Образы Luna +2 применены за 2.5 с');

  // ended multi-hero plan lists all hero names in tooltip and keeps first portrait
  const multiEnded = pillModel(state({
    on: true, seen: true, listening: true,
    planEnded: 'luna', planEndedName: 'Luna',
    planEndedHeroes: ['luna', 'axe', 'lina'], planEndedNames: ['Luna', 'Axe', 'Lina'],
  }));
  assert.equal(multiEnded.text, 'План завершён');
  assert.equal(multiEnded.heroId, 'luna');
  assert.match(multiEnded.title, /Luna, Axe, Lina/);
});
