/* Shuffle for a hero's saved looks (src/shuffle-roll.ts), worn through the Hero builder's own wearLook. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { Library } from '../src/library.ts';
import { asBuilt } from '../src/match-hold.ts';
import { createCosmetics } from '../src/schema-cosmetics.ts';
import { createShuffle, type ShuffleDeps } from '../src/shuffle.ts';

/** How many groups a roll changed. */
const rolled = async (answer: Promise<object>) => (await answer as { rolled?: number }).rolled;

const AXE = 'item:axe:';
const LUNA = 'item:luna:';

const look = (id: string, hero: string, ...pieces: [string, string][]) => ({
  id, hero, name: id, at: 0, picks: pieces.map(([slot, itemId]) => ({ slot: hero + slot, itemId, name: itemId })),
});

const LOOKS = [
  look('red', AXE, ['head', '101'], ['weapon', '102']),
  look('blue', AXE, ['head', '201'], ['weapon', '202']),
  look('gold', AXE, ['head', '301']),
  look('night', LUNA, ['head', '401']),
  look('day', LUNA, ['head', '501']),
];

function stand(t: TestContext, settings: Record<string, unknown> = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-shuffle-hero-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const library = new Library(dir);
  const store = new Map<string, unknown>(Object.entries({ dotaGamePath: dir, schemaPatch: false, shuffle: {}, itemLooks: LOOKS, ...settings }));
  const stub = {
    get: (k: string) => store.get(k) ?? null,
    set: (k: string, v: unknown) => { store.set(k, JSON.parse(JSON.stringify(v))); },
  } as unknown as ShuffleDeps['settings'];
  const cosmetics = createCosmetics({ library, settings: stub, gamePath: () => null, vanilla: () => '', refresh: () => {} });
  const log: string[] = [];
  const shuffle = createShuffle({
    settings: stub, library,
    schemaService: {
      vanilla: () => '',
      pickCosmetic: cosmetics.pickCosmetic,
      wearLook: cosmetics.wearLook,
      refreshInBackground: (async () => ({ ok: true })) as never,
      busy: () => false,
      onBusy: () => {},
    },
    blocked: () => null, modsOff: () => false, restarting: () => null,
    send: () => {}, log: (m) => { log.push(m); }, random: () => 0,
  });
  const byId = (id: string) => LOOKS.find((l) => l.id === id)!;
  return {
    library, store, shuffle, log,
    /** a saved look put on by hand */
    wear: (id: string) => cosmetics.wearLook(byId(id).hero, byId(id).picks),
    worn: (hero: string) => library.list().filter((r) => r.enabled !== false && r.slot?.startsWith(hero)).map((r) => `${r.slot!.slice(hero.length)}:${r.itemId}`).sort().join(' '),
    list(hero: string, ...ids: string[]) {
      for (const id of ids) shuffle.member(`hero:${hero}`, id, true);
      shuffle.setSwitch(`hero:${hero}`, true);
    },
    session() { shuffle.opened(); return shuffle.closed(true); },
  };
}

test('a close of Dota wears another of the looks in the list, and never the one that is on', (t) => {
  const s = stand(t);
  s.wear('red');
  s.list(AXE, 'red', 'blue', 'gold');
  let worn = s.worn(AXE);
  for (let i = 0; i < 12; i++) {
    assert.equal(s.session(), true);
    assert.notEqual(s.worn(AXE), worn);
    worn = s.worn(AXE);
    assert.ok(['head:101 weapon:102', 'head:201 weapon:202', 'head:301'].includes(worn), worn);
  }
});

test('a look with fewer pieces takes the rest off, as wearing it by hand does', (t) => {
  const s = stand(t);
  s.wear('red');
  s.list(AXE, 'red', 'gold');
  s.session();
  assert.equal(s.worn(AXE), 'head:301');
});

test('a hero with nothing equipped gets a look from the list at the next close, as a category does', (t) => {
  const s = stand(t);
  s.list(AXE, 'red', 'blue');
  assert.equal(s.session(), true);
  assert.equal(s.worn(AXE), 'head:101 weapon:102');
  assert.equal(s.shuffle.state().groups['hero:item:axe:'].on, true);
});

test('Shuffle all on a hero with nothing equipped puts one of the looks on at once', async (t) => {
  const s = stand(t);
  await s.shuffle.fill(`hero:${AXE}`, ['red', 'blue', 'gold']);
  assert.equal(s.worn(AXE), 'head:101 weapon:102');
  assert.equal(s.shuffle.state().groups['hero:item:axe:'].on, true);
});

test('Shuffle all on a hero with a saved look equipped touches nothing', async (t) => {
  const s = stand(t);
  s.wear('blue');
  await s.shuffle.fill(`hero:${AXE}`, ['red', 'blue', 'gold']);
  assert.equal(s.worn(AXE), 'head:201 weapon:202');
});

test('a saved look flagged while the hero wears another brings the one they wear in, and the shuffle starts', (t) => {
  const s = stand(t);
  s.wear('gold');
  s.shuffle.member(`hero:${AXE}`, 'blue', true);
  assert.deepEqual(s.shuffle.state().groups['hero:item:axe:'], { ids: ['blue', 'gold'], on: true });
});

test('the saved look a hero wears comes in with the first look only: taken out, it does not come back with the next', (t) => {
  const s = stand(t);
  s.wear('gold');
  s.shuffle.member(`hero:${AXE}`, 'blue', true);
  assert.deepEqual(s.shuffle.state().groups['hero:item:axe:'], { ids: ['blue', 'gold'], on: true });
  s.shuffle.member(`hero:${AXE}`, 'gold', false);
  assert.deepEqual(s.shuffle.state().groups['hero:item:axe:'], { ids: ['blue'], on: false });
  s.shuffle.member(`hero:${AXE}`, 'red', true);
  assert.deepEqual(s.shuffle.state().groups['hero:item:axe:'], { ids: ['blue', 'red'], on: true });
});

