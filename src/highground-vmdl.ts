/* A ribbon of lines on the ground made a model of the map (main's looks/highground_vmdl.rs): one of
 * the map's own embedded-mesh world-node models patched to carry the ribbon's vertices and indices
 * (no Workshop compiler needed), registered as a scene object in maps/dota/worldnodes/n0.vwnod_c and
 * named in maps/dota.vmap_c. The high-ground line is the first such layer; the marks are the rest. */
import { readKv3, numberOf, type Kv3Block, type Kv3Node } from './kv3.ts';
import { writeKv3 } from './kv3-write.ts';
import { resourceBlock, setReferences, withReferences } from './resource.ts';
import { itemsOf, member, textOf } from './map-entities.ts';
import { detached, setBool, setNum, setVec3 } from './kv3-detach.ts';
import { entryAt, entryPath, type VpkEntry, type VpkIndex } from './vpk.ts';
import { deriveEdges, parseGridNav, parseHeightGrid } from './highground.ts';
import { buildRibbonMesh, RIBBON_HALF_WIDTH, type RibbonMesh } from './highground-ribbon.ts';
import { srgbToLinear, LINE_SRGB, type LineMaterial } from './line-material.ts';
import { halfWidth, tintOf, HIGHGROUND_LINE, type LineStyle, type Rgb } from './map-line-style.ts';

/** The high-ground line's model inside maps/dota.vpk (without _c). */
export const MODEL_PATH = 'maps/dota/worldnodes/mm_highground_line.vmdl';
/** The map's own material a line falls back to when pak01 gives no white one. */
const FALLBACK_MATERIAL = 'materials/overlays/ground_edge001_tintable.vmat';
/** An upward normal as the map's flat overlays pack it (R8G8B8A8, read off Valve's own). */
const UP_NORMAL = Buffer.from([56, 10, 32, 128]);
const WORLD_NODE = 'maps/dota/worldnodes/n0.vwnod_c';

/** A float32 as IEEE binary16, as main rounds it. */
export function f32ToF16(v: number): number {
  const b = Buffer.alloc(4);
  b.writeFloatLE(v);
  const bits = b.readUInt32LE(0);
  const sign = (bits >>> 16) & 0x8000, exp = (bits >>> 23) & 0xff, mant = bits & 0x7fffff;
  if (exp === 0xff) return sign | 0x7c00 | (mant ? 0x200 : 0);
  const e = exp - 127 + 15;
  if (e >= 31) return sign | 0x7c00;
  if (e <= 0) return e < -10 ? sign : (sign | ((((mant | 0x800000) >>> (1 - e)) + 0x1000) >>> 13)) & 0xffff;
  return (sign | (e << 10) | ((mant + 0x1000) >>> 13)) & 0xffff;
}

const first = (n: Kv3Node | undefined) => itemsOf(n)[0];
const setIf = (kv: Kv3Block, n: Kv3Node | undefined, v: number) => { if (n) setNum(kv, n, v); };

/** A compiled model carrying `mesh`, patched from a template world-node model of the map (20-byte
 * vertices: position, half-float UV, packed normal). */
