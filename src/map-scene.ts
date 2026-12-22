/* The whole map in 3D for the Optimization window (main's looks/map_scene.rs): the map's world
 * exported once per game build by the Source 2 toolchain (src/map-world.ts runs it), then made light
 * enough for a window to hold.
 *
 * The export of maps/dota.vpk's world is ~160 MB of geometry with ~500 pictures beside it. The window
 * needs the shapes, their colours and which material each part wears, so the light copy keeps each
 * primitive's position, normal and first UV (and a terrain blend's weights), each material's colour
 * picture shrunk, the pictures its shaders read (src/map-scene-materials.ts), and the material's own
 * path in its extras. Skins, animations, tangents, the other UVs and every other picture go. The
 * pictures go inside the GLB, and the geometry in meshoptimizer's codecs, so the window loads one file.
 */
import fs from 'node:fs';
import path from 'node:path';

import { readGlb, writeGlb } from './glb-embed.ts';
import { meshoptCompress } from './map-meshopt.ts';
import { decodePng, encodePng } from './png-strip.ts';
import { overlayPositions, bounds } from './map-overlays.ts';
import { addLayers } from './map-layers.ts';
import { hideLayers, instanceTints, materialSwaps, modelLayers, swapMaterials, tintNodes, type GltfJson } from './map-world-node.ts';
import { blendLayers, glowColour, linearToSrgb, propSpecular, propTintMask, tintMask, tintOf, vmatInt, waterPictures, windPictures } from './map-scene-materials.ts';

/** The light copy's file in the cache, named as main names it: its number goes up when what goes
 *  into it changes, so a copy made the old way is made again. */
export const LIGHT_FILE = 'world-21.glb';

/** The toolchain's arguments for the world of `mapVpk` into `out` (a .glb), with its materials. */
export const worldExportArgs = (mapVpk: string, out: string) => ['-i', mapVpk, '-f', 'maps/dota/world.vwrld_c', '-o', out, '-d', '--gltf_export_format', 'glb', '--gltf_export_materials'];

/** RGBA halved (2x2 averaged) until neither side is over `max`. */
export function shrinkRgba(rgba: Buffer, w: number, h: number, max: number): [Buffer, number, number] {
  while (w > max || h > max) {
    const nw = Math.max(1, w >> 1), nh = Math.max(1, h >> 1);
    const out = Buffer.alloc(nw * nh * 4);
    for (let y = 0; y < nh; y++) for (let x = 0; x < nw; x++) for (let c = 0; c < 4; c++) {
      let sum = 0;
      for (const [dx, dy] of [[0, 0], [1, 0], [0, 1], [1, 1]]) sum += rgba[(Math.min(y * 2 + dy, h - 1) * w + Math.min(x * 2 + dx, w - 1)) * 4 + c];
      out[(y * nw + x) * 4 + c] = sum >> 2;
    }
    [rgba, w, h] = [out, nw, nh];
  }
  return [rgba, w, h];
}

const KEEP = ['POSITION', 'NORMAL', 'TEXCOORD_0'];
/** a terrain blend's layer weights, how soft each layer's edge is and its painted tint */
const KEEP_BLEND = ['_TEXCOORD_1', '_TEXCOORD_2', '_TEXCOORD_3'];
const PARTS: Record<string, number> = { VEC2: 2, VEC3: 3, VEC4: 4, MAT2: 4, MAT3: 9, MAT4: 16 };
const widthOf = (comp: number) => (comp === 5120 || comp === 5121 ? 1 : comp === 5122 || comp === 5123 ? 2 : 4);
const r4 = (c: number) => Math.round(c * 10000) / 10000;

/** What one material keeps, and the export's textures it reads (src/map-scene-materials.ts). */
interface Kept { layers?: [number, [number, number, number], number][]; mask?: number; wind?: [number | null, number | null]; specular?: number; glow?: number; propMask?: number; water?: [number | null, number | null] }

