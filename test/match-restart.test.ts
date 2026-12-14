/* Restart & play (src/match-restart.ts): Dota closed, only the hero's looks built, Dota started again;
 * Force close for a Dota that will not close; a Dota that never starts, and a build that hangs, given
 * up. The Tauri build's crates/mm-core/src/owner/owner_match_restart_tests.rs, ported. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { fixture, say, tick, waitFor, HERO_SELECTION, type Fixture } from './helpers/match-fixture.ts';

const step = async (f: Fixture) => (await f.mode.state(false)).step;
const idle = (f: Fixture) => async () => (await step(f)) === null;

test('Restart & play closes Dota, builds the hero and starts Dota, and the close is no crash', async () => {
  const f = fixture({ running: true });
  try {
    await f.mode.setEnabled(true);
    assert.equal(f.builds, 0, 'switched on under a running Dota: nothing built yet');
    await say(f, 'luna', HERO_SELECTION);
    f.pick('item:luna:head');
    f.pick('item:axe:head');
    const s = await f.mode.state(false);
    assert.equal(s.looks, 1);
    assert.equal(s.others, 1);
    const answered = await f.mode.restart(false);
    assert.equal(answered.step, 'closing', 'the answer is the first step, the rest runs on its own');
    await waitFor('the restart', async () => (await idle(f)()) && f.launches > 0);
    assert.deepEqual(f.closed, [false], 'Dota was asked to close, once, and not forced');
    assert.equal(f.expected, 1, 'the crash watch was told the close is the app’s own');
    assert.equal(f.builds, 1);
    assert.equal(f.setting('matchHero'), 'luna', 'the build is for her');
    assert.equal(f.setting('matchBuilding'), false);
    const built = f.last('match:built')!;
    assert.equal(built.heroId, 'luna');
    assert.equal(built.heroName, 'Luna');
    assert.equal(built.error, null);
    // the game watch only now tells of the close the restart made: the match did not end
    f.mode.onRunning(false);
    assert.equal(f.setting('matchHero'), 'luna', 'her looks stay');
    // the Dota the restart started closes later, on its own: now the looks come off
    f.set(true);
    f.set(false);
    assert.equal(f.setting('matchHero'), null);
    assert.equal(f.builds, 2);
  } finally { await f.done(); }
});

test('Restart & play with no hero reported only restarts Dota when nothing is owed', async () => {
  const f = fixture({ running: true });
  try {
    await f.mode.setEnabled(true);
    await f.mode.restart(false);
    await waitFor('the restart', async () => (await idle(f)()) && f.launches > 0);
    assert.equal(f.builds, 0, 'every look is on, and the game has them');
    assert.deepEqual(f.closed, [false]);
    assert.equal(f.setting('matchHero'), null);
  } finally { await f.done(); }
});

test('Restart & play with no hero after one narrowed the build widens it again', async () => {
  const f = fixture({ running: true });
  try {
    await f.mode.setEnabled(true);
    f.store.set('matchHero', 'axe');
    await f.mode.restart(false);
    await waitFor('the restart', async () => (await idle(f)()) && f.builds > 0);
    assert.equal(f.setting('matchHero'), null);
    assert.equal(f.closed.length, 1);
  } finally { await f.done(); }
});

test('a Dota that does not close is offered Force close, and the hero stays', async () => {
  const f = fixture({ running: true, closes: false });
  try {
    await f.mode.setEnabled(true);
    await say(f, 'luna', HERO_SELECTION);
    await f.mode.restart(false);
    await waitFor('the offer to end it', async () => (await step(f)) === 'force');
    assert.equal(f.last()?.step, 'force', 'the dialog is told');
    assert.equal(f.dota, true);
    assert.equal(f.builds, 0, 'nothing is built under a game that is still open');
    await f.mode.restart(true);
    await waitFor('the end of it', async () => (await idle(f)()) && f.builds > 0);
    assert.deepEqual(f.closed, [false, true]);
    assert.equal(f.setting('matchHero'), 'luna');
    assert.equal(f.dota, false);
  } finally { await f.done(); }
});

test('a second press while the restart is closing, building or starting changes nothing', async () => {
  const f = fixture({ running: true });
  try {
    await f.mode.setEnabled(true);
    // a build that waits until let go: the restart stays at "building"
    let release = () => {};
    f.deps.build = () => new Promise((r) => { release = () => { f.builds++; r({}); }; });
    f.store.set('matchHero', 'luna');
    await f.mode.restart(false);
    await waitFor('the build', async () => (await step(f)) === 'building');
    const again = await f.mode.restart(false);
    assert.equal(again.step, 'building', 'still the same step');
    assert.deepEqual(f.closed, [false], 'Dota was not asked to close again');
    release();
    await waitFor('the restart', idle(f));
  } finally { await f.done(); }
});

test('switching match mode off while Force close is offered gives the restart up', async () => {
  const f = fixture({ running: true, closes: false });
  try {
    await f.mode.setEnabled(true);
    await say(f, 'luna', HERO_SELECTION);
    await f.mode.restart(false);
    await waitFor('the offer to end it', async () => (await step(f)) === 'force');
    assert.equal((await f.mode.setEnabled(true)).step, 'force', 'switching it on again is not a way out');
    const off = await f.mode.setEnabled(false);
    assert.equal(off.on, false);
    assert.equal(off.step, null);
    assert.equal(f.setting('matchHero'), null);
    assert.equal(f.dota, true, 'nothing was closed or built under it');
    assert.equal(f.cfg(), null);
    f.set(false);
    assert.equal(f.setting('matchHero'), null);
  } finally { await f.done(); }
});

test('Dota closing late while Force close is offered finishes the restart', async () => {
  const f = fixture({ running: true, closes: false });
  try {
    await f.mode.setEnabled(true);
    await say(f, 'luna', HERO_SELECTION);
    await f.mode.restart(false);
    await waitFor('the offer to end it', async () => (await step(f)) === 'force');
    assert.equal(f.launches, 0);
    f.set(false);
    await waitFor('the restart to go on', async () => (await idle(f)()) && f.launches > 0);
    assert.equal(f.setting('matchHero'), 'luna', 'the hero stays');
    assert.equal(f.builds, 1);
  } finally { await f.done(); }
});

test('a Dota that never starts is given up, and every look is built again', async () => {
  const f = fixture({ running: true });
  try {
    await f.mode.setEnabled(true);
    await say(f, 'luna', HERO_SELECTION);
    await f.mode.restart(false);
    await waitFor('the restart', async () => (await idle(f)()) && f.launches > 0);
    const waiting = await f.mode.state(false);
    assert.ok((waiting.revertAt as number) > (waiting.now as number), 'the wait is counted');
    assert.equal(f.setting('matchHero'), 'luna');
    await waitFor('the hero to be let go', () => f.setting('matchHero') === null);
    assert.equal((await f.mode.state(false)).revertAt, null);
    await waitFor('the build for no hero', () => f.builds === 2);
  } finally { await f.done(); }
});

test('a Dota that starts in time keeps the hero and ends the wait', async () => {
  const f = fixture({ running: true });
  try {
    await f.mode.setEnabled(true);
    await say(f, 'luna', HERO_SELECTION);
    await f.mode.restart(false);
    await waitFor('the restart', async () => (await idle(f)()) && f.launches > 0);
    f.set(true);
    assert.equal((await f.mode.state(false)).revertAt, null);
    await tick(400);
    assert.equal(f.setting('matchHero'), 'luna', 'the wait is over, nothing lets her go');
  } finally { await f.done(); }
});

test('a build that hangs ends the restart, starts no Dota and frees Play', async () => {
  const f = fixture({ running: true, build: () => new Promise(() => {}) });
  try {
    await f.mode.setEnabled(true);
    await say(f, 'luna', HERO_SELECTION);
    await f.mode.restart(false);
    await waitFor('the build', async () => (await step(f)) === 'building');
    assert.ok(f.mode.restarting()?.error, 'Play waits while it runs');
    await waitFor('the restart to end', idle(f));
    assert.equal(f.cancelled, 1, 'the build is cancelled');
    assert.equal(f.launches, 0, 'Dota is not started under a pak that may still be written');
    assert.equal(f.setting('matchHero'), null);
    assert.equal(f.setting('schemaPending'), true);
    assert.equal(f.mode.restarting(), null, 'Play is free again');
  } finally { await f.done(); }
});

test('a build that fails does not leave the hero ticked', async () => {
  const f = fixture({ running: true, build: async () => ({ error: 'no item table' }) });
  try {
    await f.mode.setEnabled(true);
    await say(f, 'luna', HERO_SELECTION);
    await f.mode.restart(false);
    await waitFor('the restart', async () => (await idle(f)()) && f.launches > 0);
    assert.equal(f.setting('matchHero'), null);
    assert.equal(f.last('match:built')?.error, 'no item table');
    assert.equal(f.setting('schemaPending'), true);
  } finally { await f.done(); }
});

test('quick presses start one restart and not several', async () => {
  const f = fixture({ running: true });
  try {
    await f.mode.setEnabled(true);
    await Promise.all([f.mode.restart(false), f.mode.restart(false), f.mode.restart(false)]);
    await waitFor('the restart', async () => (await idle(f)()) && f.launches > 0);
    assert.deepEqual(f.closed, [false]);
    assert.equal(f.launches, 1);
  } finally { await f.done(); }
});

test('Restart & play with match mode off is refused', async () => {
  const f = fixture({ running: true });
  try {
    const r = await f.mode.restart(false);
    assert.equal(typeof r.error, 'string');
    assert.deepEqual(f.closed, []);
  } finally { await f.done(); }
});
