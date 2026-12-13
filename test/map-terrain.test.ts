// A catalog terrain on the Optimization window's 3D map (src/map-terrain.ts, src/map-base.ts,
// src/map-paint.ts) and the light of a map's zones (src/map-lights.ts), as main's map_base.rs,
// map_paint.rs, map_global_light.rs and map_build.rs weather_lights test and do them.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import AdmZip from 'adm-zip';

import { buildVpk, entryAt } from '../src/vpk.ts';
import { openVpkIndex } from '../src/vpk-read.ts';
import { encodeKv3, resource, type V } from './helpers/kv3-build.ts';
import { parseBase, baseName, catalogMap, catalogPak, catalogKept, noteKept, keptSha, keptBuiltAt, baseFile, catalogEntries, catalogPreview, takeCatalogMap, pointAtGame } from '../src/map-base.ts';
import { pakLook, lookTextures, paintAnswer, layersOf } from '../src/map-paint.ts';
import { globalLookOf, weatherLights, mapLights, mapParticleGroup, worldEffects, localLights, zonePlaces, weatherLight, WEATHERS } from '../src/map-lights.ts';
import { createMapTerrain } from '../src/map-terrain.ts';
import { toLinear } from '../src/map-world-node.ts';

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-terrain-'));
const TOOL = { pathOf: () => '/vrf' };
/** A models cache that only hands out pictures. */
const glbWith = (spritesIn: (vpk: string, key: string, textures: string[]) => Promise<Record<string, Buffer | null>>) =>
  ({ cacheRoot: () => null, once: async () => {}, spritesIn, sprites: async () => ({}) });
const lump = (ents: [string, V][][]) => resource([['DATA', encodeKv3({ obj: [['m_name', { str: 'default_ents' }],
  ['m_entityKeyValues', { arr: ents.map((values) => ({ obj: [['keyValues3Data', { obj: [['values', { obj: values }]] }]] })) }]] })]]);
const row = (name: string, v: V): [string, V][] => [['m_name', { str: name }], ['m_value', v]];
/** A compiled material: its shader and each kind of its params. */
const material = (shader: string, { ints = {}, floats = {}, vectors = {}, textures = {} }: { ints?: Record<string, number>; floats?: Record<string, number>; vectors?: Record<string, number[]>; textures?: Record<string, string> }) =>
  resource([['DATA', encodeKv3({ obj: [['m_shaderName', { str: shader }],
    ['m_intParams', { objs: Object.entries(ints).map(([k, v]) => row(k, { int: v })) }],
    ['m_floatParams', { objs: Object.entries(floats).map(([k, v]) => row(k, { dbl: v })) }],
    ['m_vectorParams', { objs: Object.entries(vectors).map(([k, v]) => row(k, { f64s: v })) }],
    ['m_textureParams', { objs: Object.entries(textures).map(([k, v]) => row(k, { str: v })) }]] })]]);

test('a base by its name', () => {
  assert.deepEqual(parseBase('game:winter'), { game: 'winter' });
  assert.deepEqual(parseBase('catalog:LowPoly & Trees.zip'), { catalog: 'LowPoly & Trees.zip' });
  for (const s of ['game:../x', 'catalog:../x.zip', 'catalog:a/b.zip', 'winter', 'catalog:']) assert.equal(parseBase(s), null, s);
  assert.equal(baseName(parseBase('catalog:LowPoly.zip')!), 'catalog:LowPoly.zip');
  assert.equal(baseName({ game: 'winter' }), 'game:winter');
});

test('the note beside a kept copy says what it was taken from', () => {
  const ud = tmp();
  assert.deepEqual([keptSha(ud, 'T.zip'), keptBuiltAt(ud, 'T.zip')], [null, null]);
  noteKept(ud, 'T.zip', null, null);
  assert.equal(fs.existsSync(path.join(path.dirname(catalogMap(ud, 'T.zip')), 'base.json')), false, 'nothing to remember, no note');
  noteKept(ud, 'T.zip', 'ab12', 1000);
  assert.deepEqual([keptSha(ud, 'T.zip'), keptBuiltAt(ud, 'T.zip')], ['ab12', 1000]);
  noteKept(ud, 'T.zip', null, 3000);
  assert.deepEqual([keptSha(ud, 'T.zip'), keptBuiltAt(ud, 'T.zip')], [null, 3000], 'a download with no hash still carries the date');
});

