/* Optimization's groups (src/map-optimize.ts, main's looks/map_optimize_tests.rs): which material,
 * particle and tree goes in which step, the old names opened into the steps, and what goes in place
 * of a file (src/map-optimize-files.ts, src/map-fow.ts). Valve's files cannot be committed: the
 * compiled files here are built by hand in the shapes the game's have. */
import test from 'node:test';
import assert from 'node:assert/strict';
import { expand, isDestruction, isTree, materialGroup, pakParticleGroup, resolvedGroup, treeKind } from '../src/map-optimize.ts';
import { mapParticleGroup } from '../src/map-lights.ts';
import { blocksPathing, isWalkableClutter, type MapWalk, type WalkStats } from '../src/map-walk.ts';
import { darkenMaterial, hideModelMaterial, sameFill, silentFrom, silentParticle, SHARED_BUSH_MATERIAL, tintMaterial } from '../src/map-optimize-files.ts';
import { FOW_BP, aghanimFow, sharpFow, FOW_FLOATS, FOW_FROM, FOW_TEXTURES } from '../src/map-fow.ts';
import { readKv3, numberOf } from '../src/kv3.ts';
import { references, resourceBlock } from '../src/resource.ts';
import { encodeKv3, resource, rerl, at, type V } from './helpers/kv3-build.ts';
import type { VpkIndex } from '../src/vpk.ts';

const fakePak = (files: Record<string, Buffer>): VpkIndex => ({
  size: 0, has: (p) => p in files, read: (p) => files[p] ?? null, paths: () => Object.keys(files),
});
const kvOf = (file: Buffer, block = 'DATA') => readKv3(resourceBlock(file, block).data);

test('materials go to their groups', () => {
  const cases: [string, string | null][] = [
    ['materials/nature/card_grass_01.vmat', 'grass'],
    ['materials/models/props_nature/plants001.vmat', 'grass'],
    ['materials/models/props_nature/grass_clump_cliffedge_green.vmat', 'grass'],
    // Dire bushes use tree_oak_leaves_08 (no trees); tree_oak_leaves_05 is shared with cuttable oaks
    ['materials/models/props_tree/tree_oak_leaves_08.vmat', 'grass'],
    ['materials/models/props_tree/tree_oak_leaves_05.vmat', null],
    ['materials/nature/card_flowers_01.vmat', 'critters'],
    ['materials/models/props_wildlife/frog.vmat', 'critters'],
    // Roshan pit walls, crystals and rim sticks stay on every step
    ['materials/models/props_nature/cliff_wall003_snow.vmat', null],
    ['materials/models/props_rock/crystal_01_color.vmat', null],
    ['materials/models/props_debris/bad_sticks001.vmat', null],
    ['materials/models/props_debris/wood_fence001_tintable.vmat', null],
    ['materials/models/props_structures/leanto_sticks_color.vmat', null],
    ['materials/models/props_nature/cliff_wall001.vmat', 'rocks'],
    ['materials/models/props_nature/river_rocks001.vmat', 'rocks'],
    ['materials/models/props_nature/boulder_01.vmat', 'rocks'],
    ['materials/models/props_rock/crystal_02.vmat', 'rocks'],
    ['materials/models/props_bones/bones_tintable_002.vmat', 'smallRocks'],
    ['materials/models/props_debris/neutral_creep_camp001.vmat', 'smallRocks'],
    ['materials/models/props_winter/present_color_red.vmat', 'smallRocks'],
    ['materials/models/props_magic/vapors_white_001.vmat', 'smallRocks'],
    ['materials/models/props_teams/bannerbase_dire.vmat', 'smallRocks'],
    ['materials/models/props_teams/team_diretide_banner_dire.vmat', 'smallRocks'],
    ['materials/models/promotional/team_banner_artifact.vmat', 'smallRocks'],
    ['materials/models/props_structures/dead_fish.vmat', 'smallRocks'],
    ['materials/models/props_teams/team_logo_dire.vmat', null],
    ['materials/models/props_gameplay/roshans_banner/roshans_banner.vmat', null],
    ['materials/models/props_structures/urn001.vmat', null],
    ['materials/overlays/blood001.vmat', 'stains'],
    ['materials/models/effects/riverflow.vmat', 'river'],
    ['materials/blends/dire_lava.vmat', 'river'],
    ['materials/models/effects/waterfall_00.vmat', 'waterfalls'],
    ['materials/models/effects/radiant_lightrays.vmat', 'rays'],
    ['materials/models/props_tree/tree_oak_leaves_00.vmat', null],
  ];
  for (const [m, g] of cases) assert.equal(materialGroup(m), g, m);
});

