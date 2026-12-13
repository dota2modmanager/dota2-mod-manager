/* The map the map record builds (src/map-build.ts, src/map-build-lump.ts; main's looks/map_build.rs
 * and map_light.rs): a terrain's files moved to the default map's names, the weather copied in from the
 * default map's zone for it, the light lowered, the trees sized and sided, the bushes hidden. The maps
 * here are entity lumps built by hand in the game's shapes; on the game of 2026-12-13 Node's built map
 * was main's to the byte, the whole VPK, for the default map and for winter's. */
import test from 'node:test';
import assert from 'node:assert/strict';
import { readKv3, numberOf, type Kv3Node } from '../src/kv3.ts';
import { resourceBlock, references } from '../src/resource.ts';
import { buildMap, hiddenBushes, isPlain, moved, relocate, type MapLook } from '../src/map-build.ts';
import { DARK, dimLights, oneSizeTrees, pickTreeForOrigin, putWeather, sideTrees, weatherLooks, zoneTypes } from '../src/map-build-lump.ts';
import { WEATHERS } from '../src/map-lights.ts';
import { lineStyleOf } from '../src/map-line-style.ts';
import { SHARED_BUSH_MATERIAL } from '../src/map-optimize-files.ts';
import { DEFAULT_TREES } from '../src/tree-sets.ts';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { openVpkIndex } from '../src/vpk.ts';
import { encodeKv3, resource, rerl, at, type V } from './helpers/kv3-build.ts';
import { fake } from './helpers/highground-fixture.ts';

const ent = (pairs: [string, V][]): V => ({ obj: [['keyValues3Data', { obj: [['values', { obj: pairs }]] }]] });
const lump = (ents: V[], refs: string[] = []) => resource([['RERL', rerl(refs)], ['DATA', encodeKv3({ obj: [['m_entityKeyValues', { arr: ents }]] })]]);
const zone = (name: string, type: V, more: [string, V][] = []) => ent([['classname', { str: 'ent_dota_lightinfo' }], ['targetname', { str: name }], ['weather_type', type], ...more]);
const tree = (origin: V, model: string, more: [string, V][] = []) => ent([['classname', { str: 'ent_dota_tree' }], ['origin', origin], ['model', { str: model }], ...more]);
/** A built archive read back from a file of its own. */
function openVpkIndexFromBuffer(bytes: Buffer) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-mapbuild-'));
  const file = path.join(dir, 'dota.vpk');
  fs.writeFileSync(file, bytes);
  const ix = openVpkIndex(file);
  const files = new Map([...ix.paths()].map((p) => [p, ix.read(p)!]));
  fs.rmSync(dir, { recursive: true, force: true });
  return { paths: () => files.keys(), read: (p: string) => files.get(p) ?? null };
}

/** Each entity's values in a lump, as the block reads them. */
function values(file: Buffer) {
  const kv = readKv3(resourceBlock(file, 'DATA').data);
  const list = (at(kv.root, 'm_entityKeyValues') as { items: Kv3Node[] }).items.map((e) => at(e, 'keyValues3Data', 'values'));
  const get = (v: Kv3Node, k: string): unknown => {
    const n = (v as { members: Map<string, Kv3Node> }).members.get(k);
    if (!n) return undefined;
    if (n.kind === 'string') return n.value;
    if (n.kind === 'number') return +numberOf(kv, n).toFixed(4);
    if (n.kind === 'array') return n.items.map((i) => (i.kind === 'number' ? +numberOf(kv, i).toFixed(4) : null));
    return n.kind;
  };
  return list.map((v) => (k: string) => get(v, k));
}

/** The default map's lump: an everyday zone and the snow's for RF, the snow's for DT, and an unnamed one. */
const defaultLump = () => lump([
  zone('light_RF', { str: '0' }, [['light_scale_day', { dbl: 2 }], ['ambient_scale_night', { one: true }], ['fog_color_day', { f64s: [1, 1, 1] }], ['origin', { f64s: [1, 2, 3] }]]),
  zone('snow_rf', { int: 1 }, [['fog_color_day', { f64s: [0.5, 0.6, 0.7] }], ['origin', { f64s: [9, 9, 9] }], ['weather_effect', { str: 'old' }]]),
  zone('snow_DT', { int: 1 }, [['fog_end_day', { dbl: 3000 }]]),
  zone('rain_RF', { int: 2 }),
  zone('nameless', { str: 'x' }),
  ent([['classname', { str: 'info_player_start_dota' }]]),
]);

