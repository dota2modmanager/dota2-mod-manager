/* Recolouring compiled particles and materials (src/kv3.ts, src/material.ts, src/recolor.ts), issue #118.
 *
 * Valve's own files cannot be committed here, so the tests build them: binary KV3 blocks of
 * versions 1, 2 and 5 with the shapes the real ones have (a colour as a typed array of INT32s, a
 * colour whose zero has no bytes of its own, a range of doubles, a binary blob), a material in the
 * older NTRO container, and resources with their blocks in the order the game writes them. On
 * 2026-10-09 the same code read and wrote back 3829 particles and materials of four heroes,
 * versions 1 to 5, 193 of them with blobs; these hold the parts that run without the game.
 */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { readKv3, readCell, numberOf, setNumber, type Kv3Node } from '../src/kv3.ts';
import { lz4Decode, lz4Literals } from '../src/lz4.ts';
import { writeKv3 } from '../src/kv3-write.ts';
import { at, encodeKv3, kv3Block, particle, range, remap, resource } from './helpers/kv3-build.ts';
import { attributeToken, materialExpressions, withConstant } from '../src/material.ts';
import { dataBlock, resourceBlocks } from '../src/resource.ts';
import { buildRecolor, liftForMod2x, recolorMaterial, recolorResource, shade, type Rgb } from '../src/recolor.ts';
import { buildVpk, entryAt, openVpkIndex } from '../src/vpk.ts';

const PINK: Rgb = [255, 193, 220];
const GEM: Rgb = [255, 60, 40];

/** Terrorblade's detail tint: exists($GemColor) ? $GemColor : float3(0.349, 0.735, 1.0). */
const float = (n: number) => { const b = Buffer.alloc(5); b[0] = 0x07; b.writeFloatLE(n, 1); return b; };
const GEM_TOKEN = Buffer.from('e6164651', 'hex');
const TINT = Buffer.concat([
  Buffer.from([0x1f]), GEM_TOKEN, Buffer.from([0x04, 10, 0, 18, 0]), // 0: exists, 5: branch to 10 or 18
  Buffer.from([0x19]), GEM_TOKEN, Buffer.from([0x02, 36, 0]), // 10: $GemColor, 15: jump to the end
  float(0.349), float(0.735), float(1), Buffer.from([0x06, 0x19, 0]), // 18: float3(...)
  Buffer.from([0x00]), // 36
]);

test('LZ4: literals round-trip, and a back-reference repeats what came before', () => {
  const text = Buffer.from('a block long enough to need a second length byte, and then some more');
  assert.deepEqual(lz4Decode(lz4Literals(text), text.length), text);
  assert.equal(lz4Decode(Buffer.from([0x35, 0x61, 0x62, 0x63, 3, 0]), 12).toString(), 'abcabcabcabc');
  assert.throws(() => lz4Decode(Buffer.from([0x35, 0x61, 0x62, 0x63, 9, 0]), 12), /outside the output/);
  assert.throws(() => lz4Decode(Buffer.from([0x35, 0x61, 0x62, 0x63, 3, 0]), 8), /past the output/);
});

test('the walk finds every array and where each number lies, and a zero with no bytes as a gap', () => {
  const kv = readKv3(kv3Block());
  assert.equal(kv.version, 2);
  const color = kv.arrays.find((a) => a.key === 'm_ConstantColor')!;
  assert.deepEqual(color.cells.map((c) => readCell(kv, c!)), [0, 210, 255, 255]);
  const min = kv.arrays.find((a) => a.key === 'm_ColorMin')!;
  assert.equal(min.cells[0], null);
  assert.deepEqual(min.cells.slice(1).map((c) => readCell(kv, c!)), [210, 255]);
});

test('a block the walk cannot account for to the last byte is refused', () => {
  const broken = kv3Block();
  broken.writeInt32LE(14, 32); // one more int than the block holds
  assert.throws(() => readKv3(broken));
  assert.throws(() => readKv3(Buffer.from('not kv3 at all, just text, long enough')), /not a binary KV3/);
});

