// The light copy of the map (src/map-scene.ts and the files it leans on): its tints, pictures and
// materials, on small made-up exports, as main's looks/map_scene_tests.rs tests them.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { MeshoptDecoder } from 'meshoptimizer';

import { readGlb, writeGlb } from '../src/glb-embed.ts';
import { encodePng, decodePng } from '../src/png-strip.ts';
import { shrinkRgba, slimGlb, slim, cloudPng, worldExportArgs, LIGHT_FILE } from '../src/map-scene.ts';
import { tintNodes, toLinear, hideLayers, swapMaterials, type MaterialSwap, type GltfJson } from '../src/map-world-node.ts';
import { tintOf, tintMask, windPictures, waterPictures, propSpecular, glowColour, linearToSrgb } from '../src/map-scene-materials.ts';
import { bounds } from '../src/map-overlays.ts';

const f32 = (xs: number[]) => Buffer.from(new Float32Array(xs).buffer);
const u16 = (xs: number[]) => Buffer.from(new Uint16Array(xs).buffer);
const grey = (v: number) => encodePng(4, 4, Buffer.alloc(4 * 4 * 4, v));
const TRIANGLE = f32([0, 0, 0, 1, 0, 0, 0, 1, 0]);
const one = (materials: GltfJson[], images: GltfJson[] = [{ uri: 'color.png' }, { uri: 'normal.png' }]) => ({
  scene: 0, scenes: [{ nodes: [0] }], nodes: [{ mesh: 0 }],
  meshes: [{ primitives: materials.map((_, i) => ({ attributes: { POSITION: 0 }, material: i })) }],
  materials, textures: images.map((_, i) => ({ source: i, sampler: 0 })), images,
  accessors: [{ bufferView: 0, componentType: 5126, count: 3, type: 'VEC3' }],
  bufferViews: [{ buffer: 0, byteOffset: 0, byteLength: 36 }], buffers: [{ byteLength: 36 }],
});
/** A meshopt view's bytes, decoded back. */
async function decoded(j: GltfJson, b: Buffer, accessor: number, count: number, size: number): Promise<Buffer> {
  await MeshoptDecoder.ready;
  const m = j.bufferViews[j.accessors[accessor].bufferView].extensions.EXT_meshopt_compression;
  const out = new Uint8Array(count * size);
  MeshoptDecoder.decodeVertexBuffer(out, count, size, new Uint8Array(b.buffer, b.byteOffset + m.byteOffset, m.byteLength));
  return Buffer.from(out);
}

test('each copy of a model takes its own tint', () => {
  const tints = new Map<string, [number, number, number][]>([
    ['n0_lr0_agg_rocks_0', [[0.2, 0.3, 0.4], [1, 1, 1], [0.5, 0.5, 0.5]]], ['overlay0', [[0.1, 0.1, 0.1]]]]);
  const j: GltfJson = { nodes: [{ name: 'n0_lr0_agg_rocks_0' }, { name: 'n0_lr0_agg_rocks_0' }, { name: 'overlay0.meshset_0' },
    { name: 'n0_lr0_agg_rocks_0', extras: { x: 1 } }, { name: 'dire_tree1.dire_tree1_model' }] };
  tintNodes(j, tints);
  assert.deepEqual(j.nodes[0].extras.tint, [0.2, 0.3, 0.4]);
  assert.equal(j.nodes[1].extras, undefined, 'white is left off');
  assert.deepEqual(j.nodes[2].extras.tint, [0.1, 0.1, 0.1], 'a mesh set takes its object\'s tint');
  assert.deepEqual(j.nodes[3].extras, { x: 1, tint: [0.5, 0.5, 0.5] }, 'the third copy, the third tint');
  assert.equal(j.nodes[4].extras, undefined);
  assert.ok(Math.abs(toLinear(115 / 255) - 0.171) < 0.001);
  assert.ok(Math.abs(linearToSrgb(toLinear(0.5)) - 0.5) < 1e-6);
});

