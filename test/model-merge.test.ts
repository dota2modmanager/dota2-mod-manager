/* A second model carried inside the first (src/model-merge.ts). */
import test from 'node:test';
import assert from 'node:assert/strict';
import { mergedModel, withBlocks } from '../src/model-merge.ts';
import { unplacedInto } from '../src/item-in-body.ts';
import { keyValuesWithParticles, modelParticleEntries } from '../src/model-particles.ts';
import { numberOf, readKv3, type Kv3Node } from '../src/kv3.ts';
import { references, resourceBlock, resourceBlocks } from '../src/resource.ts';
import { encodeKv3, resource, rerl, type V } from './helpers/kv3-build.ts';

const strs = (x: string[]): V => ({ arr: x.map((str): V => ({ str })) });
const mesh = (name: string, index: number, data: number, vbib: number, morph = -1): [string, V][] => [
  ['name', { str: name }], ['mesh_index', { int: index }], ['data_block', { int: data }], ['vbib_block', { int: vbib }], ['morph_block', { int: morph }], ['morph_texture', { str: '' }],
];
const skeleton = (names: string[], parents: number[]): V => ({ obj: [['m_boneName', strs(names)], ['m_nParent', { i32s: parents }]] });

function model(opts: { meshes: [string, V][][]; names: string[]; parents: number[]; table: number[]; starts: number[]; refs: string[]; pad: string }): Buffer {
  return resource([
    ['MDAT', Buffer.from(`${opts.pad}-mesh`)], ['MBUF', Buffer.from(`${opts.pad}-buffers`)],
    ['CTRL', encodeKv3({ obj: [['embedded_meshes', { objs: opts.meshes }], ['pool_size_hint_mesh', { int: 100 }]] })],
    ['RERL', rerl(opts.refs)],
    ['DATA', encodeKv3({ obj: [
      ['m_refMeshGroupMasks', { i32s: [5] }], ['m_refLODGroupMasks', { i32s: [255] }],
      ['m_modelSkeleton', skeleton(opts.names, opts.parents)],
      ['m_remappingTable', { i32s: opts.table }], ['m_remappingTableStarts', { i32s: opts.starts }],
      ['m_materialGroups', { objs: [[['m_name', { str: 'default' }], ['m_materials', strs(opts.refs)]]] }],
    ] })],
  ]);
}
const first = () => model({ meshes: [mesh('a', 0, 0, 1)], names: ['Root', 'arm'], parents: [-1, 0], table: [1, 0], starts: [0], refs: ['materials/a.vmat'], pad: 'first' });
const second = (meshes = [mesh('b', 0, 0, 1)]) => model({ meshes, names: ['root', 'skirt', 'tip'], parents: [-1, 0, 1], table: [2, 1, 0], starts: [0], refs: ['materials/b.vmat'], pad: 'second' });

const ints = (kv: ReturnType<typeof readKv3>, n: Kv3Node | undefined) => (n?.kind === 'array' ? n.items.map((x) => (x.kind === 'number' ? numberOf(kv, x) : null)) : []);
const get = (kv: ReturnType<typeof readKv3>, k: string) => (kv.root.kind === 'object' ? kv.root.members.get(k) : undefined);
const texts = (n: Kv3Node | undefined) => (n?.kind === 'array' ? n.items.map((x) => (x.kind === 'string' ? x.value : '')) : []);

test('a block added lies on a 16-byte line, and the file reads as before', () => {
  const out = withBlocks(first(), [{ name: 'MDAT', data: Buffer.from('x') }, { name: 'MBUF', data: Buffer.from('yz') }]);
  const blocks = resourceBlocks(out);
  assert.deepEqual(blocks.slice(0, 5).map((b) => b.name), resourceBlocks(first()).map((b) => b.name));
  assert.equal(out.toString('ascii', blocks[0].at, blocks[0].at + blocks[0].size), 'first-mesh');
  assert.equal(out.toString('ascii', blocks[5].at, blocks[5].at + 1), 'x');
  assert.equal(out.toString('ascii', blocks[6].at, blocks[6].at + 2), 'yz');
  assert.equal(blocks[5].at % 16, 0);
  assert.equal(out.readUInt32LE(0), out.length);
});

