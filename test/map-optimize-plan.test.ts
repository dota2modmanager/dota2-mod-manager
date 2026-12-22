/* Optimization's plan of a whole map (src/map-optimize.ts planSteps): a small map and pak01 in the
 * shapes the game's have, with a navigation grid, a height grid, a world node and entity lumps, so
 * the walkability, the bushes, the trees, the effects something plays and the samples are all read
 * the way the real map reads (on the game of 2026-12-13, Node's plan matched main's group for group). */
import test from 'node:test';
import assert from 'node:assert/strict';
import { drain } from '../src/steps.ts';
import { GROUPS, mapNamesSteps, planSteps, spareSteps, type Plan } from '../src/map-optimize.ts';
import { samples } from '../src/map-optimize-samples.ts';
import { mapWalkability } from '../src/map-walk.ts';
import { parseGridNav, parseHeightGrid } from '../src/highground.ts';
import { inUse, swapsOf, compiled } from '../src/fx-in-use.ts';
import { decorPak, BLANK } from '../src/map-decor-pak.ts';
import { FOW_FROM, FOW_TEXTURES } from '../src/map-fow.ts';
import { references } from '../src/resource.ts';
import { openVpkIndex, type VpkIndex } from '../src/vpk.ts';
import { encodeKv3, resource, rerl, type V } from './helpers/kv3-build.ts';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const fake = (files: Record<string, Buffer>): VpkIndex => ({ size: 0, has: (p) => p in files, read: (p) => files[p] ?? null, paths: () => Object.keys(files) });
const names = (...p: string[]) => Buffer.from(p.join('\0'));

/** A navigation grid of 4x4 cells of 64 units from (0,0): row 0 blocked, the rest walkable. */
export function gnv(): Buffer {
  const b = Buffer.alloc(32 + 16);
  b.writeUInt32LE(0xfadebead, 0);
  b.writeFloatLE(64, 4);
  b.writeInt32LE(4, 16); b.writeInt32LE(4, 20); b.writeInt32LE(0, 24); b.writeInt32LE(0, 28);
  for (let i = 0; i < 16; i++) b[32 + i] = i < 4 ? 0 : 1;
  return b;
}
/** A flat height grid at z=0, one coarse cell of 256 units subdivided 2x2, the rest flat. */
export function vhcg(): Buffer {
  const head = Buffer.alloc(36);
  head.write('vhcg', 0, 'latin1');
  head.writeUInt32LE(36, 8); head.writeUInt32LE(2, 12); head.writeUInt32LE(1, 16); head.writeUInt32LE(2, 20);
  head.writeFloatLE(128, 24); head.writeFloatLE(0, 28); head.writeFloatLE(0, 32);
  const coarse = Buffer.alloc(18);
  coarse[8] = 1; // the first cell has a fine grid
  coarse.writeFloatLE(0, 9);
  const fine = Buffer.alloc(16);
  [0, 0, 10, 10].forEach((z, i) => fine.writeFloatLE(z, i * 4));
  return Buffer.concat([head, coarse, fine]);
}

const row = (x: number, y: number, z: number): V => ({ arr: [{ f64s: [1, 0, 0, x] }, { f64s: [0, 1, 0, y] }, { f64s: [0, 0, 1, z] }] });
const flat = (x: number, y: number, z: number): V => ({ f64s: [1, 0, 0, x, 0, 1, 0, y, 0, 0, 1, z] });
const ent = (cls: string, model: string, origin: number[]): V => ({ obj: [['keyValues3Data', { obj: [['values', { obj: [
  ['classname', { str: cls }], ['model', { str: model }], ['origin', { f64s: origin }],
] }]] }]] });
const mat = (m: string) => `materials/models/${m}.vmat`;
const tints = resource([['RERL', rerl([])], ['DATA', encodeKv3({ obj: [['m_vectorParams', { arr: [{ obj: [['m_name', { str: 'g_vColorTint0' }], ['m_value', { f64s: [1, 1, 1, 1] }]] }] }]] })]]);
const fx = (children: string[] = []) => resource([['RERL', rerl(children)], ['DATA', encodeKv3({ obj: [['m_Renderers', { arr: [] }], ['m_Children', { arr: children.map((c): V => ({ obj: [['m_ChildRef', { ref: c }]] })) }]] })]]);
const BUSH = 'maps/dota/worldnodes/n0_lr0_agg_prop_tree_oak_leaves_05_0.vmdl';