test('particles go to their groups, and a building keeps the effect it falls through', () => {
  assert.equal(mapParticleGroup('particles/addons_gameplay/lamp_flame_tintable.vpcf'), 'fires');
  assert.equal(mapParticleGroup('particles/world_creature_fx/fireflies.vpcf'), 'rays');
  assert.equal(mapParticleGroup('particles/world_environmental_fx/radiant_ambient_dust.vpcf'), 'mapFx');
  assert.ok(isDestruction('particles/dire_fx/dire_tower002_destruction.vpcf'));
  assert.ok(isDestruction('particles/radiant_fx2/radiant_tower002_dest_lvl1.vpcf'));
  assert.ok(!isDestruction('particles/dire_fx/bad_ancient_ambient.vpcf'));
  assert.equal(pakParticleGroup('particles/base_attacks/ranged_tower_bad.vpcf_c'), 'towerFx');
  assert.equal(pakParticleGroup('particles/econ/courier/x/y.vpcf_c'), 'courierFx');
  assert.equal(pakParticleGroup('particles/econ/events/ti10/a.vpcf_c'), 'eventFx');
  assert.equal(pakParticleGroup('particles/econ/events/ti10/a.vmat_c'), null);
  assert.equal(pakParticleGroup('particles/rain_fx/snow.vpcf_c'), 'weather');
  assert.equal(pakParticleGroup('particles/units/heroes/hero_axe/axe_beserkers_call.vpcf_c'), null);
});

test('the names from before the steps open into their steps', () => {
  assert.deepEqual(expand(['plants', 'trees']), ['critters', 'grass', 'trees']);
  assert.deepEqual(expand(['debris', 'water', 'lights']), ['stains', 'smallRocks', 'rocks', 'waterfalls', 'river', 'rays', 'fires']);
  assert.deepEqual(expand(['stains', 'rocks']), ['stains', 'smallRocks', 'rocks']);
  assert.deepEqual(expand(['stains', 'smallRocks']), ['stains', 'smallRocks']);
  assert.deepEqual(expand(['grass', 'grass', 'nope']), ['grass']);
});

test('a tree is a standing tree, and its kind leaves out its variant', () => {
  assert.equal(treeKind('models/props_tree/dire_tree004b.vmdl_c'), 'dire_tree');
  assert.equal(treeKind('models/props_tree/dire_tree007.vmdl'), 'dire_tree');
  assert.equal(treeKind('models/props_tree/tree_oak_02.vmdl'), 'tree_oak');
  assert.equal(treeKind('models/props_tree/tree_cine_02_low.vmdl'), 'tree_cine_low');
  assert.equal(treeKind('models/props_tree/tree_gnarly001.vmdl'), 'tree_gnarly');
  assert.ok(isTree('models/props_tree/dire_tree001.vmdl'));
  assert.ok(!isTree('models/props_tree/tree_stump_01.vmdl'));
  assert.ok(!isTree('models/props_tree/dire_tree002_grow.vmdl'));
  assert.ok(!isTree('models/props_structures/tower.vmdl'));
});

