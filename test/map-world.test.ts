// The map's entities and world layers (src/map-entities.ts, src/map-layers.ts), as main's
// map_layers.rs tests them, and the export of the whole map (src/map-world.ts) with a toolchain
// that writes made-up files.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { buildVpk, entryAt } from '../src/vpk.ts';
import { readGlb, writeGlb } from '../src/glb-embed.ts';
import { encodePng } from '../src/png-strip.ts';
import { encodeKv3, resource, type V } from './helpers/kv3-build.ts';
import { globalLight, hiddenLayers, waterFlowMap, numbers } from '../src/map-entities.ts';
import { placed, placement, addLayerCopies, entityTints, addLayers, type Placed } from '../src/map-layers.ts';
import { toLinear, type GltfJson } from '../src/map-world-node.ts';
import { createMapWorld, mapWord, texturePng } from '../src/map-world.ts';
import { createMapTerrain } from '../src/map-terrain.ts';
import { LIGHT_FILE } from '../src/map-scene.ts';

const INCH = 0.0254;
const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-world-'));
/** One entity lump: its name and each entity's values. */
const lump = (name: string, ents: [string, V][][]) => resource([['DATA', encodeKv3({ obj: [['m_name', { str: name }],
  ['m_entityKeyValues', { arr: ents.map((values) => ({ obj: [['keyValues3Data', { obj: [['values', { obj: values }]] }]] })) }]] })]]);
const tree = (stem: string, skin: number, at: [number, number, number], yaw: number, size: number): Placed =>
  ({ stem, copied: true, skin, tint: [255, 255, 255], at, turn: [0, yaw, 0], size: [size, size, size] });

test('what the whole map shares, the light zone\'s water and the layers it starts with off, out of its lumps', () => {
  const lumps = [lump('default_ents', [
    [['classname', { str: 'env_global_light' }], ['texturename', { str: 'materials/clouds.vtex' }], ['cloudscale', { str: '120' }], ['cloud1direction', { str: '0 165 0' }]],
    [['classname', { str: 'env_fog_controller' }], ['fogexponent', { dbl: 2.5 }]],
    [['classname', { str: 'ent_dota_lightinfo' }]],
    [['classname', { str: 'ent_dota_lightinfo' }], ['water_flow_map_texture', { str: 'materials/flow.vtex' }]],
    [['classname', { str: 'info_world_layer' }], ['layerName', { str: 'world_layer_dire_destruction' }], ['spawnflags', { int: 0 }]],
    [['classname', { str: 'info_world_layer' }], ['layerName', { str: 'world_layer_dire_base' }], ['spawnflags', { int: 1 }]],
  ]), Buffer.from('not a resource')];
  assert.deepEqual(globalLight(lumps), { cloud_texture: 'materials/clouds.vtex', cloud_scale: 120, cloud1_direction: [0, 165, 0], fog_exponent: 2.5 });
  assert.equal(waterFlowMap(lumps), 'materials/flow.vtex');
  assert.deepEqual([...hiddenLayers(lumps)], ['world_layer_dire_destruction']);
  const noClouds = [lump('default_ents', [[['classname', { str: 'env_global_light' }], ['texturename', { str: 'c.vtex' }], ['dota_no_clouds', { bool: true }]]])];
  assert.equal(globalLight(noClouds).cloud_texture, undefined, 'no clouds when the light says so');
  assert.equal(waterFlowMap(noClouds), null);
  assert.equal(numbers('x y'), undefined);
});

test('the entities with a model in each lump, placed as they stand', () => {
  const got = placed([lump('world_layer_base', [
    [['classname', { str: 'ent_dota_tree' }], ['model', { str: 'resource_name:models/props_tree/Tree_Oak_01.vmdl' }], ['origin', { str: '100 200 128' }],
      ['angles', { str: '0 30 0' }], ['skin', { int: 5 }], ['rendercolor', { str: '65 78 63' }]],
    [['classname', { str: 'prop_static' }], ['model', { str: 'models/rock.vmdl' }], ['origin', { f64s: [1, 2, 3] }], ['scales', { f64s: [2, 2, 2] }]],
    [['classname', { str: 'ent_dota_tree' }], ['model', { str: 'models/.vmdl' }], ['origin', { str: '0 0 0' }]],
    [['classname', { str: 'ent_dota_tree' }], ['model', { str: 'models/t.vmdl' }], ['origin', { str: '0 0' }]],
  ])]).get('world_layer_base')!;
  assert.equal(got.length, 2, 'a bare .vmdl and an entity with no place are left out');
  assert.deepEqual(got[0], { stem: 'tree_oak_01', copied: true, skin: 5, tint: [65, 78, 63], at: [100, 200, 128], turn: [0, 30, 0], size: [1, 1, 1] });
  assert.deepEqual([got[1].copied, got[1].size, got[1].tint], [false, [2, 2, 2], [255, 255, 255]]);
});