/** A game with a default map, and a user data folder. */
function game() {
  const root = tmp(), g = path.join(root, 'game'), ud = path.join(root, 'ud');
  fs.mkdirSync(path.join(g, 'dota', 'maps'), { recursive: true });
  const ents = lump([
    [['classname', { str: 'ent_dota_lightinfo' }], ['targetname', { str: 'default_RF' }], ['weather_type', { int: 0 }], ['origin', { f64s: [10, 20, 0] }],
      ['inner_radius', { dbl: 100 }], ['outer_radius', { dbl: 200 }], ['color_day', { f64s: [1, 2, 3] }], ['fog_start_day', { dbl: 900 }], ['made_up', { dbl: 1 }]],
    [['classname', { str: 'ent_dota_lightinfo' }], ['targetname', { str: 'snow_RF' }], ['weather_type', { str: '1' }], ['origin', { f64s: [10, 20, 0] }],
      ['inner_radius', { dbl: 100 }], ['outer_radius', { dbl: 200 }], ['color_day', { f64s: [9, 9, 9] }]],
    [['classname', { str: 'ent_dota_lightinfo' }], ['targetname', { str: 'default_DT' }], ['weather_type', { int: -1 }], ['origin', { str: '1 2 3' }],
      ['inner_radius', { dbl: 1 }], ['outer_radius', { dbl: 2 }]],
    [['classname', { str: 'env_deferred_light_client_only' }], ['origin', { str: '1 2 3' }], ['lightcolor', { str: '255 128 0' }], ['radius', { str: '300' }]],
    [['classname', { str: 'env_deferred_light_client_only' }], ['origin', { str: '1 2 3' }], ['lightcolor', { str: '255 128 0' }], ['radius', { str: '0' }]],
    [['classname', { str: 'info_particle_system' }], ['effect_name', { str: 'resource_name:particles/world/fireflies.vpcf' }], ['origin', { f64s: [5, 6, 7] }]],
    [['classname', { str: 'dota_world_particle_system' }], ['effect_name', { str: 'particles/world/torch_flame.vpcf' }], ['origin', { str: '1 1 1' }], ['angles', { str: '0 90 0' }], ['start_active', { str: 'false' }]],
    [['classname', { str: 'dota_world_particle_system' }], ['effect_name', { str: 'particles/world/lava.vpcf' }], ['origin', { str: '1 1 1' }], ['start_active', { u32bit: 1 }]],
    [['classname', { str: 'env_global_light' }], ['texturename', { str: 'materials/clouds.vtex' }]],
  ]);
  fs.writeFileSync(path.join(g, 'dota', 'maps', 'dota.vpk'), buildVpk([entryAt('maps/dota/entities/default_ents.vents_c', ents), entryAt('materials/rock.vmat_c', Buffer.from('rock'))]));
  return { root, g, ud, ents };
}

