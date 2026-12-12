/* A hero's own pedestal sewn into its loadout clips (src/loadout-pedestal.ts), on a model and a
 * particle shaped like the game's: Valve's own cannot be committed. On the game's own files the
 * sewing was checked for every hero (126 of 128; Dawnbreaker's and Kez's clips are too big for the
 * writer, as on main). */
import test from 'node:test';
import assert from 'node:assert/strict';
import { encodeKv3, resource } from './helpers/kv3-build.ts';
import { clip, heroModel, modelParticle } from './helpers/pedestal-fixture.ts';
import { numberOf, readKv3, type Kv3Block, type Kv3Node } from '../src/kv3.ts';
import { references, resourceBlock } from '../src/resource.ts';
import { readGlb, writeGlb } from '../src/glb-embed.ts';
import { isLoadout, liftedGlb, pedestalParticle, sewIntoLoadout } from '../src/loadout-pedestal.ts';

const kvOf = (file: Buffer, block = 'ANIM') => readKv3(resourceBlock(file, block).data);
const get = (n: Kv3Node | undefined, key: string) => (n?.kind === 'object' ? n.members.get(key) : undefined);
const items = (n: Kv3Node | undefined) => (n?.kind === 'array' ? n.items : []);
const str = (n: Kv3Node | undefined) => (n?.kind === 'string' ? n.value : undefined);
const num = (kv: Kv3Block, n: Kv3Node | undefined) => (n?.kind === 'number' ? numberOf(kv, n) : NaN);
const eventsOf = (file: Buffer, name: string) => {
  const anim = items(get(kvOf(file).root, 'm_animArray')).find((a) => str(get(a, 'm_name')) === name);
  return items(get(anim, 'm_eventArray'));
};

test('the loadout clips are the loadout and its entrance, not the statue or a run', () => {
  assert.ok(isLoadout(['ACT_DOTA_LOADOUT']));
  assert.ok(isLoadout(['ACT_DOTA_LOADOUT', 'faces_mask']));
  assert.ok(isLoadout(['ACT_DOTA_SPAWN', 'loadout']));
  assert.ok(!isLoadout(['ACT_DOTA_SPAWN']));
  assert.ok(!isLoadout(['ACT_DOTA_LOADOUT_STATUE']));
  assert.ok(!isLoadout(['ACT_DOTA_RUN', 'loadout']));
});

test('each loadout clip gets the event first, one particle a length of clip, named in the model', () => {
  const sewn = sewIntoLoadout(heroModel(), (f) => `particles/mm_pedestal/x_${f}.vpcf`)!;
  assert.deepEqual(sewn.particles, [{ path: 'particles/mm_pedestal/x_40.vpcf', seconds: 40 / 30 }]);
  const [first, second] = eventsOf(sewn.model, 'loadout_default');
  const data = get(first, 'm_EventData');
  assert.equal(str(get(first, 'm_sEventName')), 'AE_CL_CREATE_PARTICLE_EFFECT_CFG');
  assert.equal(str(get(data, 'name')), 'particles/mm_pedestal/x_40.vpcf');
  assert.equal(get(data, 'name')!.flag, 1, 'the name is a resource');
  assert.equal(str(get(data, 'config')), 'mm_pedestal');
  assert.equal(num(kvOf(sewn.model), get(first, 'm_nEndFrame')), -1);
  assert.equal(str(get(second, 'm_sEventName')), 'AE_CL_PLAYSOUND', "the clip's own events stay");
  assert.equal(eventsOf(sewn.model, 'spawn_loadout').length, 1);
  assert.equal(eventsOf(sewn.model, 'run').length, 0);
  assert.equal(eventsOf(sewn.model, 'statue').length, 0);
  assert.ok(references(sewn.model).includes('particles/mm_pedestal/x_40.vpcf'));
  assert.ok(references(sewn.model).includes('models/heroes/x/x.vmesh'));
});

