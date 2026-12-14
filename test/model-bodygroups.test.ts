/* Body groups as a model's own default (src/model-bodygroups.ts). */
import test from 'node:test';
import assert from 'node:assert/strict';
import { arcanaGroups, hiddenMeshes, withBodygroups, withoutMeshes } from '../src/model-bodygroups.ts';
import { numberOf, readKv3 } from '../src/kv3.ts';
import { resourceBlock } from '../src/resource.ts';
import { encodeKv3, resource, rerl, type V } from './helpers/kv3-build.ts';

const model = (groups: string[], mask: number): Buffer => resource([['RERL', rerl([])], ['DATA', encodeKv3({ obj: [
  ['m_meshGroups', { arr: groups.map((str): V => ({ str })) }],
  ['m_nDefaultMeshGroupMask', { i64: mask }],
] })]]);
const maskOf = (b: Buffer) => {
  const kv = readKv3(resourceBlock(b, 'DATA').data);
  const n = kv.root.kind === 'object' ? kv.root.members.get('m_nDefaultMeshGroupMask') : null;
  return numberOf(kv, n as Extract<typeof n, { kind: 'number' }>);
};

test('a group takes the choice asked for, and the others stay as they were', () => {
  const m = model(['head_@0_#&0', 'head_@1_#&1', 'arm_l_@0_#&0', 'arm_l_@1_#&1'], 0b0101);
  assert.equal(maskOf(withBodygroups(m, new Map([['head', 1]])) as Buffer), 0b0110);
  assert.equal(maskOf(withBodygroups(m, new Map([['head', 1], ['arm_l', 1]])) as Buffer), 0b1010);
});

test('a mask of 1 held as its type alone takes another choice too', () => {
  // Planetfall's refit bracers: their dummy alone shown, mask 1 written with no bytes, as the game's file has it
  const m = resource([['RERL', rerl([])], ['DATA', encodeKv3({ obj: [
    ['m_meshGroups', { arr: ['arcana_@0_#&_dummy', 'arcana_@1_#&arms', 'arcana_@2_#&arms_style1'].map((str): V => ({ str })) }],
    ['m_nDefaultMeshGroupMask', { i64one: true }],
  ] })]]);
  assert.equal(maskOf(m), 1);
  assert.equal(maskOf(withBodygroups(m, new Map([['arcana', 1]])) as Buffer), 0b010);
  assert.equal(maskOf(withBodygroups(m, new Map([['arcana', 2]])) as Buffer), 0b100);
  assert.equal(maskOf(withBodygroups(m, new Map([['arcana', 0]])) as Buffer), 1, 'the choice it has');
});

test('a model emptied draws none of its meshes', () => {
  const m = resource([['RERL', rerl([])], ['DATA', encodeKv3({ obj: [
    ['m_nDefaultMeshGroupMask', { i64: -1 }],
    ['m_refMeshGroupMasks', { arr: [{ i64: -1 }] }],
  ] })]]);
  const out = withoutMeshes(m) as Buffer;
  assert.equal(maskOf(out), 0);
  const kv = readKv3(resourceBlock(out, 'DATA').data);
  const refs = kv.root.kind === 'object' ? kv.root.members.get('m_refMeshGroupMasks') : null;
  assert.deepEqual(refs?.kind === 'array' ? refs.items.map((n) => (n.kind === 'number' ? numberOf(kv, n) : null)) : null, [0]);
});

test('what is no model stays out', () => {
  assert.equal(withoutMeshes(model([], 1)), null);
});

test('a model without the group is no change', () => {
  assert.equal(withBodygroups(model(['head_@0_#&0'], 1), new Map([['tail', 1]])), null);
  assert.equal(withBodygroups(model([], 1), new Map([['head', 1]])), null);
});

test('the meshes of a choice turned off are named, for the preview to hide', () => {
  const m = resource([
    ['CTRL', encodeKv3({ obj: [['embedded_meshes', { objs: [[['name', { str: 'Upper' }], ['mesh_index', { int: 2 }]], [['name', { str: 'lower' }], ['mesh_index', { int: 3 }]]] }]] })],
    ['RERL', rerl([])],
    ['DATA', encodeKv3({ obj: [
      ['m_meshGroups', { arr: ['upper_@0_#&0', 'upper_@1_#&1', 'lower_@0_#&0', 'lower_@1_#&1'].map((str): V => ({ str })) }],
      ['m_nDefaultMeshGroupMask', { i64: 0b0101 }],
      ['m_refMeshGroupMasks', { i32s: [0, 0, 0b0001, 0b0100] }],
    ] })],
  ]);
  assert.deepEqual(hiddenMeshes(m, new Map([['upper', 1]])), ['upper']);
  assert.deepEqual(hiddenMeshes(m, new Map([['nothing', 1]])), []);
});

/** A model shaped like Planetfall's refit bracers: a dummy shown by default, and one mesh per style
 *  under the "arcana" group's choices 1 and 2. */
const arcanaModel = (choices: string[]): Buffer => resource([
  ['CTRL', encodeKv3({ obj: [['embedded_meshes', { objs: choices.map((name, i) => [['name', { str: name }], ['mesh_index', { int: i }]]) }]] })],
  ['RERL', rerl([])],
  ['DATA', encodeKv3({ obj: [
    ['m_meshGroups', { arr: choices.map((name, i): V => ({ str: `arcana_@${i}_#&${name}` })) }],
    ['m_nDefaultMeshGroupMask', { i64: 1 }],
    ['m_refMeshGroupMasks', { i32s: choices.map((_, i) => 1 << i) }],
  ] })],
]);

test('the arcana level picks the choice of a worn model\'s "arcana" group, one style\'s meshes', () => {
  const bracers = arcanaModel(['_dummy', 'arms', 'arms_style1']);
  // Planetfall in its first style is level 1, the cyan arms; in its second, level 2, the orange
  assert.deepEqual(hiddenMeshes(bracers, arcanaGroups(bracers, undefined, 1)!), ['_dummy', 'arms_style1']);
  assert.deepEqual(hiddenMeshes(bracers, arcanaGroups(bracers, undefined, 2)!), ['_dummy', 'arms']);
  // what an item sets for itself is kept beside it
  assert.deepEqual([...arcanaGroups(bracers, new Map([['head', 1]]), 1)!], [['head', 1], ['arcana', 1]]);
});

test('a level past a model\'s last choice takes the last; no level, no group or one already set changes nothing', () => {
  const stock = arcanaModel(['es_bracer_left', 'empty']);
  assert.deepEqual(arcanaGroups(stock, undefined, 2), new Map([['arcana', 1]]));
  assert.equal(arcanaGroups(stock, undefined, 0), undefined);
  const own = new Map([['arcana', 0]]);
  assert.equal(arcanaGroups(stock, own, 2), own);
  assert.equal(arcanaGroups(model(['head_@0_#&0'], 1), undefined, 1), undefined);
  assert.equal(arcanaGroups(null, undefined, 1), undefined);
  assert.equal(arcanaGroups(Buffer.from('not a model'), undefined, 1), undefined);
});