export function makeLineVmdl(template: Buffer, mesh: RibbonMesh, modelName: string, material: string, tintLinear: Rgb, upNormal = UP_NORMAL): Buffer {
  if (!mesh.positions.length || !mesh.indices.length) throw new Error('highground: empty ribbon mesh');
  const mvtx = Buffer.alloc(mesh.positions.length * 20);
  mesh.positions.forEach((p, i) => {
    p.forEach((c, k) => mvtx.writeFloatLE(c, i * 20 + k * 4));
    mvtx.writeUInt16LE(f32ToF16(mesh.uvs[i][0]), i * 20 + 12);
    mvtx.writeUInt16LE(f32ToF16(mesh.uvs[i][1]), i * 20 + 14);
    upNormal.copy(mvtx, i * 20 + 16);
  });
  const wide = mesh.positions.length > 0xffff, stride = wide ? 4 : 2;
  const midx = Buffer.alloc(mesh.indices.length * stride);
  mesh.indices.forEach((x, i) => (wide ? midx.writeUInt32LE(x, i * 4) : midx.writeUInt16LE(x & 0xffff, i * 2)));

  const ctrl = readKv3(resourceBlock(template, 'CTRL').data);
  const em = first(member(ctrl.root, 'embedded_meshes'));
  if (!em) throw new Error('highground: template CTRL has no embedded_meshes');
  const vb = first(member(em, 'm_vertexBuffers'));
  if (!vb) throw new Error('highground: template CTRL has no vertex buffer');
  setIf(ctrl, member(vb, 'm_nElementCount'), mesh.positions.length);
  setIf(ctrl, member(vb, 'm_nElementSizeInBytes'), 20);
  const vbm = member(vb, 'm_bMeshoptCompressed');
  if (vbm) setBool(vbm, false);
  const ib = first(member(em, 'm_indexBuffers'));
  if (!ib) throw new Error('highground: template CTRL has no index buffer');
  setIf(ctrl, member(ib, 'm_nElementCount'), mesh.indices.length);
  setIf(ctrl, member(ib, 'm_nElementSizeInBytes'), stride);
  const ibm = member(ib, 'm_bMeshoptCompressed');
  if (ibm) setBool(ibm, false);

  const mdat = readKv3(resourceBlock(template, 'MDAT').data);
  const so = first(member(mdat.root, 'm_sceneObjects'));
  if (!so) throw new Error('highground: template MDAT has no sceneObjects');
  setVec3(mdat, member(so, 'm_vMinBounds'), mesh.min as Rgb);
  setVec3(mdat, member(so, 'm_vMaxBounds'), mesh.max as Rgb);
  const dcs = member(so, 'm_drawCalls');
  if (dcs?.kind === 'array') {
    dcs.items.length = Math.min(1, dcs.items.length);
    const dc = dcs.items[0];
    if (!dc) throw new Error('highground: template MDAT has no drawCalls');
    setVec3(mdat, member(dc, 'm_vTintColor'), tintLinear);
    setIf(mdat, member(dc, 'm_flAlpha'), 1);
    setIf(mdat, member(dc, 'm_nBaseVertex'), 0);
    setIf(mdat, member(dc, 'm_nVertexCount'), mesh.positions.length);
    setIf(mdat, member(dc, 'm_nStartIndex'), 0);
    setIf(mdat, member(dc, 'm_nIndexCount'), mesh.indices.length);
    if (dc.kind === 'object' && dc.members.has('m_material')) dc.members.set('m_material', { kind: 'string', value: material, flag: 1 });
    const bvh = member(dc, 'm_rootBvhNodes');
    if (bvh?.kind === 'array') bvh.items.length = 0;
  }
  const db = member(so, 'm_drawBounds');
  if (db?.kind === 'array') db.items.length = 0;

  const data = readKv3(resourceBlock(template, 'DATA').data);
  const name = member(data.root, 'm_name');
  if (name?.kind === 'string') name.value = modelName;

  let out = resourceBlock(template, 'MVTX').replace(mvtx);
  out = resourceBlock(out, 'MIDX').replace(midx);
  out = resourceBlock(out, 'MDAT').replace(writeKv3(mdat));
  out = resourceBlock(out, 'CTRL').replace(writeKv3(ctrl));
  out = resourceBlock(out, 'DATA').replace(writeKv3(data));
  return setReferences(out, [material]);
}

/** A single-draw-call, 20-byte embedded-mesh world-node model (position at 0, UV at 12, normal at 16). */
export function isGoodTemplate(file: Buffer): boolean {
  try {
    const ctrl = readKv3(resourceBlock(file, 'CTRL').data);
    const em = first(member(ctrl.root, 'embedded_meshes'));
    const vb = first(member(em, 'm_vertexBuffers')), ib = first(member(em, 'm_indexBuffers'));
    const num = (n: Kv3Node | undefined) => (n?.kind === 'number' ? numberOf(ctrl, n) : undefined);
    if (!vb || !ib || num(member(vb, 'm_nElementSizeInBytes')) !== 20) return false;
    const fields = itemsOf(member(vb, 'm_inputLayoutFields'));
    if (fields.length !== 3) return false;
    const want = [['POSITION', 0], ['TEXCOORD', 12], ['NORMAL', 16]] as const;
    if (!want.every(([s, o], i) => textOf(member(fields[i], 'm_pSemanticName')) === s && num(member(fields[i], 'm_nOffset')) === o)) return false;
    resourceBlock(file, 'MDAT');
    return !!member(ib, 'm_nBlockIndex');
  } catch { return false; }
}

const typeFlags = (kv: Kv3Block, o: Kv3Node): string | number | undefined => {
  const n = member(o, 'm_nObjectTypeFlags');
  return n?.kind === 'string' ? n.value : n?.kind === 'number' ? Math.trunc(numberOf(kv, n)) : undefined;
};

/** The world node with a scene object for `modelPath` added: a copy of an overlay's (`overlay`) or of
 * a static object that casts no shadow, at the origin, lit at each vertex, on the base layer. */