test('the zones\' light: the everyday look, each weather\'s, the small lights, the standing effects, where each zone stands', () => {
  const { ents } = game();
  assert.deepEqual(weatherLight([ents], WEATHERS[0], 'RF').weather!.color_day, [9, 9, 9]);
  const v = weatherLights([ents]);
  assert.deepEqual(Object.keys(v), ['plain', 'snow']);
  const plain = v.plain as Record<string, unknown>;
  assert.deepEqual(plain.color_day, [1, 2, 3]);
  assert.equal(plain.fog_start_day, 900);
  assert.equal(plain.made_up, undefined, 'cut to what the window\'s light reads');
  assert.equal(plain.cloud_texture, 'materials/clouds.vtex', 'with what the whole map shares');
  assert.deepEqual(plain.local_lights, [[1, 2, 3, 255, 128, 0, 1, 300]], 'a light that reaches nowhere is left out');
  assert.deepEqual(localLights([ents]).length, 1);
  assert.deepEqual(worldEffects([ents]).map((e) => [e.fx, e.group]), [['particles/world/fireflies.vpcf', 'rays'], ['particles/world/lava.vpcf', 'mapFx']], 'one that starts off is left out');
  assert.deepEqual(zonePlaces([ents], null).map((z) => z.zone), ['RF'], 'a zone with its place as text has none');
  assert.deepEqual((v.snow as { zones: { zone: string }[] }).zones.map((z) => z.zone), ['RF']);
  assert.equal(mapParticleGroup('particles/world/brazier.vpcf'), 'fires');
});

test('a map without an everyday zone is lit by its global light', () => {
  const light = { color: [216, 208, 207], lightscale: '5', ambientcolor1: [63, 144, 169], ambientscale1: '5', ambientangles: [0, 23, 0],
    ambientcolor2: [230, 175, 177], ambientscale2: '1', ambientcolor3: [230, 175, 177], groundscale: '1', specularpower: '28' };
  const fog = { fogcolor: [149, 239, 255], fogstart: '1250', fogend: '4500' };
  const v = globalLookOf(light, fog, [66, 0, 0])!;
  assert.deepEqual(v.color_day, [216, 208, 207]);
  assert.equal(v.light_scale_day, 5);
  assert.deepEqual(v.ambient_direction_day, [0, 23, 0]);
  assert.equal(v.shadow_ground_scale_day, 1);
  assert.deepEqual(v.light_direction_day, [66, 0, 0]);
  assert.equal(v.fog_end_day, 4500);
  assert.equal(globalLookOf(null, null, null), null);
  const winterish = lump([[['classname', { str: 'env_global_light' }], ['color', { str: '147 138 212' }], ['angles', { str: '50 10 0' }]]]);
  assert.deepEqual((weatherLights([winterish]).plain as Record<string, unknown>).color_day, [147, 138, 212]);
});

test('a map\'s lights are read once while its file stays the same; one that will not read is null', () => {
  const { g } = game();
  const map = path.join(g, 'dota', 'maps', 'dota.vpk');
  const a = mapLights(map);
  assert.ok(a?.plain);
  assert.equal(mapLights(map), a, 'kept');
  assert.equal(mapLights(path.join(g, 'missing.vpk')), null);
  fs.writeFileSync(path.join(g, 'junk.vpk'), 'junk');
  assert.equal(mapLights(path.join(g, 'junk.vpk')), null);
});

/** A terrain pak: a fog-of-war material, a see-through one at no opacity, a water, a ground blend and a plain one. */
const terrainPak = () => buildVpk([
  entryAt('materials/nature/flowers.vmat_c', material('dota_fow.vfx', {})),
  entryAt('materials/puddle.vmat_c', material('global_lit_simple.vfx', { ints: { F_TRANSLUCENT: 1 }, floats: { g_flOpacityScale: 0 } })),
  entryAt('materials/river.vmat_c', material('water_dota.vfx', { floats: { g_flSpeed: 2 } })),
  entryAt('materials/ground.vmat_c', material('multiblend.vfx', { textures: { g_tColor0: 'Materials/Sand.vtex', g_tColor1: 'materials/grass.vtex' },
    vectors: { g_vColorTint1: [0.5, 1, 0, 1] }, floats: { g_flTexCoordScale0: 2 } })),
  entryAt('materials/rock.vmat_c', material('global_lit_simple.vfx', { textures: { g_tColor: 'materials/rock.vtex' }, vectors: { g_vTexCoordScale: [4, 4] } })),
  entryAt('materials/broken.vmat_c', Buffer.from('not a material')),
  entryAt('materials/sand.vtex_c', Buffer.from('x')),
]);