test('a grey picture takes the tint of its layer', () => {
  const m = { extras: { vmat: {
    TextureParams: { g_tColor0: 'materials/nature/sand_color.vtex', g_tColor1: 'materials/nature/grass_color.vtex' },
    VectorParams: { g_vColorTint0: [1, 1, 1, 0], g_vColorTint1: [0.5, 1, 0, 1] } } } };
  const t = tintOf(m, 'grass_color.vtex')!;
  assert.ok(Math.abs(t[0] - 0.214) < 0.01 && Math.abs(t[1] - 1) < 1e-9 && t[2] === 0);
  assert.equal(tintOf(m, 'sand_color.vtex'), null, 'white is no tint');
  assert.ok(tintOf({ extras: { vmat: { TextureParams: { g_tColor: 'a/rock.vtex' }, VectorParams: { g_vColorTint: [0.2, 0.2, 0.2, 0] } } } }, 'rock.vtex'));
  assert.equal(tintOf({}, 'x'), null);
});

test('a picture is halved until it fits', () => {
  const [out, w, h] = shrinkRgba(Buffer.alloc(8 * 4 * 4, 255), 8, 4, 3);
  assert.deepEqual([w, h], [2, 1]);
  assert.equal(out.length, 2 * 4);
  assert.ok(out.every((b) => b === 255));
  const [same, w1, h1] = shrinkRgba(Buffer.from([1, 2, 3, 4]), 1, 1, 256);
  assert.deepEqual([[...same], w1, h1], [[1, 2, 3, 4], 1, 1]);
});

test('a blend with a tint mask names its texture', () => {
  const textures = [{ source: 0 }, { source: 1 }];
  const images = [{ name: 'sand_color_psd_1.vtex' }, { name: 'sand_path002_mask_psd_52b589c0.vtex' }];
  const m = (on: number) => ({ extras: { vmat: { IntParams: { F_TINT_MASK: on }, TextureParams: { g_tTintMasks: 'materials/sand_path002_mask_psd_52b589c0.vtex' } } } });
  assert.equal(tintMask(m(1), textures, images), 1);
  assert.equal(tintMask(m(0), textures, images), null, 'the mask is read only where the blend uses it');
});

test('a swaying material names its wind mask and noise', () => {
  const textures = [{ source: 0 }, { source: 1 }];
  const images = [{ name: 'armandpine_mask_psd_53929b27.vtex' }, { name: 'two_channel_noise_psd_93f8d443.vtex' }];
  const m = (on: number) => ({ extras: { vmat: { IntParams: { F_ENABLE_WIND: on }, TextureParams: {
    g_tWindMask: 'materials/models/props_tree/armandpine/armandpine_mask_psd_53929b27.vtex', g_tWindNoise: 'materials/dev/two_channel_noise_psd_93f8d443.vtex' } } } });
  assert.deepEqual(windPictures(m(1), textures, images), [0, 1]);
  assert.equal(windPictures(m(0), textures, images), null, 'a material that does not sway has none');
  assert.deepEqual(windPictures(m(1), textures.slice(0, 1), images), [0, null], 'a picture the export left out is none');
});

test('the water names its normal and noise', () => {
  const textures = [{ source: 0 }, { source: 1 }];
  const images = [{ name: 'water_river_normal_sharp_temp_normal_tga_4ab60bd5.vtex' }, { name: 'water_noise_000_tga_d68b7ee6.vtex' }];
  const m = (shader: string) => ({ extras: { vmat: { ShaderName: shader, TextureParams: {
    g_tNormal: 'materials/water/water_river_normal_sharp_temp_normal_tga_4ab60bd5.vtex', g_tNoise: 'materials/water/water_noise_000_tga_d68b7ee6.vtex' } } } });
  assert.deepEqual(waterPictures(m('water_dota.vfx'), textures, images), [0, 1]);
  assert.equal(waterPictures(m('global_lit_simple.vfx'), textures, images), null, 'only the water');
});

