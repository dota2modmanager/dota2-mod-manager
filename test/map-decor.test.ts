/* The map without its decor (src/map-decor.ts): the decor materials are read off the map in force
 * and the models it names, each group becomes copies of the game's blank material, and the record
 * in My mods is built again after an update. The map and pak01 here are small paks with the names
 * the game's have; Valve's own files cannot be committed. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { buildVpk, entryAt, openVpkIndex } from '../src/vpk.ts';
import { GROUPS } from '../src/map-optimize.ts';
import { BLANK, clampGroups, createMapDecor, hidesBushes, otherModsPaks } from '../src/map-decor.ts';

const BLANK_BYTES = Buffer.from('blank material');
const names = (...p: string[]) => Buffer.from(p.join('\0'));

/** The game's pak01 and map: a flower baked into a world mesh, a fern model on its own, a tree, a building. */
function game(dir: string, mapExtra: string[] = []) {
  const g = path.join(dir, 'game');
  fs.mkdirSync(path.join(g, 'dota', 'maps'), { recursive: true });
  fs.mkdirSync(path.join(g, 'dota_russian'), { recursive: true });
  const mats = ['models/props_nature/flowers001', 'models/props_nature/fern001', 'models/props_debris/barrel001', 'models/props_tree/tree_oak_00', 'models/props_structures/good_base', 'nature/card_grass_default_001', 'overlays/blood001', 'blends/mod_radiant_000'];
  fs.writeFileSync(path.join(g, 'dota', 'pak01_dir.vpk'), buildVpk([
    entryAt(BLANK, BLANK_BYTES),
    ...mats.map((m) => entryAt(`materials/${m}.vmat_c`, Buffer.from(m))),
    entryAt('models/props_nature/fern001.vmdl_c', names('materials/models/props_nature/fern001.vmat')),
  ]));
  fs.writeFileSync(path.join(g, 'dota', 'maps', 'dota.vpk'), buildVpk([
    entryAt('maps/dota/worldnodes/n0_lr0_agg_prop_flowers_0.vmdl_c', names('materials/models/props_nature/flowers001.vmat', 'materials/Models/Props_Debris/barrel001.vmat')),
    entryAt('maps/dota/worldnodes/n0.vwnod_c', names('models/props_nature/fern001.vmdl', 'materials/models/props_tree/tree_oak_00.vmat', 'materials/models/props_structures/good_base.vmat')),
    entryAt('maps/dota.vmap_c', names('materials/nature/card_grass_default_001.vmat', 'materials/overlays/blood001.vmat', 'materials/blends/mod_radiant_000.vmat', 'materials/models/props_nature/gone_from_pak01.vmat', ...mapExtra)),
  ]));
  return g;
}

test('what the window sends opens into the steps, each once', () => {
  assert.deepEqual(clampGroups(['debris', 'plants', 'debris', 'nope']), ['critters', 'grass', 'stains', 'smallRocks', 'rocks']);
  assert.deepEqual(clampGroups(['trees', 7]), ['trees']);
  assert.deepEqual(clampGroups('plants'), []);
});

test('the bushes are hidden by the map only while Optimization is on and takes the grass', () => {
  const rec = (decor: string[], enabled?: boolean) => [{ id: 'a', name: 'x', files: [], generated: { decor }, enabled }] as never;
  assert.ok(!hidesBushes([]));
  assert.ok(hidesBushes(rec(['critters', 'grass'])));
  assert.ok(!hidesBushes(rec(['critters', 'grass'], false)));
  assert.ok(!hidesBushes(rec(['critters'])));
});

