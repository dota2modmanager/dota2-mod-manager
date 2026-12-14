/* A compiled model (`.vmdl_c`) as the GPU wants it: vertex and index buffers, the draw calls that
 * name them, and the skeleton (main's mm-render model.rs).
 *
 * The vertex bytes go to the shader as they lie in the file, the way the game sends them. One field
 * is the exception: older models pack the normal and tangent differently, see `packFrame`. The
 * bone numbers in the vertices count within the mesh; `Mesh.bones` gives the model's. */
import { MeshoptDecoder } from 'meshoptimizer';
import { readKv3, type Kv3Block, type Kv3Node } from './kv3.ts';
import { resourceBlocks } from './resource.ts';
import { Face } from './render3d-face.ts';
import { floats, get, items, mask, number, text, truth, whole } from './render3d-kv.ts';

/** A bone at rest: its parent, its place and turn (x, y, z, w) within it. */
export interface Bone { name: string; parent: number | null; position: number[]; rotation: number[] }

/** A vertex field: name and number as the shaders know them, a DXGI format, its offset in the vertex. */
export interface Field { semantic: string; index: number; dxgi: number; offset: number }
/** The vertices of a mesh: bytes a vertex, how many, the bytes and the fields in each. */
export interface VertexBuffer { stride: number; count: number; data: Buffer; fields: Field[] }
/** `width` is 2 or 4 bytes an index. */
export interface IndexBuffer { width: number; data: Buffer }

/** A draw call of a mesh. */
export interface MeshDraw {
  material: string;
  /** The vertex buffers by slot, with where in the buffer the first vertex is. */
  vertexBuffers: [number, number][];
  indexBuffer: number;
  firstIndex: number;
  indexCount: number;
  baseVertex: number;
  tint: number[];
  alpha: number;
}

/** A mesh of a model. */
export interface Mesh {
  name: string;
  /** Which levels of detail show it, a bit each; the first is the closest. */
  lodMask: bigint;
  groupMask: bigint;
  vertexBuffers: VertexBuffer[];
  indexBuffers: IndexBuffer[];
  draws: MeshDraw[];
  /** The model's bone for each bone number of the vertices; null where the model says none. */
  bones: (number | null)[];
  /** From the model's space into each of the model's bones, rows of a 3x4 matrix. */
  inverseBind: (number[] | null)[];
  /** How many bones pull at one vertex, 0 for a mesh without any. */
  weights: number;
  face: Face | null;
}

/** A model read. */
export interface Model {
  meshes: Mesh[];
  bones: Bone[];
  /** The materials by look: the first list is the default, the others replace it place by place. */
  materialGroups: string[][];
  /** Which mesh groups show by default, a bit each. */
  meshGroups: bigint;
  /** Meshes kept outside this file (`.vmesh`), which this reader leaves to the caller. */
  outside: string[];
}

/** Resolves when the meshopt codec can decode; readModel needs it. */
export const modelCodecReady: Promise<void> = MeshoptDecoder.ready;

function decodeVertices(count: number, size: number, raw: Buffer): Buffer {
  const out = new Uint8Array(count * size);
  MeshoptDecoder.decodeVertexBuffer(out, count, size, raw);
  return Buffer.from(out.buffer, out.byteOffset, out.byteLength);
}

function decodeIndices(count: number, width: number, raw: Buffer, sequence: boolean): Buffer {
  const out = new Uint8Array(count * width);
  if (sequence) MeshoptDecoder.decodeIndexSequence(out, count, width, raw);
  else MeshoptDecoder.decodeIndexBuffer(out, count, width, raw);
  return Buffer.from(out.buffer, out.byteOffset, out.byteLength);
}