test('a shiny prop names its specular picture', () => {
  const textures = [{ source: 0 }], images = [{ name: 'rock_refl_psd_1.vtex' }];
  const m = (shader: string, spec: number) => ({ extras: { vmat: { ShaderName: shader, IntParams: { F_SPECULAR: spec }, TextureParams: { g_tSpecular: 'materials/rock_refl_psd_1.vtex' } } } });
  assert.equal(propSpecular(m('global_lit_simple.vfx', 1), textures, images), 0);
  assert.equal(propSpecular(m('global_lit_simple.vfx', 0), textures, images), null, 'no F_SPECULAR, no shine');
  assert.equal(propSpecular(m('multiblend.vfx', 1), textures, images), null, 'the ground shines its own way');
  assert.equal(propSpecular(m('global_lit_simple.vfx', 1), [], images), null, 'a picture the export left out');
});

test('a glow names its colour beside the scroll picture the export gives it', () => {
  const textures = [{ source: 0 }, { source: 1 }];
  const images = [{ name: 'glow_00_trans_tga_9465ced8.vtex' }, { name: 'glow_00_color_psd_fe064f15.vtex' }];
  const m = (overlay: number) => ({ extras: { vmat: { IntParams: { F_TRANSLUCENT: 1, F_ADDITIVE_BLEND: 1, F_OVERLAY: overlay },
    TextureParams: { g_tColor: 'materials/models/effects/glow_00_color_psd_fe064f15.vtex', g_tScrollSpeed: 'materials/models/effects/glow_00_trans_tga_9465ced8.vtex' } } } });
  assert.equal(glowColour(m(0), textures, images), 1);
  assert.equal(glowColour(m(1), textures, images), null, 'an overlay\'s glow keeps its own colour');
});

test('a bumpy prop keeps its normal picture', async () => {
  const json = one([{ extras: { vmat: { ShaderName: 'global_lit_simple.vfx', IntParams: { F_NORMAL_MAP: 1 } } },
    pbrMetallicRoughness: { baseColorTexture: { index: 0 } }, normalTexture: { index: 1 } }]);
  const { json: j } = readGlb(await slimGlb(json, TRIANGLE, () => grey(128), 2, [])) as { json: GltfJson };
  const n = j.materials[0].normalTexture?.index;
  assert.equal(typeof n, 'number', 'the normal picture is kept');
  assert.notEqual(n, j.materials[0].pbrMetallicRoughness.baseColorTexture.index);
  assert.equal(j.textures.length, 2);
});

test('a prop names its tint mask and drops the export\'s colour', async () => {
  const vmat = (mask: boolean) => ({ ShaderName: 'global_lit_simple.vfx', VectorParams: { g_vColorTint: [0.5, 0.5, 0.5, 0] },
    TextureParams: { g_tColor: 'color.vtex', g_tTintMask: 'mask.vtex' }, ...(mask ? { IntParams: { F_TINT_MASK: 1 } } : {}) });
  const pbr = (f: number[]) => ({ baseColorTexture: { index: 0 }, baseColorFactor: f });
  const json = one([
    { extras: { vmat: vmat(true) }, pbrMetallicRoughness: pbr([0.03, 0.05, 0.03, 1]) },
    { extras: { vmat: vmat(false) }, pbrMetallicRoughness: pbr([0.03, 0.05, 0.03, 1]) },
    { extras: { vmat: { ShaderName: 'global_lit_simple.vfx' } }, pbrMetallicRoughness: pbr([0.27, 0.3, 0.19, 1]) },
    { extras: { vmat: { ShaderName: 'global_lit_simple.vfx', IntParams: { F_OVERLAY: 1 } } }, pbrMetallicRoughness: pbr([0.0032, 0.0049, 0.0032, 1]) },
  ], [{ uri: 'color.png', name: 'color.vtex' }, { uri: 'mask.png', name: 'mask.vtex' }]);
  const { json: j } = readGlb(await slimGlb(json, TRIANGLE, () => grey(128), 2, [])) as { json: GltfJson };
  const masked = j.materials[0];
  assert.equal(typeof masked.extras.propTintMask, 'number', 'the mask is kept and named');
  assert.equal(masked.pbrMetallicRoughness.baseColorFactor, undefined, 'the masked tint is the window\'s');
  assert.equal(masked.extras.copyTint, undefined, 'a material with a tint of its own has no copy\'s');
  const plain = j.materials[1];
  assert.equal(plain.extras.propTintMask, undefined);
  assert.ok(Math.abs(plain.pbrMetallicRoughness.baseColorFactor[0] - 0.214) < 0.01, 'g_vColorTint, not the export\'s colour');
  const copy = j.materials[2];
  assert.deepEqual(copy.extras.copyTint, [0.27, 0.3, 0.19], 'the export\'s colour is its copy\'s tint');
  assert.equal(copy.pbrMetallicRoughness.baseColorFactor, undefined, 'not a colour as well');
  // an overlay's tint is its draw call's, linear already: the export's second linearisation undone
  assert.ok(Math.abs(j.materials[3].extras.copyTint[0] - 0.0415) < 0.002, String(j.materials[3].extras.copyTint));
});