test('a model sewn twice keeps one pedestal event a clip, the newer', () => {
  const once = sewIntoLoadout(heroModel(), (f) => `particles/mm_pedestal/x_${f}.vpcf`)!;
  const twice = sewIntoLoadout(once.model, (f) => `particles/mm_pedestal/y_${f}.vpcf`)!;
  const events = eventsOf(twice.model, 'loadout_default');
  assert.equal(events.length, 2);
  assert.equal(str(get(get(events[0], 'm_EventData'), 'name')), 'particles/mm_pedestal/y_40.vpcf');
});

test('a model without loadout clips, or without animations, carries none', () => {
  const runs = resource([['ANIM', encodeKv3({ obj: [['m_animArray', { objs: [clip('run', ['ACT_DOTA_RUN'], 20)] }]] })]]);
  assert.equal(sewIntoLoadout(runs, () => 'x.vpcf'), null);
  assert.equal(sewIntoLoadout(resource([['DATA', encodeKv3({ obj: [] })]]), () => 'x.vpcf'), null);
  assert.equal(sewIntoLoadout(resource([['ANIM', encodeKv3({ obj: [] })]]), () => 'x.vpcf'), null);
});

test("the pedestal's particle draws the pedestal once, at the hero's feet and height, for a clip and a little more", () => {
  const p = pedestalParticle(modelParticle(), 'models/heroes/pedestal/pedestal_1.vmdl', 10, -8);
  const kv = kvOf(p, 'DATA'), root = kv.root;
  assert.equal(num(kv, get(root, 'm_nMaxParticles')), 1);
  assert.deepEqual(items(get(root, 'm_ConstantColor')).map((n) => num(kv, n)), [255, 255, 255, 255]);
  const models = items(get(items(get(root, 'm_Renderers'))[0], 'm_ModelList'));
  assert.deepEqual(models.map((m) => str(get(m, 'm_model'))), ['models/heroes/pedestal/pedestal_1.vmdl']);
  const inits = items(get(root, 'm_Initializers'));
  assert.deepEqual(inits.map((i) => str(get(i, '_class'))), ['C_INIT_CreateWithinSphere', 'C_INIT_PositionOffset', 'C_INIT_InitFloat']);
  assert.deepEqual(items(get(inits[1], 'm_OffsetMin')).map((n) => num(kv, n)), [0, 0, -8]);
  assert.ok(Math.abs(num(kv, get(get(inits[2], 'm_InputValue'), 'm_flLiteralValue')) - 10.15) < 1e-9);
  assert.equal(str(get(items(get(root, 'm_controlPointConfigurations'))[0], 'm_name')), 'mm_pedestal');
  assert.ok(references(p).includes('models/heroes/pedestal/pedestal_1.vmdl'));
  const high = pedestalParticle(modelParticle(), 'models/x.vmdl', 1, 500), hkv = kvOf(high, 'DATA');
  assert.deepEqual(items(get(items(get(hkv.root, 'm_Initializers'))[1], 'm_OffsetMax')).map((n) => num(hkv, n)), [0, 0, 64], 'held within the most');
});

test('a particle that draws no model is no base for a pedestal', () => {
  const plain = resource([['DATA', encodeKv3({ obj: [['m_Renderers', { objs: [[['_class', { str: 'C_OP_RenderSprites' }]]] }]] })]]);
  assert.throws(() => pedestalParticle(plain, 'models/x.vmdl', 1, 0), /draws no model/);
});

test("a lifted GLB moves its scene's roots up under one node, in metres", () => {
  const glb = writeGlb({ asset: { version: '2.0' }, scene: 0, scenes: [{ nodes: [0] }], nodes: [{ name: 'a' }] } as never, Buffer.alloc(0));
  assert.equal(liftedGlb(glb, 0), glb);
  const { json } = readGlb(liftedGlb(glb, 10));
  const doc = json as unknown as { scenes: { nodes: number[] }[]; nodes: { children?: number[]; translation?: number[] }[] };
  assert.deepEqual(doc.scenes[0].nodes, [1]);
  assert.deepEqual(doc.nodes[1].children, [0]);
  assert.ok(Math.abs(doc.nodes[1].translation![1] - 0.254) < 1e-9);
  assert.throws(() => liftedGlb(Buffer.from('nope'), 1));
});