test('a saved look flagged while the hero wears an outfit that was never saved is only flagged, and the second starts the shuffle', (t) => {
  const s = stand(t);
  const rec = s.library.add({ name: 'belt', categoryId: 'cosmetic', files: [] });
  s.library.update(rec.id, { slot: `${AXE}belt`, itemId: '999' });
  s.shuffle.member(`hero:${AXE}`, 'blue', true);
  assert.deepEqual(s.shuffle.state().groups['hero:item:axe:'], { ids: ['blue'], on: false });
  s.shuffle.member(`hero:${AXE}`, 'gold', true);
  assert.deepEqual(s.shuffle.state().groups['hero:item:axe:'], { ids: ['blue', 'gold'], on: true });
});

test('a bare hero with a look flagged gets the second one, and the shuffle starts', (t) => {
  const s = stand(t);
  s.shuffle.member(`hero:${AXE}`, 'red', true);
  s.shuffle.member(`hero:${AXE}`, 'blue', true);
  assert.deepEqual(s.shuffle.state().groups['hero:item:axe:'], { ids: ['red', 'blue'], on: true });
  assert.equal(s.session(), true);
  assert.equal(s.worn(AXE), 'head:101 weapon:102');
});

test('Shuffle all on a hero with a single item equipped, and no saved look, touches nothing', async (t) => {
  const s = stand(t);
  const rec = s.library.add({ name: 'belt', categoryId: 'cosmetic', files: [] });
  s.library.update(rec.id, { slot: `${AXE}belt`, itemId: '999' });
  await s.shuffle.fill(`hero:${AXE}`, ['red', 'blue']);
  assert.equal(s.worn(AXE), 'belt:999');
});

test('everything taken off a hero switches their shuffle off, and they stay bare', (t) => {
  const s = stand(t);
  s.wear('red');
  s.list(AXE, 'red', 'blue');
  for (const r of s.library.list()) s.library.removeRecord(r.id);
  assert.equal(s.session(), false);
  assert.equal(s.worn(AXE), '');
  assert.equal(s.shuffle.state().groups['hero:item:axe:'].on, false);
});

test('a look put on by hand switches the shuffle off and keeps the list', (t) => {
  const s = stand(t);
  s.wear('red');
  s.list(AXE, 'red', 'blue');
  s.wear('gold');
  assert.deepEqual(s.shuffle.state().groups['hero:item:axe:'], { ids: ['red', 'blue'], on: false });
  assert.equal(s.session(), false);
  assert.equal(s.worn(AXE), 'head:301');
});

test('a saved look that was deleted drops out of the list', (t) => {
  const s = stand(t);
  s.wear('red');
  s.list(AXE, 'red', 'blue', 'gold');
  s.store.set('itemLooks', LOOKS.filter((l) => l.id !== 'gold'));
  assert.deepEqual(s.shuffle.state().groups['hero:item:axe:'].ids, ['red', 'blue']);
});

test('one look left in the list is nothing to shuffle', (t) => {
  const s = stand(t);
  s.wear('red');
  s.list(AXE, 'red');
  assert.equal(s.session(), false);
  assert.equal(s.worn(AXE), 'head:101 weapon:102');
});

test('each hero rolls from their own list, and a hero with no list is left alone', async (t) => {
  const s = stand(t);
  s.wear('red');
  s.wear('night');
  s.list(AXE, 'red', 'blue');
  assert.equal(await rolled(s.shuffle.roll()), 1);
  assert.equal(s.worn(AXE), 'head:201 weapon:202');
  assert.equal(s.worn(LUNA), 'head:401');
  s.list(LUNA, 'night', 'day');
  assert.equal(await rolled(s.shuffle.roll()), 2);
  assert.equal(s.worn(LUNA), 'head:501');
});

test("a hero's items go in without the item table, so their shuffle does not wait for it", (t) => {
  const s = stand(t, { schemaPatch: false });
  s.wear('red');
  s.list(AXE, 'red', 'blue');
  assert.equal(s.session(), true);
});

test('a hero match mode has paused is shuffled in the library and stays out of the build until it lets go', async (t) => {
  const s = stand(t, { matchMode: true, matchHero: 'luna' });
  s.wear('red');
  s.list(AXE, 'red', 'blue');
  assert.equal(await rolled(s.shuffle.roll()), 1);
  assert.equal(s.worn(AXE), 'head:201 weapon:202', 'the new look is the one equipped');
  const settings = { get: (k: string) => s.store.get(k) };
  const inBuild = () => asBuilt(s.library.list(), settings).filter((r) => r.enabled !== false && r.slot?.startsWith(AXE)).length;
  assert.equal(inBuild(), 0, 'and none of it is built while Luna is the match hero');
  s.store.set('matchHero', null);
  assert.equal(inBuild(), 2, 'it is all built once match mode lets go');
});

test("all of a hero's saved looks go into the list in one go, and clearing them switches the shuffle off", (t) => {
  const s = stand(t);
  s.wear('red');
  s.shuffle.member(`hero:${AXE}`, ['red', 'blue', 'gold'], true);
  s.shuffle.setSwitch(`hero:${AXE}`, true);
  assert.deepEqual(s.shuffle.state().groups['hero:item:axe:'], { ids: ['red', 'blue', 'gold'], on: true });
  s.shuffle.member(`hero:${AXE}`, ['red', 'blue', 'gold'], false);
  assert.equal(s.shuffle.state().groups['hero:item:axe:'], undefined);
  assert.equal(s.session(), false);
  assert.equal(s.worn(AXE), 'head:101 weapon:102', 'and what is equipped stays');
});
