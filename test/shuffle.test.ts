/* Shuffle for the looks from the game (src/shuffle.ts): what a roll puts on, when it may roll at all,
 * and what turns it off. A real library in a temp folder; the game's table is a few lines of text. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { Library } from '../src/library.ts';
import { createBackgroundBuilds } from '../src/background-builds.ts';
import { createShuffle, type ShuffleDeps } from '../src/shuffle.ts';
import { fixture as matchFixture, listening, post, say, tick, waitFor, HERO_SELECTION, IN_PROGRESS } from './helpers/match-fixture.ts';

const item = (id: string, name: string, slot: string) => `
\t\t"${id}"
\t\t{
\t\t\t"name"\t\t"${name}"
\t\t\t"prefab"\t\t"${slot}"
\t\t\t"item_slot"\t\t"${slot}"
\t\t\t"visuals"
\t\t\t{
\t\t\t\t"asset_modifier"\t\t"1"
\t\t\t}
\t\t}`;

const table = (items: string[]) => `"items_game"\n{\n\t"items"\n\t{${items.join('')}\n\t}\n}\n`;

const COURIERS = [item('10', 'Donkey', 'courier'), item('11', 'Baby Roshan', 'courier'), item('12', 'Golem', 'courier')];
const WEATHER = [item('20', 'Snow', 'weather'), item('21', 'Rain', 'weather')];

function stand(t: TestContext, { settings = {}, items = [...COURIERS, ...WEATHER] as string[] } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-shuffle-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const library = new Library(dir);
  const store = new Map<string, unknown>(Object.entries({ dotaGamePath: dir, schemaPatch: true, shuffle: {}, ...settings }));
  const s = {
    library, store, builds: 0, sent: [] as string[], log: [] as string[],
    text: table(items),
    blocked: null as { error: string } | null,
    restarting: null as { error: string } | null,
    modsOff: false,
    busy: false,
    /** what the shuffle asked to be called when a build starts or ends */
    onBusy: [] as (() => void)[],
    /** a look picked by hand, as the window picks one */
    pick(slot: string, itemId: string, name = itemId) {
      for (const r of library.list()) if (r.slot === slot && r.enabled !== false) library.setEnabled(r.id, false);
      const dormant = library.list().find((r) => r.slot === slot && r.itemId === itemId);
      if (dormant) return library.update(dormant.id, { enabled: true });
      const rec = library.add({ name, categoryId: 'cosmetic', files: [] });
      return library.update(rec.id, { slot, itemId });
    },
    on: (slot: string) => library.list().find((r) => r.slot === slot && r.enabled !== false)?.itemId ?? null,
    rows: (slot: string) => library.list().filter((r) => r.slot === slot),
    list(slot: string, ...ids: string[]) {
      for (const id of ids) shuffle.member(`slot:${slot}`, id, true);
      shuffle.setSwitch(`slot:${slot}`, true);
    },
    /** Dota runs, and then closes by itself */
    session() { shuffle.opened(); return shuffle.closed(true); },
  };
  const settingsStub = {
    get: (k: string) => store.get(k) ?? null,
    set: (k: string, v: unknown) => { store.set(k, JSON.parse(JSON.stringify(v))); },
  } as unknown as ShuffleDeps['settings'];
  const deps: ShuffleDeps = {
    settings: settingsStub,
    library,
    schemaService: {
      vanilla: () => s.text,
      pickCosmetic: ((slot: string, id: string | number, name: string) => s.pick(slot, String(id), name)) as never,
      wearLook: (() => ({ applied: 0, picks: 0 })) as never,
      refreshInBackground: (async () => { s.builds++; return { ok: true }; }) as never,
      busy: () => s.busy,
      onBusy: (fn: () => void) => { s.onBusy.push(fn); },
    },
    blocked: () => s.blocked,
    modsOff: () => s.modsOff,
    restarting: () => s.restarting,
    send: (channel, what) => { s.sent.push(what ? `${channel} ${what}` : channel); },
    log: (m) => { s.log.push(m); },
    random: () => 0,
  };
  const shuffle = createShuffle(deps);
  return Object.assign(s, { shuffle });
}

/** How many groups a roll changed. */
const rolled = async (answer: Promise<object>) => (await answer as { rolled?: number }).rolled;