/** The materials reduced to what the window draws by; the textures they read added to `used`. */
function slimMaterials(materials: GltfJson[], textures: GltfJson[], images: GltfJson[], used: Set<number>): Kept[] {
  return materials.map((m, mi) => {
    const k: Kept = {};
    const wind = windPictures(m, textures, images);
    if (wind) { k.wind = wind; for (const t of wind) if (t !== null) used.add(t); }
    const water = waterPictures(m, textures, images);
    if (water) { k.water = water; for (const t of water) if (t !== null) used.add(t); }
    const layers = blendLayers(m, textures, images);
    const propMask = layers.length ? null : propTintMask(m, textures, images);
    if (propMask !== null) { used.add(propMask); k.propMask = propMask; }
    const glow = glowColour(m, textures, images);
    if (glow !== null) { used.add(glow); k.glow = glow; }
    const spec = propSpecular(m, textures, images);
    if (spec !== null) { used.add(spec); k.specular = spec; }
    if (layers.length) {
      for (const l of layers) used.add(l[0]);
      k.layers = layers;
      const mask = tintMask(m, textures, images);
      if (mask !== null) { used.add(mask); k.mask = mask; }
    }
    const out: GltfJson = {};
    for (const key of ['name', 'extras', 'alphaMode', 'alphaCutoff', 'doubleSided']) if (m?.[key] !== undefined) out[key] = m[key];
    // the export's colour is the tint of the copy that wears this material: it goes over as that
    // copy's tint (copyTint), which the window lays as the game does; only its alpha stays a colour
    const pbr: GltfJson = {};
    const factor: number[] = (m?.pbrMetallicRoughness?.baseColorFactor ?? []).filter((x: unknown) => typeof x === 'number');
    if (factor.length > 3 && factor[3] < 1) pbr.baseColorFactor = [1, 1, 1, factor[3]];
    // an overlay's tint is its draw call's, which the map keeps linear already
    const overlay = vmatInt(m, 'F_OVERLAY') === 1;
    const copyTint = factor.length >= 3 && factor.slice(0, 3).some((c) => Math.abs(c - 1) > 1e-3) ? factor.slice(0, 3).map((c) => (overlay ? linearToSrgb(c) : c)) : null;
    const base = m?.pbrMetallicRoughness?.baseColorTexture?.index;
    const image = typeof base === 'number' ? images[textures[base]?.source]?.name ?? '' : '';
    const own = tintOf(m, image);
    if (own && propMask === null) pbr.baseColorFactor = [own[0], own[1], own[2], 1];
    if (copyTint && (overlay || !own)) out.extras = { ...(out.extras ?? {}), copyTint: copyTint.map(r4) };
    // the game draws water with a shader of its own and no colour picture: give it the river's colour
    const shader = String(m?.extras?.vmat?.ShaderName ?? '');
    if (typeof base !== 'number' && shader.includes('water')) { pbr.baseColorFactor = [0.035, 0.12, 0.16, 0.8]; out.alphaMode = 'BLEND'; }
    // a prop's normal picture: its rocks and planks take the light by their bumps
    const normal = m?.normalTexture?.index;
    if (typeof normal === 'number' && vmatInt(m, 'F_NORMAL_MAP') === 1 && !k.layers && !shader.includes('water')) { used.add(normal); out.normalTexture = { index: normal }; }
    if (typeof base === 'number') { used.add(base); pbr.baseColorTexture = { index: base }; }
    pbr.metallicFactor = 0;
    pbr.roughnessFactor = 1;
    out.pbrMetallicRoughness = pbr;
    materials[mi] = out;
    return k;
  });
}

/**
 * The light copy of an exported world: `json` and `bin` of the toolchain's GLB, `picture` reading an
 * image's file by its uri. The map's own pictures (PNGs) go inside as textures of their own, each
 * named in the file's extras (`clouds`, `waterFlow`).
 */
