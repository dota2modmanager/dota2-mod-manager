/* What goes back when a build is cancelled or fails (src/shuffle-undo.ts), with the app's own pieces:
 * the library, the queue of background builds and the build bar's Cancel. Only the build itself is
 * stood in for, so a test can hold it open, cancel it or make it fail. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { Library } from '../src/library.ts';
import { createBackgroundBuilds } from '../src/background-builds.ts';
import { createBuildUndo } from '../src/build-undo.ts';
import { createCosmetics } from '../src/schema-cosmetics.ts';
import { createShuffle, type ShuffleDeps } from '../src/shuffle.ts';
import { presetsService, type PresetInstaller } from '../src/presets-service.ts';
import { PAUSE } from '../src/steps.ts';
import type { BuildYield, Refreshed } from '../src/schema-build.ts';
import type { Preset } from '../src/types.ts';

const item = (id: string, slot: string) => `
\t\t"${id}"
\t\t{
\t\t\t"name"\t\t"Look ${id}"
\t\t\t"prefab"\t\t"${slot}"
\t\t\t"item_slot"\t\t"${slot}"
\t\t\t"visuals"
\t\t\t{
\t\t\t\t"asset_modifier"\t\t"1"
\t\t\t}
\t\t}`;

const TABLE = `"items_game"\n{\n\t"items"\n\t{${['20', '21', '22'].map((id) => item(id, 'weather')).join('')}${['10', '11'].map((id) => item(id, 'courier')).join('')}\n\t}\n}\n`;

const AXE = 'item:axe:';
const look = (id: string, itemId: string) => ({ id, hero: AXE, name: id, at: 0, picks: [{ slot: `${AXE}head`, itemId, name: itemId }] });

const WEATHER = 'slot:weather';
const COURIER = 'slot:courier';
const HERO = `hero:${AXE}`;

const tick = () => new Promise<void>((resolve) => setImmediate(resolve));

function stand(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-shuffle-undo-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const library = new Library(dir);
  const store = new Map<string, unknown>(Object.entries({ dotaGamePath: dir, schemaPatch: true, shuffle: {}, itemLooks: [look('red', '101'), look('blue', '201')] }));
  const settings = {
    get: (k: string) => store.get(k) ?? null,
    set: (k: string, v: unknown) => { store.set(k, JSON.parse(JSON.stringify(v))); },
  } as unknown as ShuffleDeps['settings'];

  /** the build: held open until let go, and then it writes, or fails with `fail` */
  const gate = { hold: false, fail: '' };
  let game: { mark(): void } = { mark() {} };
  const builds = createBackgroundBuilds(function* (): Generator<BuildYield, Refreshed, boolean | undefined> {
    while (gate.hold) yield PAUSE;
    if (gate.fail) return { ok: false, error: gate.fail };
    game.mark();
    return { ok: true };
  }, () => {});
  const buildUndo = createBuildUndo({
    library, settings,
    installer: { setEnabled: () => {}, masterIsOff: () => false, setMasterEnabled: () => ({ changed: 0 }) } as never,
    schema: { cancel: () => builds.cancel() },
  });
  game = buildUndo;

  const cosmetics = createCosmetics({ library, settings, gamePath: () => null, vanilla: () => '', refresh: () => {} });
  const sent: string[] = [];
  const shuffle = createShuffle({
    settings, library,
    schemaService: {
      vanilla: () => TABLE,
      pickCosmetic: cosmetics.pickCosmetic,
      wearLook: cosmetics.wearLook,
      refreshInBackground: builds.inBackground,
      busy: builds.busy,
      onBusy: builds.onBusy,
    },
    blocked: () => null, modsOff: () => false, restarting: () => null,
    send: (channel, what) => { sent.push(what ? `${channel} ${what}` : channel); },
    log: () => {}, random: () => 0,
  });

  const s = {
    library, store, settings, gate, builds, shuffle, sent, cosmetics,
    on: (slot: string) => library.list().find((r) => r.slot === slot && r.enabled !== false)?.itemId ?? null,
    groups: () => shuffle.state().groups,
    /** a look put on by hand, as the window's channel does it: the row, and then a build */
    equip(slot: string, itemId: string) {
      cosmetics.pickCosmetic(slot, itemId, itemId, '', { write: false });
      return builds.inBackground();
    },
    wear(id: string) {
      const l = [look('red', '101'), look('blue', '201')].find((x) => x.id === id)!;
      cosmetics.wearLook(AXE, l.picks, { write: false });
      return builds.inBackground();
    },
    /** a list with its shuffle on, over what is equipped */
    list(group: string, ...ids: string[]) {
      shuffle.member(group, ids, true);
      shuffle.setSwitch(group, true);
    },
    /** what is equipped now is what the game has */
    async written() {
      gate.hold = false;
      gate.fail = '';
      await builds.inBackground();
    },
    /** Cancel on the bar, as src/ipc-game.ts answers it */
    cancel: () => shuffle.cancelling(() => buildUndo.cancel()),
    /** `action` with its build held open; `during` happens while the bar is up; then Cancel */
    async cancelled<T>(action: () => Promise<T>, during: () => void | Promise<void> = () => {}) {
      gate.hold = true;
      const answer = action();
      await tick();
      // the window asks for the lists while a build runs, which is what used to switch a shuffle off
      shuffle.state();
      await during();
      shuffle.state();
      assert.equal(s.cancel().ok, true, 'there was a build to cancel');
      gate.hold = false;
      const out = await answer;
      await builds.settled();
      return out;
    },
    /** `action` with a build that fails */
    async failed<T>(action: () => Promise<T>, during: () => void | Promise<void> = () => {}) {
      gate.hold = true;
      const answer = action();
      await tick();
      shuffle.state();
      await during();
      gate.fail = 'the disk is full';
      gate.hold = false;
      const out = await answer;
      await builds.settled();
      gate.fail = '';
      return out;
    },
    /** Dota runs and closes, and the close's build as src/match-app.ts asks for it */
    close() {
      shuffle.opened();
      return shuffle.closed(true) ? shuffle.carry(builds.inBackground()) : Promise.resolve(null);
    },
  };
  return s;
}