test('a close of Dota puts another look from the list on, and never the one that is on', (t) => {
  const s = stand(t);
  s.pick('courier', '10', 'Donkey');
  s.list('courier', '10', '11', '12');
  let worn = '10';
  for (let i = 0; i < 20; i++) {
    assert.equal(s.session(), true);
    const next = String(s.on('courier'));
    assert.notEqual(next, worn);
    assert.ok(['10', '11', '12'].includes(next));
    worn = next;
  }
  assert.equal(s.rows('courier').length, 1, 'one row in My mods after twenty rolls');
  assert.equal(s.builds, 0, "the close's build is match mode's");
  assert.equal(s.sent.length, 20, 'and the window is told each time');
});

test('a row switched off for the look a roll lands on does not stay as a second row of it', (t) => {
  const s = stand(t);
  s.pick('courier', '11', 'Baby Roshan');
  s.pick('courier', '10', 'Donkey');
  s.list('courier', '10', '11');
  s.session();
  assert.deepEqual(s.rows('courier').map((r) => [r.itemId, r.enabled !== false, r.name]), [['11', true, 'Baby Roshan']]);
});

test('a category with nothing on gets its first look at the next close', (t) => {
  const s = stand(t);
  s.list('weather', '20', '21');
  assert.equal(s.session(), true);
  assert.equal(s.on('weather'), '20');
});

test('nothing rolls until Dota has been seen open: the app says closed at its start and at a reload', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11');
  assert.equal(s.shuffle.closed(true), false);
  assert.equal(s.shuffle.closed(true), false);
  assert.equal(s.on('courier'), '10');
  s.shuffle.opened();
  assert.equal(s.shuffle.closed(true), true);
  assert.equal(s.shuffle.closed(true), false, 'and once for that game');
});

test("Restart & play's own close rolls nothing, and ends what was seen open", (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11');
  s.shuffle.opened();
  assert.equal(s.shuffle.closed(false), false);
  assert.equal(s.shuffle.closed(true), false, 'a reload afterwards is not the end of a game');
  assert.equal(s.on('courier'), '10');
});

test('a category whose shuffle is off keeps its look, and so does one with fewer than two looks listed', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.pick('weather', '20');
  s.list('courier', '10', '11');
  s.shuffle.setSwitch('slot:courier', false);
  s.list('weather', '20');
  assert.equal(s.session(), false);
  assert.equal(s.on('courier'), '10');
  assert.equal(s.on('weather'), '20');
  assert.ok(s.log.some((l) => l.includes('slot:weather skipped, fewer than two')));
});

test('looks the game no longer has are dropped from the list', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11', '999');
  assert.equal(s.session(), true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'].ids, ['10', '11']);
});

test('a game whose table lists nothing for the category empties no list', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11');
  s.text = table(WEATHER);
  assert.equal(s.session(), false);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['10', '11'], on: true });
});

test('a table that cannot be read leaves the look and the list, and says so in the log', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11');
  Object.defineProperty(s, 'text', { get() { throw new Error('pak01 is missing'); } });
  assert.equal(s.session(), false);
  assert.equal(s.on('courier'), '10');
  assert.ok(s.log.some((l) => l.includes('pak01 is missing')));
});

test('a look put on by hand turns the shuffle off and keeps the list', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11');
  s.pick('courier', '12');
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['10', '11'], on: false });
  s.pick('courier', '10');
  assert.equal(s.shuffle.state().groups['slot:courier'].on, false, 'going back to the old look does not switch it on again');
  assert.equal(s.session(), false);
});

test('a look put on by hand is left alone even if Dota closes before the window has looked', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11');
  s.pick('courier', '12');
  assert.equal(s.session(), false);
  assert.equal(s.on('courier'), '12');
});

test('a look taken off by hand turns the shuffle off', (t) => {
  const s = stand(t);
  const rec = s.pick('courier', '10');
  s.list('courier', '10', '11');
  s.library.removeRecord(rec!.id);
  assert.equal(s.session(), false);
  assert.equal(s.on('courier'), null);
});

test('switching the shuffle on again takes whatever is on now as its start', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11');
  s.pick('courier', '12');
  s.shuffle.state();
  s.shuffle.setSwitch('slot:courier', true);
  assert.equal(s.session(), true);
  assert.equal(s.on('courier'), '10');
});