test('a terrain\'s names move to the default map\'s, and only they', () => {
  assert.equal(moved('maps/dota_winter/world.vwrld', 'winter'), 'maps/dota/world.vwrld');
  assert.equal(moved('maps/dota_winter.vmap', 'winter'), 'maps/dota.vmap');
  assert.equal(moved('maps/Dota_Winter', 'winter'), 'maps/dota');
  assert.equal(moved('maps/dota_winterland/x', 'winter'), 'maps/dota_winterland/x');
  assert.equal(moved('materials/x.vmat', 'winter'), 'materials/x.vmat');
  const file = resource([['RERL', rerl(['maps/dota_winter/world.vwrld', 'materials/x.vmat'])], ['DATA', encodeKv3({ obj: [['m_world', { str: 'maps/dota_winter/world.vwrld' }]] })]]);
  const out = relocate(file, 'winter');
  assert.deepEqual(references(out), ['maps/dota/world.vwrld', 'materials/x.vmat']);
  assert.equal((at(readKv3(resourceBlock(out, 'DATA').data).root, 'm_world') as { value: string }).value, 'maps/dota/world.vwrld');
});

test('the weather goes into every everyday zone with the default map\'s look for it, its own fields kept', () => {
  const looks = weatherLooks([defaultLump(), Buffer.from('not a resource')], WEATHERS[0]);
  assert.deepEqual([...looks.keys()], ['RF', 'DT']);
  assert.equal(weatherLooks([defaultLump()], 'particles/none.vpcf').size, 0);
  assert.deepEqual(zoneTypes(defaultLump()), [0, 1, 1, 2, 0]);
  assert.deepEqual(zoneTypes(Buffer.from('x')), []);
  const [out, n] = putWeather(defaultLump(), WEATHERS[0], looks, null);
  assert.equal(n, 2, 'the everyday zone and the one with a type that is no number');
  const [rf, snow, , , nameless] = values(out);
  assert.equal(rf('weather_effect'), WEATHERS[0]);
  assert.deepEqual(rf('fog_color_day'), [0.5, 0.6, 0.7]);
  assert.deepEqual(rf('origin'), [1, 2, 3], 'where the zone is stays');
  assert.equal(rf('targetname'), 'light_RF');
  assert.equal(snow('weather_effect'), 'old');
  assert.equal(nameless('weather_effect'), WEATHERS[0]);
  assert.equal(nameless('fog_color_day'), undefined, 'no zone of its name in the default map');
  // no everyday zone: left as it was
  const snowOnly = lump([zone('a_RF', { int: 1 })]);
  assert.deepEqual(putWeather(snowOnly, WEATHERS[1], looks, null), [snowOnly, 0]);
});

test('a map with no everyday zone takes the weather in copies of its first weather\'s zones', () => {
  const winter = lump([zone('w_RF', { int: 3 }, [['compile_source_id', { int: 7 }]]), zone('w_DF', { str: '3' }), zone('w_DT', { int: 4 }), zone('one', { one: true })]);
  const [out, n] = putWeather(winter, WEATHERS[0], weatherLooks([defaultLump()], WEATHERS[0]), 3);
  assert.equal(n, 2);
  const v = values(out);
  assert.equal(v.length, 6);
  assert.deepEqual(v.map((x) => x('targetname')), ['w_RF', 'w_DF', 'w_DT', 'one', 'mm_weather_0_RF', 'mm_weather_1_DF']);
  assert.deepEqual(v.map((x) => x('weather_type')), [3, '3', 4, 1, 0, '0']);
  assert.equal(v[4]('compile_source_id'), undefined);
  assert.equal(v[0]('compile_source_id'), 7);
  assert.deepEqual(v[4]('fog_color_day'), [0.5, 0.6, 0.7]);
  assert.equal(v[5]('weather_effect'), WEATHERS[0]);
  // a 1 kept as its type alone goes to the type that is 0
  const [ones] = putWeather(lump([zone('o_RF', { one: true })]), WEATHERS[0], new Map(), 1);
  assert.deepEqual(values(ones).map((x) => x('weather_type')), [1, 0]);
});

test('the dark look lowers each zone\'s light, a 1 kept as its type alone staying', () => {
  const [out, n] = dimLights(defaultLump(), DARK);
  assert.equal(n, 1);
  const [rf] = values(out);
  assert.equal(rf('light_scale_day'), 1);
  assert.equal(rf('ambient_scale_night'), 1);
  assert.throws(() => dimLights(lump([zone('a', { int: 0 })]), DARK), /no light on the map to dim/);
});