test('walkability keeps what blocks the way and takes walkable clutter of a seasonal folder', () => {
  const blocking: WalkStats = { inBounds: 11, walkable: 3, all3x3: 1, groundTotal: 11, groundWalkable: 3 };
  const overhead: WalkStats = { inBounds: 70, walkable: 13, all3x3: 3, groundTotal: 0, groundWalkable: 0 };
  const clutter: WalkStats = { inBounds: 6, walkable: 6, all3x3: 6, groundTotal: 6, groundWalkable: 6 };
  const cliffEdge: WalkStats = { inBounds: 17, walkable: 10, all3x3: 0, groundTotal: 15, groundWalkable: 10 };
  assert.ok(blocksPathing(blocking) && !isWalkableClutter(blocking));
  assert.ok(!blocksPathing(overhead) && !blocksPathing(clutter) && isWalkableClutter(clutter) && !isWalkableClutter(cliffEdge));
  const m = (s: string) => `materials/models/${s}.vmat`;
  const walk: MapWalk = {
    stats: new Map([
      [m('props_debris/custom_barrier'), blocking], [m('props_debris/dire_chain001_tint'), overhead],
      [m('props_frostivus/snow_pile'), clutter], [m('props_foliage/fern01'), clutter], [m('props_frostivus/shop_gift'), clutter],
      [m('props_structures/ancient_giant_skeleton'), clutter], [m('props_debris/bad_sticks001'), clutter],
    ]),
    protectedMats: new Set([m('props_frostivus/shop_gift'), m('effects/waterfall_00')]),
  };
  assert.equal(resolvedGroup(m('props_debris/custom_barrier'), walk), null);
  assert.equal(resolvedGroup(m('props_debris/dire_chain001_tint'), walk), 'smallRocks');
  assert.equal(resolvedGroup(m('props_frostivus/snow_pile'), walk), 'smallRocks');
  assert.equal(resolvedGroup(m('props_foliage/fern01'), walk), 'grass');
  assert.equal(resolvedGroup(m('props_frostivus/shop_gift'), walk), null);
  assert.equal(resolvedGroup(m('props_structures/ancient_giant_skeleton'), walk), null);
  assert.equal(resolvedGroup(m('props_debris/bad_sticks001'), walk), null);
  // what play wears guards grass and small debris only, the waterfalls step stays
  assert.equal(resolvedGroup(m('effects/waterfall_00'), walk), 'waterfalls');
  assert.equal(resolvedGroup(m('props_frostivus/snow_pile'), null), null);
});

test('the bushes\' model points at the transparent material, and nothing else of it changes', () => {
  const other = 'materials/models/props_nature/bush_spring_01.vmat';
  const name = 'maps/dota/worldnodes/n0_lr0_agg_prop_tree_oak_leaves_05_0.vmdl';
  const raw = resource([
    ['RERL', rerl([SHARED_BUSH_MATERIAL, other])],
    ['DATA', encodeKv3({ obj: [['m_name', { str: name }]] })],
    ['MDAT', encodeKv3({ obj: [['m_material', { str: SHARED_BUSH_MATERIAL.toUpperCase() }], ['m_other', { str: other }]] })],
  ]);
  const out = hideModelMaterial(raw, SHARED_BUSH_MATERIAL);
  assert.deepEqual(references(out), ['materials/dev/transparent.vmat', other]);
  assert.equal((at(kvOf(out).root, 'm_name') as { value: string }).value, name);
  const mdat = kvOf(out, 'MDAT').root;
  assert.equal((at(mdat, 'm_material') as { value: string }).value, 'materials/dev/transparent.vmat');
  assert.equal((at(mdat, 'm_other') as { value: string }).value, other);
  // a model that names none of it comes back as it was
  const plain = resource([['RERL', rerl([other])], ['DATA', encodeKv3({ obj: [['m_name', { str: name }]] })]]);
  assert.ok(hideModelMaterial(plain, SHARED_BUSH_MATERIAL).equals(plain));
});