test('an overlay with a tint of its own keeps its draw calls', async () => {
  // TI10's cliff rims: a pale blue tint of the material's own, masked, and a near black draw call
  const vmat = { ShaderName: 'global_lit_simple.vfx', IntParams: { F_OVERLAY: 1, F_TINT_MASK: 1 }, VectorParams: { g_vColorTint: [0.89, 0.96, 1, 0] },
    TextureParams: { g_tColor: 'color.vtex', g_tTintMask: 'mask.vtex' } };
  const json = one([{ extras: { vmat }, pbrMetallicRoughness: { baseColorTexture: { index: 0 }, baseColorFactor: [0.0082, 0.0056, 0.0051, 1] } }],
    [{ uri: 'color.png', name: 'color.vtex' }, { uri: 'mask.png', name: 'mask.vtex' }]);
  const { json: j } = readGlb(await slimGlb(json, Buffer.alloc(36), () => grey(128), 2, [])) as { json: GltfJson };
  assert.ok(Math.abs(j.materials[0].extras.copyTint[0] - 0.0876) < 0.003, String(j.materials[0].extras.copyTint));
});

test('the light copy keeps shapes and colour and drops the rest', async () => {
  // one triangle: positions (accessor 0), tangents (1), indices (2); a material with a colour and a normal picture
  const bin = Buffer.concat([TRIANGLE, f32(new Array(12).fill(1)), u16([0, 1, 2, 0])]);
  const json = {
    scene: 0, scenes: [{ nodes: [0] }], nodes: [{ mesh: 0, skin: 0 }], skins: [{}],
    meshes: [{ primitives: [{ attributes: { POSITION: 0, TANGENT: 1 }, indices: 2, material: 0 }] }],
    materials: [{ name: 'grass', extras: { vmat: { Name: 'materials/nature/card_grass.vmat' } },
      pbrMetallicRoughness: { baseColorTexture: { index: 0 }, metallicRoughnessTexture: { index: 1 } }, normalTexture: { index: 1 } }],
    textures: [{ source: 0, sampler: 0 }, { source: 1, sampler: 0 }], images: [{ uri: 'color.png' }, { uri: 'normal.png' }],
    accessors: [{ bufferView: 0, componentType: 5126, count: 3, type: 'VEC3' }, { bufferView: 1, componentType: 5126, count: 3, type: 'VEC4' },
      { bufferView: 2, componentType: 5123, count: 3, type: 'SCALAR' }],
    bufferViews: [{ buffer: 0, byteOffset: 0, byteLength: 36 }, { buffer: 0, byteOffset: 36, byteLength: 48 }, { buffer: 0, byteOffset: 84, byteLength: 8 }],
    buffers: [{ byteLength: 92 }],
  };
  const asked: string[] = [];
  const out = await slimGlb(json, bin, (u) => { asked.push(u); return u === 'color.png' ? grey(10) : null; }, 2, []);
  const { json: j, bin: b } = readGlb(out) as { json: GltfJson; bin: Buffer };
  const prim = j.meshes[0].primitives[0];
  assert.deepEqual(Object.keys(prim.attributes), ['POSITION']);
  assert.equal(j.accessors.length, 2, 'the tangents\' accessor is gone');
  assert.ok(j.nodes[0].skin === undefined && j.skins === undefined);
  assert.equal(j.materials[0].extras.vmat.Name, 'materials/nature/card_grass.vmat');
  assert.equal(j.materials[0].normalTexture, undefined);
  assert.equal(j.images.length, 1);
  assert.deepEqual(asked, ['color.png'], 'only the colour picture is read');
  assert.equal(j.bufferViews[j.accessors[prim.attributes.POSITION].bufferView].extensions.EXT_meshopt_compression.mode, 'ATTRIBUTES');
  assert.deepEqual(await decoded(j, b, prim.attributes.POSITION, 3, 12), TRIANGLE, 'the positions came across byte for byte');
  assert.equal(j.extensionsRequired[0], 'EXT_meshopt_compression');
  assert.equal(j.bufferViews[j.accessors[prim.indices].bufferView].extensions.EXT_meshopt_compression.mode, 'TRIANGLES');
});

