/* Shuffle lists in a preset (src/shuffle-preset.ts), through the presets service that applies them. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { Library } from '../src/library.ts';
import { presetsService, type PresetInstaller } from '../src/presets-service.ts';
import { shuffleToSave } from '../src/shuffle-preset.ts';
import { currentGroups, setMember, setSwitch } from '../src/shuffle-state.ts';
import type { Preset } from '../src/types.ts';

function stand(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-shuffle-preset-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const library = new Library(dir);
  const values: Record<string, unknown> = {};
  const settings = {
    get: (k: string) => values[k] ?? null,
    set: (k: string, v: unknown) => { values[k] = JSON.parse(JSON.stringify(v)); },
  } as never;
  const pick = (slot: string, itemId: string) => {
    for (const r of library.list()) if (r.slot === slot && r.enabled !== false) library.setEnabled(r.id, false);
    const dormant = library.list().find((r) => r.slot === slot && r.itemId === itemId);
    if (dormant) return library.update(dormant.id, { enabled: true });
    const rec = library.add({ name: itemId, categoryId: 'cosmetic', files: [] });
    return library.update(rec.id, { slot, itemId });
  };
  const svc = presetsService({
    catalog: { load: async () => ({}) } as never, library, settings, deployAndApply: () => [],
    installer: { analyzeRecord: () => null } as unknown as PresetInstaller,
    schemaService: { refreshInBackground: async () => {}, pickCosmetic: (slot: string, itemId: string) => pick(slot, itemId) },
  });
  return {
    library, svc, pick,
    saveLooks(...looks: object[]) { values.itemLooks = looks; },
    /** Axe's list given these looks, and his shuffle switched */
    hero(on: boolean, ...ids: string[]) {
      for (const id of ids) setMember(settings, library, 'hero:item:axe:', id, true);
      setSwitch(settings, library, 'hero:item:axe:', on);
    },
    list(slot: string, on: boolean, ...ids: string[]) {
      for (const id of ids) setMember(settings, library, `slot:${slot}`, id, true);
      setSwitch(settings, library, `slot:${slot}`, on);
    },
    off: (slot: string) => setSwitch(settings, library, `slot:${slot}`, false),
    add: (slot: string, id: string) => setMember(settings, library, `slot:${slot}`, id, true),
    groups: () => Object.fromEntries(Object.entries(currentGroups(settings, library)).map(([id, g]) => [id, { ids: g.ids, on: g.on }])),
    /** as presets:save does */
    save(name: string): Preset {
      library.savePreset(name);
      const p = library.listPresets().find((x) => x.name === name)!;
      return library.updatePreset(p.id, { shuffle: shuffleToSave(settings, library) })!;
    },
    on: (slot: string) => library.list().find((r) => r.slot === slot && r.enabled !== false)?.itemId ?? null,
  };
}

test('a preset saves every list with its switch, on or off', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.pick('weather', '20');
  s.list('courier', true, '10', '11');
  s.list('weather', false, '20', '21');
  assert.deepEqual(s.save('Both').shuffle, {
    'slot:courier': { ids: ['10', '11'], on: true },
    'slot:weather': { ids: ['20', '21'], on: false },
  });
});

test('applying it brings each list back with its switch as it was saved', async (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.pick('weather', '20');
  s.list('courier', true, '10', '11');
  s.list('weather', false, '20', '21');
  const preset = s.save('Both');

  s.add('courier', '12');
  s.off('courier');
  s.pick('weather', '21');
  s.list('weather', true, '22');
  assert.deepEqual(await s.svc.applyPreset(preset), []);
  assert.deepEqual(s.groups(), {
    'slot:courier': { ids: ['10', '11'], on: true },
    'slot:weather': { ids: ['20', '21'], on: false },
  });
  assert.equal(s.on('weather'), '20');
});

test('a category the preset has a look for and no list keeps its list, with the shuffle off', async (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  const preset = s.save('No lists');
  s.list('courier', true, '10', '11');
  await s.svc.applyPreset(preset);
  assert.deepEqual(s.groups(), { 'slot:courier': { ids: ['10', '11'], on: false } });
});

test('a category the preset says nothing about loses its list', async (t) => {
  const s = stand(t);
  s.pick('weather', '20');
  const preset = s.save('Weather only');
  s.pick('courier', '10');
  s.list('courier', true, '10', '11');
  await s.svc.applyPreset(preset);
  assert.deepEqual(s.groups(), {});
  assert.equal(s.on('courier'), null, 'and its look goes off, as it always has');
});

test('a list saved for a category with no look on is still that preset’s', async (t) => {
  const s = stand(t);
  s.list('courier', false, '10', '11');
  const preset = s.save('Ready');
  s.add('courier', '12');
  await s.svc.applyPreset(preset);
  assert.deepEqual(s.groups(), { 'slot:courier': { ids: ['10', '11'], on: false } });
});

