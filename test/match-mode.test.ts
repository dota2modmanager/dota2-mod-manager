/* Match mode against a Dota that runs and one that does not (src/match-mode.ts): a pak is never built
 * under a running game, what Dota reports is taken in, and the file for Dota comes and goes with the
 * switch. The Tauri build's crates/mm-core/src/owner/owner_match_tests.rs, ported. */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';

import { FILE_NAME } from '../src/match-gsi.ts';
import { fixture, listening, post, report, say, tick, HERO_SELECTION, STRATEGY } from './helpers/match-fixture.ts';

test('switching it on builds nothing, and off under a running Dota waits for it to close', async () => {
  const f = fixture({ running: true });
  try {
    const on = await f.mode.setEnabled(true);
    assert.equal(on.on, true);
    assert.equal(on.pending, false, 'nothing is held back');
    assert.equal(f.builds, 0);
    assert.ok(f.cfg(), 'the file for Dota is written');
    assert.ok(fs.readdirSync(path.join(f.game, 'dota', 'cfg', 'gamestate_integration')).includes(FILE_NAME));
    await f.mode.setEnabled(false);
    assert.equal(f.builds, 0, 'off with no hero: nothing to build');
    assert.equal(f.cfg(), null, 'and the file is gone again');
    // switched off while a hero narrows the build under a running Dota: the looks come back when it closes
    await f.mode.setEnabled(true);
    f.store.set('matchHero', 'luna');
    const off = await f.mode.setEnabled(false);
    assert.equal(off.on, false);
    assert.equal(off.pending, true);
    assert.equal(off.applied, 'luna', 'the running game still has her build');
    assert.equal(f.builds, 0, 'no build was asked for under a running game');
    assert.equal(f.setting('schemaPending'), true, 'the next Play or start builds it');
    f.set(false);
    assert.equal(f.builds, 1, 'Dota closes: the build it waited for is asked for, once');
    const after = await f.mode.state(false);
    assert.equal(after.pending, false);
    assert.equal(after.applied, null);
    f.set(false);
    assert.equal(f.builds, 1, 'a second close has nothing owed');
    assert.equal(f.last()?.seen, true);
  } finally { await f.done(); }
});

test('with Dota closed a build is asked for only when a hero was narrowing it', async () => {
  const f = fixture();
  try {
    await f.mode.setEnabled(true);
    await f.mode.setEnabled(false);
    assert.equal(f.builds, 0);
    await f.mode.setEnabled(true);
    f.store.set('matchHero', 'luna');
    await f.mode.setEnabled(false);
    assert.equal(f.builds, 1, 'off with a hero narrowing the build: every look is built again');
    assert.equal(f.setting('matchHero'), null);
  } finally { await f.done(); }
});

test('Dota opening owes nothing and changes nothing; the dialog is seen once the mode was turned on', async () => {
  const f = fixture();
  try {
    f.set(true);
    assert.equal(f.builds, 0);
    assert.equal(f.told('match:changed').length, 0);
    f.set(false);
    assert.equal((await f.mode.state(false)).seen, false, 'a fresh install has not seen it');
    assert.equal((await f.mode.setEnabled(false)).seen, false, 'turning it off first is not turning it on');
    assert.equal((await f.mode.setEnabled(true)).seen, true);
    assert.equal((await f.mode.setEnabled(false)).seen, true, 'and it stays seen');
  } finally { await f.done(); }
});

test('the file names the port the listener got and the token, and goes with the switch', async () => {
  const f = fixture();
  try {
    const on = await f.mode.setEnabled(true);
    assert.equal(on.listening, true);
    assert.equal(on.error, null);
    const { port, token } = listening(f);
    const text = f.cfg()!;
    assert.ok(text.includes(`http://127.0.0.1:${port}/`), 'it names the port');
    assert.ok(text.includes(token));
    assert.ok(!text.includes('"player"'), "never the player's section");
    const off = await f.mode.setEnabled(false);
    assert.equal(off.listening, false);
    assert.equal(f.cfg(), null);
    assert.ok(fs.statSync(path.join(f.game, 'dota', 'cfg', 'gamestate_integration')).isDirectory(), 'the folder stays');
    // the port is let go of before it answers
    await new Promise<void>((resolve, reject) => {
      const s = net.createServer().once('error', reject).listen(port, '127.0.0.1', () => s.close(() => resolve()));
    });
  } finally { await f.done(); }
});