const material = (tints: [string, number[]][]) => resource([['RERL', rerl([])], ['DATA', encodeKv3({ obj: [
  ['m_vectorParams', { arr: tints.map(([n, v]): V => ({ obj: [['m_name', { str: n }], ['m_value', { f64s: v }]] })) }],
] })]]);
const tintsOf = (file: Buffer) => {
  const kv = kvOf(file);
  return (at(kv.root, 'm_vectorParams') as unknown as { items: never[] }).items.map((p) => (at(p, 'm_value') as unknown as { items: never[] }).items.map((x) => +numberOf(kv, x).toFixed(4)));
};

test('a ground comes out darker, or in a colour, its alpha and other vectors left', () => {
  const file = material([['g_vColorTint0', [1, 0.5, 0.25, 1]], ['g_vColorTint1', [0.8, 0.8, 0.8, 0.5]], ['g_vSpecular', [1, 1, 1, 1]]]);
  assert.deepEqual(tintsOf(darkenMaterial(file, 0.5)), [[0.5, 0.25, 0.125, 1], [0.4, 0.4, 0.4, 0.5], [1, 1, 1, 1]]);
  assert.deepEqual(tintsOf(tintMaterial(file, [1, 0.5, 0])), [[1, 0.25, 0, 1], [0.8, 0.4, 0, 0.5], [1, 1, 1, 1]]);
  assert.throws(() => darkenMaterial(material([['g_vSpecular', [1, 1, 1, 1]]]), 0.5), /no colour tint/);
});

const particleFile = (extra: [string, V][] = []) => resource([['RERL', rerl(['particles/child.vpcf'])], ['DATA', encodeKv3({ obj: [
  ['m_Renderers', { arr: [{ obj: [['_class', { str: 'C_OP_RenderSprites' }]] }] }],
  ['m_Emitters', { arr: [{ obj: [['_class', { str: 'C_OP_InstantaneousEmitter' }]] }] }],
  ['m_Children', { arr: [{ obj: [['m_ChildRef', { ref: 'particles/child.vpcf' }]] }] }],
  ['m_nMaxParticles', { int: 16 }],
  ...extra,
] })]]);

test('a particle made silent keeps nothing that shows, and the smallest that reads is the one used', () => {
  const out = silentParticle(particleFile());
  const kv = kvOf(out);
  for (const key of ['m_Renderers', 'm_Emitters', 'm_Children']) assert.equal((at(kv.root, key) as { items: unknown[] }).items.length, 0, key);
  assert.equal(numberOf(kv, at(kv.root, 'm_nMaxParticles') as never), 16);
  assert.deepEqual(references(out), ['particles/child.vpcf']);
  const big = particleFile([['m_flNote', { str: 'x'.repeat(400) }]]);
  const pak = fakePak({ 'a.vpcf_c': Buffer.from('not a particle'), 'b.vpcf_c': big, 'c.vpcf_c': particleFile() });
  assert.ok(silentFrom(pak, ['a.vpcf_c', 'b.vpcf_c', 'c.vpcf_c', 'gone.vpcf_c']).length < big.length);
  assert.throws(() => silentFrom(fakePak({ 'a.vpcf_c': Buffer.from('x') }), ['a.vpcf_c']), /silent/);
});

test('fills compare as main\'s do', () => {
  assert.ok(sameFill({ kind: 'model', from: 'a' }, { kind: 'model', from: 'a' }));
  assert.ok(!sameFill({ kind: 'model', from: 'a' }, { kind: 'model', from: 'b' }));
  assert.ok(!sameFill({ kind: 'darken', k: 0.4 }, { kind: 'darken', k: 0.65 }));
  assert.ok(sameFill({ kind: 'bytes', data: Buffer.from('x') }, { kind: 'bytes', data: Buffer.from('x') }));
  assert.ok(!sameFill({ kind: 'material' }, { kind: 'particle' }));
});