for (const version of [1, 2] as const) {
  test(`a binary blob (version ${version}) is read, and written back at another length with everything around it kept`, () => {
    const kv = readKv3(encodeKv3({ obj: [
      ['m_nCount', { int: 7 }],
      ['m_first', { blob: Buffer.from('abc') }],
      ['m_second', { blob: Buffer.from('defgh') }],
      ['m_vScale', { f64s: [1.5, 2.5, 3.5] }],
    ] }, version));
    assert.deepEqual(kv.blobs.map((b) => b.data.toString()), ['abc', 'defgh']);
    kv.blobs[0].data = Buffer.from('a much longer first blob');
    const back = readKv3(kv.encode());
    assert.deepEqual(back.blobs.map((b) => b.data.toString()), ['a much longer first blob', 'defgh']);
    assert.equal(numberOf(back, at(back.root, 'm_nCount') as Extract<Kv3Node, { kind: 'number' }>), 7);
    assert.deepEqual(range(back, at(back.root, 'm_vScale')), [1.5, 2.5, 3.5]);
  });
}

test('a version 5 block compressed with zstd, as a model\'s animations are, is read, changed where a number lies, and packed again', () => {
  const kv = readKv3(encodeKv3({ obj: [
    ['m_name', { str: 'attack' }],
    ['m_nFrames', { int: 32 }],
    ['m_frames', { blob: Buffer.from('the frames of the clip') }],
    ['m_vScale', { f64s: [1.5, 2.5] }],
  ] }, 5));
  assert.equal(kv.version, 5);
  assert.equal((at(kv.root, 'm_name') as { value: string }).value, 'attack');
  assert.equal(kv.blobs[0].data.toString(), 'the frames of the clip');
  assert.ok(setNumber(kv, at(kv.root, 'm_nFrames') as Extract<Kv3Node, { kind: 'number' }>, 40));
  const back = readKv3(kv.encode());
  assert.equal(numberOf(back, at(back.root, 'm_nFrames') as Extract<Kv3Node, { kind: 'number' }>), 40);
  assert.deepEqual(range(back, at(back.root, 'm_vScale')), [1.5, 2.5]);
  assert.equal(back.blobs[0].data.toString(), 'the frames of the clip', 'the blobs\' zstd frame carried over as it was');
  back.blobs[0].data = Buffer.from('other frames');
  assert.throws(() => back.encode(), /zstd/, 'new blobs in a zstd block are not written');
});

test('the main colour becomes the chosen one, a darker one a darker shade of it, and greys stay', () => {
  assert.deepEqual(shade([0, 210, 255], PINK), PINK);
  const [r, g, b] = shade([31, 89, 88], PINK);
  assert.ok(r > g && r > b && r < 120, `a dark teal becomes a dark pink, not ${[r, g, b]}`);
  assert.deepEqual(shade([128, 128, 128], PINK), [128, 128, 128]);
  assert.deepEqual(shade([0, 0, 0], PINK), [0, 0, 0]);
});

test('a particle is recoloured in place, and a colour with no room for a channel is left whole', () => {
  const before = particle(kv3Block());
  const r = recolorResource(before, PINK);
  assert.equal(r.changed, 1);
  assert.equal(r.skipped, 1, 'm_ColorMin keeps its zero');
  const kv = readKv3(dataBlock(r.file).data);
  const get = (key: string) => kv.arrays.find((a) => a.key === key)!.cells.map((c) => (c ? readCell(kv, c) : 0));
  assert.deepEqual(get('m_ConstantColor'), [...PINK, 255]);
  assert.deepEqual(get('m_ColorMin'), [0, 210, 255], 'untouched');
  assert.equal(r.file.readUInt32LE(0), r.file.length, 'the file size in the header follows the new block');
});

test('the tint a gem gives through control point 15 is scaled so the gem comes out as the chosen colour', () => {
  // the arcana's gem is (255, 60, 40); an operator mapping it into [0, 1] must now give PINK / 255
  const block = encodeKv3({ obj: [
    ['m_ConstantColor', { i32s: [0, 210, 255, 255] }],
    ['m_Initializers', { arr: [remap(15), remap(15, [2, 2, 2]), remap(3)] }],
  ] });
  const r = recolorResource(particle(block), PINK, { gem: GEM });
  assert.equal(r.changed, 2, 'two tints from the gem, and the colour under them left as it is');
  const kv = readKv3(dataBlock(r.file).data);
  const out = (i: number) => range(kv, at(kv.root, 'm_Initializers', i, 'm_vOutputMax'));
  assert.deepEqual(out(0), [1, 3.217, 5.5], 'the gem times this range is PINK');
  assert.deepEqual(out(1), [2, 6.433, 11], 'a range of 2 keeps its brightness');
  assert.deepEqual(out(2), [1, 1, 1], 'a remap from another control point is not the gem');
  assert.deepEqual(kv.arrays.find((a) => a.key === 'm_ConstantColor')!.cells.map((c) => readCell(kv, c!)), [0, 210, 255, 255]);
});