test('the second model comes in as a mesh of the first, on a skeleton of both', () => {
  const out = mergedModel(first(), second()) as Buffer;
  const blocks = resourceBlocks(out);
  const ctrl = readKv3(resourceBlock(out, 'CTRL').data);
  const data = readKv3(resourceBlock(out, 'DATA').data);
  const meshes = get(ctrl, 'embedded_meshes');
  assert.ok(meshes?.kind === 'array' && meshes.items.length === 2);
  const m = meshes.items[1];
  const field = (k: string) => { const n = m.kind === 'object' ? m.members.get(k) : null; return numberOf(ctrl, n as never); };
  assert.equal(field('mesh_index'), 1);
  assert.equal(blocks[field('data_block') as number].name, 'MDAT');
  assert.equal(out.toString('ascii', blocks[field('vbib_block') as number].at, blocks[field('vbib_block') as number].at + 14), 'second-buffers');
  assert.deepEqual(ints(ctrl, get(ctrl, 'embedded_meshes')).length, 2);
  const skel = get(data, 'm_modelSkeleton');
  const bones = skel?.kind === 'object' ? skel.members : new Map();
  assert.deepEqual(texts(bones.get('m_boneName')), ['Root', 'arm', 'skirt', 'tip'], 'a bone of the same name in another case is the same bone');
  assert.deepEqual(ints(data, bones.get('m_nParent')), [-1, 0, 0, 2]);
  assert.deepEqual(ints(data, get(data, 'm_remappingTable')), [1, 0, 3, 2, 0]);
  assert.deepEqual(ints(data, get(data, 'm_remappingTableStarts')), [0, 2]);
  assert.deepEqual(ints(data, get(data, 'm_refMeshGroupMasks')), [5, 5]);
  assert.deepEqual(ints(data, get(data, 'm_refLODGroupMasks')), [255, 255]);
  assert.deepEqual(references(out), ['materials/a.vmat', 'materials/b.vmat']);
});

test('a morph block that names no morph keeps the second model out', () => {
  assert.equal(mergedModel(first(), second([mesh('b', 0, 0, 1, 2)])), null);
});

/* A hero's body names its mesh fields the newer way and keeps its buffers in MVTX/MIDX blocks
   listed under m_nBlockIndex; a face of its own is a morph (MRPH) its animations drive by number. */