/** The model in a `.vmdl_c`. Await modelCodecReady once first. */
export function readModel(file: Buffer): Model {
  const blocks = resourceBlocks(file);
  const bytes = (index: number) => {
    const b = blocks[index];
    if (!b) throw new Error('model: no such block');
    if (b.at + b.size > file.length) throw new Error('model: a block past the end');
    return file.subarray(b.at, b.at + b.size);
  };
  const named = (name: string) => blocks.findIndex((b) => b.name === name);
  const tree = (index: number) => readKv3(bytes(index));
  const dataAt = named('DATA');
  if (dataAt < 0) throw new Error('model: no DATA');
  const data = tree(dataAt);
  const root = data.root;
  const model: Model = {
    bones: readBones(data),
    materialGroups: items(get(root, 'm_materialGroups')).map((g) => items(get(g, 'm_materials')).map(text)),
    meshGroups: mask(data, get(root, 'm_nDefaultMeshGroupMask')),
    outside: items(get(root, 'm_refMeshes')).map(text),
    meshes: [],
  };
  const ctrlAt = named('CTRL');
  if (ctrlAt < 0) return model;
  const ctrl = tree(ctrlAt);
  const table = items(get(root, 'm_remappingTable')).map((n) => { const b = whole(data, n); return b !== undefined && b < model.bones.length ? b : null; });
  const starts = items(get(root, 'm_remappingTableStarts')).map((n) => whole(data, n)).filter((n): n is number => n !== undefined);
  for (const entry of items(get(ctrl.root, 'embedded_meshes'))) {
    // the same members under their older names in most of the game's models
    const part = (now: string, old: string) => whole(ctrl, get(entry, now) ?? get(entry, old));
    const place = part('m_nMeshIndex', 'mesh_index');
    if (place === undefined) throw new Error('model: a mesh with no number');
    const dataBlock = part('m_nDataBlock', 'data_block');
    if (dataBlock === undefined) throw new Error('model: a mesh with no data');
    const meshData = tree(dataBlock);
    const start = starts[place] ?? 0, end = starts[place + 1] ?? table.length;
    const morph = part('m_nMorphBlock', 'morph_block');
    const skeleton = get(meshData.root, 'm_skeleton');
    const mesh: Mesh = {
      name: text(get(entry, 'm_Name') ?? get(entry, 'name')),
      lodMask: mask(data, items(get(root, 'm_refLODGroupMasks'))[place]),
      groupMask: mask(data, items(get(root, 'm_refMeshGroupMasks'))[place]),
      draws: readDraws(meshData),
      bones: table.slice(start, end),
      inverseBind: inverseBind(meshData, model.bones),
      weights: whole(meshData, get(skeleton, 'm_nBoneWeightCount')) ?? 0,
      face: morph === undefined ? null : Face.read(bytes(morph)),
      vertexBuffers: [],
      indexBuffers: [],
    };
    for (const b of items(get(entry, 'm_vertexBuffers'))) mesh.vertexBuffers.push(vertexBuffer(ctrl, b, bytes));
    for (const b of items(get(entry, 'm_indexBuffers'))) mesh.indexBuffers.push(indexBuffer(ctrl, b, bytes));
    const vbibBlock = part('m_nVBIBBlock', 'vbib_block');
    if (vbibBlock !== undefined) [mesh.vertexBuffers, mesh.indexBuffers] = vbib(bytes(vbibBlock));
    mesh.vertexBuffers = mesh.vertexBuffers.map(forShaders);
    model.meshes.push(mesh);
  }
  return model;
}

/** What stands for a material of the default look in another one. */
export function lookMaterial(model: Model, name: string, look: number): string {
  const place = model.materialGroups[0]?.indexOf(name) ?? -1;
  return (place >= 0 && model.materialGroups[look]?.[place]) || name;
}

/** In the closest level of detail. */
export const near = (mesh: Mesh) => (mesh.lodMask & 1n) !== 0n;

/** Drawn with these mesh groups on. A model with no groups has 0 for them and draws everything. */
export const shown = (mesh: Mesh, groups: bigint) => near(mesh) && (groups === 0n || (mesh.groupMask & groups) !== 0n);

function readBones(data: Kv3Block): Bone[] {
  const skeleton = get(data.root, 'm_modelSkeleton');
  const list = (name: string) => items(get(skeleton, name));
  const parents = list('m_nParent'), places = list('m_bonePosParent'), turns = list('m_boneRotParent');
  return list('m_boneName').map((name, i) => ({
    name: text(name),
    parent: whole(data, parents[i]) ?? null,
    position: floats(data, places[i], 3) ?? [0, 0, 0],
    rotation: floats(data, turns[i], 4) ?? [0, 0, 0, 1],
  }));
}

function inverseBind(mesh: Kv3Block, bones: Bone[]): (number[] | null)[] {
  const out: (number[] | null)[] = bones.map(() => null);
  for (const b of items(get(get(mesh.root, 'm_skeleton'), 'm_bones'))) {
    const i = bones.findIndex((x) => x.name === text(get(b, 'm_boneName')));
    if (i >= 0) out[i] = floats(mesh, get(b, 'm_invBindPose'), 12) ?? null;
  }
  return out;
}

function readDraws(mesh: Kv3Block): MeshDraw[] {
  return items(get(mesh.root, 'm_sceneObjects')).flatMap((o) => items(get(o, 'm_drawCalls'))).map((d) => {
    const count = (name: string) => whole(mesh, get(d, name)) ?? 0;
    const buffer = (b: Kv3Node): [number, number] => [whole(mesh, get(b, 'm_hBuffer')) ?? 0, whole(mesh, get(b, 'm_nBindOffsetBytes')) ?? 0];
    const ib = get(d, 'm_indexBuffer');
    return {
      material: text(get(d, 'm_material')),
      vertexBuffers: items(get(d, 'm_vertexBuffers')).map(buffer),
      indexBuffer: ib ? buffer(ib)[0] : 0,
      firstIndex: count('m_nStartIndex'),
      indexCount: count('m_nIndexCount'),
      baseVertex: Math.trunc(number(mesh, get(d, 'm_nBaseVertex')) ?? 0),
      tint: floats(mesh, get(d, 'm_vTintColor'), 3) ?? [1, 1, 1],
      alpha: Math.fround(number(mesh, get(d, 'm_flAlpha')) ?? 1),
    };
  });
}