test("a report with the token names the hero, and one without is not Dota's", async () => {
  const f = fixture();
  try {
    await f.mode.setEnabled(true);
    const { port, token } = listening(f);
    assert.equal(await post(port, report('not-the-token', 'axe', HERO_SELECTION)), 200);
    await tick(100);
    assert.equal((await f.mode.state(false)).heard, false);
    await say(f, 'luna', HERO_SELECTION);
    const s = await f.mode.state(false);
    assert.equal(s.heroName, 'Luna');
    const told = f.told('match:changed').length;
    await post(port, report(token, 'luna', HERO_SELECTION));
    await tick(100);
    assert.equal(f.told('match:changed').length, told, 'the same match said again is not news');
    await say(f, 'luna', STRATEGY);
    f.set(false);
    assert.equal((await f.mode.state(false)).heard, false, 'what Dota said ends with it');
  } finally { await f.done(); }
});

test('a file written under a running Dota is owed a restart until Dota reads it', async () => {
  const f = fixture({ running: true });
  try {
    assert.equal((await f.mode.setEnabled(true)).restart, true, 'Dota reads the file only when it starts');
    await say(f, 'luna', HERO_SELECTION);
    assert.equal((await f.mode.state(false)).restart, false, 'a report at all means it read the file');
  } finally { await f.done(); }
});

test('a game folder that is not set still turns it on, the pill says why, and the refresh tries again', async () => {
  const f = fixture({ game: false });
  try {
    const on = await f.mode.setEnabled(true);
    assert.equal(on.on, true);
    assert.equal(typeof on.error, 'string');
    assert.equal(on.listening, false);
    f.store.set('dotaGamePath', f.game);
    await tick(60);
    const s = await f.mode.state(true);
    assert.equal(s.error, null, 'set up once the folder is there');
    assert.equal(s.listening, true);
    assert.ok(f.cfg());
  } finally { await f.done(); }
});

test("two switches at once open one listener, and the file names it", async () => {
  const f = fixture();
  try {
    await Promise.all([f.mode.setEnabled(true), f.mode.setEnabled(true)]);
    assert.ok(f.cfg()!.includes(`:${listening(f).port}/`));
    assert.equal(f.log.filter((l) => l.includes('listening on')).length, 1);
  } finally { await f.done(); }
});

test("when Dota closes any other way the hero's looks come off, and the plan's end is noted", async () => {
  const f = fixture({ running: true, settings: { matchMode: true, matchHero: 'luna' } });
  try {
    f.set(false);
    assert.equal(f.setting('matchHero'), null);
    assert.equal(f.builds, 1);
    assert.equal(f.setting('matchPlanEnded'), 'luna');
    assert.equal(f.last()?.planEndedName, 'Luna');
  } finally { await f.done(); }
});

test("a hero left over from a match is let go at the app's start, and stays while Dota still runs", async () => {
  const gone = fixture({ settings: { matchMode: true, matchHero: 'luna' } });
  const runs = fixture({ running: true, settings: { matchMode: true, matchHero: 'luna' } });
  try {
    await gone.mode.start();
    assert.equal(gone.setting('matchHero'), null);
    assert.equal(gone.builds, 1);
    assert.ok(gone.cfg(), 'and the file is put right');
    await runs.mode.start();
    assert.equal(runs.setting('matchHero'), 'luna');
    assert.equal(runs.builds, 0);
  } finally { await gone.done(); await runs.done(); }
});

test('an app that starts with match mode off and a hero left lets it go when no Dota runs', async () => {
  const f = fixture({ settings: { matchMode: false, matchHero: 'luna' } });
  try {
    await f.mode.start();
    assert.equal(f.setting('matchHero'), null);
    assert.equal(f.builds, 1);
  } finally { await f.done(); }
});

test('removing everything takes the file out, stops the listener and turns the mode off', async () => {
  const f = fixture();
  try {
    await f.mode.setEnabled(true);
    f.store.set('matchHero', 'luna');
    await f.mode.removedEverything();
    assert.equal(f.cfg(), null);
    assert.equal(f.setting('matchMode'), false);
    assert.equal(f.setting('matchHero'), null);
    const s = f.last()!;
    assert.equal(s.on, false);
    assert.equal(s.listening, false);
  } finally { await f.done(); }
});

test("a hero whose restart was cut short is not trusted at the app's start", async () => {
  const f = fixture({ running: true, settings: { matchMode: true, matchHero: 'luna', matchBuilding: true } });
  try {
    await f.mode.start();
    assert.equal(f.setting('matchHero'), null);
    assert.equal(f.setting('schemaPending'), true, 'Dota runs: built once it closes');
    assert.equal(f.setting('matchPlanEnded'), null, 'and no note that a plan ended');
  } finally { await f.done(); }
});