test('an overlay comes back down onto what it lies on', async () => {
  // one triangle interleaved as the toolchain writes it, position then normal (straight up); its
  // material an overlay, the export's lift of 1/2.54 m along that normal in it
  const lift = 1 / 2.54;
  const bin = Buffer.concat([f32([[0, 0], [1, 0], [0, 1]].flatMap(([x, z]) => [x, 2 + lift, z, 0, 1, 0])), u16([0, 1, 2, 0])]);
  const json = {
    scene: 0, scenes: [{ nodes: [0] }], nodes: [{ mesh: 0 }],
    meshes: [{ primitives: [{ attributes: { POSITION: 0, NORMAL: 1 }, indices: 2, material: 0 }] }],
    materials: [{ name: 'cracks_glow_000', extras: { vmat: { Name: 'materials/overlays/cracks_glow_000.vmat', ShaderName: 'global_lit_simple.vfx', IntParams: { F_OVERLAY: 1, F_ADDITIVE_BLEND: 1 } } } }],
    accessors: [{ bufferView: 0, byteOffset: 0, componentType: 5126, count: 3, type: 'VEC3', min: [0, 2.39, 0], max: [1, 2.4, 1] },
      { bufferView: 0, byteOffset: 12, componentType: 5126, count: 3, type: 'VEC3' }, { bufferView: 1, componentType: 5123, count: 3, type: 'SCALAR' }],
    bufferViews: [{ buffer: 0, byteOffset: 0, byteLength: 72, byteStride: 24 }, { buffer: 0, byteOffset: 72, byteLength: 8 }],
    buffers: [{ byteLength: 80 }],
  };
  const { json: j, bin: b } = readGlb(await slimGlb(json, bin, () => null, 2, [])) as { json: GltfJson; bin: Buffer };
  const pa = j.meshes[0].primitives[0].attributes.POSITION;
  const back = await decoded(j, b, pa, 3, 12);
  const ys = [0, 1, 2].map((i) => back.readFloatLE(i * 12 + 4));
  assert.ok(ys.every((y) => Math.abs(y - 2) < 1e-5), `on the plane it was cut from: ${ys}`);
  assert.ok(Math.abs(j.accessors[pa].max[1] - 2) < 1e-5, 'its bounds came down with it');
});

test('a layer the map starts with off draws nothing', () => {
  const j: GltfJson = { nodes: [{ name: 'n0_lr1_agg_merge_dire_lava_0', mesh: 0 }, { name: 'n0_lr4_agg_merge_mod_dire_path_000_2', mesh: 1 },
    { name: 'n0_lr0_agg_prop_cliff_wall001_0', mesh: 2 }, { name: 'n0_lr1_agg_merge_dire_lava_0.meshset_0', mesh: 3 }] };
  hideLayers(j, new Map([['n0_lr1_agg_merge_dire_lava_0', 'world_layer_dire_destruction'], ['n0_lr4_agg_merge_mod_dire_path_000_2', 'world_layer_dire_base']]),
    new Set(['world_layer_dire_destruction']));
  assert.equal(j.nodes[0].mesh, undefined, 'the destruction layer is off');
  assert.equal(j.nodes[1].mesh, 1, 'the base layer stays');
  assert.equal(j.nodes[2].mesh, 2, 'a model on no layer stays');
  assert.equal(j.nodes[3].mesh, undefined, 'a mesh set goes with its object');
});