test('a close rolls nothing with the mods off, the looks switched off remotely, or no game folder', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11');
  s.modsOff = true;
  assert.equal(s.session(), false);
  s.modsOff = false;
  s.blocked = { error: 'switched off' };
  assert.equal(s.session(), false);
  s.blocked = null;
  s.store.delete('dotaGamePath');
  assert.equal(s.session(), false);
  assert.equal(s.on('courier'), '10');
  assert.ok(s.log.filter((l) => l.startsWith('shuffle: not rolled:')).length === 3, s.log.join('\n'));
});

test('looks from the game are not rolled while the item table is off', (t) => {
  const s = stand(t, { settings: { schemaPatch: false } });
  s.pick('courier', '10');
  s.list('courier', '10', '11');
  assert.equal(s.session(), false);
  assert.ok(s.log.some((l) => l.includes('the item table is off')));
});

test('ReShuffle rolls every category that is shuffling and builds once', async (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.pick('weather', '20');
  s.list('courier', '10', '11');
  s.list('weather', '20', '21');
  assert.equal(await rolled(s.shuffle.roll()), 2);
  assert.equal(s.on('courier'), '11');
  assert.equal(s.on('weather'), '21');
  assert.equal(s.builds, 1);
});

test('ReShuffle with nothing to roll asks for no build', async (t) => {
  const s = stand(t);
  assert.equal(await rolled(s.shuffle.roll()), 0);
  assert.equal(s.builds, 0);
});

test('ReShuffle refuses while Dota is open, a restart is under way, the mods are off or a build runs', async (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11');
  const refused = async (why: RegExp) => {
    assert.match(String(s.shuffle.state().refusal), why);
    const r = await s.shuffle.roll();
    assert.match(String((r as { error?: string }).error), why);
    assert.equal(s.on('courier'), '10');
    assert.equal(s.builds, 0);
  };
  s.blocked = { error: 'Dota is open' };
  await refused(/Dota is open/);
  s.blocked = null;
  s.restarting = { error: 'a restart is under way' };
  await refused(/a restart is under way/);
  s.restarting = null;
  s.modsOff = true;
  await refused(/.+/);
  s.modsOff = false;
  s.busy = true;
  await refused(/.+/);
  s.busy = false;
  assert.equal(s.shuffle.state().refusal, null);
});

test('only a category or a hero can have a list', (t) => {
  const s = stand(t);
  for (const group of ['slot:items', 'slot:item:axe:head', 'courier', 'slot:', 'other:x', 'hero:axe', 'hero:item:axe:head', 'hero:']) {
    assert.ok('error' in s.shuffle.member(group, '10', true), group);
    assert.ok('error' in s.shuffle.setSwitch(group, true), group);
  }
  assert.deepEqual(s.shuffle.state().groups, {});
});

test('a settings file edited into nonsense reads as no lists', (t) => {
  const s = stand(t, { settings: { shuffle: { 'slot:courier': null, 'slot:weather': { ids: 'all' }, junk: { ids: ['1'], on: true } } } });
  assert.deepEqual(s.shuffle.state().groups, {});
});

// ---------- with match mode, which owns the moment Dota closes ----------

function withMatch(settings: Record<string, unknown> = {}) {
  const f = matchFixture({ settings });
  const told: string[] = [];
  let changes = true;
  f.deps.shuffle = {
    opened: () => { told.push('open'); },
    closed: (normal, midMatch) => {
      told.push(!normal ? 'close by the app' : midMatch ? 'close mid-match' : 'close');
      return normal && !midMatch && changes;
    },
  };
  return Object.assign(f, { shuffleTold: told, nothingToRoll: () => { changes = false; } });
}

test('a close that rolled a look is built once, with match mode off', async () => {
  const f = withMatch();
  try {
    f.set(true);
    f.set(false);
    assert.deepEqual(f.shuffleTold, ['open', 'close']);
    assert.equal(f.builds, 1);
  } finally { await f.done(); }
});

test('a close that rolled nothing asks for no build', async () => {
  const f = withMatch();
  try {
    f.nothingToRoll();
    f.set(true);
    f.set(false);
    assert.equal(f.builds, 0);
  } finally { await f.done(); }
});