test('the other mods\' paks are found on, off or under the master switch, never Optimization\'s own', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-decor-'));
  try {
    for (const f of ['pak02_dir.vpk', 'pak03_dir.vpk.off', 'pak04_dir.vpk.moff', 'pak05_dir.vpk']) fs.writeFileSync(path.join(dir, f), 'x');
    const lib = (id: string, rel: string, decor?: string[]) => ({ id, name: id, files: [{ root: 'lang', relPath: rel }, { root: 'lang', relPath: rel.replace('_dir', '_000') }], ...(decor ? { generated: { decor } } : {}) });
    const records = [lib('a', 'pak02_dir.vpk'), lib('b', 'pak03_dir.vpk'), lib('c', 'pak04_dir.vpk'), lib('own', 'pak05_dir.vpk', ['grass']), lib('gone', 'pak09_dir.vpk')] as never;
    assert.deepEqual(otherModsPaks(records, dir).map((p) => path.basename(p)), ['pak02_dir.vpk', 'pak03_dir.vpk.off', 'pak04_dir.vpk.moff']);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

function world(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-decor-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const g = game(dir);
  const userdata = path.join(dir, 'userdata');
  const installer = new Installer({ userDataDir: userdata, getGamePath: () => g, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(userdata);
  const rebuilt: string[] = [];
  const service = createMapDecor({ gamePath: () => g, installer, library, onRebuilt: (id) => rebuilt.push(id) });
  const pak = (rec: { files: { relPath: string }[] }) => openVpkIndex(path.join(installer.langFolder(), rec.files[0].relPath));
  return { g, service, library, installer, rebuilt, pak };
}

const counts = (c: Record<string, number>) => Object.fromEntries(GROUPS.map((g) => [g, c[g] ?? 0]));

test('a look is one record in Optimization, built again in its slot with other groups', async (t) => {
  const w = world(t);
  const st = await w.service.state();
  assert.deepEqual(st.counts, counts({ grass: 3, stains: 1, smallRocks: 1, dusk: 1, dark: 1 }));
  assert.deepEqual(st.samples?.grass.models, ['models/props_nature/fern001.vmdl']);
  assert.equal(st.installed, null);
  assert.deepEqual(st.grounds, []);
  await assert.rejects(w.service.install([]), /убрать|take off/i);
  // the dark look is the map's now: on its own it is nothing to take off
  await assert.rejects(w.service.install(['dark']), /убрать|take off/i);
  const rec = await w.service.install(['plants']);
  assert.equal(rec.categoryId, 'optimization');
  assert.equal(rec.name, 'Map without decor');
  assert.equal([...w.pak(rec).paths()].length, 3);
  const again = await w.service.install(['plants', 'debris', 'trees', 'dark']);
  assert.equal(again.id, rec.id);
  assert.equal(again.name, 'Optimization');
  assert.equal([...w.pak(again).paths()].length, 5);
  assert.equal(w.library.list().length, 1);
  assert.deepEqual((await w.service.state()).installed, { id: rec.id, groups: ['critters', 'grass', 'stains', 'smallRocks', 'rocks', 'trees'], enabled: true });
  assert.equal(await w.service.rebuildNow(), rec.id);
  await w.service.warm();
});

test('a whole-map terrain in the language folder is the map read', async (t) => {
  const w = world(t);
  const own = path.join(w.installer.langFolder(), 'maps');
  fs.mkdirSync(own, { recursive: true });
  fs.writeFileSync(path.join(own, 'dota.vpk'), buildVpk([entryAt('maps/dota.vmap_c', names('materials/overlays/blood001.vmat'))]));
  assert.deepEqual((await w.service.state()).counts, counts({ stains: 1 }));
});

test('after an update the record is built again, and says so', async (t) => {
  const w = world(t);
  const rec = await w.service.install(['debris']);
  assert.deepEqual(w.service.rebuild(['other']), []);
  assert.deepEqual(w.service.rebuild([rec.id]), []);
  for (let i = 0; i < 50 && !w.rebuilt.length; i++) await new Promise((r) => setTimeout(r, 20));
  assert.deepEqual(w.rebuilt, [rec.id]);
  assert.equal(w.library.list().length, 1);
});
