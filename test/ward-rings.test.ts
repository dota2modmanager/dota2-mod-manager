/* The rings around placed wards (src/ward-rings.ts) and their record in My mods
 * (src/ward-rings-service.ts), on particles shaped like the game's: Valve's own cannot be committed. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { encodeKv3, resource, rerl, type V } from './helpers/kv3-build.ts';
import { numberOf, readKv3, type Kv3Block, type Kv3Node } from '../src/kv3.ts';
import { references, resourceBlock } from '../src/resource.ts';
import {
  attachChild, buildFiles, buildRing, DEFAULT_OBSERVER_RADIUS, DEFAULT_SENTRY_RADIUS, isDecay, isLifespan, ITEMS_SCRIPT_PATH,
  OBSERVER_COLOR, OBSERVER_RING_PATH, OBSERVER_RING_REF, OBSERVER_WARD_PATH, readRadii, RING_GROUND_OFFSET, RING_TEMPLATE_PATH,
  ringSegments, SENTRY_COLOR, SENTRY_RING_PATH, SENTRY_RING_REF, SENTRY_WARD_PATH, UNITS_SCRIPT_PATH,
} from '../src/ward-rings.ts';
import { createWardRings, isWardRings } from '../src/ward-rings-service.ts';
import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { buildVpk, entryAt, sharedVpkIndex } from '../src/vpk.ts';

const cpParam: V = { obj: [['m_nType', { str: 'PF_TYPE_CONTROL_POINT_COMPONENT' }], ['m_nControlPoint', { int: 1 }], ['m_nVectorComponent', { int: 0 }]] };

/** A compiled particle shaped like the game's range_display_grnd.vpcf_c. */
const template = () => resource([['RERL', rerl(['materials/particle/beam_generic_2.vtex'])], ['DATA', encodeKv3({ obj: [
  ['_class', { str: 'CParticleSystemDefinition' }],
  ['m_nMaxParticles', { int: 32 }],
  ['m_flConstantRadius', { dbl: 6 }],
  ['m_ConstantColor', { i32s: [76, 193, 82, 255] }],
  ['m_Renderers', { objs: [[['_class', { str: 'C_OP_RenderRopes' }], ['m_flRadiusScale', { dbl: 0.5 }], ['m_bDisableZBuffering', { yes: true }],
    ['m_nOutputBlendMode', { str: 'PARTICLE_OUTPUT_BLEND_MODE_MOD2X' }]]] }],
  ['m_Operators', { objs: [
    [['_class', { str: 'C_OP_BasicMovement' }]],
    [['_class', { str: 'C_OP_PositionLock' }]],
    [['_class', { str: 'C_OP_Decay' }], ['m_nOpEndCapState', { str: 'PARTICLE_ENDCAP_ENDCAP_ON' }]],
    [['_class', { str: 'C_OP_MovementPlaceOnGround' }], ['m_flOffset', { dbl: 5 }], ['m_flMaxTraceLength', { dbl: 768 }], ['m_flTraceOffset', { dbl: 384 }]],
  ] }],
  ['m_Initializers', { objs: [
    [['_class', { str: 'C_INIT_RingWave' }], ['m_bEvenDistribution', { yes: true }], ['m_flParticlesPerOrbit', { dbl: 23 }],
      ['m_flInitialRadius', cpParam], ['m_flThickness', cpParam], ['m_flInitialSpeedMin', cpParam], ['m_flInitialSpeedMax', cpParam]],
    [['_class', { str: 'C_INIT_InitFloat' }], ['m_nOutputField', { int: 1 }]],
  ] }],
  ['m_Emitters', { objs: [[['_class', { str: 'C_OP_InstantaneousEmitter' }],
    ['m_nParticlesToEmit', { obj: [['m_nType', { str: 'PF_TYPE_LITERAL' }], ['m_flLiteralValue', { dbl: 24 }]] }]]] }],
] })]]);

/** A compiled ward particle with the stock children it has. */
const ward = (children: string[]) => resource([['RERL', rerl(children)], ['DATA', encodeKv3({ obj: [
  ['_class', { str: 'CParticleSystemDefinition' }],
  ['m_Children', { arr: children.map((c): V => ({ obj: [['m_ChildRef', { ref: c }]] })) }],
] })]]);

const kvOf = (file: Buffer) => readKv3(resourceBlock(file, 'DATA').data);
const get = (n: Kv3Node | undefined, key: string) => (n?.kind === 'object' ? n.members.get(key) : undefined);
const items = (n: Kv3Node | undefined) => (n?.kind === 'array' ? n.items : []);
const num = (kv: Kv3Block, n: Kv3Node | undefined) => (n?.kind === 'number' ? numberOf(kv, n) : NaN);
const str = (n: Kv3Node | undefined) => (n?.kind === 'string' ? n.value : undefined);
const cls = (n: Kv3Node) => str(get(n, '_class'));