test('a particle shared with the plain hero keeps its own colours: only the gem tint changes', () => {
  const r = recolorResource(particle(kv3Block()), PINK, { gem: GEM, own: false });
  assert.equal(r.changed, 0);
});

test('a number stored as its type alone can only become the other of 0 and 1', () => {
  const kv = readKv3(encodeKv3({ obj: [['a', { one: true }]] }));
  const a = at(kv.root, 'a') as Extract<Kv3Node, { kind: 'number' }>;
  assert.equal(setNumber(kv, a, 0.5), false);
  assert.equal(setNumber(kv, a, 0), true);
  assert.equal(numberOf(kv, at(readKv3(kv.encode()).root, 'a') as Extract<Kv3Node, { kind: 'number' }>), 0, 'and it survives being written back');
});

test('a uint32 0 or 1 stored as its type alone is read, set, and written back as a plain uint32', () => {
  const kv = readKv3(encodeKv3({ obj: [['m_nFlags', { u32bit: 0 }], ['m_bOn', { u32bit: 1 }], ['m_nAfter', { int: 7 }]] }));
  const num = (k: typeof kv, key: string) => at(k.root, key) as Extract<Kv3Node, { kind: 'number' }>;
  assert.deepEqual(['m_nFlags', 'm_bOn', 'm_nAfter'].map((key) => numberOf(kv, num(kv, key))), [0, 1, 7]);
  assert.equal(setNumber(kv, num(kv, 'm_nFlags'), 1), true);
  // a block written here is version 4 at most, where the game does not take these types
  const back = readKv3(writeKv3(kv));
  assert.deepEqual(['m_nFlags', 'm_bOn', 'm_nAfter'].map((key) => num(back, key).type), [12, 12, 11]);
  assert.deepEqual(['m_nFlags', 'm_bOn', 'm_nAfter'].map((key) => numberOf(back, num(back, key))), [1, 1, 7]);
});

test('a scale with Color in its name is not taken for a colour', () => {
  const r = recolorResource(particle(encodeKv3({ obj: [['m_vecTailColorScale', { f64s: [1.5, 1.5, 1.5] }]] })), PINK);
  assert.equal(r.changed, 0);
});

test('a file with nothing to recolour comes back as it was', () => {
  const grey = particle(kv3Block([90, 90, 90, 255]));
  const r = recolorResource(grey, PINK);
  assert.equal(r.changed, 0);
  assert.equal(r.file, grey);
});

test('the name an expression reads is hashed the way the game does', () => {
  assert.equal(attributeToken('$GemColor'), GEM_TOKEN.readUInt32LE(0));
});

test('an expression reads the chosen colour instead of the gem, its jumps moved and its other branch kept', () => {
  const next = withConstant(TINT, attributeToken('$GemColor'), [1, 0.5, 0.25])!;
  const want = Buffer.concat([
    Buffer.from([0x1f]), GEM_TOKEN, Buffer.from([0x04, 10, 0, 31, 0]),
    float(1), float(0.5), float(0.25), Buffer.from([0x06, 0x19, 0]), Buffer.from([0x02, 49, 0]),
    float(0.349), float(0.735), float(1), Buffer.from([0x06, 0x19, 0]),
    Buffer.from([0x00]),
  ]);
  assert.deepEqual(next, want);
  assert.equal(withConstant(TINT, attributeToken('$SomethingElse'), [1, 1, 1]), null, 'nothing to replace');
  assert.equal(withConstant(Buffer.from([0x0a, 0x00]), attributeToken('$GemColor'), [1, 1, 1]), null, 'an opcode it does not know');
});