export function injectIntoWorldnode(vwnod: Buffer, modelPath: string, overlay: boolean): Buffer {
  const block = resourceBlock(vwnod, 'DATA');
  const kv = readKv3(block.data);
  const sos = member(kv.root, 'm_sceneObjects');
  if (sos?.kind !== 'array') throw new Error('highground: worldnode has no m_sceneObjects');
  const is = (o: Kv3Node, ...want: (string | number)[]) => want.includes(typeFlags(kv, o)!);
  const template = overlay
    ? sos.items.find((o) => is(o, 'OBJECT_TYPE_OVERLAY', 512)) ?? sos.items[0]
    : sos.items.find((o) => typeof typeFlags(kv, o) === 'number' && is(o, 1032)) ?? sos.items.find((o) => is(o, 8, 'OBJECT_TYPE_RENDER_TO_CUBEMAPS')) ?? sos.items[0];
  if (!template) throw new Error('highground: worldnode m_sceneObjects is empty');
  const obj = detached(kv, template);
  const ident = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];
  const rows = itemsOf(member(obj, 'm_vTransform'));
  if (rows.length === 3 && rows[0].kind === 'array') rows.forEach((r, ri) => itemsOf(r).slice(0, 4).forEach((c, ci) => setNum(kv, c, ident[ri * 4 + ci])));
  else if (rows.length === 12) rows.forEach((c, k) => setNum(kv, c, ident[k]));
  setIf(kv, member(obj, 'm_flFadeStartDistance'), 0);
  setIf(kv, member(obj, 'm_flFadeEndDistance'), 0);
  // FLT_MAX: the world's light sampled at each vertex rather than at one point
  const FLT_MAX = 3.4028234663852886e38;
  setVec3(kv, member(obj, 'm_vLightingOrigin'), [FLT_MAX, FLT_MAX, FLT_MAX]);
  for (const c of itemsOf(member(obj, 'm_vTintColor'))) setNum(kv, c, 1);
  if (obj.kind === 'object') {
    if (obj.members.has('m_skin')) obj.members.set('m_skin', { kind: 'string', value: '' });
    if (obj.members.has('m_renderableModel')) obj.members.set('m_renderableModel', { kind: 'string', value: modelPath, flag: 1 });
  }
  sos.items.push(obj);
  // the layer of each scene object, kept beside them: layer 0, the base, shown from the start
  const layers = member(kv.root, 'm_sceneObjectLayerIndices');
  if (layers?.kind === 'array' && layers.items.length) {
    const zero = detached(kv, layers.items[0]);
    try { setNum(kv, zero, 0); } catch { /* as it was */ }
    layers.items.push(zero);
  }
  return withReferences(block.replace(writeKv3(kv)), [modelPath]);
}

/** A ribbon put in `entries` as a model of its own, named by the world node and the map, with its material. */
export function injectRibbonLayer(entries: VpkEntry[], mesh: RibbonMesh, modelPath: string, material: LineMaterial | null, fallbackLinear: Rgb): void {
  const world = (e: VpkEntry) => entryPath(e).startsWith('maps/dota/worldnodes/') && entryPath(e).endsWith('.vmdl_c');
  const template = (entries.find((e) => world(e) && entryPath(e).includes('mesh_overlay') && isGoodTemplate(e.data))
    ?? entries.find((e) => world(e) && isGoodTemplate(e.data)))?.data;
  if (!template) throw new Error('highground: no compatible worldnode mesh template found in map');
  const mat = material ?? { path: FALLBACK_MATERIAL, bytes: null, overlay: true, tintLinear: fallbackLinear };
  const vmdl = makeLineVmdl(template, mesh, modelPath, mat.path, mat.tintLinear);
  const at = entries.findIndex((e) => entryPath(e) === WORLD_NODE);
  if (at < 0) throw new Error(`highground: ${WORLD_NODE} not found`);
  entries[at] = entryAt(WORLD_NODE, injectIntoWorldnode(entries[at].data, modelPath, mat.overlay));
  const vmap = entries.findIndex((e) => entryPath(e) === 'maps/dota.vmap_c');
  if (vmap >= 0) { try { entries[vmap] = entryAt('maps/dota.vmap_c', withReferences(entries[vmap].data, [modelPath])); } catch { /* as it was */ } }
  const put = (p: string, d: Buffer) => { for (let i = entries.length - 1; i >= 0; i--) if (entryPath(entries[i]) === p) entries.splice(i, 1); entries.push(entryAt(p, d)); };
  put(`${modelPath}_c`, vmdl);
  if (mat.bytes) put(`${mat.path}_c`, mat.bytes);
}

/** The file a build reads: the built map's own, else the game's default map's. */
export const readEntry = (entries: VpkEntry[], defaultMap: VpkIndex, p: string) => {
  const norm = p.replace(/\\/g, '/').toLowerCase();
  return entries.find((e) => entryPath(e) === norm)?.data ?? defaultMap.read(norm);
};

/** The high-ground line traced off the map's grids and put in `entries`; how many lines were drawn. */
export function addHighgroundLine(entries: VpkEntry[], defaultMap: VpkIndex, material: LineMaterial | null, style: LineStyle): number {
  const vhcgBytes = readEntry(entries, defaultMap, 'maps/dota.vhcg');
  if (!vhcgBytes) throw new Error('highground: maps/dota.vhcg not found');
  const gnvBytes = readEntry(entries, defaultMap, 'maps/dota.gnv');
  if (!gnvBytes) throw new Error('highground: maps/dota.gnv not found');
  const vhcg = parseHeightGrid(vhcgBytes);
  const lines = deriveEdges(vhcg, parseGridNav(gnvBytes));
  if (!lines.length) return 0;
  const mesh = buildRibbonMesh(lines, vhcg, halfWidth(style, RIBBON_HALF_WIDTH));
  injectRibbonLayer(entries, mesh, MODEL_PATH, material, srgbToLinear(tintOf(style, HIGHGROUND_LINE, LINE_SRGB)));
  return lines.length;
}