/** Snow (20) on, and in a list with Rain (21) that is shuffling. */
async function snowShuffling(t: TestContext) {
  const s = stand(t);
  await s.equip('weather', '20');
  s.list(WEATHER, '20', '21');
  await s.written();
  return s;
}

// ---------- ReShuffle ----------

test('a cancelled ReShuffle puts the old look back, and the shuffle stays on', async (t) => {
  const s = await snowShuffling(t);
  const answer = await s.cancelled(() => s.shuffle.roll());
  assert.equal(s.on('weather'), '20');
  assert.deepEqual(s.groups()[WEATHER], { ids: ['20', '21'], on: true });
  assert.equal((answer as { cancelled?: boolean }).cancelled, true);
  assert.equal((answer as { rolled?: number }).rolled, 0, 'nothing for the window to say new looks are on about');
});

test('and it still shuffles at the next close', async (t) => {
  const s = await snowShuffling(t);
  await s.cancelled(() => s.shuffle.roll());
  await s.close();
  assert.equal(s.on('weather'), '21');
});

test('a ReShuffle whose build fails puts the old look back, and the shuffle stays on', async (t) => {
  const s = await snowShuffling(t);
  const rows = structuredClone(s.library.list());
  const answer = await s.failed(() => s.shuffle.roll());
  assert.equal((answer as { error?: string }).error, 'the disk is full');
  assert.deepEqual(s.library.list(), rows);
  assert.deepEqual(s.groups()[WEATHER], { ids: ['20', '21'], on: true });
});

test('every group one ReShuffle changed goes back together, a hero with them', async (t) => {
  const s = stand(t);
  await s.equip('weather', '20');
  await s.equip('courier', '10');
  await s.wear('red');
  s.list(WEATHER, '20', '21');
  s.list(COURIER, '10', '11');
  s.list(HERO, 'red', 'blue');
  await s.written();
  for (const how of ['cancelled', 'failed'] as const) {
    await s[how](() => s.shuffle.roll());
    assert.equal(s.on('weather'), '20', how);
    assert.equal(s.on('courier'), '10', how);
    assert.equal(s.on(`${AXE}head`), '101', how);
    for (const g of [WEATHER, COURIER, HERO]) assert.equal(s.groups()[g].on, true, `${how}: ${g}`);
  }
});

test('a category ReShuffled by its own button leaves nothing behind when its build fails', async (t) => {
  const s = await snowShuffling(t);
  await s.failed(() => s.shuffle.roll(WEATHER));
  assert.equal(s.on('weather'), '20');
  assert.deepEqual(s.groups()[WEATHER], { ids: ['20', '21'], on: true });
});

test('a ReShuffle whose build is written stays, and a later cancel of something else does not undo it', async (t) => {
  const s = await snowShuffling(t);
  await s.shuffle.roll();
  assert.equal(s.on('weather'), '21');
  await s.cancelled(() => s.equip('courier', '10'));
  assert.equal(s.on('weather'), '21');
  assert.deepEqual(s.groups()[WEATHER], { ids: ['20', '21'], on: true });
});

test('a shuffle switched on since the game was last written is still on after a cancel', async (t) => {
  const s = stand(t);
  await s.equip('weather', '20');
  await s.written();
  s.list(WEATHER, '20', '21');
  await s.cancelled(() => s.shuffle.roll());
  assert.deepEqual(s.groups()[WEATHER], { ids: ['20', '21'], on: true });
});