test('a terrain pak\'s materials sort into hidden, waters, grounds and plain', () => {
  const dir = tmp();
  fs.writeFileSync(path.join(dir, 'pak.vpk'), terrainPak());
  const look = pakLook(openVpkIndex(path.join(dir, 'pak.vpk')));
  assert.deepEqual(look.hidden.sort(), ['materials/nature/flowers.vmat', 'materials/puddle.vmat']);
  assert.deepEqual([...look.waters.keys()], ['materials/river.vmat']);
  const ground = look.grounds.get('materials/ground.vmat')!;
  assert.deepEqual(ground.map((l) => [l[0], l[2]]), [['materials/sand.vtex', 2], ['materials/grass.vtex', 1]]);
  assert.ok(Math.abs(ground[1][1][0] - toLinear(0.5)) < 1e-9);
  assert.deepEqual(look.plain.get('materials/rock.vmat'), ['materials/rock.vtex', [1, 1, 1], 4]);
  assert.deepEqual(lookTextures(look).sort(), ['materials/grass.vtex', 'materials/rock.vtex', 'materials/sand.vtex']);
  assert.deepEqual(layersOf({ shader: '', floats: {}, ints: {}, vectors: {}, textures: { g_tColor1: 'x.vtex' } }), [], 'layers stop at the first missing one');
  const png = Buffer.from('png');
  const answer = paintAnswer(look, { 'materials/sand.vtex': png, 'materials/grass.vtex': png });
  assert.deepEqual(answer.plain['materials/rock.vmat'], { png: null, tint: [1, 1, 1], uv: 4 });
  assert.deepEqual(answer.grounds['materials/ground.vmat'].map((l) => l.png), [png, png]);
  assert.equal(answer.waters['materials/river.vmat'].FloatParams.g_flSpeed, 2);
  assert.deepEqual(paintAnswer(look, { 'materials/sand.vtex': png }).grounds, {}, 'a ground with a picture missing is left out whole');
});

test('a catalog terrain kept: a whole map, or a pak beside where a map would be, and the default map with it', () => {
  const { g, ud, root } = game();
  const zipOf = (name: string, files: [string, Buffer][]) => { const z = new AdmZip(); for (const [p, b] of files) z.addFile(p, b); const p = path.join(root, name); z.writeZip(p); return p; };
  takeCatalogMap(zipOf('winter.zip', [['Dota Winter/maps/dota.vpk', Buffer.from('a map')], ['readme.txt', Buffer.from('hi')]]), catalogMap(ud, 'Winter.zip'));
  assert.equal(fs.readFileSync(catalogMap(ud, 'Winter.zip'), 'utf8'), 'a map');
  assert.equal(baseFile(g, ud, { catalog: 'Winter.zip' }), catalogMap(ud, 'Winter.zip'));
  takeCatalogMap(zipOf('low.zip', [['LowPoly.vpk', terrainPak()]]), catalogMap(ud, 'LowPoly.zip'));
  assert.ok(fs.existsSync(catalogPak(ud, 'LowPoly.zip')) && catalogKept(ud, 'LowPoly.zip'));
  assert.equal(baseFile(g, ud, { catalog: 'LowPoly.zip' }), path.join(g, 'dota', 'maps', 'dota.vpk'), 'a pak goes over the default map');
  assert.throws(() => takeCatalogMap(zipOf('none.zip', [['readme.txt', Buffer.from('hi')]]), catalogMap(ud, 'None.zip')));
  assert.equal(baseFile(g, ud, { game: 'winter' }), null);
  assert.equal(baseFile(g, ud, null), path.join(g, 'dota', 'maps', 'dota.vpk'));
  assert.equal(catalogEntries(ud, null).length, 0);
  assert.equal(catalogEntries(ud, { catalog: 'Winter.zip' }).length, 0, 'a map has no entries to lay over');
  const preview = catalogPreview(g, ud, 'LowPoly.zip')!;
  const ix = openVpkIndex(preview);
  assert.ok(ix.has('materials/ground.vmat_c') && ix.has('maps/dota/entities/default_ents.vents_c'));
  assert.notEqual(ix.read('materials/rock.vmat_c')!.toString(), 'rock', 'the pak\'s material over the map\'s');
  assert.equal(catalogPreview(g, ud, 'LowPoly.zip'), preview, 'made once');
  pointAtGame(g, ud, 'LowPoly.zip');
  assert.match(fs.readFileSync(path.join(path.dirname(catalogPak(ud, 'LowPoly.zip')), 'gameinfo.gi'), 'utf8'), /SearchPaths/);
});