function verifyRing(file: Buffer, radius: number, color: number[]) {
  const kv = kvOf(file), root = kv.root, points = ringSegments(radius) + 1;
  assert.equal(num(kv, get(root, 'm_nMaxParticles')), points);
  const thickness = num(kv, get(root, 'm_flConstantRadius'));
  assert.ok(thickness >= 6 && thickness <= 8, `thickness ${thickness}`);
  assert.deepEqual(items(get(root, 'm_ConstantColor')).map((n) => num(kv, n)), color);
  assert.equal(num(kv, get(root, 'm_flCullRadius')), -1);
  const renderers = items(get(root, 'm_Renderers'));
  assert.ok(renderers.length, 'the ring keeps its renderer');
  for (const r of renderers) {
    assert.equal(get(r, 'm_bDisableZBuffering'), undefined, 'the ring depth-tests under units');
    assert.equal(get(r, 'm_nOutputBlendMode'), undefined, 'no MOD2X blend');
  }
  const ops = items(get(root, 'm_Operators'));
  assert.ok(!ops.some(isDecay), 'no decay');
  assert.equal(num(kv, get(ops.find((o) => cls(o) === 'C_OP_MovementPlaceOnGround'), 'm_flOffset')), RING_GROUND_OFFSET);
  const inits = items(get(root, 'm_Initializers'));
  assert.ok(!inits.some((i) => isLifespan(kv, i)), 'no lifespan');
  const wave = inits.find((i) => cls(i) === 'C_INIT_RingWave');
  assert.equal(num(kv, get(wave, 'm_flParticlesPerOrbit')), ringSegments(radius));
  assert.equal(str(get(get(wave, 'm_flInitialRadius'), 'm_nType')), 'PF_TYPE_LITERAL');
  assert.equal(num(kv, get(get(wave, 'm_flInitialRadius'), 'm_flLiteralValue')), radius);
  const emit = get(items(get(root, 'm_Emitters')).find((e) => cls(e) === 'C_OP_InstantaneousEmitter'), 'm_nParticlesToEmit');
  assert.equal(str(get(emit, 'm_nType')), 'PF_TYPE_LITERAL');
  assert.equal(num(kv, get(emit, 'm_flLiteralValue')), points);
}

test('a ring has its radius and colour as literals, no decay, and an orbit that closes', () => {
  verifyRing(buildRing(template(), 1600, OBSERVER_COLOR), 1600, OBSERVER_COLOR);
  verifyRing(buildRing(template(), 1050, SENTRY_COLOR), 1050, SENTRY_COLOR);
});

test('a ring is refused a radius that is not one, and a template without what it changes', () => {
  assert.throws(() => buildRing(template(), 0, OBSERVER_COLOR), /invalid radius/);
  assert.throws(() => buildRing(ward([]), 1600, OBSERVER_COLOR), /C_INIT_RingWave/);
});

test('the orbit has a point about every 100 units, between 64 and 128', () => {
  assert.equal(ringSegments(1600), 96);
  assert.equal(ringSegments(100), 64);
  assert.equal(ringSegments(5000), 128);
});

test('the ring goes on the ward as one more child and one more reference, once however often it is asked', () => {
  const patched = attachChild(ward(['particles/items2_fx/ward_b.vpcf']), OBSERVER_RING_REF);
  const children = items(get(kvOf(patched).root, 'm_Children')).map((c) => get(c, 'm_ChildRef')!);
  assert.deepEqual(children.map(str), ['particles/items2_fx/ward_b.vpcf', OBSERVER_RING_REF]);
  assert.deepEqual(children.map((r) => r.flag), [1, 1]);
  assert.ok(references(patched).includes('particles/items2_fx/ward_b.vpcf'));
  assert.ok(references(patched).includes(OBSERVER_RING_REF));
  const again = attachChild(patched, `${OBSERVER_RING_REF}_c`);
  assert.equal(items(get(kvOf(again).root, 'm_Children')).length, 2);
});

test('a ward without children gets the list', () => {
  const bare = resource([['RERL', rerl([])], ['DATA', encodeKv3({ obj: [['_class', { str: 'CParticleSystemDefinition' }]] })]]);
  const patched = attachChild(bare, SENTRY_RING_REF);
  assert.deepEqual(items(get(kvOf(patched).root, 'm_Children')).map((c) => str(get(c, 'm_ChildRef'))), [SENTRY_RING_REF]);
});

test('the radii come from the scripts, through comments with braces in them, else the defaults', () => {
  const units = Buffer.from('"DOTAUnits"\n{\n\t// comment with { stray brace\n\t"npc_dota_observer_wards"\n\t{\n\t\t"VisionDaytimeRange" "1750"\n\t}\n}');
  const items = Buffer.from('"DOTAAbilities"\n{\n\t"item_ward_sentry"\n\t{\n\t\t"AbilityValues"\n\t\t{\n\t\t\t"true_sight_range"\n\t\t\t{\n\t\t\t\t"value" "1125"\n\t\t\t}\n\t\t}\n\t}\n}');
  const read = (p: string) => (p === UNITS_SCRIPT_PATH ? units : p === ITEMS_SCRIPT_PATH ? items : null);
  assert.deepEqual(readRadii(read), [1750, 1125]);
  assert.deepEqual(readRadii(() => null), [DEFAULT_OBSERVER_RADIUS, DEFAULT_SENTRY_RADIUS]);
  const flat = Buffer.from('"DOTAAbilities" { "item_ward_observer" { "AbilityValues" { "vision_range_tooltip" "1500" } } }');
  assert.deepEqual(readRadii((p) => (p === ITEMS_SCRIPT_PATH ? flat : null)), [1500, DEFAULT_SENTRY_RADIUS]);
  assert.deepEqual(readRadii(() => Buffer.from('"x" { "broken')), [DEFAULT_OBSERVER_RADIUS, DEFAULT_SENTRY_RADIUS]);
});

