/* The high-ground line (src/highground.ts, src/highground-ribbon.ts, src/highground-vmdl.ts,
 * src/line-material.ts; main's looks/highground.rs and highground_vmdl.rs): the ramps traced on the
 * grids, laid as ribbons, written into a model patched from one of the map's own, and registered in
 * the world node. The compiled files are built by hand in the shapes the game's have; on the game of
 * 2026-12-13 Node's line and marks came out as main's to the byte (the ward vision's dashes within
 * a float's last bits). */
import test from 'node:test';
import assert from 'node:assert/strict';
import { deriveEdges, lineLength, parseGridNav, parseHeightGrid } from '../src/highground.ts';
import { buildPolylinesRibbon, buildRibbonMesh, RIVER_WATER_Z } from '../src/highground-ribbon.ts';
import { addHighgroundLine, f32ToF16, injectIntoWorldnode, injectRibbonLayer, isGoodTemplate, makeLineVmdl, MODEL_PATH } from '../src/highground-vmdl.ts';
import { pickLineMaterial, pickTintedMaterial, setMaterialColor, srgbToLinear } from '../src/line-material.ts';
import { lineStyleJson, lineStyleOf, parseHex, tintOf, halfWidth, HIGHGROUND_LINE, CAMP_BORDERS } from '../src/map-line-style.ts';
import { detached, setBool, setNum } from '../src/kv3-detach.ts';
import { readKv3, numberOf, type Kv3Node } from '../src/kv3.ts';
import { writeKv3 } from '../src/kv3-write.ts';
import { references, resourceBlock } from '../src/resource.ts';
import { entryAt, entryPath, type VpkEntry } from '../src/vpk.ts';
import { encodeKv3, resource, rerl, at } from './helpers/kv3-build.ts';
import { fake, gnv, template, vhcg, whiteMaterial, worldNode } from './helpers/highground-fixture.ts';

const kvOf = (file: Buffer, b = 'DATA') => readKv3(resourceBlock(file, b).data);
const num = (file: Buffer, b: string, ...p: (string | number)[]) => { const kv = kvOf(file, b); return numberOf(kv, at(kv.root, ...p) as never); };
const str = (file: Buffer, b: string, ...p: (string | number)[]) => (at(kvOf(file, b).root, ...p) as { value: string }).value;

/** A ramp up the x axis: low ground at 0, high at 256, sloping between x 128 and 384. */
const ramp = (x: number) => Math.min(256, Math.max(0, x - 128));

test('a line style is read clamped, its bad colours dropped, and sent back in the setting\'s shape', () => {
  assert.deepEqual(lineStyleJson(lineStyleOf(undefined)), { opacity: 0.7, width: 1, colors: {} });
  const s = lineStyleOf({ opacity: 5, width: 0.1, colors: { [CAMP_BORDERS]: '#ff8000', 'terrain:nope': '#ffffff', [HIGHGROUND_LINE]: 'red' } });
  assert.equal(s.opacity, 1);
  assert.equal(s.width, 0.5);
  assert.deepEqual(lineStyleJson(s), { opacity: 1, width: 0.5, colors: { [CAMP_BORDERS]: '#ff8000' } });
  assert.deepEqual(tintOf(lineStyleOf({}), HIGHGROUND_LINE, [1, 0.5, 0]), [0.7, 0.35, 0]);
  assert.equal(halfWidth(lineStyleOf({ width: 1.5 }), 6), 9);
  assert.equal(parseHex('#12345'), null);
  assert.deepEqual(lineStyleOf([1]).colors.size, 0);
});