test('a preset saved before presets kept looks touches no list', async (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  const preset = s.save('Old');
  delete preset.picks;
  delete preset.shuffle;
  s.list('courier', true, '10', '11');
  await s.svc.applyPreset(preset);
  assert.deepEqual(s.groups(), { 'slot:courier': { ids: ['10', '11'], on: true } });
});

test('with the looks switched off remotely no list is touched', async (t) => {
  const s = stand(t);
  s.pick('weather', '20');
  const preset = s.save('Weather only');
  s.pick('courier', '10');
  s.list('courier', true, '10', '11');
  await s.svc.applyPreset(preset, { picks: false });
  assert.deepEqual(s.groups(), { 'slot:courier': { ids: ['10', '11'], on: true } });
});

test('a preset stays the one you are in while its shuffle changes the look', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', true, '10', '11');
  const preset = s.save('Couriers');
  assert.equal(s.svc.presetState(preset), 'active');

  // a roll: the category's row rewritten, and the list told that this is what it wears now
  const row = s.library.list()[0];
  s.library.update(row.id, { itemId: '11' });
  s.list('courier', true);
  assert.equal(s.svc.presetState(preset), 'active');
});

test('a list changed, a switch flipped or a shuffle it did not save means it is not', (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.pick('weather', '20');
  s.list('courier', true, '10', '11');
  const preset = s.save('Couriers');

  s.add('courier', '12');
  assert.equal(s.svc.presetState(preset), null, 'another look in the list');

  const again = s.save('Couriers');
  s.off('courier');
  assert.equal(s.svc.presetState(again), null, 'the switch flipped');

  s.list('courier', true);
  assert.equal(s.svc.presetState(again), 'active');
  s.list('weather', true, '20', '21');
  assert.equal(s.svc.presetState(again), null, 'a shuffle the preset did not save');
});

test('a shuffle does not travel: a received preset has none, and switches off what was on', async (t) => {
  const s = stand(t);
  s.pick('courier', '10');
  s.list('courier', true, '10', '11');
  const received = { id: 'r', name: 'From a friend', updatedAt: 0, mods: [], picks: [{ slot: 'courier', itemId: '12', name: '12', effectId: '' }] } as Preset;
  await s.svc.applyPreset(received);
  assert.deepEqual(s.groups(), { 'slot:courier': { ids: ['10', '11'], on: false } });
  assert.equal(s.on('courier'), '12');
});

// ---------- a hero's saved looks ----------

const AXE = 'hero:item:axe:';
const look = (id: string) => ({ id, hero: 'item:axe:', name: id, picks: [{ slot: 'item:axe:head', itemId: id, name: id }], at: 0 });

test("a preset saves a hero's list and switch, and applying it brings both back", async (t) => {
  const s = stand(t);
  s.saveLooks(look('1'), look('2'), look('3'));
  s.pick('item:axe:head', '1');
  s.hero(true, '1', '2');
  const preset = s.save('Axe');
  assert.deepEqual(preset.shuffle, { [AXE]: { ids: ['1', '2'], on: true } });

  s.pick('item:axe:head', '3');
  assert.equal(s.groups()[AXE].on, false, 'changed by hand');
  await s.svc.applyPreset(preset);
  assert.deepEqual(s.groups(), { [AXE]: { ids: ['1', '2'], on: true } });
  assert.equal(s.on('item:axe:head'), '1');
});

test('a saved look deleted since drops out of the list when the preset is applied', async (t) => {
  const s = stand(t);
  s.saveLooks(look('1'), look('2'), look('3'));
  s.pick('item:axe:head', '1');
  s.hero(true, '1', '2', '3');
  const preset = s.save('Axe');
  s.saveLooks(look('1'), look('2'));
  await s.svc.applyPreset(preset);
  assert.deepEqual(s.groups(), { [AXE]: { ids: ['1', '2'], on: true } });
  assert.equal(s.svc.presetState(preset), 'active', 'and the preset is still the one you are in');
});

test('a hero the preset dresses without a list keeps theirs with the shuffle off; one it says nothing about loses it', async (t) => {
  const s = stand(t);
  s.saveLooks(look('1'), look('2'));
  s.pick('item:axe:head', '1');
  const dressed = s.save('Axe dressed');
  s.hero(true, '1', '2');
  await s.svc.applyPreset(dressed);
  assert.deepEqual(s.groups(), { [AXE]: { ids: ['1', '2'], on: false } });

  s.hero(true);
  await s.svc.applyPreset({ id: 'bare', name: 'Bare', updatedAt: 0, mods: [], picks: [] } as Preset);
  assert.deepEqual(s.groups(), {});
});

test('what a shuffling hero wears is not what makes a preset the one you are in', (t) => {
  const s = stand(t);
  s.saveLooks(look('1'), look('2'));
  s.pick('item:axe:head', '1');
  s.hero(true, '1', '2');
  const preset = s.save('Axe');
  s.pick('item:axe:head', '2');
  s.hero(true);
  assert.equal(s.svc.presetState(preset), 'active');
});