const ctrl = (name: string, min: number, max: number): [string, V][] => [['m_szName', { str: name }], ['m_szType', { str: 'default' }], ['min', { dbl: min }], ['max', { dbl: max }]];
const op = (code: string, data: number): [string, V][] => [['m_OpCode', { str: code }], ['m_Data', { dbl: data }]];
const morph = (ctrls: [string, V][][], rules: [string, V][][][]) => encodeKv3({ obj: [
  ['m_FlexControllers', { objs: ctrls }],
  ['m_FlexRules', { objs: rules.map((ops): [string, V][] => [['m_nFlex', { int: 0 }], ['m_FlexOps', { objs: ops }]]) }],
] });
/** Key values as a model's DATA keeps them, for one that lists particles of its own. */
const info = (text?: string): [string, V][] => (text === undefined ? [] : [['m_modelInfo', { obj: [['m_keyValueText', { str: text }]] }]]);
function body(face: Buffer | null, keys?: string): Buffer {
  const row: [string, V][] = [['m_name', { str: 'body' }], ['m_nMeshIndex', { int: 0 }], ['m_nDataBlock', { int: 0 }], ['m_nMorphBlock', { int: face ? 3 : -1 }],
    ['m_vertexBuffers', { objs: [[['m_nBlockIndex', { int: 1 }]]] }], ['m_indexBuffers', { objs: [[['m_nBlockIndex', { int: 2 }]]] }]];
  return resource([
    ['MDAT', encodeKv3({ obj: [['m_skeleton', { obj: [['m_bones', { objs: [[['m_boneName', { str: 'Root' }]]] }]] }]] })],
    ['MVTX', Buffer.from('body-vertices')], ['MIDX', Buffer.from('body-indices')],
    ...(face ? [['MRPH', face] as [string, Buffer]] : []),
    ['CTRL', encodeKv3({ obj: [['embedded_meshes', { objs: [row] }]] })],
    ['RERL', rerl(['materials/body.vmat'])],
    ['DATA', encodeKv3({ obj: [
      ...info(keys),
      ['m_refMeshGroupMasks', { i32s: [1] }], ['m_refLODGroupMasks', { i32s: [1] }],
      ['m_modelSkeleton', { obj: [['m_boneName', strs(['Root', 'jaw'])], ['m_nParent', { i32s: [-1, 0] }], ['m_boneScaleParent', { f64s: [1, 1] }]] }],
      ['m_remappingTable', { i32s: [0, 1] }], ['m_remappingTableStarts', { i32s: [0] }],
      ['m_materialGroups', { objs: [[['m_name', { str: 'default' }], ['m_materials', strs(['materials/body.vmat'])]]] }],
    ] })],
  ]);
}
/** An older-layout hat with a beard: its morph reads `ctrls` by number. */
function hat(face: Buffer | null, keys?: string): Buffer {
  return resource([
    ['MDAT', encodeKv3({ obj: [['m_skeleton', { obj: [['m_bones', { objs: [[['m_boneName', { str: 'hat' }]]] }]] }]] })],
    ['VBIB', Buffer.from('hat-buffers')],
    ...(face ? [['MRPH', face] as [string, Buffer]] : []),
    ['CTRL', encodeKv3({ obj: [['embedded_meshes', { objs: [mesh('hat', 0, 0, 1, face ? 2 : -1)] }]] })],
    ['RERL', rerl(['materials/hat.vmat'])],
    ['DATA', encodeKv3({ obj: [
      ...info(keys),
      ['m_refMeshGroupMasks', { i32s: [1] }], ['m_refLODGroupMasks', { i32s: [2] }],
      ['m_modelSkeleton', skeleton(['root', 'hat', 'stale'], [-1, 0, 1])],
      // a stale palette tail: the mesh's own skeleton has one bone, the table three
      ['m_remappingTable', { i32s: [1, 2, 0] }], ['m_remappingTableStarts', { i32s: [0] }],
      ['m_materialGroups', { objs: [[['m_name', { str: 'default' }], ['m_materials', strs(['materials/hat.vmat'])]]] }],
    ] })],
  ]);
}
const rows = (out: Buffer) => { const c = readKv3(resourceBlock(out, 'CTRL').data); const m = get(c, 'embedded_meshes'); return { c, rows: m?.kind === 'array' ? m.items : [] }; };
const num = (kv: ReturnType<typeof readKv3>, n: Kv3Node | undefined, k: string) => { const v = n?.kind === 'object' ? n.members.get(k) : undefined; return v?.kind === 'number' ? numberOf(kv, v) : null; };

test('a hat of the older layout goes into a body of the newer one, every block it names with it', () => {
  const out = mergedModel(body(null), hat(null)) as Buffer;
  const blocks = resourceBlocks(out);
  const { c, rows: r } = rows(out);
  assert.equal(r.length, 2);
  assert.equal(num(c, r[1], 'mesh_index'), 1, 'the row keeps its own layout, numbered after the body\'s');
  assert.equal(blocks[num(c, r[1], 'data_block') as number].name, 'MDAT');
  assert.equal(blocks[num(c, r[1], 'vbib_block') as number].name, 'VBIB');
  const data = readKv3(resourceBlock(out, 'DATA').data);
  assert.deepEqual(ints(data, get(data, 'm_refLODGroupMasks')), [1, 2], 'the hat keeps its own level of detail');
  assert.deepEqual(ints(data, get(data, 'm_remappingTable')), [0, 1, 2], 'only the mesh\'s own bone of the palette comes along');
  const skel = get(data, 'm_modelSkeleton');
  const scale = skel?.kind === 'object' ? skel.members.get('m_boneScaleParent') : undefined;
  assert.equal(scale?.kind === 'array' && scale.items.length, 4, 'a bone with no scale of its own gets 1');
  assert.deepEqual(references(out), ['materials/body.vmat', 'materials/hat.vmat']);
});