test('a detached copy carries its own numbers, and setting them leaves the block\'s alone', () => {
  const kv = readKv3(encodeKv3({ obj: [['a', { int: 4 }], ['z', { i64zero: true }], ['b', { yes: true }], ['c', { bool: true }], ['list', { f64s: [1, 2] }]] }));
  const copy = detached(kv, kv.root);
  setNum(kv, at(copy, 'a'), 9);
  setNum(kv, at(copy, 'z'), 7);
  setNum(kv, at(copy, 'list', 1), 5);
  setBool(at(copy, 'b'), false);
  setBool(at(copy, 'c'), false);
  assert.equal(numberOf(kv, at(kv.root, 'a') as never), 4);
  const back = readKv3(writeKv3({ ...kv, root: copy }));
  assert.deepEqual(['a', 'z'].map((k) => numberOf(back, at(back.root, k) as never)), [9, 7]);
  assert.equal(numberOf(back, at(back.root, 'list', 1) as never), 5);
  assert.deepEqual([(at(back.root, 'b') as { type: number }).type, (at(back.root, 'c') as { value: number }).value], [14, 0]);
  setNum(kv, at(kv.root, 'a'), 3);
  assert.equal(numberOf(kv, at(kv.root, 'a') as never), 3);
  assert.throws(() => setNum(kv, { kind: 'string', value: 'x' }, 1), /number node/);
  assert.throws(() => setNum(kv, { kind: 'number', type: 99, cell: null, typeAt: null }, 1), /unsupported/);
});

test('half floats round as main rounds them', () => {
  assert.deepEqual([0, 1, 0.25, 0.75, -2, 65520, 1e-8, 6e-5, Infinity, NaN].map(f32ToF16), [0, 0x3c00, 0x3400, 0x3a00, 0xc000, 0x7c00, 0, 0x03ef, 0x7c00, 0x7e00]);
});

test('the ramps are traced where the ground crosses a tier and a hero walks across, not up a cliff', () => {
  const grid = parseHeightGrid(vhcg(5, 3, (x) => ramp(x)));
  const lines = deriveEdges(grid, parseGridNav(gnv(10, 6)));
  assert.deepEqual(lines.map((l) => l.zThreshold).sort((a, b) => a - b), [96, 224]);
  for (const l of lines) {
    assert.ok(lineLength(l) >= 64);
    assert.ok(l.points.every((p) => Math.abs(p[0] - (128 + l.zThreshold)) < 1e-3), 'on the contour');
  }
  // the same slope with the ground blocked: a cliff, no line
  assert.deepEqual(deriveEdges(grid, parseGridNav(gnv(10, 6, () => 0))), []);
  const mesh = buildRibbonMesh(lines, grid, 6);
  assert.equal(mesh.positions.length, lines.reduce((a, l) => a + l.points.length * 2, 0));
  assert.ok(mesh.indices.length > 0 && mesh.min[0] < mesh.max[0]);
});

test('a closed or open line becomes a ribbon above the ground and the river\'s water', () => {
  const grid = parseHeightGrid(vhcg(4, 4, () => 0));
  const style = { halfWidth: 3.5, zLift: 8.5, clearRadius: 32, maxSegmentLen: 64 };
  const square = buildPolylinesRibbon([{ points: [[100, 100], [300, 100], [300, 300], [100, 300], [100, 100]], fallbackZ: 0, closed: true }], grid, style);
  assert.equal(square.positions.length, (4 * 4 + 1) * 2, 'each side cut in 4, and the seam closed');
  assert.ok(square.positions.every((p) => p[2] === RIVER_WATER_Z + 8.5));
  const open = buildPolylinesRibbon([{ points: [[0, 0], [10, 0]], fallbackZ: 0, closed: false }, { points: [[5, 5]], fallbackZ: 0, closed: false }], grid, { ...style, maxSegmentLen: 0 });
  assert.equal(open.positions.length, 4);
  assert.deepEqual(open.positions.map((p) => p[1]), [3.5, -3.5, 3.5, -3.5]);
  assert.deepEqual(buildPolylinesRibbon([], grid, style), { positions: [], uvs: [], indices: [], min: [0, 0, 0], max: [0, 0, 0] });
});