function world() {
  const pak: Record<string, Buffer> = {
    [BLANK]: Buffer.from('blank'),
    [`${mat('props_debris/barrel001')}_c`]: Buffer.from('m'), [`${mat('props_debris/fence_like')}_c`]: Buffer.from('m'),
    [`${mat('props_nature/grass01')}_c`]: Buffer.from('m'), [`${mat('props_tree/tree_oak_leaves_05')}_c`]: Buffer.from('m'),
    [`${mat('props_frostivus/snow_pile')}_c`]: Buffer.from('m'), [`${mat('props_structures/tower_wall')}_c`]: Buffer.from('m'),
    'materials/blends/mod_radiant_000.vmat_c': tints, 'materials/blends/dire_lava_tint.vmat_c': tints,
    'models/props_debris/barrel001.vmdl_c': names(mat('props_debris/barrel001')),
    'models/props_debris/fence_like.vmdl_c': names(mat('props_debris/fence_like')),
    'models/props_frostivus/snow_pile.vmdl_c': names(mat('props_frostivus/snow_pile')),
    'models/props_structures/tower.vmdl_c': names(mat('props_structures/tower_wall')),
    'models/props_debris/lamp001.vmdl_c': names(mat('props_debris/barrel001')),
    // three trees: two of one kind and a light one of another, a mesh of their own each
    'models/props_tree/dire_tree004.vmdl_c': resource([['RERL', rerl(['models/props_tree/dire_tree004.vmesh'])]]),
    'models/props_tree/dire_tree004.vmesh_c': Buffer.alloc(900),
    'models/props_tree/dire_tree004b.vmdl_c': resource([['RERL', rerl(['models/props_tree/dire_tree004b.vmesh'])]]),
    'models/props_tree/dire_tree004b.vmesh_c': Buffer.alloc(500),
    'models/props_tree/tree_oak_01.vmdl_c': resource([['RERL', rerl(['models/props_tree/tree_oak_01.vmesh'])], ['DATA', names(mat('props_tree/tree_oak_leaves_05'))]]),
    'models/props_tree/tree_oak_01.vmesh_c': Buffer.alloc(700),
    'particles/rain_fx/snow.vpcf_c': fx(), 'particles/rain_fx/rain.vpcf_c': fx(),
    'particles/econ/courier/c/ambient.vpcf_c': fx(), 'particles/econ/events/e/used.vpcf_c': fx(),
    'particles/dire_fx/bad_ancient_ambient.vpcf_c': fx(), 'particles/dire_fx/torch_flame.vpcf_c': fx(),
    'particles/dire_fx/dire_tower002_destruction.vpcf_c': fx(),
    // an ability's effect names the rain as a child: the rain stays
    'particles/units/hero/spell.vpcf_c': fx(['particles/rain_fx/rain.vpcf']),
    'scripts/items/items_game.txt': Buffer.from('"asset" "particles/base/tp.vpcf" "modifier" "particles/econ/events/e/used.vpcf"'),
    [FOW_FROM]: Buffer.from('not a material'), [`${FOW_TEXTURES[0][1]}_c`]: Buffer.from('black'),
  };
  const node = resource([['DATA', encodeKv3({ obj: [
    ['m_sceneObjects', { arr: [
      { obj: [['m_renderableModel', { str: 'models/props_debris/barrel001.vmdl' }], ['m_vTransform', row(100, 100, 0)]] },
      // a fence on a blocked cell, twice, and once in the open
      { obj: [['m_renderableModel', { str: 'models/props_debris/fence_like.vmdl' }], ['m_vTransform', row(10, 10, 0)]] },
      { obj: [['m_renderableModel', { str: 'models/props_debris/fence_like.vmdl' }], ['m_vTransform', row(70, 10, 0)]] },
      { obj: [['m_renderableModel', { str: 'models/props_debris/fence_like.vmdl' }], ['m_vTransform', row(100, 150, 0)]] },
    ] }],
    ['m_aggregateSceneObjects', { arr: [
      { obj: [['m_renderableModel', { str: BUSH }], ['m_fragmentTransforms', { arr: [flat(150, 150, 0)] }]] },
      { obj: [['m_renderableModel', { str: 'models/props_tree/tree_oak_01.vmdl' }], ['m_fragmentTransforms', { arr: [] }]] },
    ] }],
  ] })]]);
  const lump = resource([['DATA', encodeKv3({ obj: [['m_entityKeyValues', { arr: [
    ent('ent_dota_tree', 'models/props_tree/tree_oak_01.vmdl', [130, 130, 0]),
    ent('prop_dynamic_clientside', 'models/props_frostivus/snow_pile.vmdl', [130, 130, 0]),
    ent('npc_dota_tower', 'models/props_structures/tower.vmdl', [200, 200, 0]),
    ent('trigger_multiple', 'models/props_debris/fence_like.vmdl', [10, 10, 0]),
  ] }]] })]]);
  const map: Record<string, Buffer> = {
    'maps/dota.gnv': gnv(), 'maps/dota.vhcg': vhcg(),
    'maps/dota/worldnodes/n0.vwnod_c': node, 'maps/dota/entities/default_ents.vents_c': lump,
    [`${BUSH}_c`]: resource([['RERL', rerl([mat('props_tree/tree_oak_leaves_05')])], ['DATA', encodeKv3({ obj: [['m_material', { str: mat('props_tree/tree_oak_leaves_05') }]] })]]),
    'maps/dota.vmap_c': names(mat('props_nature/grass01'), 'materials/blends/mod_radiant_000.vmat', 'materials/blends/dire_lava_tint.vmat',
      'models/props_tree/dire_tree004.vmdl', 'models/props_tree/dire_tree004b.vmdl', 'models/props_debris/lamp001.vmdl',
      'particles/dire_fx/bad_ancient_ambient.vpcf', 'particles/dire_fx/torch_flame.vpcf', 'particles/dire_fx/dire_tower002_destruction.vpcf',
      'particles/rain_fx/snow.vpcf', 'particles/not_in_pak.vpcf'),
  };
  return { pak: fake(pak), map: fake(map) };
}