export async function slimGlb(json: GltfJson, bin: Buffer, picture: (uri: string) => Buffer | null, maxPx: number, own: [string, Buffer][]): Promise<Buffer> {
  const accessors: GltfJson[] = json.accessors ?? [], views: GltfJson[] = json.bufferViews ?? [];
  const textures: GltfJson[] = json.textures ?? [], images: GltfJson[] = json.images ?? [];
  const used = new Set<number>();
  const materials: GltfJson[] = structuredClone(json.materials ?? []);
  const kept = slimMaterials(materials, textures, images, used);

  // the accessors the kept attributes and the indices use
  const meshes: GltfJson[] = structuredClone(json.meshes ?? []);
  const usedAcc = new Set<number>(), indexAcc = new Set<number>();
  for (const mesh of meshes) for (const p of mesh?.primitives ?? []) {
    const blend = typeof p.material === 'number' && !!kept[p.material]?.layers;
    if (p.attributes) for (const key of Object.keys(p.attributes)) {
      if (!KEEP.includes(key) && !(blend && KEEP_BLEND.includes(key))) delete p.attributes[key];
      else if (typeof p.attributes[key] === 'number') usedAcc.add(p.attributes[key]);
    }
    if (typeof p.indices === 'number') { usedAcc.add(p.indices); indexAcc.add(p.indices); }
    delete p.targets;
  }

  const chunks: Buffer[] = [];
  let size = 0;
  const outViews: GltfJson[] = [];
  const pushView = (data: Buffer, target?: number, stride?: number): number => {
    const pad = (4 - (size % 4)) % 4;
    if (pad) { chunks.push(Buffer.alloc(pad)); size += pad; }
    const v: GltfJson = { buffer: 0, byteOffset: size, byteLength: data.length };
    if (target !== undefined) v.target = target;
    if (stride !== undefined) v.byteStride = stride;
    chunks.push(data);
    size += data.length;
    outViews.push(v);
    return outViews.length - 1;
  };

  // Each accessor kept is taken out of the interleaved view on its own and packed tight, once per
  // span of the same data, so the tangents and the other UVs stay behind.
  const moved = overlayPositions(json, bin);
  const spans = new Map<string, [number, boolean]>();
  const accMap = new Map<number, number>();
  const outAcc: GltfJson[] = [];
  for (const a of [...usedAcc].sort((x, y) => x - y)) {
    const acc = accessors[a];
    if (!acc) throw new Error(`map: no accessor ${a}`);
    const type = acc.type ?? 'SCALAR', comp = acc.componentType ?? 5126, count = acc.count ?? 0;
    if (typeof acc.bufferView !== 'number' || acc.sparse) { accMap.set(a, outAcc.length); outAcc.push(structuredClone(acc)); continue; }
    const v = acc.bufferView, at = acc.byteOffset ?? 0;
    const key = JSON.stringify([v, at, comp, type, count]);
    let span = spans.get(key);
    if (!span) {
      const elem = (PARTS[type] ?? 1) * widthOf(comp);
      const view = views[v];
      if (!view) throw new Error(`map: no buffer view ${v}`);
      const off = view.byteOffset ?? 0, stride = view.byteStride > 0 ? view.byteStride : elem;
      let data = moved.get(a);
      if (!data) {
        data = Buffer.alloc(count * elem);
        for (let i = 0; i < count; i++) {
          const s = off + at + i * stride;
          if (s + elem > bin.length) throw new Error('map: an accessor past the end');
          bin.copy(data, i * elem, s, s + elem);
        }
      }
      // 32-bit indices that all fit in 16 bits take half the room
      let narrow = comp === 5125 && indexAcc.has(a);
      if (narrow) for (let i = 0; i + 4 <= data.length; i += 4) if (data.readUInt32LE(i) >= 65536) { narrow = false; break; }
      if (narrow) { const n = Buffer.alloc(data.length / 2); for (let i = 0; i < data.length / 4; i++) n.writeUInt16LE(data.readUInt32LE(i * 4), i * 2); data = n; }
      span = [pushView(data, view.target), narrow];
      spans.set(key, span);
    }
    const out = structuredClone(acc);
    out.bufferView = span[0];
    // an overlay put back keeps its bounds true: the window frames and culls by them
    const b = moved.has(a) ? bounds(moved.get(a)!) : null;
    if (b) [out.min, out.max] = b;
    if (span[1]) out.componentType = 5123;
    delete out.byteOffset;
    accMap.set(a, outAcc.length);
    outAcc.push(out);
  }
  for (const mesh of meshes) for (const p of mesh?.primitives ?? []) {
    for (const key of Object.keys(p.attributes ?? {})) if (accMap.has(p.attributes[key])) p.attributes[key] = accMap.get(p.attributes[key]);
    if (accMap.has(p.indices)) p.indices = accMap.get(p.indices);
  }

  // the pictures, shrunk, inside the file; a picture that will not read is left out
  const texMap = new Map<number, number>(), imgMap = new Map<number, number>();
  const outTex: GltfJson[] = [], outImg: GltfJson[] = [];
  for (const t of [...used].sort((x, y) => x - y)) {
    const src = textures[t]?.source;
    if (typeof src !== 'number') continue;
    let ni = imgMap.get(src);
    if (ni === undefined) {
      const png = picture(String(images[src]?.uri ?? ''));
      const got = png && decodePng(png);
      if (!got) continue;
      const [rgba, w, h] = shrinkRgba(got.rgba, got.width, got.height, maxPx);
      outImg.push({ bufferView: pushView(encodePng(w, h, rgba)), mimeType: 'image/png' });
      ni = outImg.length - 1;
      imgMap.set(src, ni);
    }
    texMap.set(t, outTex.length);
    outTex.push({ source: ni, sampler: 0 });
  }
  const tex = (t: number | null | undefined) => (t === null || t === undefined ? undefined : texMap.get(t));
  kept.forEach((k, mi) => {
    const e = materials[mi].extras;
    if (k.layers) {
      const list = k.layers.flatMap(([t, tint, scale]) => (texMap.has(t) ? [{ texture: texMap.get(t), tint, scale }] : []));
      if (list.length === k.layers.length && e && typeof e === 'object') { e.layers = list; if (tex(k.mask) !== undefined) e.tintMask = tex(k.mask); }
    }
    const put = (key: string, t: number | null | undefined) => { if (e && typeof e === 'object' && tex(t) !== undefined) e[key] = tex(t); };
    if (k.wind) { put('windMask', k.wind[0]); put('windNoise', k.wind[1]); }
    put('specular', k.specular);
    put('glowColour', k.glow);
    put('propTintMask', k.propMask);
    if (k.water) { put('waterNormal', k.water[0]); put('waterNoise', k.water[1]); }
  });
  for (const m of materials) {
    if (m.normalTexture) { const n = tex(m.normalTexture.index); if (n !== undefined) m.normalTexture = { index: n }; else delete m.normalTexture; }
    const n = tex(m.pbrMetallicRoughness?.baseColorTexture?.index);
    if (n !== undefined) m.pbrMetallicRoughness.baseColorTexture = { index: n }; else delete m.pbrMetallicRoughness?.baseColorTexture;
  }

  const nodes: GltfJson[] = structuredClone(json.nodes ?? []);
  for (const n of nodes) delete n?.skin;
  const extras: GltfJson = {};
  for (const [name, png] of own) {
    outImg.push({ bufferView: pushView(png), mimeType: 'image/png' });
    outTex.push({ source: outImg.length - 1, sampler: 0 });
    extras[name] = outTex.length - 1;
  }
  const out: GltfJson = {
    asset: { version: '2.0', generator: 'dota2-mod-manager map_scene' }, scene: json.scene ?? 0, scenes: json.scenes ?? [],
    nodes, meshes, materials, accessors: outAcc, bufferViews: outViews, buffers: [{ byteLength: size }],
  };
  if (Object.keys(extras).length) out.extras = extras;
  if (outTex.length) {
    out.textures = outTex;
    out.images = outImg;
    out.samplers = [{ magFilter: 9729, minFilter: 9987, wrapS: 10497, wrapT: 10497 }];
  }
  const [packed, packedBin] = await meshoptCompress(out, Buffer.concat(chunks, size));
  return writeGlb(packed, packedBin);
}