/** A KV3 material: one expression in a blob, and an INSG block after DATA, as the game writes them. */
const kv3Material = (code: Buffer) => resource([
  ['RERL', Buffer.from('references')],
  ['DATA', encodeKv3({ obj: [
    ['m_materialName', { str: 'materials/test.vmat' }],
    ['m_dynamicParams', { arr: [{ obj: [['m_name', { str: 'g_vDetail1ColorTint' }], ['m_value', { blob: code }]] }] }],
  ] })],
  ['INSG', Buffer.from('input signature, kept as it was')],
]);

/**
 * An NTRO material: struct descriptions for MaterialResourceData_t (its m_dynamicParams) and
 * MaterialParamBuffer_t (m_name from its base, m_value), then the data with one expression.
 */
function ntroMaterial(code: Buffer): Buffer {
  const structs = [
    { id: 1, name: 'MaterialParam_t', size: 4, base: 0, fields: [['m_name', 0]] },
    { id: 2, name: 'MaterialParamBuffer_t', size: 12, base: 1, fields: [['m_value', 4]] },
    { id: 3, name: 'MaterialResourceData_t', size: 8, base: 0, fields: [['m_dynamicParams', 0]] },
  ] as const;
  const fieldCount = structs.reduce((a, s) => a + s.fields.length, 0);
  const listAt = 20;
  const fieldsAt = listAt + structs.length * 40;
  const textAt = fieldsAt + fieldCount * 24;
  const names: Buffer[] = [];
  let textEnd = textAt;
  const name = (s: string) => { const at = textEnd; names.push(Buffer.from(`${s}\0`)); textEnd += s.length + 1; return at; };
  const ntro = Buffer.alloc(textAt);
  ntro.writeUInt32LE(4, 0); ntro.writeUInt32LE(listAt - 4, 4); ntro.writeUInt32LE(structs.length, 8);
  let f = fieldsAt;
  structs.forEach((s, i) => {
    const e = listAt + i * 40;
    ntro.writeUInt32LE(s.id, e + 4);
    ntro.writeUInt32LE(name(s.name) - (e + 8), e + 8);
    ntro.writeUInt16LE(s.size, e + 20);
    ntro.writeUInt32LE(s.base, e + 24);
    ntro.writeUInt32LE(f - (e + 28), e + 28);
    ntro.writeUInt32LE(s.fields.length, e + 32);
    for (const [fname, off] of s.fields) {
      ntro.writeUInt32LE(name(fname) - f, f);
      ntro.writeInt16LE(off, f + 6);
      f += 24;
    }
  });
  // data: the root (pointer and count), one element, its name, its code
  const data = Buffer.alloc(8 + 12);
  data.writeUInt32LE(8 - 0, 0); data.writeUInt32LE(1, 4);
  const paramName = Buffer.from('g_vDetail1ColorTint\0');
  data.writeUInt32LE(20 - 8, 8); // m_name, from its own position
  data.writeUInt32LE(20 + paramName.length - 12, 12); data.writeUInt32LE(code.length, 16);
  return resource([['RERL', Buffer.from('references')], ['NTRO', Buffer.concat([ntro, ...names])], ['DATA', Buffer.concat([data, paramName, code])]]);
}

for (const [container, build] of [['KV3', kv3Material], ['NTRO', ntroMaterial]] as const) {
  test(`${container === 'NTRO' ? 'an' : 'a'} ${container} material reads the chosen colour where it read the gem's`, () => {
    const before = build(TINT);
    assert.deepEqual(materialExpressions(before), [{ name: 'g_vDetail1ColorTint', code: TINT }]);
    const r = recolorMaterial(before, [255, 0, 0]);
    assert.equal(r.changed, 1);
    const [e] = materialExpressions(r.file);
    assert.equal(e.name, 'g_vDetail1ColorTint');
    assert.equal(e.code.length, TINT.length + 13, 'three numbers and a call where one read was');
    assert.equal(e.code.readFloatLE(11), 1);
    assert.equal(e.code.includes(Buffer.concat([Buffer.from([0x19]), GEM_TOKEN])), false, 'the gem is no longer read');
    assert.equal(r.file.readUInt32LE(0), r.file.length);
    for (const b of resourceBlocks(r.file)) assert.equal(b.at % 16, 0, `${b.name} stays aligned`);
    if (container === 'KV3') {
      const insg = resourceBlocks(r.file).find((b) => b.name === 'INSG')!;
      assert.equal(r.file.toString('ascii', insg.at, insg.at + insg.size), 'input signature, kept as it was');
    }
  });
}