/** The Aghanim's pass as the game ships it, in shape: its numbers, its sparkle, its two pictures. */
function aghanim(floats = FOW_FLOATS.map(([n]) => n)) {
  return resource([['RERL', rerl(['materials/dev/stars.vtex', 'materials/dev/nebula.vtex', 'materials/dev/keep.vtex'])], ['DATA', encodeKv3({ obj: [
    ['m_materialName', { str: 'materials/dev/deferred_post_process_aghanim.vmat' }],
    ['m_floatParams', { arr: floats.map((n): V => ({ obj: [['m_name', { str: n }], ['m_flValue', { dbl: 3 }]] })) }],
    ['m_vectorParams', { arr: [{ obj: [['m_name', { str: 'g_vSparklyColor' }], ['m_value', { f64s: [0.2, 0.3, 0.4, 0.5] }]] }] }],
    ['m_textureParams', { arr: [
      { obj: [['m_name', { str: 'g_tFog' }], ['m_pValue', { str: 'materials/dev/stars.vtex' }]] },
      { obj: [['m_name', { str: 'g_Nebula' }], ['m_pValue', { str: 'materials/dev/nebula.vtex_c' }]] },
    ] }],
  ] })]]);
}

test('the fog of war\'s edge is the Aghanim pass with its blur at 0, named as the frame\'s own pass', () => {
  const black = `${FOW_TEXTURES[0][1]}_c`;
  const out = sharpFow(fakePak({ [FOW_FROM]: aghanim(), [black]: Buffer.from('black') }));
  const kv = kvOf(out);
  assert.equal((at(kv.root, 'm_materialName') as { value: string }).value, 'materials/dev/deferred_post_process.vmat');
  const floats = (at(kv.root, 'm_floatParams') as unknown as { items: never[] }).items.map((p) => [(at(p, 'm_name') as { value: string }).value, +numberOf(kv, at(p, 'm_flValue') as never).toFixed(3)]);
  assert.deepEqual(floats, FOW_FLOATS);
  const tex = (at(kv.root, 'm_textureParams') as unknown as { items: never[] }).items.map((p) => (at(p, 'm_pValue') as { value: string }).value);
  assert.deepEqual(tex, [FOW_TEXTURES[0][1], `${FOW_TEXTURES[1][1]}_c`]);
  assert.deepEqual(references(out), ['materials/dev/keep.vtex', FOW_TEXTURES[0][1]]);
  assert.throws(() => sharpFow(fakePak({ [FOW_FROM]: aghanim() })), /no materials\/dev\/primary_black/);
  assert.throws(() => sharpFow(fakePak({ [black]: Buffer.from('black') })), /no materials\/dev\/deferred/);
  assert.throws(() => sharpFow(fakePak({ [FOW_FROM]: aghanim(['g_flFOWSoftness']), [black]: Buffer.from('b') })), /1 numbers and 2 pictures/);
});

test('Aghanim Battle Pass uses item 18713 and preserves the supplied material parameters', () => {
  const source = aghanim();
  const textures = Object.fromEntries(references(source).map((p) => [p + '_c', Buffer.from('texture')]));
  assert.equal(FOW_BP, 'materials/dev/deferred_post_process_aghanim_bp.vmat_c');
  const out = aghanimFow(fakePak({ [FOW_BP]: source, [FOW_FROM]: Buffer.from('wrong variant'), ...textures }));
  assert.deepEqual(references(out), references(source));
  const kv = kvOf(out);
  assert.equal((at(kv.root, 'm_materialName') as { value: string }).value, 'materials/dev/deferred_post_process.vmat');
  for (const [i] of FOW_FLOATS.entries()) assert.equal(numberOf(kv, at(kv.root, 'm_floatParams', i, 'm_flValue') as never), 3);
  assert.throws(() => aghanimFow(fakePak({ [FOW_BP]: source })), /Missing Aghanim/);
  assert.throws(() => aghanimFow(fakePak({ [FOW_FROM]: source, ...textures })), /Missing Aghanim/);
});