/**
 * The light copy of the toolchain's GLB at `world`, its pictures read beside it, each copy in the tint
 * the map's world node gives it, nothing of the world layers in `hidden`, its material swaps with the
 * `materials` read for them, the trees and props of the shown layers among the entity `lumps`, and
 * the map's `own` pictures inside.
 */
export async function slim(world: string, vwnod: Buffer | null, lumps: Buffer[], hidden: Set<string>, materials: Map<string, [GltfJson, string]>, own: [string, Buffer][], maxPx: number): Promise<Buffer> {
  const { json, bin } = readGlb(fs.readFileSync(world)) as { json: GltfJson; bin: Buffer };
  if (vwnod) {
    tintNodes(json, instanceTints(vwnod));
    hideLayers(json, modelLayers(vwnod), hidden);
    swapMaterials(json, materialSwaps(vwnod), materials);
  }
  addLayers(json, lumps, hidden);
  const dir = path.dirname(world);
  const picture = (uri: string): Buffer | null => {
    let plain: string;
    try { plain = decodeURIComponent(uri); } catch { return null; }
    if (!plain || plain.includes('..') || plain.includes(':')) return null;
    try { return fs.readFileSync(path.join(dir, plain)); } catch { return null; }
  };
  return slimGlb(json, bin, picture, maxPx, own);
}

/** One of the map's own pictures (a PNG the toolchain wrote: the clouds, the water's flow) at most 512 pixels across. */
export function cloudPng(png: Buffer): Buffer | null {
  const got = decodePng(png);
  if (!got) return null;
  const [rgba, w, h] = shrinkRgba(got.rgba, got.width, got.height, 512);
  return encodePng(w, h, rgba);
}