test('a colour is read as three numbers or a hex code, and nothing else', async () => {
  const { parseColor } = await import('../tools/recolor.mjs');
  assert.deepEqual(parseColor('255,193,220'), [255, 193, 220]);
  assert.deepEqual(parseColor('#FFC1DC'), [255, 193, 220]);
  assert.deepEqual(parseColor('ffc1dc'), [255, 193, 220]);
  for (const bad of ['256,0,0', '1,2', 'pink', '', null]) assert.equal(parseColor(bad), null, String(bad));
});

test('a gem is asked for by its name and comes out of the table in the game (issue #392)', async (t) => {
  const { gemTarget } = await import('../tools/recolor.mjs');
  const game = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-gem-'));
  t.after(() => fs.rmSync(game, { recursive: true, force: true }));
  fs.mkdirSync(path.join(game, 'dota'));
  const table = '"items_game"\n{\n\t"colors"\n\t{\n\t\t"unusual_rubiline"\n\t\t{\n\t\t\t"color_name"\t\t"UnusualRubiline"\n\t\t\t"hex_color"\t\t"#D11FA1"\n\t\t}\n\t}\n}\n';
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([entryAt('scripts/items/items_game.txt', Buffer.from(table, 'latin1'))]));
  const said: string[] = [];
  t.mock.method(console, 'log', (m: string) => { said.push(m); });
  assert.deepEqual(await gemTarget(game, 'rubiline'), [209, 31, 161]);
  assert.deepEqual(said, ['Rubiline: #d11fa1']);
  await assert.rejects(gemTarget(game, 'Midas Gold'), /no gem "Midas Gold"; the game has: Rubiline/);
});

test('a set becomes one VPK of the files that took the colour, from the game\'s own pak01', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-recolor-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const pak01 = path.join(dir, 'pak01_dir.vpk');
  const arcana = 'particles/econ/items/terrorblade/terrorblade_horns_arcana';
  const hero = 'particles/units/heroes/hero_terrorblade';
  const tinted = particle(encodeKv3({ obj: [['m_Initializers', { arr: [remap(15)] }]] }));
  fs.writeFileSync(pak01, buildVpk([
    entryAt(`${arcana}/glow.vpcf_c`, particle(kv3Block())),
    entryAt(`${arcana}/smoke.vpcf_c`, particle(kv3Block([90, 90, 90, 255]))),
    entryAt(`${arcana}/broken.vpcf_c`, Buffer.from('not a resource, not long enough either')),
    entryAt(`${hero}/sword.vpcf_c`, tinted),
    entryAt(`${hero}/plain.vpcf_c`, particle(kv3Block())),
    entryAt('materials/models/heroes/terrorblade/armor.vmat_c', kv3Material(TINT)),
    entryAt('particles/units/heroes/hero_axe/axe_attack.vpcf_c', particle(kv3Block())),
  ]));
  const out = buildRecolor({ pak01, set: 'terrorblade-arcana', target: PINK });
  assert.equal(out.files, 4, 'the arcana\'s glow, the hero\'s gem tint, an ability of his the gem does not tint, and the armour; not the grey smoke or Axe');
  assert.equal(out.failed.length, 1);
  assert.match(out.failed[0].path, /broken/);
  const mod = path.join(dir, 'mod_dir.vpk');
  fs.writeFileSync(mod, out.vpk);
  const read = (p: string) => openVpkIndex(mod).read(p) as Buffer;
  const glow = readKv3(dataBlock(read(`${arcana}/glow.vpcf_c`)).data);
  assert.deepEqual(glow.arrays[0].cells.map((c) => readCell(glow, c!)), [...PINK, 255]);
  // Terror Wave and Demon Zeal: Valve's arcana does not tint them, and they stayed blue in any colour
  const plain = readKv3(dataBlock(read(`${hero}/plain.vpcf_c`)).data);
  assert.deepEqual(plain.arrays[0].cells.map((c) => readCell(plain, c!)), [...PINK, 255]);
  const sword = readKv3(dataBlock(read(`${hero}/sword.vpcf_c`)).data);
  assert.deepEqual(range(sword, at(sword.root, 'm_Initializers', 0, 'm_vOutputMax')), [1, 3.217, 5.5]);
  assert.equal(materialExpressions(read('materials/models/heroes/terrorblade/armor.vmat_c'))[0].code.length, TINT.length + 13);
  assert.throws(() => buildRecolor({ pak01, set: 'nobody', target: PINK }), /no set/);
});