const paths = (plan: Plan, g: (typeof GROUPS)[number]) => (plan.get(g) ?? []).map(([p]) => p);

test('the plan reads every group off the map, and keeps what blocks the way, the trees and what plays', () => {
  const { pak, map } = world();
  const plan = drain(planSteps(map, pak, '/nowhere/pak01_dir.vpk'));
  assert.deepEqual([...plan.keys()], [...GROUPS]);
  assert.deepEqual(paths(plan, 'grass'), [`${BUSH}_c`, `${mat('props_nature/grass01')}_c`]);
  const [, bush] = plan.get('grass')![0];
  assert.equal(bush.kind, 'bytes');
  assert.deepEqual(references((bush as { data: Buffer }).data), ['materials/dev/transparent.vmat']);
  // the barrel is clutter, the fence blocks the way, the snow pile is walkable clutter of a seasonal folder
  assert.deepEqual(paths(plan, 'smallRocks'), [`${mat('props_debris/barrel001')}_c`, `${mat('props_frostivus/snow_pile')}_c`]);
  assert.deepEqual(paths(plan, 'mapFx'), ['particles/dire_fx/bad_ancient_ambient.vpcf_c']);
  assert.deepEqual(paths(plan, 'fires'), ['particles/dire_fx/torch_flame.vpcf_c']);
  assert.deepEqual(paths(plan, 'weather'), ['particles/rain_fx/snow.vpcf_c']);
  assert.deepEqual(paths(plan, 'courierFx'), ['particles/econ/courier/c/ambient.vpcf_c']);
  assert.deepEqual(paths(plan, 'eventFx'), []);
  const light = { kind: 'model', from: 'models/props_tree/dire_tree004b.vmdl_c' };
  assert.deepEqual(plan.get('trees'), [['models/props_tree/dire_tree004.vmdl_c', light], ['models/props_tree/tree_oak_01.vmdl_c', light]]);
  assert.deepEqual(plan.get('treesSimple'), [['models/props_tree/dire_tree004.vmdl_c', light]]);
  assert.deepEqual(plan.get('dusk'), [['materials/blends/mod_radiant_000.vmat_c', { kind: 'darken', k: 0.65 }]]);
  assert.deepEqual(paths(plan, 'fowEdge'), []);
  const s = samples(drain(mapNamesSteps(map, pak)), pak, plan);
  assert.deepEqual(s.fires.models, ['models/props_debris/lamp001.vmdl']);
  assert.deepEqual(s.trees.swaps, [['models/props_tree/dire_tree004.vmdl', 'models/props_tree/dire_tree004b.vmdl'], ['models/props_tree/tree_oak_01.vmdl', 'models/props_tree/dire_tree004b.vmdl']]);
  assert.equal(s.trees.after, 'models/props_tree/dire_tree004b.vmdl');
  assert.deepEqual(s.weather.particles, ['particles/rain_fx/snow.vpcf']);
  assert.deepEqual(s.grass.materials, [mat('props_nature/grass01')]);
});

