/* The map of one's own (src/map-make.ts, src/map-make-install.ts, src/ground-build.ts; main's
 * looks/map_make.rs, ground_build.rs and owner_studios.rs decor_install): the map built from the
 * record's names into the language folder beside a pak of its own, one record in My mods, the
 * Optimization record of before split in two, a catalog base downloaded and dated, and the ground in
 * polygons compiled. The game here is a few files in the game's shapes. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import AdmZip from 'adm-zip';
import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { buildVpk, entryAt, entryPath, openVpkIndex, type VpkEntry } from '../src/vpk.ts';
import { createMapMake, isMapName, mapChoice, mapState, MAP_REL } from '../src/map-make.ts';
import { createMapInstall, createMapRecords } from '../src/map-make-install.ts';
import { compiled, faceted, groundJob, groundTextures, placed } from '../src/ground-build.ts';
import { catalogMap, keptSha, noteKept } from '../src/map-base.ts';
import { lineStyleOf, RUNE_SPOTS } from '../src/map-line-style.ts';
import { encodeKv3, resource, rerl, type V } from './helpers/kv3-build.ts';
import { fake, template, vhcg, whiteMaterial, worldNode } from './helpers/highground-fixture.ts';
import { encodePng } from '../src/png-strip.ts';

const ent = (pairs: [string, V][]): V => ({ obj: [['keyValues3Data', { obj: [['values', { obj: pairs }]] }]] });
const lump = () => resource([['RERL', rerl([])], ['DATA', encodeKv3({ obj: [['m_entityKeyValues', { arr: [
  ent([['classname', { str: 'ent_dota_lightinfo' }], ['targetname', { str: 'a_RF' }], ['weather_type', { int: 0 }], ['light_scale_day', { dbl: 2 }]]),
  ent([['classname', { str: 'dota_item_rune_spawner_bounty' }], ['origin', { f64s: [64, 64, 0] }]]),
] }]] })]]);

function world(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-mapmake-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const g = path.join(dir, 'game');
  fs.mkdirSync(path.join(g, 'dota', 'maps'), { recursive: true });
  fs.mkdirSync(path.join(g, 'dota_russian'), { recursive: true });
  fs.writeFileSync(path.join(g, 'dota', 'pak01_dir.vpk'), buildVpk([entryAt('materials/dev/white.vmat_c', whiteMaterial()), entryAt('materials/dev/transparent.vmat_c', Buffer.from('t'))]));
  const map = [entryAt('maps/dota/entities/default_ents.vents_c', lump()), entryAt('maps/dota.vhcg', vhcg(2, 2, () => 0)),
    entryAt('maps/dota/worldnodes/n0.vwnod_c', worldNode()), entryAt('maps/dota/worldnodes/n0_lr4_mesh_overlay4.vmdl_c', template()), entryAt('maps/dota.vmap_c', resource([['RERL', rerl([])]]))];
  fs.writeFileSync(path.join(g, 'dota', 'maps', 'dota.vpk'), buildVpk(map));
  fs.writeFileSync(path.join(g, 'dota', 'maps', 'dota_winter.vpk'), buildVpk([entryAt('maps/dota_winter/entities/default_ents.vents_c', lump())]));
  const userData = path.join(dir, 'userdata');
  const installer = new Installer({ userDataDir: userData, getGamePath: () => g, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(userData);
  const logs: string[] = [];
  const make = createMapMake({ gamePath: () => g, userData, installer, library, lineStyle: () => lineStyleOf({ width: 2 }), log: (m) => logs.push(m) });
  const lang = (rel: string) => path.join(installer.langFolder(), rel);
  return { g, dir, userData, installer, library, make, logs, lang };
}

test('a record\'s names say its base and weather, and which names are the map\'s', () => {
  assert.deepEqual(mapChoice(['base:game:winter', 'weather:rain', 'dark']), { base: { game: 'winter' }, weather: 1 });
  assert.deepEqual(mapChoice(['base:nope', 'weather:hail']), { base: null, weather: null });
  assert.deepEqual(['dark', 'tint:ff0000', 'terrain:rune-spots', 'trees:one-size', 'grass'].map(isMapName), [true, true, true, true, false]);
  assert.equal(mapState([]), null);
  assert.deepEqual(mapState([{ id: 'a', name: 'x', files: [], generated: { map: ['dark'] }, enabled: false }] as never), { id: 'a', names: ['dark'], lineStyle: null, enabled: false });
});

test('the map is built into the language folder with a pak of its own, one record rebuilt in place', async (t) => {
  const w = world(t);
  await assert.rejects(w.make.put(['grass'], [], false), /Pick a terrain, a weather or a look/);
  const rec = await w.make.put(['base:game:winter', 'dark', 'weather:snow', 'tint:808080', 'trees:one-size', 'trees:by-side'], [], false);
  assert.deepEqual((rec.generated as { map: string[] }).map, ['dark', 'tint:808080', 'base:game:winter', 'weather:snow', 'trees:one-size', 'trees:by-side']);
  assert.equal(rec.name, 'Map of your own');
  assert.equal(rec.categoryId, 'terrains');
  assert.ok(fs.existsSync(w.lang(MAP_REL)));
  assert.deepEqual(rec.files.map((f) => f.relPath).slice(-1), [MAP_REL]);
  assert.equal(typeof (rec as { mapBuiltAt?: number }).mapBuiltAt, 'number');
  assert.ok(w.logs.some((l) => l.startsWith('map: terrain winter, weather in 1 zones, light in 1 zones')));
  assert.deepEqual(w.make.state(), { id: rec.id, names: (rec.generated as { map: string[] }).map, lineStyle: null, enabled: true });
  // a mark: the line style goes with the record; the pak goes, the map stays, still one record
  const again = await w.make.put([RUNE_SPOTS], [], false);
  assert.equal(again.id, rec.id);
  assert.deepEqual(again.generated, { map: [RUNE_SPOTS], lineStyle: { opacity: 0.7, width: 2, colors: {} } });
  assert.ok(again.files.some((f) => f.relPath !== MAP_REL), 'the mark\'s material in the pak');
  assert.ok(openVpkIndex(w.lang(MAP_REL)).has('maps/dota/worldnodes/mm_rune_spots.vmdl_c'));
  assert.equal(w.library.list().length, 1);
  // a terrain of another record that put a map is switched off
  const other = w.library.add({ name: 'Winter', categoryId: 'terrains', styleLabel: null, fileRef: null, preview: null, files: [{ root: 'lang', relPath: MAP_REL }] });
  await w.make.put(['dusk'], [], false);
  assert.equal(w.library.find(other.id)!.enabled, false);
  // after an update, kept off when it was off
  w.library.setEnabled(rec.id, false);
  assert.equal(w.make.due([rec.id]), rec.id);
  assert.equal(w.make.due(['x']), null);
  assert.equal(await w.make.rebuildNow(), rec.id);
  assert.equal(w.library.find(rec.id)!.enabled, false);
  assert.deepEqual(w.make.grounds(['base:game:winter']), []);
});

test('a build that cannot be done says so, and the record stays', async (t) => {
  const w = world(t);
  assert.equal(await w.make.rebuildNow(), null);
  const rec = await w.make.put(['dark'], [], false);
  w.library.update(rec.id, { generated: { map: [] } });
  assert.equal(await w.make.rebuildNow(), null);
  assert.ok(w.logs.some((l) => l.startsWith('map make: could not build again after the update')));
  const none = createMapMake({ gamePath: () => null, userData: w.userData, installer: w.installer, library: w.library, lineStyle: () => lineStyleOf({}) });
  await assert.rejects(none.put(['dark'], [], false), /game folder/i);
  assert.deepEqual(none.grounds(['dark']), []);
});

test('a catalog base older than the game\'s map goes in off, dated by the note taken when it was kept', async (t) => {
  const w = world(t);
  const file = catalogMap(w.userData, 'Old.zip');
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.copyFileSync(path.join(w.g, 'dota', 'maps', 'dota.vpk'), file);
  noteKept(w.userData, 'Old.zip', 'aa', 1000);
  const rec = await w.make.put(['base:catalog:Old.zip'], [], false);
  assert.equal(rec.enabled, false);
  assert.equal((rec as { mapBuiltAt?: number }).mapBuiltAt, 1000);
  // a current one goes in on; not kept on this computer any more, the map built before stays, with its date
  const now = Date.now();
  noteKept(w.userData, 'Old.zip', 'aa', now);
  assert.equal((await w.make.put(['base:catalog:Old.zip'], [], false)).enabled, true);
  fs.rmSync(file);
  const again = await w.make.put(['base:catalog:Old.zip'], [], false);
  assert.equal(again.mapBuiltAt, now);
  assert.ok(again.files.some((f) => f.relPath === MAP_REL));
});

test('an Optimization record that made the map gives it to a record of its own', async (t) => {
  const w = world(t);
  fs.mkdirSync(path.dirname(w.lang('pak05_dir.vpk')), { recursive: true });
  fs.writeFileSync(w.lang('pak05_dir.vpk'), buildVpk([entryAt('materials/x/grass.vtex_c', Buffer.from('poly')), entryAt('materials/x.vmat_c', Buffer.from('m'))]));
  const old = w.library.add({ name: 'Optimization', categoryId: 'optimization', styleLabel: null, fileRef: null, preview: null, files: [{ root: 'lang', relPath: 'pak05_dir.vpk' }, { root: 'lang', relPath: MAP_REL }] });
  w.library.update(old.id, { generated: { decor: ['grass', 'dark', 'facets:small'] }, enabled: false });
  assert.deepEqual(w.make.keptPictures(w.library.find(old.id)!).map(entryPath), ['materials/x/grass.vtex_c']);
  await w.make.adoptLegacy();
  const [decor, map] = w.library.list();
  assert.deepEqual(decor.generated, { decor: ['grass'] });
  assert.deepEqual(decor.files, [{ root: 'lang', relPath: 'pak05_dir.vpk' }]);
  assert.deepEqual((map.generated as { map: string[] }).map, ['dark', 'facets:small']);
  assert.equal(map.enabled, false, 'it was off, it stays off');
  assert.ok(w.logs.some((l) => l.includes('moved to a record of its own (dark, facets:small)')));
  await w.make.adoptLegacy();
  assert.equal(w.library.list().length, 2, 'once');
});

test('Optimization alone has no map to give', async (t) => {
  const w = world(t);
  await w.make.adoptLegacy();
  const old = w.library.add({ name: 'O', categoryId: 'optimization', styleLabel: null, fileRef: null, preview: null, files: [] });
  w.library.update(old.id, { generated: { decor: ['grass'] } });
  await w.make.adoptLegacy();
  assert.equal(w.library.list().length, 1);
});

/** A ground material of the game: a terrain blend painting with two pictures. */
const blend = (textures: string[]) => resource([['RERL', rerl(textures)], ['DATA', encodeKv3({ obj: [
  ['m_materialName', { str: 'materials/blends/a.vmat' }], ['m_shaderName', { str: 'blend.vfx' }],
  ['m_textureParams', { objs: textures.map((tx, k): [string, V][] => [['m_name', { str: `g_tColor${k}` }], ['m_pValue', { ref: tx }]]) }],
] })]]);