test('a ribbon is written into a model patched from the map\'s own overlay', () => {
  const t = template();
  assert.ok(isGoodTemplate(t));
  assert.ok(!isGoodTemplate(template(24)) && !isGoodTemplate(template(20, ['POSITION', 'NORMAL'])) && !isGoodTemplate(Buffer.alloc(40)));
  const mesh = { positions: [[0, 0, 1], [10, 0, 1], [0, 10, 1]] as [number, number, number][], uvs: [[0, 0.25], [1, 0.75], [0.5, 0.25]] as [number, number][], indices: [0, 1, 2], min: [0, 0, 1], max: [10, 10, 1] };
  const out = makeLineVmdl(t, mesh, MODEL_PATH, 'materials/line.vmat', [0.1, 0.2, 0.3]);
  assert.deepEqual(references(out), ['materials/line.vmat']);
  assert.equal(str(out, 'DATA', 'm_name'), MODEL_PATH);
  assert.equal(num(out, 'CTRL', 'embedded_meshes', 0, 'm_vertexBuffers', 0, 'm_nElementCount'), 3);
  assert.equal((at(kvOf(out, 'CTRL').root, 'embedded_meshes', 0, 'm_vertexBuffers', 0, 'm_bMeshoptCompressed') as { type: number }).type, 14);
  assert.equal(num(out, 'MDAT', 'm_sceneObjects', 0, 'm_drawCalls', 0, 'm_nIndexCount'), 3);
  assert.equal((at(kvOf(out, 'MDAT').root, 'm_sceneObjects', 0, 'm_drawCalls') as { items: unknown[] }).items.length, 1);
  assert.equal(str(out, 'MDAT', 'm_sceneObjects', 0, 'm_drawCalls', 0, 'm_material'), 'materials/line.vmat');
  assert.equal(+num(out, 'MDAT', 'm_sceneObjects', 0, 'm_vMaxBounds', 0).toFixed(3), 10);
  const mvtx = resourceBlock(out, 'MVTX').data;
  assert.equal(mvtx.length, 60);
  assert.deepEqual([mvtx.readFloatLE(20), mvtx.readUInt16LE(32), mvtx.readUInt16LE(34), [...mvtx.subarray(36, 40)]], [10, 0x3c00, 0x3a00, [56, 10, 32, 128]]);
  assert.deepEqual([...resourceBlock(out, 'MIDX').data], [0, 0, 1, 0, 2, 0]);
  assert.throws(() => makeLineVmdl(t, { ...mesh, indices: [] }, MODEL_PATH, 'm', [1, 1, 1]), /empty ribbon/);
});

test('the world node gains a scene object for the line, at the origin on the base layer', () => {
  const node = worldNode();
  for (const [overlay, from] of [[true, 'OBJECT_TYPE_OVERLAY'], [false, 1032]] as const) {
    const out = injectIntoWorldnode(node, MODEL_PATH, overlay);
    const kv = kvOf(out);
    const items = (at(kv.root, 'm_sceneObjects') as { items: Kv3Node[] }).items;
    assert.equal(items.length, 3);
    const added = items[2];
    const flags = at(added, 'm_nObjectTypeFlags');
    assert.equal(flags.kind === 'string' ? flags.value : numberOf(kv, flags as never), from);
    assert.equal((at(added, 'm_renderableModel') as { value: string }).value, MODEL_PATH);
    assert.equal((at(added, 'm_skin') as { value: string }).value, '');
    assert.deepEqual((at(added, 'm_vTransform') as { items: Kv3Node[] }).items.map((r) => (r as { items: Kv3Node[] }).items.map((c) => numberOf(kv, c as never))), [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]]);
    assert.equal(numberOf(kv, at(items[0], 'm_vTransform', 0, 0) as never), 2, 'the copied object is left as it was');
    assert.equal(numberOf(kv, at(kv.root, 'm_sceneObjectLayerIndices', 2) as never), 0);
    assert.deepEqual(references(out), ['models/rock.vmdl', MODEL_PATH]);
  }
  assert.throws(() => injectIntoWorldnode(resource([['DATA', encodeKv3({ obj: [] })]]), MODEL_PATH, true), /no m_sceneObjects/);
  assert.throws(() => injectIntoWorldnode(worldNode([]), MODEL_PATH, true), /empty/);
});