/** A buffer's element count, element size and stored bytes. */
function stored(ctrl: Kv3Block, b: Kv3Node, bytes: (i: number) => Buffer): [number, number, Buffer] {
  for (const packed of ['m_bCompressedZSTD', 'm_bCompressedZ3']) {
    if (truth(get(b, packed))) throw new Error(`model: a buffer packed with ${packed}, which nothing here unpacks`);
  }
  const part = (name: string) => {
    const v = whole(ctrl, get(b, name));
    if (v === undefined) throw new Error(`model: a buffer with no ${name}`);
    return v;
  };
  return [part('m_nElementCount'), part('m_nElementSizeInBytes'), bytes(part('m_nBlockIndex'))];
}

function vertexBuffer(ctrl: Kv3Block, b: Kv3Node, bytes: (i: number) => Buffer): VertexBuffer {
  const [count, size, raw] = stored(ctrl, b, bytes);
  const data = truth(get(b, 'm_bMeshoptCompressed')) ? decodeVertices(count, size, raw) : Buffer.from(raw);
  if (data.length < count * size) throw new Error('model: a vertex buffer shorter than it says');
  const fields = items(get(b, 'm_inputLayoutFields')).map((f) => {
    const n = (name: string) => whole(ctrl, get(f, name)) ?? 0;
    return { semantic: text(get(f, 'm_pSemanticName')), index: n('m_nSemanticIndex'), dxgi: n('m_Format'), offset: n('m_nOffset') };
  });
  return { stride: size, count, data, fields };
}

function indexBuffer(ctrl: Kv3Block, b: Kv3Node, bytes: (i: number) => Buffer): IndexBuffer {
  const [count, width, raw] = stored(ctrl, b, bytes);
  if (width !== 2 && width !== 4) throw new Error(`model: indices of ${width} bytes`);
  const data = truth(get(b, 'm_bMeshoptCompressed')) ? decodeIndices(count, width, raw, truth(get(b, 'm_bMeshoptIndexSequence'))) : Buffer.from(raw);
  if (data.length < count * width) throw new Error('model: an index buffer shorter than it says');
  return { width, data };
}

const TAU = Math.PI * 2;
const f = Math.fround;

/** A normal and a tangent of four bytes, in the 32 bits the shaders take. Older models keep the
 *  bytes, and the game repacks them as it loads: a sign and 11 bits of angle for the tangent,
 *  then two times 10 bits of the normal folded into a square. */