test('a mod\'s particles are spared too, and the pak puts each fill in', () => {
  const { pak, map } = world();
  const plan = drain(planSteps(map, pak, '/nowhere/pak01_dir.vpk'));
  drain(spareSteps(plan, pak, '/nowhere/pak01_dir.vpk', new Set(['particles/econ/courier/c/ambient.vpcf_c'])));
  assert.deepEqual(paths(plan, 'courierFx'), []);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-opt-'));
  try {
    fs.writeFileSync(path.join(dir, 'out_dir.vpk'), decorPak(pak, plan, ['grass', 'smallRocks', 'weather', 'trees', 'dark', 'nope']));
    const out = openVpkIndex(path.join(dir, 'out_dir.vpk'));
    assert.deepEqual(out.read(`${mat('props_nature/grass01')}_c`), Buffer.from('blank'));
    assert.ok(out.read('models/props_tree/dire_tree004.vmdl_c')!.equals(pak.read('models/props_tree/dire_tree004b.vmdl_c')!));
    assert.ok(out.read('particles/rain_fx/snow.vpcf_c')!.length > 0);
    assert.ok(out.has(`${BUSH}_c`) && out.has('materials/blends/mod_radiant_000.vmat_c'));
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('the pak lays another map\'s ground first, a colour over it, and files under and over', () => {
  const { pak } = world();
  const plan: Plan = new Map(GROUPS.map((g) => [g, []]));
  plan.get('stains')!.push(['materials/overlays/a.vmat_c', { kind: 'bytes', data: Buffer.from('ours') }]);
  const under = { ext: 'txt', folder: 'x', name: 'under', crc: 0, preload: Buffer.alloc(0), data: Buffer.from('u') };
  const extra = { ...under, name: 'extra', data: Buffer.from('e') };
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-opt-'));
  try {
    const vpk = decorPak(pak, plan, ['stains'], [['materials/blends/ours.vmat', 'materials/blends/mod_radiant_000.vmat']],
      { tint: [128, 64, 255], grounds: ['materials/blends/ours.vmat', 'materials/blends/gone.vmat'], under: [under], extra: [extra] });
    fs.writeFileSync(path.join(dir, 'out_dir.vpk'), vpk);
    const out = openVpkIndex(path.join(dir, 'out_dir.vpk'));
    assert.deepEqual([...out.paths()].sort(), ['materials/blends/ours.vmat_c', 'materials/overlays/a.vmat_c', 'x/extra.txt', 'x/under.txt']);
    assert.ok(!out.read('materials/blends/ours.vmat_c')!.equals(tints));
    assert.throws(() => decorPak(world().map, plan, []), /transparent|В игре нет/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('walkability counts each placed prop on the navigation grid, and a map without one has none', () => {
  const { pak, map } = world();
  const walk = mapWalkability(map, pak)!;
  assert.deepEqual(walk.stats.get(mat('props_debris/fence_like')), { inBounds: 3, walkable: 1, all3x3: 1, groundTotal: 3, groundWalkable: 1 });
  assert.ok(walk.protectedMats.has(mat('props_structures/tower_wall')) && walk.protectedMats.has(mat('props_tree/tree_oak_leaves_05')));
  assert.equal(mapWalkability(fake({}), pak), null);
  assert.equal(mapWalkability(fake({ 'maps/dota.gnv': Buffer.from('bad') }), pak), null);
});

test('the grids read as main reads them, and refuse what is not theirs', () => {
  const g = parseGridNav(gnv());
  assert.equal(g.flagsAtCell(0, 0), 0);
  assert.equal(g.flagsAtCell(9, 9), undefined);
  assert.ok(g.walkable(100, 100) && !g.walkable(10, 10));
  const h = parseHeightGrid(vhcg());
  assert.equal(h.heightAt(0, 0), 0);
  assert.equal(h.heightAt(64, 64), 5);
  assert.equal(h.heightAt(64, 128), undefined);
  assert.equal(h.heightAt(200, 10), 0);
  assert.equal(h.heightAt(-1, 0), undefined);
  assert.equal(h.highestNear(64, 100, 16), 9.0625);
  assert.throws(() => parseGridNav(Buffer.alloc(40)), /bad header/);
  assert.throws(() => parseHeightGrid(Buffer.alloc(40)), /bad header/);
  assert.throws(() => parseHeightGrid(vhcg().subarray(0, 50)), /truncated/);
});

test('what is reached from outside the silenced, child after child, stays', () => {
  const graph = { refs: new Map([['a', ['b']], ['b', ['c']], ['c', []], ['x', ['y']], ['y', []], ['s', []]]), swaps: swapsOf('"asset" "particles/A.vpcf" "modifier" "particles/S.vpcf"') };
  graph.refs.set('particles/s.vpcf_c', []);
  assert.deepEqual(graph.swaps, [['particles/a.vpcf_c', 'particles/s.vpcf_c']]);
  assert.deepEqual([...inUse(graph, new Set(['b', 'c', 'y', 'particles/s.vpcf_c']), [])].sort(), ['b', 'c', 'particles/s.vpcf_c', 'y']);
  assert.deepEqual([...inUse(graph, new Set(['x', 'y']), ['x'])].sort(), ['x', 'y']);
  assert.equal(compiled('Particles\\A.vpcf'), 'particles/a.vpcf_c');
});