test('a line\'s material is a white of pak01 copied and tinted, else the map\'s own', () => {
  const pak = fake({ 'materials/dev/primary_white.vmat_c': whiteMaterial('hero.vfx', [['F_TRANSLUCENT', 1]]), 'materials/dev/white.vmat_c': whiteMaterial() });
  const m = pickLineMaterial(pak, lineStyleOf({}))!;
  assert.equal(m.path, 'materials/d2mm_highground_line.vmat');
  assert.deepEqual(m.tintLinear, [1, 1, 1]);
  assert.equal(str(m.bytes!, 'DATA', 'm_materialName'), m.path);
  assert.equal(+num(m.bytes!, 'DATA', 'm_vectorParams', 0, 'm_value', 0).toFixed(3), 0.665);
  // none of the list: the first simple one of materials/dev/, the dark and see-through left out
  const dev = fake({ 'materials/dev/black.vmat_c': whiteMaterial(), 'materials/dev/hero.vmat_c': whiteMaterial('hero.vfx'), 'materials/dev/unlit_grey.vmat_c': whiteMaterial('unlit.vfx', [['F_OVERLAY', 1]]) });
  const d = pickTintedMaterial(dev, 'materials/x.vmat', [1, 0, 0], [0.5, 0.5, 0.5])!;
  assert.ok(d.overlay);
  assert.equal(pickTintedMaterial(fake({ 'materials/dev/water.vmat_c': whiteMaterial('water.vfx') }), 'm', [1, 1, 1], [1, 1, 1]), null);
  const plain = resource([['RERL', rerl([])], ['DATA', encodeKv3({ obj: [['m_shaderName', { str: 'simple.vfx' }]] })]]);
  assert.deepEqual(pickTintedMaterial(fake({ 'materials/dev/white.vmat_c': plain }), 'm', [1, 1, 1], [0.5, 0.5, 0.5])!.tintLinear, [0.5, 0.5, 0.5]);
  assert.equal(setMaterialColor(plain, 'm', [1, 1, 1])[1], false);
  assert.deepEqual(srgbToLinear([0, 0.04, 1]).map((x) => +x.toFixed(5)), [0, 0.0031, 1]);
});

test('the line goes into the map with its model and material, and a map with no ramp gets none', () => {
  const entries: VpkEntry[] = [
    entryAt('maps/dota/worldnodes/n0.vwnod_c', worldNode()), entryAt('maps/dota/worldnodes/n0_lr4_mesh_overlay4.vmdl_c', template()),
    entryAt('maps/dota.vmap_c', resource([['RERL', rerl(['maps/dota/worldnodes/n0.vwnod'])]])),
  ];
  const def = fake({ 'maps/dota.vhcg': vhcg(5, 3, ramp), 'maps/dota.gnv': gnv(10, 6) });
  const mat = pickLineMaterial(fake({ 'materials/dev/white.vmat_c': whiteMaterial() }), lineStyleOf({}));
  assert.equal(addHighgroundLine(entries, def, mat, lineStyleOf({})), 2);
  const paths = entries.map(entryPath);
  assert.ok(paths.includes(`${MODEL_PATH}_c`) && paths.includes('materials/d2mm_highground_line.vmat_c'));
  assert.deepEqual(references(entries.find((e) => entryPath(e) === 'maps/dota.vmap_c')!.data), ['maps/dota/worldnodes/n0.vwnod', MODEL_PATH]);
  // again: the model is replaced, not doubled
  addHighgroundLine(entries, def, null, lineStyleOf({}));
  assert.equal(entries.filter((e) => entryPath(e) === `${MODEL_PATH}_c`).length, 1);
  assert.equal(addHighgroundLine(entries, fake({ 'maps/dota.vhcg': vhcg(2, 2, () => 0), 'maps/dota.gnv': gnv(4, 4) }), null, lineStyleOf({})), 0);
  assert.throws(() => addHighgroundLine([], fake({}), null, lineStyleOf({})), /vhcg not found/);
  assert.throws(() => addHighgroundLine([], fake({ 'maps/dota.vhcg': vhcg(1, 1, () => 0) }), null, lineStyleOf({})), /gnv not found/);
  const mesh = { positions: [[0, 0, 0], [1, 0, 0], [0, 1, 0]] as [number, number, number][], uvs: [[0, 0], [0, 0], [0, 0]] as [number, number][], indices: [0, 1, 2], min: [0, 0, 0], max: [1, 1, 0] };
  assert.throws(() => injectRibbonLayer([], mesh, MODEL_PATH, null, [1, 1, 1]), /no compatible worldnode mesh template/);
  assert.throws(() => injectRibbonLayer([entryAt('maps/dota/worldnodes/x.vmdl_c', template())], mesh, MODEL_PATH, null, [1, 1, 1]), /n0.vwnod_c not found/);
});