test('the Techies arcana\'s gem colours the cart and the abilities, whose colours are written in (#1051)', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-recolor-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const pak01 = path.join(dir, 'pak01_dir.vpk');
  const hero = 'particles/units/heroes/hero_techies';
  fs.writeFileSync(pak01, buildVpk([entryAt(`${hero}/techies_cart_trail.vpcf_c`, particle(kv3Block()))]));
  const out = buildRecolor({ pak01, set: 'techies-arcana', target: PINK });
  assert.equal(out.files, 1, 'a written colour, no gem tint: baked');
  const mod = path.join(dir, 'mod_dir.vpk');
  fs.writeFileSync(mod, out.vpk);
  const cart = readKv3(dataBlock(openVpkIndex(mod).read(`${hero}/techies_cart_trail.vpcf_c`) as Buffer).data);
  assert.deepEqual(cart.arrays[0].cells.map((c) => readCell(cart, c!)), [...PINK, 255]);
});

test('an immortal with no gem has its colour written in: the game turns its tint off for it (issue #392)', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-recolor-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const pak01 = path.join(dir, 'pak01_dir.vpk');
  const wings = 'particles/econ/items/terrorblade/terrorblade_back_ti8';
  const tinted = encodeKv3({ obj: [['m_ConstantColor', { i32s: [0, 210, 255, 255] }], ['m_Initializers', { arr: [remap(15)] }]] });
  fs.writeFileSync(pak01, buildVpk([
    entryAt(`${wings}/glow.vpcf_c`, particle(tinted)),
    entryAt('particles/econ/items/terrorblade/terrorblade_horns_arcana/glow.vpcf_c', particle(kv3Block())),
  ]));
  const out = buildRecolor({ pak01, set: 'terrorblade-span', target: PINK });
  assert.equal(out.files, 1, 'the wings only, not the arcana beside them');
  const mod = path.join(dir, 'mod_dir.vpk');
  fs.writeFileSync(mod, out.vpk);
  const kv = readKv3(dataBlock(openVpkIndex(mod).read(`${wings}/glow.vpcf_c`) as Buffer).data);
  assert.deepEqual(kv.arrays.find((a) => a.key === 'm_ConstantColor')!.cells.map((c) => readCell(kv, c!)).slice(0, 3), PINK, 'baked: the colour the tint would give');
  assert.deepEqual(range(kv, at(kv.root, 'm_Initializers', 0, 'm_vOutputMax')), [1, 1, 1], 'the tint itself is left: with no gem it is off');
});

test('a MOD2X layer keeps some of every channel, so pure red does not fill the ground with red fog', () => {
  const mod2x = (color: number[]) => particle(encodeKv3({ obj: [
    ['m_ColorMin', { i32s: color }],
    ['m_Renderers', { arr: [{ obj: [['m_nOutputBlendMode', { str: 'PARTICLE_OUTPUT_BLEND_MODE_MOD2X' }]] }] }],
  ] }));
  const color = (file: Buffer) => { const kv = readKv3(dataBlock(file).data); return kv.arrays.find((a) => a.key === 'm_ColorMin')!.cells.map((c) => readCell(kv, c!)); };
  const r = liftForMod2x(mod2x([180, 1, 2, 255]));
  assert.equal(r.changed, 1);
  assert.deepEqual(color(r.file), [180, 54, 54, 255], 'every channel at least 30% of the strongest, alpha as it was');
  assert.equal(liftForMod2x(mod2x([180, 90, 60, 255])).changed, 0, 'a colour that has them already is left');
  const plain = particle(encodeKv3({ obj: [['m_ColorMin', { i32s: [180, 1, 2, 255] }]] }));
  assert.equal(liftForMod2x(plain).file, plain, 'a particle drawn another way comes back as it was');
});