test("the roll shares the build that takes a match's hero off", async () => {
  const f = withMatch({ matchMode: true, matchHero: 'luna' });
  try {
    f.set(true);
    f.set(false);
    assert.equal(f.builds, 1);
    assert.equal(f.setting('matchHero'), null);
  } finally { await f.done(); }
});

test('Restart & play closing Dota is told as the app closing it', async () => {
  const f = withMatch({ matchMode: true, matchPlanned: true, matchPlanHeroes: ['luna'] });
  try {
    f.set(true);
    const close = f.deps.closeDota;
    f.deps.closeDota = async (force) => { await close(force); f.set(false); };
    await f.mode.restart(false);
    for (let i = 0; i < 100 && f.launches === 0; i++) await tick();
    assert.equal(f.launches, 1);
    assert.deepEqual(f.shuffleTold, ['open', 'close by the app']);
    assert.equal(f.builds, 1, "the restart's own build and no other");
  } finally { await f.done(); }
});

// ---------- a close in the middle of a match ----------

test('a close in the middle of a match rolls nothing, and the next one does', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11');
  s.shuffle.opened();
  assert.equal(s.shuffle.closed(true, true), false);
  assert.equal(s.on('courier'), '10');
  assert.ok(s.log.includes('shuffle: not rolled: Dota closed in the middle of a match'));
  assert.equal(s.session(), true);
  assert.equal(s.on('courier'), '11');
});

const POST_GAME = 'DOTA_GAMERULES_STATE_POST_GAME';
const REAL = '8012345678';

for (const [when, phase, matchId, told] of [
  ['in a match', IN_PROGRESS, REAL, 'close mid-match'],
  ['in the draft', HERO_SELECTION, REAL, 'close mid-match'],
  ['on the post-game screen', POST_GAME, REAL, 'close'],
  ['in a game with no match id', IN_PROGRESS, '', 'close'],
  ['in a game with a zero match id', IN_PROGRESS, '0', 'close'],
] as const) {
  test(`match mode tells a close ${when} as "${told}"`, async () => {
    const f = withMatch();
    try {
      await f.mode.setEnabled(true);
      f.set(true);
      await say(f, 'luna', phase, matchId);
      f.set(false);
      assert.deepEqual(f.shuffleTold, ['open', told]);
    } finally { await f.done(); }
  });
}

test('back in the menu after a match, a close is one to shuffle at', async () => {
  const f = withMatch();
  try {
    await f.mode.setEnabled(true);
    f.set(true);
    await say(f, 'luna', IN_PROGRESS);
    const { port, token } = listening(f);
    await post(port, { provider: { name: 'Dota 2', appid: 570 }, auth: { token } });
    await waitFor('the menu', async () => (await f.mode.state(false)).phase === null);
    f.set(false);
    assert.deepEqual(f.shuffleTold, ['open', 'close']);
  } finally { await f.done(); }
});

test('a second crash before Dota has said anything is still the middle of the match', async () => {
  const f = withMatch();
  try {
    await f.mode.setEnabled(true);
    f.set(true);
    await say(f, 'luna', IN_PROGRESS);
    f.set(false);
    f.set(true);
    f.set(false);
    assert.deepEqual(f.shuffleTold, ['open', 'close mid-match', 'open', 'close mid-match']);
  } finally { await f.done(); }
});

test('with match mode switched off, a match it heard of earlier holds nothing back', async () => {
  const f = withMatch();
  try {
    await f.mode.setEnabled(true);
    f.set(true);
    await say(f, 'luna', IN_PROGRESS);
    await f.mode.setEnabled(false);
    f.set(false);
    assert.deepEqual(f.shuffleTold, ['open', 'close']);
  } finally { await f.done(); }
});

test('match mode still unpauses and builds after a close in the middle of a match', async () => {
  const f = withMatch({ matchHero: 'luna' });
  try {
    await f.mode.setEnabled(true);
    f.set(true);
    await say(f, 'luna', IN_PROGRESS);
    f.set(false);
    assert.deepEqual(f.shuffleTold, ['open', 'close mid-match']);
    assert.equal(f.setting('matchHero'), null);
    assert.equal(f.builds, 1);
  } finally { await f.done(); }
});