test('a beard is fitted to the face it sits on: a controller the body has is read by its number, a new one goes on the end', () => {
  const face = morph([ctrl('jaw_open', 0, 1), ctrl('smile', 0, 1)], [[op('FLEX_OP_FETCH1', 0)]]);
  // a constant of its own, as every face the game ships has, to copy a new operator's shape from
  const beard = morph([ctrl('smile', 0, 2), ctrl('beard_wave', 0, 1)], [[op('FLEX_OP_FETCH1', 0), op('FLEX_OP_FETCH1', 1)], [op('FLEX_OP_CONST', 0.5)]]);
  const out = mergedModel(body(face), hat(beard)) as Buffer;
  assert.ok(out);
  const host = readKv3(resourceBlock(out, 'MRPH').data);
  const names = (kv: ReturnType<typeof readKv3>) => { const l = get(kv, 'm_FlexControllers'); return l?.kind === 'array' ? l.items.map((x) => (x.kind === 'object' && x.members.get('m_szName')?.kind === 'string' ? (x.members.get('m_szName') as { value: string }).value : '')) : []; };
  assert.deepEqual(names(host), ['jaw_open', 'smile', 'beard_wave'], 'the body\'s own numbers stay where its animations drive them');
  const carried = readKv3(resourceBlock(out, 'MRPH', 1).data);
  const rule = get(carried, 'm_FlexRules');
  const ops = rule?.kind === 'array' && rule.items[0].kind === 'object' ? rule.items[0].members.get('m_FlexOps') : undefined;
  const list = ops?.kind === 'array' ? ops.items.map((o) => [o.kind === 'object' && (o.members.get('m_OpCode') as { value: string }).value, num(carried, o, 'm_Data')]) : [];
  // smile was 0..2 in the beard and is 0..1 on the body: read as number 1, scaled by 2
  assert.deepEqual(list, [['FLEX_OP_FETCH1', 1], ['FLEX_OP_CONST', 2], ['FLEX_OP_MUL', 0], ['FLEX_OP_FETCH1', 2]]);
  // with no constant to copy, a range that needs scaling cannot be written: it stays out
  const bare = morph([ctrl('smile', 0, 2)], [[op('FLEX_OP_FETCH1', 0)]]);
  assert.equal(mergedModel(body(face), hat(bare)), null);
});

test('a beard on a body with no face brings its own; one of another type, or an operator this cannot renumber, stays out', () => {
  const beard = morph([ctrl('smile', 0, 1)], [[op('FLEX_OP_FETCH1', 0)]]);
  assert.ok(mergedModel(body(null), hat(beard)));
  const typed = encodeKv3({ obj: [['m_FlexControllers', { objs: [[['m_szName', { str: 'smile' }], ['m_szType', { str: 'eyelid' }], ['min', { dbl: 0 }], ['max', { dbl: 1 }]]] }], ['m_FlexRules', { objs: [] }]] });
  assert.equal(mergedModel(body(morph([ctrl('x', 0, 1), ctrl('smile', 0, 1)], [])), hat(typed)), null);
  const odd = morph([ctrl('frown', 0, 1)], [[op('FLEX_OP_DOMINATE', 0)]]);
  assert.equal(mergedModel(body(morph([ctrl('smile', 0, 1)], [])), hat(odd)), null);
});