test('a layer tree is a copy of the same model placed by its entity', () => {
  const def = tree('tree_oak_01', 5, [-6080, -7168, 256], 150, 0.8);
  const place = placement(def);
  const json: GltfJson = { scene: 0, scenes: [{ nodes: [0, 1, 2] }], nodes: [
    { name: 'tree_oak_01.tree_oak_01_model.5', mesh: 7, matrix: place }, { name: 'tree_oak_01.tree_oak_01_stump_model.5', mesh: 8, matrix: place },
    { name: 'tree_pine_01.tree_pine_01_model', mesh: 9, matrix: placement(tree('tree_pine_01', 0, [0, 0, 0], 0, 1)) }] };
  const layer = tree('tree_oak_01', 5, [100, 200, 128], 30, 1);
  assert.equal(addLayerCopies(json, [def], [layer]), 1);
  assert.equal(json.nodes.length, 5);
  assert.equal(json.scenes[0].nodes.length, 5);
  assert.deepEqual([json.nodes[3].mesh, json.nodes[4].mesh], [7, 8]);
  const m: number[] = json.nodes[3].matrix, want = placement(layer);
  for (let k = 0; k < 16; k++) assert.ok(Math.abs(m[k] - want[k]) < 1e-5, `${k}: ${m[k]} ${want[k]}`);
  // the window's x is the game's y, its z the game's x, in metres
  assert.ok(Math.abs(m[12] - 200 * INCH) < 1e-6 && Math.abs(m[14] - 100 * INCH) < 1e-6 && Math.abs(m[13] - 128 * INCH) < 1e-6);
  assert.equal(addLayerCopies(json, [tree('tree_oak_01', 5, [-6080, -7168, 256], 150, 0.8)], [layer]), 0, 'a second time adds nothing: the entity is there');
});

test('a model the export has no copy of is left out', () => {
  const json: GltfJson = { scenes: [{ nodes: [] }], nodes: [] };
  assert.equal(addLayerCopies(json, [], [tree('logo_radiant_default', 0, [0, 0, 0], 0, 1)]), 0);
  assert.equal(json.nodes.length, 0);
});

test('an entity\'s tint is taken to linear light once', () => {
  const tower = { ...tree('dire_tower002', 0, [4000, 4000, 128], 0, 1), tint: [65, 78, 63] as [number, number, number] };
  const lin = (c: number) => toLinear(c / 255);
  const twice = [65, 78, 63].map((c) => toLinear(lin(c)));
  const json: GltfJson = {
    nodes: [{ name: 'dire_tower002.dire_tower002_model', mesh: 0, matrix: placement(tower) }, { name: 'rock.meshset_0', mesh: 1, matrix: placement(tree('rock', 0, [0, 0, 0], 0, 1)) }],
    meshes: [{ primitives: [{ material: 0 }] }, { primitives: [{ material: 1 }] }],
    materials: [{ pbrMetallicRoughness: { baseColorFactor: [...twice, 1] } }, { pbrMetallicRoughness: { baseColorFactor: [0.5, 0.5, 0.5, 1] } }],
  };
  assert.equal(entityTints(json, [tower]), 1);
  const f = json.materials[0].pbrMetallicRoughness.baseColorFactor;
  assert.ok(Math.abs(f[0] - lin(65)) < 1e-5 && Math.abs(f[1] - lin(78)) < 1e-5);
  assert.equal(f[3], 1);
  assert.equal(json.materials[1].pbrMetallicRoughness.baseColorFactor[0], 0.5);
});

