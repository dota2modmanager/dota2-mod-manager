/* "Plan to play as" (src/match-plan.ts) and the heads-up notification (src/match-notify.ts). The Tauri
 * build's owner_match_plan_tests.rs and owner_match_notify_tests.rs, ported. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { wanted, type Facts } from '../src/match-watch.ts';
import { fixture, say, tick, waitFor, HERO_SELECTION, IN_PROGRESS, STRATEGY, type Fixture } from './helpers/match-fixture.ts';

const idle = (f: Fixture) => async () => (await f.mode.state(false)).step === null;

test('a hero planned with Dota closed is built for at once, and no Dota is started', async () => {
  const f = fixture({ settings: { matchMode: true } });
  try {
    const answered = await f.mode.plan('luna');
    assert.equal(answered.step, 'planning');
    assert.ok(f.mode.restarting()?.error, 'Play waits while a plan builds');
    await waitFor('the build', async () => (await idle(f)()) && f.builds > 0);
    assert.deepEqual(f.setting('matchPlanHeroes'), ['luna']);
    assert.equal(f.setting('matchPlanned'), true);
    assert.equal(f.launches, 0);
    assert.equal(f.mode.restarting(), null);
    // clearing it builds every hero again and says nothing ended
    await f.mode.plan(null);
    await waitFor('the build', async () => (await idle(f)()) && f.builds > 1);
    assert.deepEqual(f.setting('matchPlanHeroes'), []);
    assert.equal(f.setting('matchPlanEnded'), null);
  } finally { await f.done(); }
});

test('a plan is refused with Dota open, with match mode off, and for what is no hero', async () => {
  const off = fixture();
  const open = fixture({ running: true, settings: { matchMode: true } });
  try {
    assert.equal(typeof (await off.mode.plan('luna')).error, 'string');
    assert.equal(typeof (await open.mode.plan('luna')).error, 'string');
    assert.equal(typeof (await open.mode.plan('../luna')).error, 'string');
    assert.equal(typeof (await open.mode.plan(42)).error, 'string');
    assert.equal(off.builds + open.builds, 0);
  } finally { await off.done(); await open.done(); }
});

test('a plan keeps up to five heroes, drops repeats, and all end when Dota closes', async () => {
  const f = fixture({ settings: { matchMode: true } });
  try {
    assert.equal(typeof (await f.mode.plan(['a', 'b', 'c', 'd', 'e', 'f'])).error, 'string', 'six is too many');
    await f.mode.plan(['npc_dota_hero_luna', 'axe', 'luna']);
    await waitFor('the build', idle(f));
    assert.deepEqual(f.setting('matchPlanHeroes'), ['luna', 'axe']);
    const s = await f.mode.state(false);
    assert.deepEqual(s.appliedNames, ['Luna', 'Axe']);
    f.set(true);
    f.set(false);
    assert.deepEqual(f.setting('matchPlanEnded'), ['luna', 'axe']);
    assert.equal(f.setting('matchPlanned'), false);
    // the note stays until the player presses Play
    f.mode.played();
    assert.equal(f.setting('matchPlanEnded'), null);
  } finally { await f.done(); }
});

test('Restart & play keeps a planned hero when Dota reports none, and replaces the plan for another', async () => {
  const f = fixture({ settings: { matchMode: true } });
  try {
    await f.mode.plan('luna');
    await waitFor('the build', idle(f));
    f.set(true);
    await f.mode.restart(false);
    await waitFor('the restart', async () => (await idle(f)()) && f.launches > 0);
    assert.deepEqual(f.setting('matchPlanHeroes'), ['luna'], 'the plan stays');
    f.dota = true;
    await f.mode.setEnabled(true);
    await say(f, 'axe', HERO_SELECTION);
    await f.mode.restart(false);
    await waitFor('the restart', async () => (await idle(f)()) && f.launches > 1);
    assert.equal(f.setting('matchHero'), 'axe');
    assert.deepEqual(f.setting('matchPlanHeroes'), []);
    assert.equal(f.setting('matchPlanned'), false);
  } finally { await f.done(); }
});

test('the stock-others switch is kept, and rebuilds only while a plan is on', async () => {
  const f = fixture({ settings: { matchMode: true } });
  try {
    await f.mode.setPlanStock(true);
    assert.equal(f.setting('matchPlanStockOthers'), true);
    assert.equal(f.builds, 0, 'no plan: nothing to build');
    await f.mode.plan('luna');
    await waitFor('the build', idle(f));
    const before = f.builds;
    await f.mode.setPlanStock(false);
    assert.equal(f.builds, before + 1);
  } finally { await f.done(); }
});

test('switching match mode off forgets the plan and the note', async () => {
  const f = fixture({ settings: { matchMode: true, matchPlanEnded: 'luna', matchPlanned: true, matchPlanHeroes: ['axe'] } });
  try {
    await f.mode.setEnabled(false);
    assert.equal(f.setting('matchPlanEnded'), null);
    assert.equal(f.setting('matchPlanned'), false);
    assert.deepEqual(f.setting('matchPlanHeroes'), []);
  } finally { await f.done(); }
});

const due = (over: Partial<Facts> = {}): Facts => ({
  on: true, notify: true, running: true, step: null, phase: HERO_SELECTION, hero: 'luna',
  applied: [], pending: false, others: 1, told: false, ...over,
});

test('the heads-up is due for a hero picked in the draft whose restart the pill offers', () => {
  assert.equal(wanted(due()), true);
  assert.equal(wanted(due({ phase: STRATEGY })), true);
  for (const off of [{ on: false }, { notify: false }, { running: false }, { step: 'closing' as const }, { phase: IN_PROGRESS },
    { hero: null }, { told: true }, { applied: ['luna'] }, { others: 0 }]) {
    assert.equal(wanted(due(off)), false, JSON.stringify(off));
  }
  assert.equal(wanted(due({ others: 0, applied: ['axe'] })), true, 'another hero still in the game');
});

test('a hero named in the draft is told once per match, and taken down when Dota closes', async () => {
  const f = fixture({ running: true, settings: { matchNotify: true } });
  try {
    f.pick('item:axe:head');
    await f.mode.setEnabled(true);
    await say(f, 'luna', HERO_SELECTION);
    assert.equal(f.shown.length, 1);
    assert.ok(f.shown[0]!.includes('Luna') || f.shown[0]!.includes('Луна'));
    await say(f, 'luna', STRATEGY);
    assert.equal(f.shown.length, 1, 'not again for the same match');
    // a swap renames the one on screen
    await say(f, 'lina', STRATEGY);
    assert.equal(f.renamed.length, 1);
    f.set(false);
    assert.equal(f.hidden, 1);
  } finally { await f.done(); }
});

test('nothing is shown with the switch off, after the draft, or with the app in front', async () => {
  const f = fixture({ running: true });
  try {
    f.pick('item:axe:head');
    await f.mode.setEnabled(true);
    await say(f, 'luna', HERO_SELECTION);
    assert.equal(f.shown.length, 0, 'switch off');
    await f.mode.setNotify(true);
    await say(f, 'luna', IN_PROGRESS, '2');
    assert.equal(f.shown.length, 0, 'past the draft');
    f.showing = false;
    await say(f, 'luna', HERO_SELECTION, '3');
    assert.equal(f.shown.length, 0, 'the app is in front');
  } finally { await f.done(); }
});

test('it stays until a little after the player spawns, and switching it off takes it down', async () => {
  const f = fixture({ running: true, settings: { matchNotify: true } });
  try {
    f.pick('item:axe:head');
    await f.mode.setEnabled(true);
    await say(f, 'luna', HERO_SELECTION);
    await say(f, 'luna', IN_PROGRESS);
    assert.equal(f.hidden, 0, 'still up just after the spawn');
    await waitFor('it to go', () => f.hidden === 1);
    await say(f, 'luna', HERO_SELECTION, 'next');
    assert.equal(f.shown.length, 2, 'a new match is told again');
    await f.mode.setNotify(false);
    assert.equal(f.hidden, 2);
    await tick(50);
  } finally { await f.done(); }
});