export function packFrame(b: [number, number, number, number]): number {
  // a direction from two bytes, and whether the second byte's spare sign is set
  const direction = (x0: number, y0: number): [number[], boolean] => {
    const half = (v: number): [number, boolean, boolean] => {
      const low = v < 128;
      const rest = Math.abs(v - 128) - (low ? 1 : 0);
      const minus = rest < 64;
      return [f((Math.abs(rest - 64) - (minus ? 1 : 0)) / 63), minus, low];
    };
    const [x, xMinus, zMinus] = half(x0), [y, yMinus, spare] = half(y0);
    const z = f(f(1 - x) - y);
    const length = f(Math.sqrt(f(f(f(x * x) + f(y * y)) + f(z * z))));
    const signed = (v: number, minus: boolean) => f(minus ? -v / length : v / length);
    return [[signed(x, xMinus), signed(y, yMinus), signed(z, zMinus)], spare];
  };
  const dot = (p: number[], q: number[]) => f(f(f(p[0] * q[0]) + f(p[1] * q[1])) + f(p[2] * q[2]));
  const [n] = direction(b[0], b[1]);
  const [tangent, left] = direction(b[2], b[3]);

  const sum = f(f(Math.abs(n[0]) + Math.abs(n[1])) + Math.abs(n[2]));
  let x = f(n[0] / sum), y = f(n[1] / sum);
  if (n[2] < 0) {
    const sx = Math.sign(x) || (Object.is(x, -0) ? -1 : 1), sy = Math.sign(y) || (Object.is(y, -0) ? -1 : 1);
    [x, y] = [f((1 - Math.abs(y)) * sx), f((1 - Math.abs(x)) * sy)];
  }
  const step = (v: number) => Math.max(0, Math.trunc(f(f(f(f(v + 1) / 2) * 1023) + 0.5)));
  const qx = step(x), qy = step(y);

  // the angle counts from an axis the shader makes out of the normal it unpacks
  const back = (v: number) => f(f(f(v / 1023) * 2) - 1);
  let nx = back(qx), ny = back(qy);
  const nz = f(f(1 - Math.abs(nx)) - Math.abs(ny));
  const fold = Math.min(Math.max(-nz, 0), 1);
  const unfold = (v: number) => f(v >= 0 ? v - fold : v + fold);
  nx = unfold(nx); ny = unfold(ny);
  const length = f(Math.sqrt(f(f(f(nx * nx) + f(ny * ny)) + f(nz * nz))));
  const m = [f(nx / length), f(ny / length), f(nz / length)];
  const side = m[2] >= 0 ? 1 : -1;
  const r = f(1 / f(side + m[2]));
  const axis = [f(1 - f(f(f(side * m[0]) * m[0]) * r)), f(f(f(-side * m[0]) * m[1]) * r), f(-side * m[0])];
  const across = [f(f(m[1] * axis[2]) - f(m[2] * axis[1])), f(f(m[2] * axis[0]) - f(m[0] * axis[2])), f(f(m[0] * axis[1]) - f(m[1] * axis[0]))];
  let angle = f(Math.acos(Math.min(Math.max(dot(tangent, axis), -1), 1)));
  if (dot(tangent, across) < 0) angle = f(TAU - angle);
  const turn = Math.min(2047, Math.trunc(f(f(f(angle / f(TAU)) * 2047) + 0.5)));
  return ((left ? 0 : 1) | (turn << 1) | (qx << 12) | (qy << 22)) >>> 0;
}

/** The buffer the way the shaders take it, whatever the age of the model. */
function forShaders(vb: VertexBuffer): VertexBuffer {
  const field = vb.fields.find((x) => x.semantic.toUpperCase() === 'NORMAL' && x.dxgi === 28);
  if (!field) return vb;
  field.dxgi = 42;
  for (let v = 0; v + vb.stride <= vb.data.length; v += vb.stride) {
    const at = v + field.offset;
    if (at + 4 > v + vb.stride) continue;
    vb.data.writeUInt32LE(packFrame([vb.data[at], vb.data[at + 1], vb.data[at + 2], vb.data[at + 3]]), at);
  }
  return vb;
}

/** The older block with all of a mesh's buffers: a table of vertex buffers, then one of index
 *  buffers, 24 bytes an entry, every offset counted from the place that holds it. */
function vbib(b: Buffer): [VertexBuffer[], IndexBuffer[]] {
  const u32 = (at: number) => {
    if (at + 4 > b.length) throw new Error('model: a read past the buffers');
    return b.readUInt32LE(at);
  };
  const entry = (at: number): [number, number, Buffer] => {
    const count = u32(at), sizeBits = u32(at + 4);
    // the lowest flag above the size changes nothing here; the next one is a zstd frame
    if (sizeBits >>> 27) throw new Error(`model: buffer flags 0x${(sizeBits >>> 26).toString(16)}, which nothing here reads`);
    const size = sizeBits & 0x3ffffff;
    const from = at + 16 + u32(at + 16);
    const length = u32(at + 20);
    if (from + length > b.length) throw new Error('model: a buffer past the end');
    return [count, size, b.subarray(from, from + length)];
  };
  const vertices: VertexBuffer[] = [];
  for (let i = 0; i < u32(4); i++) {
    const at = u32(0) + i * 24;
    const [count, size, raw] = entry(at);
    const data = raw.length === count * size ? Buffer.from(raw) : decodeVertices(count, size, raw);
    const fields: Field[] = [];
    for (let k = 0; k < u32(at + 12); k++) {
      const fa = at + 8 + u32(at + 8) + k * 56;
      if (fa + 32 > b.length) throw new Error('model: a read past the buffers');
      const name = b.subarray(fa, fa + 32);
      const zero = name.indexOf(0);
      fields.push({ semantic: name.toString('latin1', 0, zero < 0 ? 32 : zero), index: u32(fa + 32), dxgi: u32(fa + 36), offset: u32(fa + 40) });
    }
    vertices.push({ stride: size, count, data, fields });
  }
  const indices: IndexBuffer[] = [];
  for (let i = 0; i < u32(12); i++) {
    const [count, width, raw] = entry(8 + u32(8) + i * 24);
    if (width !== 2 && width !== 4) throw new Error(`model: indices of ${width} bytes`);
    const data = raw.length === count * width ? Buffer.from(raw) : decodeIndices(count, width, raw, false);
    indices.push({ width, data });
  }
  return [vertices, indices];
}