// ---------- Shuffle all ----------

for (const how of ['cancelled', 'failed'] as const) {
  test(`Shuffle all on a category with nothing equipped, ${how}: no list, shuffle off, nothing equipped`, async (t) => {
    const s = stand(t);
    await s.written();
    await s[how](() => s.shuffle.fill(WEATHER, ['20', '21', '22']));
    assert.equal(s.on('weather'), null);
    assert.equal(s.groups()[WEATHER], undefined);
    assert.deepEqual(s.library.list(), []);
  });

  test(`Shuffle all over a look already flagged, ${how}: the list is that one look again`, async (t) => {
    const s = stand(t);
    s.shuffle.member(WEATHER, '22', true);
    await s.written();
    await s[how](() => s.shuffle.fill(WEATHER, ['20', '21', '22']));
    assert.deepEqual(s.groups()[WEATHER], { ids: ['22'], on: false });
    assert.equal(s.on('weather'), null);
  });

  test(`Shuffle all on a hero with nothing equipped, ${how}: no list, shuffle off, the hero bare`, async (t) => {
    const s = stand(t);
    await s.written();
    await s[how](() => s.shuffle.fill(HERO, ['red', 'blue']));
    assert.equal(s.on(`${AXE}head`), null);
    assert.equal(s.groups()[HERO], undefined);
  });
}

test('Shuffle all shows its list and switch while the build runs', async (t) => {
  const s = stand(t);
  await s.written();
  await s.cancelled(() => s.shuffle.fill(WEATHER, ['20', '21', '22']), () => {
    assert.deepEqual(s.groups()[WEATHER], { ids: ['20', '21', '22'], on: true });
    assert.ok(s.sent.includes('shuffle:changed lists'), 'and the window is told to read them');
  });
});

test('Shuffle all whose build is written keeps everything', async (t) => {
  const s = stand(t);
  await s.written();
  const answer = await s.shuffle.fill(WEATHER, ['20', '21', '22']);
  assert.equal((answer as { rolled?: number }).rolled, 1);
  assert.equal(s.on('weather'), '20');
  assert.deepEqual(s.groups()[WEATHER], { ids: ['20', '21', '22'], on: true });
});

// ---------- the reshuffle when Dota closes ----------

test('the reshuffle at a close, cancelled: the old look, and the shuffle stays on', async (t) => {
  const s = await snowShuffling(t);
  await s.cancelled(() => s.close());
  assert.equal(s.on('weather'), '20');
  assert.deepEqual(s.groups()[WEATHER], { ids: ['20', '21'], on: true });
});

test('the reshuffle at a close, with a build that fails: the old look, and the shuffle stays on', async (t) => {
  const s = await snowShuffling(t);
  await s.failed(() => s.close());
  assert.equal(s.on('weather'), '20');
  assert.deepEqual(s.groups()[WEATHER], { ids: ['20', '21'], on: true });
  assert.ok(s.sent.includes('shuffle:changed lists'), 'and the window is told');
});

// ---------- a look put on by hand ----------

test('a look put on by hand switches the shuffle off, and cancelling its build switches it back on', async (t) => {
  const s = await snowShuffling(t);
  await s.cancelled(() => s.equip('weather', '22'), () => {
    assert.equal(s.groups()[WEATHER].on, false, 'off while it is on its way');
  });
  assert.equal(s.on('weather'), '20');
  assert.deepEqual(s.groups()[WEATHER], { ids: ['20', '21'], on: true });
  assert.ok(s.sent.includes('shuffle:changed lists'), 'and the window is told');
});

test('a look put on by hand whose build fails stays on, as the app keeps it for the next build', async (t) => {
  const s = await snowShuffling(t);
  await s.failed(() => s.equip('weather', '22'));
  assert.equal(s.on('weather'), '22');
  assert.equal(s.groups()[WEATHER].on, false);
});

test('a look put on by hand and written stays off its shuffle through a later cancel', async (t) => {
  const s = await snowShuffling(t);
  await s.equip('weather', '22');
  assert.equal(s.groups()[WEATHER].on, false);
  await s.cancelled(() => s.equip('courier', '10'));
  assert.equal(s.on('weather'), '22');
  assert.equal(s.groups()[WEATHER].on, false);
});

test('a look put on by hand in the category while a ReShuffle builds survives that build failing', async (t) => {
  const s = await snowShuffling(t);
  let second: Promise<unknown> = Promise.resolve();
  await s.failed(() => s.shuffle.roll(), () => { second = s.equip('weather', '22'); });
  await second;
  assert.equal(s.on('weather'), '22');
  assert.equal(s.groups()[WEATHER].on, false);
});