test('the ground\'s pictures are cut into polygons, compiled and put back at their own paths', async () => {
  const pak = fake({ 'materials/blends/a.vmat_c': blend(['materials/t/grass.vtex', 'materials/t/path.vtex']), 'materials/blends/b.vmat_c': blend(['materials/t/grass.vtex']) });
  assert.deepEqual(groundTextures(pak, ['materials/blends/a.vmat', 'materials/blends/b.vmat_c', 'materials/none.vmat']), ['materials/t/grass.vtex', 'materials/t/path.vtex']);
  assert.equal(compiled('a.vtex_c'), 'a.vtex_c');
  const [job, names] = groundJob([['materials/t/grass.vtex', Buffer.from([1])]]);
  assert.deepEqual(job.compile, ['materials/d2mm_ground/t0.vmat']);
  assert.match(job.files[1].data.toString(), /TextureColor "materials\/d2mm_ground\/t0.png"/);
  assert.deepEqual(placed([entryAt('materials/d2mm_ground/t0_png_0a1b.vtex_c', Buffer.from([9])), entryAt('materials/d2mm_ground/t0.vmat_c', Buffer.from([8]))], names).map(entryPath), ['materials/t/grass.vtex_c']);
  const png = encodePng(8, 8, Buffer.alloc(8 * 8 * 4, 120));
  const logs: string[] = [];
  let tries = 0;
  const out = await faceted(pak, ['materials/blends/a.vmat'], 'small', async (tx) => Object.fromEntries(tx.map((x, i) => [x, i ? Buffer.from('bad') : png])),
    async (j) => { if (!tries++) throw new Error('died'); return j.compile.map((c) => entryAt(c.replace('.vmat', '_png_ab12.vtex_c'), Buffer.from('v'))); }, (m) => logs.push(m));
  assert.deepEqual(out.map(entryPath), ['materials/t/grass.vtex_c']);
  assert.deepEqual(logs, ['map ground: compiling again after: died', 'map ground: 1 of 2 pictures in polygons']);
  assert.deepEqual(await faceted(pak, [], 'small', async () => ({}), async () => []), []);
  assert.deepEqual(await faceted(pak, ['materials/blends/b.vmat'], 'large', async () => ({ x: null }), async () => [], (m) => logs.push(m)), []);
  assert.equal(logs.at(-1), 'map ground: no pictures to cut, the toolchain is missing');
});