test('without one of its three particles nothing is built, and the error names it', () => {
  assert.throws(() => buildFiles((p) => (p === RING_TEMPLATE_PATH ? template() : null)), new RegExp(OBSERVER_WARD_PATH.replace(/[\\^$.*+?()[\]{}|]/g, '\\$&')));
});

function world(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-ward-rings-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const game = path.join(dir, 'game'), lang = path.join(game, 'dota_russian');
  fs.mkdirSync(lang, { recursive: true });
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([
    entryAt(RING_TEMPLATE_PATH, template()),
    entryAt(OBSERVER_WARD_PATH, ward(['particles/items2_fx/ward_b.vpcf'])),
    entryAt(SENTRY_WARD_PATH, ward(['particles/items2_fx/ward_true_sight_b.vpcf'])),
  ]));
  const userdata = path.join(dir, 'userdata');
  const installer = new Installer({ userDataDir: userdata, getGamePath: () => game, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(userdata);
  let gameSet = true;
  const lines: string[] = [];
  const rings = createWardRings({ gamePath: () => (gameSet ? game : null), installer, library, log: (m) => lines.push(m) });
  const mine = () => library.list().find(isWardRings) ?? null;
  return { game, lang, library, installer, rings, mine, lines, noGame: () => { gameSet = false; } };
}

test('on writes the pak with both rings and both wards, a rebuild keeps its record, off takes both away', (t) => {
  const { lang, library, rings, mine, lines } = world(t);
  rings.sync(true);
  const rec = mine()!;
  assert.ok(rec, 'a record');
  const pak = path.join(lang, rec.files[0].relPath);
  const built = sharedVpkIndex(pak);
  verifyRing(built.read(OBSERVER_RING_PATH)!, 1600, OBSERVER_COLOR);
  verifyRing(built.read(SENTRY_RING_PATH)!, 1050, SENTRY_COLOR);
  assert.ok(built.has(OBSERVER_WARD_PATH) && built.has(SENTRY_WARD_PATH));

  assert.deepEqual(rings.rebuild(['someone else']), []);
  assert.deepEqual(rings.rebuild([rec.id]), [rec.id]);
  assert.equal(library.list().filter(isWardRings).length, 1);
  assert.ok(fs.existsSync(path.join(lang, mine()!.files[0].relPath)));

  rings.sync(false);
  assert.equal(mine(), null);
  assert.ok(!fs.existsSync(pak));
  assert.deepEqual(lines.filter((l) => /^ward rings: (on|off|rebuilt)/.test(l)), ['ward rings: on', 'ward rings: rebuilt from game files', 'ward rings: off']);
});

test('reconcile applies a switch made while Dota ran, and leaves a record switched off by hand when the setting is off', (t) => {
  const { library, installer, rings, mine } = world(t);
  rings.reconcile(true);
  const rec = mine()!;
  assert.ok(rec);
  installer.setEnabled(rec.files, false, rec.id);
  library.setEnabled(rec.id, false);
  rings.reconcile(false);
  assert.ok(mine(), 'a record switched off by hand stays');
  rings.reconcile(true);
  assert.equal(mine()!.enabled, true);
  rings.reconcile(false);
  assert.equal(mine(), null, 'an active record goes when the setting is off');
});

test('with no game folder, on is refused, reconcile waits, and a rebuild does nothing', (t) => {
  const { rings, mine, noGame } = world(t);
  rings.sync(true);
  const id = mine()!.id;
  noGame();
  assert.throws(() => rings.sync(true), /game folder|папка/i);
  assert.deepEqual(rings.rebuild([id]), []);
  rings.sync(false);
  rings.reconcile(true);
  assert.equal(mine(), null);
});

test('a rebuild that fails says so and answers nothing', (t) => {
  const { rings, mine, lines, game } = world(t);
  rings.sync(true);
  const id = mine()!.id;
  // the game's particles changed into something the ring cannot be made from
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([entryAt(RING_TEMPLATE_PATH, ward([])),
    entryAt(OBSERVER_WARD_PATH, ward([])), entryAt(SENTRY_WARD_PATH, ward([]))]));
  assert.deepEqual(rings.rebuild([id]), []);
  assert.ok(lines.some((l) => l.startsWith('ward rings: could not rebuild: ')), lines.join('\n'));
  assert.ok(mine(), 'the old record stays');
});