test('copies sharing a material each wear their own tint', () => {
  // TI10 Sanctum: one material for every birch, its colour one birch's green taken twice
  const lin = (c: number) => toLinear(c / 255);
  const green = { ...tree('ti10_goldenbirch001', 0, [100, 0, 128], 0, 1), tint: [88, 120, 67] as [number, number, number] };
  const gold = { ...tree('ti10_goldenbirch001', 0, [900, 0, 128], 0, 1), tint: [239, 209, 89] as [number, number, number] };
  const plain = tree('ti10_goldenbirch001', 0, [1700, 0, 128], 0, 1);
  const node = (p: Placed) => ({ name: 'ti10_goldenbirch001.leaves', mesh: 0, matrix: placement(p) });
  const json: GltfJson = { nodes: [node(green), node(gold), node(plain)], meshes: [{ primitives: [{ material: 0 }] }],
    materials: [{ pbrMetallicRoughness: { baseColorFactor: [...green.tint.map((c) => toLinear(lin(c))), 1] } }] };
  assert.equal(entityTints(json, [green, gold, plain]), 1);
  const tint = (i: number): number[] => json.nodes[i].extras.tint;
  assert.ok(Math.abs(tint(0)[1] - lin(120)) < 1e-4);
  assert.ok(Math.abs(tint(1)[0] - lin(239)) < 1e-4 && Math.abs(tint(1)[1] - lin(209)) < 1e-4);
  assert.deepEqual(tint(2), [1, 1, 1], 'a white birch is white, not the material\'s green');
  // a world layer's birch made from the green one wears its own gold
  json.scenes = [{ nodes: [0, 1, 2] }];
  assert.equal(addLayerCopies(json, [green], [{ ...gold, at: [3000, 0, 128] }]), 1);
  assert.ok(Math.abs(tint(3)[0] - lin(239)) < 1e-4);
});

test('placement turns as the game does', () => {
  // yaw 90: the window's +z (the game's +x) goes to the window's +x
  const m = placement(tree('t', 0, [0, 0, 0], 90, 1));
  assert.ok(Math.abs(m[8] - 1) < 1e-9 && Math.abs(m[10]) < 1e-9);
});

test('the shown layers\' trees go on the map; a layer the map starts with off stays off', () => {
  const ent = (x: number): [string, V][] => [['classname', { str: 'ent_dota_tree' }], ['model', { str: 'models/tree_oak_01.vmdl' }], ['origin', { str: `${x} 0 0` }]];
  const json: GltfJson = { scenes: [{ nodes: [0] }], nodes: [{ name: 'tree_oak_01.model', mesh: 0, matrix: placement(tree('tree_oak_01', 0, [0, 0, 0], 0, 1)) }] };
  const lumps = [lump('default_ents', [ent(0)]), lump('world_layer_shown', [ent(500)]), lump('world_layer_off', [ent(900)])];
  assert.equal(addLayers(json, lumps, new Set(['world_layer_off'])), 1);
  assert.equal(json.nodes.length, 2);
});

test('a word names another of the game\'s maps; anything else is the default one', () => {
  assert.equal(mapWord('winter'), 'winter');
  for (const w of [undefined, null, '', '../x', 'a'.repeat(17), 5]) assert.equal(mapWord(w), null);
});

/** A game with a map archive, and a toolchain that writes what each export asks for. */
function world() {
  const root = tmp();
  const game = path.join(root, 'game');
  const maps = path.join(game, 'dota', 'maps');
  fs.mkdirSync(maps, { recursive: true });
  const ents = lump('default_ents', [[['classname', { str: 'env_global_light' }], ['texturename', { str: 'materials/clouds.vtex' }]],
    [['classname', { str: 'ent_dota_lightinfo' }], ['water_flow_map_texture', { str: 'materials/flow.vtex' }]]]);
  fs.writeFileSync(path.join(maps, 'dota.vpk'), buildVpk([entryAt('maps/dota/entities/default_ents.vents_c', ents), entryAt('materials/flow.vtex_c', Buffer.from('x'))]));
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([entryAt('materials/clouds.vtex_c', Buffer.from('x'))]));
  const calls: string[][] = [];
  const png = encodePng(2, 2, Buffer.alloc(16, 50));
  const run = async (exe: string, args: string[]) => {
    calls.push(args);
    const out = args[args.indexOf('-o') + 1], file = args[args.indexOf('-f') + 1];
    if (file === 'maps/dota/world.vwrld_c') {
      const json = { scene: 0, scenes: [{ nodes: [0] }], nodes: [{ mesh: 0 }], meshes: [{ primitives: [{ attributes: { POSITION: 0 } }] }],
        accessors: [{ bufferView: 0, componentType: 5126, count: 3, type: 'VEC3' }], bufferViews: [{ buffer: 0, byteOffset: 0, byteLength: 36 }], buffers: [{ byteLength: 36 }] };
      fs.writeFileSync(out, writeGlb(json, Buffer.from(new Float32Array([0, 0, 0, 1, 0, 0, 0, 1, 0]).buffer)));
    } else {
      const to = path.join(out, file.replace(/\.vtex_c$/, '.png'));
      fs.mkdirSync(path.dirname(to), { recursive: true });
      fs.writeFileSync(to, png);
    }
  };
  const logs: string[] = [];
  const cache = path.join(root, 'cache');
  const glb = { cacheRoot: (key: string) => path.join(cache, key), once: async (r: string, f: string[], work: (fresh: string[]) => Promise<void>) => work(f) };
  return { root, game, maps, calls, run, logs, cache, glb, log: (m: string) => logs.push(m) };
}