// ---------- what the window is told, since it asks only when something has happened ----------

test('ReShuffle answers with the lists as they are once its build has ended', async (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11');
  assert.deepEqual(await s.shuffle.roll(), { ok: true, rolled: 1, groups: { 'slot:courier': { ids: ['10', '11'], on: true } }, refusal: null });
});

test('a refused ReShuffle answers with what refused it, for the button to grey with', async (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11');
  s.blocked = { error: 'Dota is open' };
  assert.equal((await s.shuffle.roll() as { refusal?: string }).refusal, 'Dota is open');
});

test('the window is told when a build starts and when it ends, whoever asked for the build', async (t) => {
  const s = stand(t);
  const builds = createBackgroundBuilds(function* () { return { ok: true }; }, () => {});
  assert.equal(s.onBusy.length, 1);
  builds.onBusy(s.onBusy[0]);
  const first = builds.inBackground();
  assert.deepEqual(s.sent, ['shuffle:changed refusal'], 'it started');
  const second = builds.inBackground();
  assert.equal(s.sent.length, 1, 'a second build behind the first is the same wait');
  await Promise.all([first, second]);
  assert.deepEqual(s.sent, ['shuffle:changed refusal', 'shuffle:changed refusal'], 'it ended');
  const third = builds.inBackground();
  builds.cancel();
  await third;
  assert.equal(s.sent.length, 4, 'and a cancelled one ends too');
  await builds.settled();
  assert.equal(s.sent.length, 4);
});

// ---------- Shuffle all and Clear all ----------

test('Shuffle all on a category with nothing equipped puts one of its looks on at once', async (t) => {
  const s = stand(t);
  assert.equal(await rolled(s.shuffle.fill('slot:weather', ['20', '21'])), 1);
  assert.equal(s.on('weather'), '20');
  assert.equal(s.builds, 1);
  assert.deepEqual(s.shuffle.state().groups['slot:weather'], { ids: ['20', '21'], on: true }, 'and the look it put on is not taken for a hand pick');
});

test('Shuffle all on a category with a look equipped touches nothing', async (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  assert.equal(await rolled(s.shuffle.fill('slot:courier', ['10', '11', '12'])), 0);
  assert.equal(s.on('courier'), '10');
  assert.equal(s.builds, 0);
  assert.equal(s.shuffle.state().groups['slot:courier'].on, true);
});

test('Shuffle all where ReShuffle could not run keeps the list without an error, and the close equips one', async (t) => {
  const s = stand(t);
  s.blocked = { error: 'Dota is open' };
  const answer = await s.shuffle.fill('slot:weather', ['20', '21']);
  assert.equal((answer as { error?: string }).error, undefined);
  assert.equal(s.on('weather'), null);
  assert.equal(s.builds, 0);
  assert.equal(s.shuffle.state().groups['slot:weather'].on, true);
  s.blocked = null;
  assert.equal(s.session(), true);
  assert.equal(s.on('weather'), '20');
});

test('only a category or a hero can be filled', async (t) => {
  const s = stand(t);
  assert.ok('error' in await s.shuffle.fill('nonsense', ['10']));
  assert.deepEqual(s.shuffle.state().groups, {});
});

test('every look goes into a list in one go, and a look already there is not there twice', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.shuffle.member('slot:courier', '11', true);
  s.shuffle.member('slot:courier', ['10', '11', '12'], true);
  s.shuffle.setSwitch('slot:courier', true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['11', '10', '12'], on: true });
  assert.equal(s.session(), true);
});

test('clearing a list switches its shuffle off, and flagging looks again does not switch it back on', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11', '12');
  s.shuffle.member('slot:courier', ['10', '11', '12'], false);
  assert.equal(s.shuffle.state().groups['slot:courier'], undefined);
  s.shuffle.member('slot:courier', ['10', '11'], true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['10', '11'], on: false });
  assert.equal(s.session(), false);
  assert.equal(s.on('courier'), '10');
});

test('unflagging down to one look switches the shuffle off, and flagging another starts it again', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11', '12');
  s.shuffle.member('slot:courier', ['11', '12'], false);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['10'], on: false });
  s.shuffle.member('slot:courier', '11', true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['10', '11'], on: true });
});