test('the trees go to their own size and straight, and each onto its side\'s model', () => {
  const trees = lump([
    tree({ f64s: [100, 100, 0] }, 'models/props_tree/tree_oak_01.vmdl', [['scales', { f64s: [0.8, 0.8, 0.8] }], ['angles', { f64s: [0, 45, 0] }]]),
    tree({ str: '-100 -50 0' }, 'models/props_tree/dire_tree004.vmdl', [['scales', { f64s: [1, 1, 1] }]]),
    tree({ f64s: [-10, -10, 0] }, 'models\\props_tree\\tree_pine_01.vmdl'),
    tree({ f64s: [5] }, 'models/props_tree/tree_pine_01.vmdl'),
    tree({ f64s: [500, 500, 0] }, 'models/props/rock.vmdl'),
    tree({ f64s: [500, 500, 0] }, 'models/props_tree/dire_tree008.vmdl'),
  ]);
  const [sized, n] = oneSizeTrees(trees);
  assert.equal(n, 1);
  assert.deepEqual([values(sized)[0]('scales'), values(sized)[0]('angles')], [[1, 1, 1], [0, 0, 0]]);
  assert.deepEqual(oneSizeTrees(lump([tree({ f64s: [0, 0, 0] }, 'm')])), [lump([tree({ f64s: [0, 0, 0] }, 'm')]), 0]);
  const [sided, m] = sideTrees(trees);
  assert.equal(m, 2);
  const v = values(sided);
  assert.ok(DEFAULT_TREES.dire.includes(v[0]('model') as string));
  assert.ok(DEFAULT_TREES.radiant.includes(v[1]('model') as string));
  assert.deepEqual(v.slice(2).map((x) => x('model')), ['models\\props_tree\\tree_pine_01.vmdl', 'models/props_tree/tree_pine_01.vmdl', 'models/props/rock.vmdl', 'models/props_tree/dire_tree008.vmdl']);
  assert.deepEqual(sideTrees(lump([])), [lump([]), 0]);
  // the pick is FNV-1a over the rounded origin, halves away from zero, as main's
  assert.equal(pickTreeForOrigin(['a', 'b', 'c'], [0, 0, 0]), pickTreeForOrigin(['a', 'b', 'c'], [0.4, -0.4, 0]));
  assert.notEqual(pickTreeForOrigin(['a', 'b', 'c', 'd', 'e'], [-0.5, 0, 0]), pickTreeForOrigin(['a', 'b', 'c', 'd', 'e'], [-0.4, 0, 0]));
});

const plain: MapLook = { terrain: null, weather: null, light: null, oneSize: false, treesBySide: false, highgroundLine: false, lineMaterial: null,
  marks: {}, markMaterials: { materials: {}, wardVisionRadius: null }, lineStyle: lineStyleOf({}), hideBushes: false };

test('a terrain is built at the default map\'s names with the weather, light, trees and bushes in', () => {
  assert.ok(isPlain(plain) && isPlain({ ...plain, light: 1 }));
  assert.ok(!isPlain({ ...plain, light: DARK }) && !isPlain({ ...plain, marks: { runeSpots: true } }));
  const bush = resource([['RERL', rerl([SHARED_BUSH_MATERIAL])], ['DATA', encodeKv3({ obj: [['m_material', { str: SHARED_BUSH_MATERIAL }]] })]]);
  assert.equal(hiddenBushes('maps/dota/worldnodes/b.vmdl_c', resource([['RERL', rerl([])]])), null);
  assert.equal(hiddenBushes('models/b.vmdl_c', bush), null);
  const winter = fake({
    'maps/dota_winter.vmap_c': resource([['RERL', rerl(['maps/dota_winter/world.vwrld'])]]),
    'maps/dota_winter/entities/default_ents.vents_c': lump([zone('w_RF', { int: 1 }, [['light_scale_day', { dbl: 4 }]]), tree({ f64s: [0, 0, 0] }, 'm', [['scales', { f64s: [2, 2, 2] }]])]),
    'maps/dota_winter/worldnodes/n0_bush.vmdl_c': bush,
    'maps/dota_winter.txt': Buffer.from('notes'),
  });
  const def = fake({ 'maps/dota/entities/default_ents.vents_c': defaultLump() });
  const [bytes, said] = buildMap(winter, def, { ...plain, terrain: 'winter', weather: WEATHERS[0], light: DARK, oneSize: true, treesBySide: true, hideBushes: true });
  assert.equal(said, 'map: terrain winter, weather in 1 zones, light in 2 zones, 1 trees to their own size, 0 trees to their side, 1 bush models hidden, '
    + '0 high-ground lines, 0 camps, 0 ward spots, 0 no-ward zones, 0 runes, 0 ward hills, 0 roshan pits, 0 tormentors');
  const built = openVpkIndexFromBuffer(bytes);
  assert.deepEqual([...built.paths()].sort(), ['maps/dota.txt', 'maps/dota.vmap_c', 'maps/dota/entities/default_ents.vents_c', 'maps/dota/worldnodes/n0_bush.vmdl_c']);
  assert.deepEqual(references(built.read('maps/dota.vmap_c')!), ['maps/dota/world.vwrld']);
  assert.deepEqual(references(built.read('maps/dota/worldnodes/n0_bush.vmdl_c')!), ['materials/dev/transparent.vmat']);
  const [copy] = values(built.read('maps/dota/entities/default_ents.vents_c')!).slice(2);
  assert.equal(copy('targetname'), 'mm_weather_0_RF');
  assert.equal(copy('light_scale_day'), 2, 'its own light, the snow look carrying none, halved');
  // the default map itself, nothing that takes a weather
  assert.throws(() => buildMap(fake({ 'maps/dota/entities/x.vents_c': lump([]) }), def, { ...plain, weather: WEATHERS[0] }), /no lighting zone/);
  const [same] = buildMap(fake({ 'maps/dota.vmap_c': Buffer.from('m') }), def, plain);
  assert.equal(openVpkIndexFromBuffer(same).read('maps/dota.vmap_c')!.toString(), 'm');
});