test('a look put on elsewhere while a ReShuffle builds survives that build failing', async (t) => {
  const s = await snowShuffling(t);
  let second: Promise<unknown> = Promise.resolve();
  await s.failed(() => s.shuffle.roll(), () => { second = s.equip('courier', '10'); });
  await second;
  assert.equal(s.on('courier'), '10');
  assert.equal(s.on('weather'), '20');
  assert.equal(s.groups()[WEATHER].on, true);
});

// ---------- what a cancel leaves alone ----------

test('a look flagged while the bar is up stays flagged after Cancel', async (t) => {
  const s = await snowShuffling(t);
  await s.cancelled(() => s.shuffle.roll(), () => { s.shuffle.member(COURIER, ['10', '11'], true); });
  assert.deepEqual(s.groups()[COURIER], { ids: ['10', '11'], on: false });
  assert.deepEqual(s.groups()[WEATHER], { ids: ['20', '21'], on: true });
});

test('a shuffle switched off while the bar is up stays off after Cancel', async (t) => {
  const s = await snowShuffling(t);
  await s.cancelled(() => s.shuffle.roll(), () => { s.shuffle.setSwitch(WEATHER, false); });
  assert.equal(s.on('weather'), '20');
  assert.deepEqual(s.groups()[WEATHER], { ids: ['20', '21'], on: false });
});

test('a shuffle switched on while the bar is up stays on after Cancel, over the look that came back', async (t) => {
  const s = stand(t);
  await s.equip('weather', '20');
  s.shuffle.member(WEATHER, ['20', '21'], true);
  await s.written();
  await s.cancelled(() => s.equip('weather', '22'), () => { s.shuffle.setSwitch(WEATHER, true); });
  assert.equal(s.on('weather'), '20');
  assert.deepEqual(s.groups()[WEATHER], { ids: ['20', '21'], on: true });
});

test('a Cancel that finds no build to stop changes nothing', async (t) => {
  const s = await snowShuffling(t);
  assert.equal(s.cancel().ok, false);
  assert.equal(s.on('weather'), '20');
  assert.deepEqual(s.groups()[WEATHER], { ids: ['20', '21'], on: true });
});

test('without any shuffle, Cancel does what it always did: the look back, nothing written and nobody told', async (t) => {
  const s = stand(t);
  await s.equip('weather', '20');
  await s.written();
  const kept = s.store.get('shuffle');
  await s.cancelled(() => s.equip('weather', '22'));
  assert.equal(s.on('weather'), '20');
  assert.deepEqual(s.groups(), {});
  assert.equal(s.store.get('shuffle'), kept, 'the settings key was not written again');
  assert.deepEqual(s.sent.filter((x) => x !== 'shuffle:changed refusal'), []);
});

// ---------- a preset ----------

function presetOn(s: ReturnType<typeof stand>) {
  const svc = presetsService({
    catalog: { load: async () => ({}) } as never, library: s.library, settings: s.settings as never, deployAndApply: () => [],
    installer: { analyzeRecord: () => null } as unknown as PresetInstaller,
    schemaService: { refreshInBackground: () => s.builds.inBackground(), pickCosmetic: s.cosmetics.pickCosmetic as never },
  });
  const preset = {
    id: 'p', name: 'Rainy', updatedAt: 0, mods: [],
    picks: [{ slot: 'weather', itemId: '21', name: '21', effectId: '' }],
    shuffle: { [WEATHER]: { ids: ['21', '22'], on: true } },
  } as unknown as Preset;
  return () => svc.applyPreset(preset);
}

test('a preset whose build is cancelled leaves the lists and switches as they were', async (t) => {
  const s = stand(t);
  await s.equip('weather', '20');
  s.list(WEATHER, '20', '21');
  s.shuffle.member(COURIER, ['10', '11'], true);
  await s.written();
  await s.cancelled(presetOn(s));
  assert.equal(s.on('weather'), '20');
  assert.deepEqual(s.groups(), { [WEATHER]: { ids: ['20', '21'], on: true }, [COURIER]: { ids: ['10', '11'], on: false } });
});

test('a preset whose build is written brings its lists', async (t) => {
  const s = stand(t);
  await s.equip('weather', '20');
  s.list(WEATHER, '20', '21');
  await s.written();
  await presetOn(s)();
  assert.equal(s.on('weather'), '21');
  assert.deepEqual(s.groups(), { [WEATHER]: { ids: ['21', '22'], on: true } });
});

test('a preset whose build fails is kept for the next build, lists included', async (t) => {
  const s = stand(t);
  await s.equip('weather', '20');
  s.list(WEATHER, '20', '21');
  await s.written();
  await s.failed(presetOn(s));
  assert.equal(s.on('weather'), '21');
  assert.deepEqual(s.groups(), { [WEATHER]: { ids: ['21', '22'], on: true } });
});