// ---------- a look flagged from its card, into a list too short to shuffle ----------

test('the first look flagged brings the equipped one into the list with it, and the shuffle starts', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.shuffle.member('slot:courier', '11', true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['11', '10'], on: true });
  assert.equal(s.session(), true);
  assert.equal(s.on('courier'), '11');
});

test('the equipped look comes in with the first look only: taken out, it does not come back with the next', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.shuffle.member('slot:courier', '11', true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['11', '10'], on: true });
  s.shuffle.member('slot:courier', '10', false);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['11'], on: false });
  s.shuffle.member('slot:courier', '12', true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['11', '12'], on: true });
});

test('a list with one look in it takes the next look without the equipped one', (t) => {
  const s = stand(t);
  s.shuffle.member('slot:courier', '11', true);
  s.pick('courier', '10');
  s.shuffle.member('slot:courier', '12', true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['11', '12'], on: true });
});

test('the equipped look flagged by itself is one look in a list, and nothing starts', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.shuffle.member('slot:courier', '10', true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['10'], on: false });
  s.shuffle.member('slot:courier', '11', true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['10', '11'], on: true });
});

test('a look added to a list of two or more starts a shuffle that was off, without bringing the equipped look in', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.shuffle.member('slot:courier', ['11', '12'], true);
  s.shuffle.member('slot:courier', '13', true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['11', '12', '13'], on: true });
});

test('a shuffle the player switched off starts again with the next look added, and can be switched off again', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11', '12');
  s.shuffle.setSwitch('slot:courier', false);
  s.shuffle.member('slot:courier', '13', true);
  assert.equal(s.shuffle.state().groups['slot:courier'].on, true);
  s.shuffle.setSwitch('slot:courier', false);
  assert.equal(s.shuffle.state().groups['slot:courier'].on, false, 'and it stays off until another is added');
});

test('switched off and cut down to one look, a look added starts it again', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', '10', '11');
  s.shuffle.setSwitch('slot:courier', false);
  s.shuffle.member('slot:courier', '11', false);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['10'], on: false });
  s.shuffle.member('slot:courier', '12', true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['10', '12'], on: true });
});

test('the equipped look added to a list that already has another starts the shuffle', (t) => {
  const s = stand(t);
  s.shuffle.member('slot:courier', '11', true);
  s.pick('courier', '10');
  s.shuffle.member('slot:courier', '10', true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['11', '10'], on: true });
});

test('with nothing equipped one look is only flagged, and the second starts the shuffle', (t) => {
  const s = stand(t);
  s.shuffle.member('slot:courier', '11', true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['11'], on: false });
  s.shuffle.member('slot:courier', '12', true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['11', '12'], on: true });
  assert.equal(s.session(), true, 'and the next close gives the empty category a look');
});

test('a list given whole starts nothing, whatever its size', (t) => {
  const s = stand(t);
  s.shuffle.member('slot:courier', ['11', '12', '13'], true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['11', '12', '13'], on: false });
});

test('looks given as a list are kept as given', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.shuffle.member('slot:courier', ['11'], true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['11'], on: false });
});

test('a look unflagged brings nothing in with it', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.shuffle.member('slot:courier', ['11'], true);
  s.shuffle.member('slot:courier', '11', false);
  assert.equal(s.shuffle.state().groups['slot:courier'], undefined);
});

test('a flag starts no shuffle of looks from the game while the item table is off', (t) => {
  const s = stand(t, { settings: { schemaPatch: false } });
  s.pick('courier', '10');
  s.shuffle.member('slot:courier', '11', true);
  assert.deepEqual(s.shuffle.state().groups['slot:courier'], { ids: ['11'], on: false });
});

test("a category's own ReShuffle rolls that category and no other", async (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.pick('weather', '20');
  s.list('courier', '10', '11');
  s.list('weather', '20', '21');
  assert.equal(await rolled(s.shuffle.roll('slot:weather')), 1);
  assert.equal(s.on('weather'), '21');
  assert.equal(s.on('courier'), '10');
  assert.equal(s.builds, 1);
  assert.equal(await rolled(s.shuffle.roll('slot:terrain')), 0);
  assert.ok('error' in await s.shuffle.roll('nonsense'));
  assert.equal(s.builds, 1);
});