test('a swapped draw takes its material and the other copies keep theirs', () => {
  const vmat = (colour: string) => ({ IntParams: { F_TRANSLUCENT: 1, F_ADDITIVE_BLEND: 1 }, FloatParams: { g_flScrollUvSpeed: 1.25 },
    TextureParams: { g_tColor: colour, g_tScrollSpeed: 'materials/models/effects/fountain_radiant_00_scroll_tga_2aa7d8c.vtex' } });
  const j: GltfJson = {
    nodes: [{ name: 'fountain_dire_00.meshset_0', mesh: 0 }, { name: 'fountain_dire_00.meshset_0', mesh: 0 }],
    meshes: [{ primitives: [{ attributes: { POSITION: 0 }, material: 0 }] }],
    materials: [{ name: 'fountain_dire_00', extras: { vmat: vmat('materials/models/effects/fountain_dire_00_color_psd_df815c13.vtex') } }],
    textures: [{ source: 0 }], images: [{ uri: 'scroll.png', name: 'fountain_radiant_00_scroll_tga_2aa7d8c.vtex' }],
  };
  const dire01 = vmat('materials/models/effects/fountain_dire_01_color_psd_a0bbbb6c.vtex');
  dire01.FloatParams.g_flScrollUvSpeed = 0.66;
  const material = 'materials/models/effects/fountain_dire_01.vmat';
  const swap = (copy: number, draw: number): MaterialSwap => ({ model: 'fountain_dire_00', copy, draw, material });
  swapMaterials(j, [swap(1, 0), swap(0, 3)], new Map([[material, [dire01, 'materials/models/effects/fountain_dire_01_color_psd_a0bbbb6c.png']]]));
  assert.equal(j.nodes[0].mesh, 0, 'the first copy and a draw it does not have stay');
  assert.equal(j.nodes[1].mesh, 1, 'the second copy draws a mesh of its own');
  assert.equal(j.meshes[0].primitives[0].material, 0);
  assert.equal(j.meshes[1].primitives[0].material, 1);
  const m = j.materials[1];
  assert.equal(m.name, 'fountain_dire_01');
  assert.equal(m.extras.vmat.FloatParams.g_flScrollUvSpeed, 0.66);
  assert.equal(j.images[1].uri, 'materials/models/effects/fountain_dire_01_color_psd_a0bbbb6c.png');
  assert.equal(glowColour(m, j.textures, j.images), 1, 'the swap\'s colour picture is the glow\'s');
});

test('the light copy of an export on disk reads its pictures beside it, never above, and carries the map\'s own', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-scene-'));
  fs.writeFileSync(path.join(dir, 'color.png'), grey(200));
  const json = one([{ pbrMetallicRoughness: { baseColorTexture: { index: 0 } } }, { pbrMetallicRoughness: { baseColorTexture: { index: 1 } } }],
    [{ uri: 'color.png' }, { uri: '..%2Fsecret.png' }]);
  const world = path.join(dir, 'world.glb');
  fs.writeFileSync(world, writeGlb(json, TRIANGLE));
  const clouds = cloudPng(encodePng(1024, 2, Buffer.alloc(1024 * 2 * 4, 9)))!;
  assert.equal(decodePng(clouds)!.width, 512, 'the map\'s own pictures at most 512 across');
  assert.equal(cloudPng(Buffer.from('not a png')), null);
  const { json: j } = readGlb(await slim(world, null, [], new Set(), new Map(), [['clouds', clouds]], 256)) as { json: GltfJson };
  assert.equal(j.images.length, 2, 'the colour picture and the clouds; the one above the folder is not read');
  assert.equal(typeof j.extras.clouds, 'number');
  assert.deepEqual(worldExportArgs('dota.vpk', 'out/world.glb').slice(0, 4), ['-i', 'dota.vpk', '-f', 'maps/dota/world.vwrld_c']);
  assert.match(LIGHT_FILE, /\.glb$/);
  assert.deepEqual(bounds(f32([0, 1, 2, -1, 5, 0])), [[-1, 1, 0], [0, 5, 2]]);
  assert.equal(bounds(Buffer.alloc(0)), null);
});