/** The 3D view's maps over a world of `w`'s, the toolchain there or not. */
const terrain = (w: ReturnType<typeof world>, opts: { tool?: boolean; game?: string | null; run?: typeof w.run } = {}) => {
  const toolchain = { pathOf: () => (opts.tool === false ? null : '/vrf') }, getGamePath = () => (opts.game === undefined ? w.game : opts.game);
  return createMapTerrain({ userData: w.root, glb: { ...w.glb, spritesIn: async () => ({}), sprites: async () => ({}) }, toolchain, getGamePath, langFolder: () => w.root,
    world: createMapWorld({ glb: w.glb, toolchain, getGamePath, run: opts.run ?? w.run, log: w.log }), download: async () => { throw new Error('offline'); }, log: w.log });
};

test('the whole map is exported once, made light with its clouds and water inside, and the heavy export goes', async () => {
  const w = world();
  const mw = terrain(w);
  const scene = await mw.scene();
  assert.equal(scene.ready, true, w.logs.join('\n'));
  assert.equal(scene.tool, true);
  const light = path.join(w.cache, 'map', LIGHT_FILE);
  const lightBytes = fs.readFileSync(light);
  assert.equal(scene.size, lightBytes.length);
  const { json } = readGlb(lightBytes) as { json: GltfJson };
  assert.deepEqual(Object.keys(json.extras), ['clouds', 'waterFlow']);
  assert.equal(json.extensionsUsed[0], 'EXT_meshopt_compression');
  assert.ok(!fs.existsSync(path.join(w.cache, 'map', 'export')), 'the heavy export is gone');
  // the flow map is the map's own, the clouds the game's
  const pakOf = (texture: string) => w.calls.find((a) => a.includes(texture))![1];
  assert.equal(pakOf('materials/flow.vtex_c'), path.join(w.maps, 'dota.vpk'));
  assert.equal(pakOf('materials/clouds.vtex_c'), path.join(w.game, 'dota', 'pak01_dir.vpk'));
  const made = w.calls.length;
  assert.deepEqual(await mw.bytes(), lightBytes, 'the bytes of the light copy');
  assert.equal(w.calls.length, made, 'kept: nothing exported a second time');
});

test('no toolchain, no map, a failed export: never ready, and said why', async () => {
  const w = world();
  assert.deepEqual(await terrain(w, { tool: false }).scene(), { ready: false, tool: false });
  const mw = terrain(w);
  assert.deepEqual(await mw.scene('winter'), { ready: false, tool: true }, 'the game has no dota_winter.vpk');
  assert.deepEqual(await mw.scene('game:winter'), { ready: false, tool: true });
  assert.deepEqual(await mw.scene('catalog:LowPoly.zip'), { ready: false, tool: true }, 'a terrain that will not download');
  assert.ok(w.logs.some((l) => /decor scene: offline/.test(l)));
  const broken = terrain(w, { run: async () => { throw new Error('crashed'); } });
  fs.mkdirSync(path.join(w.cache, 'map'), { recursive: true });
  fs.writeFileSync(path.join(w.cache, 'map', 'world-20.glb'), '');
  assert.equal(await broken.bytes(), null);
  assert.ok(!fs.existsSync(path.join(w.cache, 'map', 'world-20.glb')), 'a light copy made the old way goes too');
  assert.ok(w.logs.some((l) => /export failed \(crashed\)/.test(l)), w.logs.join('\n'));
  assert.equal(await terrain(w, { game: null }).bytes(), null);
});

test('a texture name that is not one, or reaches above the game, is refused', async () => {
  const w = world();
  const map = path.join(w.maps, 'dota.vpk');
  await assert.rejects(texturePng(w.run, '/vrf', w.game, map, 'materials/x.vmat', w.root), /not a texture/);
  await assert.rejects(texturePng(w.run, '/vrf', w.game, map, '../x.vtex', w.root), /not a texture/);
  assert.equal(await texturePng(w.run, '/vrf', w.game, map, 'Materials\\Flow.vtex_c', path.join(w.root, 'x')), 'materials/flow.png');
});