test('decor:paint: a pak\'s look with its pictures, a whole map\'s light, a failed download\'s reason', async () => {
  const { g, ud, root } = game();
  const z = new AdmZip(); z.addFile('LowPoly.vpk', terrainPak()); z.writeZip(path.join(root, 'low.zip'));
  const z2 = new AdmZip(); z2.addFile('maps/dota.vpk', fs.readFileSync(path.join(g, 'dota', 'maps', 'dota.vpk'))); z2.writeZip(path.join(root, 'map.zip'));
  const asked: string[][] = [];
  const progress: string[] = [];
  const mt = createMapTerrain({
    userData: ud, world: { world: async () => null, worldAt: async () => null }, toolchain: TOOL, getGamePath: () => g, langFolder: () => path.join(g, 'lang'),
    glb: glbWith(async (vpk, key, textures) => { asked.push(textures); return Object.fromEntries(textures.map((t) => [t, Buffer.from(t)])); }),
    download: async (c, f) => { if (f === 'Gone.zip') throw new Error('404'); return path.join(root, f === 'LowPoly.zip' ? 'low.zip' : 'map.zip'); },
    progress: (p) => progress.push(p.type),
  });
  const pak = await mt.paint('LowPoly.zip') as { kind: string; grounds: Record<string, unknown[]> };
  assert.equal(pak.kind, 'pak');
  assert.equal(pak.grounds['materials/ground.vmat'].length, 2);
  assert.equal(asked[0].length, 3);
  const map = await mt.paint('Winter.zip') as { kind: string; light: Record<string, unknown> };
  assert.deepEqual([map.kind, Object.keys(map.light)], ['map', ['plain', 'snow']]);
  assert.deepEqual(await mt.paint('Gone.zip'), { error: '404' });
  assert.deepEqual(progress, ['done', 'done', 'error']);
  assert.equal(await createMapTerrain({ userData: ud, world: { world: async () => null, worldAt: async () => null }, toolchain: TOOL, getGamePath: () => null, langFolder: () => '',
    glb: glbWith(async () => ({})), download: async () => '' }).paint('LowPoly.zip'), null);
});

test('decor:scene names a catalog terrain: a whole map is exported from where it is kept, a pak on the default map', async () => {
  const { g, ud, root } = game();
  const z = new AdmZip(); z.addFile('LowPoly.vpk', terrainPak()); z.writeZip(path.join(root, 'low.zip'));
  const at: [string, string][] = [];
  const mt = createMapTerrain({
    userData: ud, toolchain: TOOL, getGamePath: () => g, langFolder: () => path.join(g, 'lang'), glb: glbWith(async () => ({})), download: async () => path.join(root, 'low.zip'),
    world: { world: async () => null, worldAt: async (map, key) => { at.push([path.basename(map), key]); const p = path.join(root, 'light.glb'); fs.writeFileSync(p, 'glb'); return p; } },
  });
  assert.deepEqual(await mt.scene('catalog:LowPoly.zip'), { ready: true, tool: true, size: 3 });
  assert.equal(at[0][0], 'preview.vpk');
  assert.match(at[0][1], /^map-cat2-[0-9a-f]{12}$/);
  fs.mkdirSync(path.dirname(catalogMap(ud, 'Winter.zip')), { recursive: true });
  fs.writeFileSync(catalogMap(ud, 'Winter.zip'), 'a map');
  assert.deepEqual(await mt.bytes('catalog:Winter.zip'), Buffer.from('glb'));
  assert.equal(at[1][0], 'dota.vpk');
});