test('a pick with no stock path goes into its one hero\'s body, its second model beside it (src/item-files.ts)', () => {
  const block = (heroes: string[]) => `"9001"\n{\n\t"model_player"\t"models/items/brew/hat.vmdl"\n\t"used_by_heroes"\n\t{\n${heroes.map((h) => `\t\t"${h}"\t"1"\n`).join('')}\t}\n}\n`;
  const files = new Map<string, Buffer>([['models/items/brew/hat.vmdl_c', hat(null)], ['models/heroes/brew/brew.vmdl_c', body(null)], ['models/items/brew/mug.vmdl_c', second()]]);
  const current = (at: string) => files.get(at);
  const bodyAt = (hero: string) => (hero === 'npc_dota_hero_brewmaster' ? 'models/heroes/brew/brew.vmdl_c' : null);
  const put = unplacedInto({ block: block(['npc_dota_hero_brewmaster']), source: 'Icebrew', skin: 0, extras: ['models/items/brew/mug.vmdl', 'models/items/brew/gone.vmdl'] }, current, bodyAt);
  assert.equal(put?.at, 'models/heroes/brew/brew.vmdl_c');
  assert.equal(rows(put!.model).rows.length, 3, 'the body, the hat and the mug');
  assert.equal(put?.extras, false, 'a second model the game has not got is said to be left out');
  assert.equal(unplacedInto({ block: block(['npc_dota_hero_brewmaster', 'npc_dota_hero_axe']), source: 'x', skin: 0, extras: [] }, current, bodyAt), null, 'not one hero\'s');
  assert.equal(unplacedInto({ block: block(['npc_dota_hero_axe']), source: 'x', skin: 0, extras: [] }, current, bodyAt), null, 'no body to go into');
  files.set('models/heroes/brew/brew.vmdl_c', Buffer.from('not a model'));
  assert.equal(unplacedInto({ block: block(['npc_dota_hero_brewmaster']), source: 'x', skin: 0, extras: [] }, current, bodyAt), null, 'a body this cannot read');
});

test('a pick that goes into its hero\'s body brings its effects onto the body (src/item-in-body.ts)', () => {
  /* Discord, 2026-12-17 to 2026-12-21, item table off: Morphling's Blade of Tears without its blades,
     which are its particle_create, and an effect picked for Arc Warden's head not shown. */
  const block = `"9002"\n{\n\t"model_player"\t"models/items/brew/hat.vmdl"\n\t"used_by_heroes"\n\t{\n\t\t"npc_dota_hero_brewmaster"\t"1"\n\t}\n}\n`;
  const own = keyValuesWithParticles('', ['particles/hat_own_ambient.vpcf']);
  const files = new Map<string, Buffer>([['models/items/brew/hat.vmdl_c', hat(null, own)], ['models/heroes/brew/brew.vmdl_c', body(null, keyValuesWithParticles('', ['particles/body_ambient.vpcf']))]]);
  const current = (at: string) => files.get(at);
  const bodyAt = () => 'models/heroes/brew/brew.vmdl_c';
  const put = unplacedInto({ block, source: 'Blades', skin: 0, extras: [], systems: ['particles/blade.vpcf', 'particles/picked.vpcf'], added: ['particles/picked.vpcf'], token: 'ab12cd34' }, current, bodyAt);
  assert.ok(put?.effects, 'its effects came along');
  const listed = modelParticleEntries(put.model).map((l) => l.path);
  assert.deepEqual(listed, ['particles/body_ambient.vpcf', 'particles/hat_own_ambient.vpcf', 'particles/blade.vpcf', 'particles/picked.vpcf'],
    'the body keeps its own, then the item\'s own ambients, its particle_create, and a picked effect that hangs on points as it is');
  for (const p of ['particles/hat_own_ambient.vpcf', 'particles/blade.vpcf']) assert.ok(references(put.model).includes(p), `${p} is loaded with the body`);
  assert.deepEqual(put.entries, [], 'nothing spread, nothing copied');
  // a body whose key values cannot be changed takes the item bare, and says so
  files.set('models/heroes/brew/brew.vmdl_c', body(null));
  const bare = unplacedInto({ block, source: 'Blades', skin: 0, extras: [], systems: ['particles/blade.vpcf'], added: [] }, current, bodyAt);
  assert.ok(bare && !bare.effects);
  assert.equal(modelParticleEntries(bare.model).length, 0);
  // an item with no effects at all is not said to have lost any
  files.set('models/items/brew/hat.vmdl_c', hat(null));
  assert.equal(unplacedInto({ block, source: 'x', skin: 0, extras: [] }, current, bodyAt)?.effects, true);
});