test('decor:install builds the map record, downloads its catalog base, and builds Optimization again on it', async (t) => {
  const w = world(t);
  const calls: string[] = [];
  const zip = path.join(w.dir, 'T.zip');
  const z = new AdmZip();
  z.addFile('maps/dota.vpk', fs.readFileSync(path.join(w.g, 'dota', 'maps', 'dota.vpk')));
  z.writeZip(zip);
  let bushes = false;
  const stub = {
    adoptLegacy: async () => { calls.push('adopt'); }, put: async (n: string[], extra: VpkEntry[]) => { calls.push(`put ${n.join(' ')} ${extra.length}`); return { id: 'm' } as never; },
    grounds: () => ['materials/blends/a.vmat'], due: (ids: string[]) => (ids.includes('m') ? 'm' : null), rebuildNow: async () => { calls.push('map again'); return 'm'; },
  };
  const decor = { install: async () => { calls.push('decor'); bushes = true; return { id: 'd' } as never; }, rebuild: (ids: string[]) => { calls.push(`decor later ${ids}`); return []; }, rebuildNow: async () => { calls.push('decor again'); return 'd'; } };
  const library = { list: () => (bushes ? [{ id: 'd', name: 'O', files: [], generated: { decor: ['grass'] } }] : []) as never };
  let fail = false;
  const inst = createMapInstall({ mapMake: stub, mapDecor: decor, library, userData: w.userData, gamePath: () => w.g,
    download: async (c, f) => { calls.push(`download ${c} ${f}`); if (fail) throw new Error('offline'); return zip; }, publishedHash: () => 'BB',
    sprites: async () => ({}), compile: async () => [], onRebuilt: (id) => calls.push(`rebuilt ${id}`), log: (m) => calls.push(m) });
  await inst.installMap(['base:catalog:T.zip', 'dark'], 'ff8800', 'small');
  assert.equal(keptSha(w.userData, 'T.zip'), 'BB');
  assert.ok(fs.existsSync(catalogMap(w.userData, 'T.zip')));
  // kept and current: no download; re-uploaded and offline: the old copy builds
  await inst.installMap(['base:catalog:T.zip'], '', '');
  noteKept(w.userData, 'T.zip', 'aa', null);
  fail = true;
  await inst.installMap(['base:catalog:T.zip'], null, null);
  fs.rmSync(path.dirname(catalogMap(w.userData, 'T.zip')), { recursive: true });
  await assert.rejects(inst.installMap(['base:catalog:T.zip']), /offline/);
  assert.deepEqual(calls.splice(0), ['download terrains T.zip', 'adopt', 'put base:catalog:T.zip dark tint:ff8800 facets:small 0', 'decor again',
    'adopt', 'put base:catalog:T.zip 0', 'decor again',
    'download terrains T.zip', 'decor: keeping the old map base for T.zip: offline', 'adopt', 'put base:catalog:T.zip 0', 'decor again', 'download terrains T.zip']);
  // Optimization: the map built again when it starts hiding the bushes
  await inst.installDecor(['grass']);
  assert.deepEqual(calls.splice(0), ['adopt', 'decor', 'map again']);
  // after an update: the map first, Optimization after it
  assert.deepEqual(inst.rebuild(['x']), []);
  assert.deepEqual(inst.rebuild(['m', 'd']), []);
  await new Promise((r) => setTimeout(r, 10));
  assert.deepEqual(calls, ['decor later x', 'map again', 'rebuilt m', 'decor later m,d']);
  const noGame = createMapInstall({ mapMake: stub, mapDecor: decor, library, userData: w.userData, gamePath: () => null, download: async () => zip, sprites: async () => ({}), compile: async () => [] });
  await assert.rejects(noGame.installMap(['dark'], null, 'large'), /game folder/i);
});

test('the app makes both services over its own settings, catalog, toolchain and compiler', async (t) => {
  const w = world(t);
  const settings = { get: (k: string) => (k === 'dotaGamePath' ? w.g : k === 'mapLineStyle' ? { width: 1.5 } : undefined) } as never;
  const { mapMake, mapInstall } = createMapRecords({ settings, userData: w.userData, installer: w.installer, library: w.library,
    catalog: { publishedHash: () => null }, glb: { sprites: async () => ({}) }, compiler: { compile: async () => [] }, onRebuilt: () => {}, log: () => {} });
  const rec = await mapInstall.installMap([RUNE_SPOTS], null, 'small');
  assert.deepEqual(rec.generated, { map: ['facets:small', RUNE_SPOTS], lineStyle: { opacity: 0.7, width: 1.5, colors: {} } });
  assert.equal(mapMake.state()!.id, rec.id);
});
