// Which of the game's trees a node of the map's 3D view is, by its name (renderer/catalog/decor/map-trees.ts).
import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { propTintMaskOf, treeModelOf } from '../renderer/catalog/decor/map-trees.ts';

test('a tree node names its model, with or without the dot three takes out', () => {
  assert.equal(treeModelOf('dire_tree004.dire_tree004_model'), 'dire_tree004');
  assert.equal(treeModelOf('dire_tree004dire_tree004_model'), 'dire_tree004');
  assert.equal(treeModelOf('tree_oak_01btree_oak_01b_model'), 'tree_oak_01b');
  assert.equal(treeModelOf('tree_pine_01tree_pine_01_model_3'), 'tree_pine_01');
  assert.equal(treeModelOf('Tree_Pine_01Tree_Pine_01_model'), 'tree_pine_01');
  // a part of another material keeps its number when three takes the dot out
  assert.equal(treeModelOf('tree_oak_01btree_oak_01b_model12'), 'tree_oak_01b');
  assert.equal(treeModelOf('tree_oak_01btree_oak_01b_model12_4'), 'tree_oak_01b');
});

test("a tower node names its model, its base and the Dire's parts too, which a tower set swaps", () => {
  assert.equal(treeModelOf('dire_tower002dire_tower002'), 'dire_tower002');
  assert.equal(treeModelOf('dire_tower002dire_tower002_3'), 'dire_tower002');
  assert.equal(treeModelOf('radiant_tower002radiant_tower002_model'), 'radiant_tower002');
  assert.equal(treeModelOf('radiant_tower002radiant_tower_base001'), 'radiant_tower002');
  // the bases the map merged into one draw stay as they are
  assert.equal(treeModelOf('n0_lr0_agg_prop_radiant_tower_base002_0'), null);
});

test('the merged trees and other nodes name none', () => {
  assert.equal(treeModelOf('n0_lr0_agg_prop_tree_oak_leaves_05_12'), null);
  assert.equal(treeModelOf('dire_tree004tree_dire_04_stump_model'), null);
  assert.equal(treeModelOf('rock_01'), null);
  assert.equal(treeModelOf(''), null);
});

test("a set's model finds its tint mask in its own export, so the map's tint stays inside the mask", () => {
  const json = { textures: [{ source: 0 }, { source: 1 }], images: [{ name: 'tower_dire_rock_golem_color_png_1a2b3c4d.vtex' }, { name: 'tower_dire_rock_golem_tintmask_png_5e6f7a8b.vtex' }] };
  const mat = (vmat: unknown) => Object.assign(new THREE.MeshStandardMaterial(), { userData: { vmat } });
  const masked = mat({ IntParams: { F_TINT_MASK: 1 }, TextureParams: { g_tTintMask: 'materials/models/props_structures/rock_golem/tower_dire_rock_golem_tintmask_png_5e6f7a8b.vtex' } });
  assert.equal(propTintMaskOf(masked, json), 1);
  // without the switch the game tints all of it, and a mask the export left out names none
  assert.equal(propTintMaskOf(mat({ IntParams: {}, TextureParams: { g_tTintMask: 'x/tower_dire_rock_golem_tintmask_png_5e6f7a8b.vtex' } }), json), null);
  assert.equal(propTintMaskOf(mat({ IntParams: { F_TINT_MASK: 1 }, TextureParams: { g_tTintMask: 'x/other.vtex' } }), json), null);
});
