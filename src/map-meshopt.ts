/* The map's geometry in meshoptimizer's codecs (main's looks/meshopt.rs), so the Optimization
 * window loads a world of ~160 MB in a few tens of MB. The npm meshoptimizer encoder does the
 * packing; this file only lays the views out as EXT_meshopt_compression wants them.
 */

import { MeshoptEncoder } from 'meshoptimizer';
import type { GltfJson } from './map-world-node.ts';

const widthOf = (comp: number) => (comp === 5120 || comp === 5121 ? 1 : comp === 5122 || comp === 5123 ? 2 : 4);

/**
 * The geometry squeezed with EXT_meshopt_compression, which three.js's MeshoptDecoder reads: each
 * vertex attribute's view in meshoptimizer's vertex codec, each index view in its triangle codec. A
 * view the codecs cannot take and the pictures stay as they are. The views keep their size in a
 * fallback buffer with no bytes, as the extension has it.
 */
export async function meshoptCompress(json: GltfJson, bin: Buffer): Promise<[GltfJson, Buffer]> {
  await MeshoptEncoder.ready;
  const accessors: GltfJson[] = json.accessors ?? [];
  const uses = new Map<number, [boolean, number, number]>();
  for (const mesh of json.meshes ?? []) for (const p of mesh?.primitives ?? []) {
    const mark = (a: unknown, indices: boolean) => {
      const acc = typeof a === 'number' ? accessors[a] : undefined;
      if (!acc || typeof acc.bufferView !== 'number') return;
      const parts = ({ VEC2: 2, VEC3: 3, VEC4: 4 } as Record<string, number>)[acc.type] ?? 1;
      uses.set(acc.bufferView, [indices, parts * widthOf(acc.componentType), acc.count ?? 0]);
    };
    for (const a of Object.values(p.attributes ?? {})) mark(a, false);
    mark(p.indices, true);
  }
  const views: GltfJson[] = json.bufferViews ?? [];
  const chunks: Buffer[] = [];
  let size = 0, fallback = 0;
  views.forEach((view, i) => {
    const off = view.byteOffset ?? 0, len = view.byteLength ?? 0;
    if (off + len > bin.length) throw new Error('map: a buffer view past the end');
    const data = new Uint8Array(bin.buffer, bin.byteOffset + off, len);
    const use = uses.get(i);
    let packed: [Uint8Array, number, number, 'TRIANGLES' | 'ATTRIBUTES'] | null = null;
    if (use?.[0] && (use[1] === 2 || use[1] === 4) && use[2] % 3 === 0 && use[2] > 0) packed = [MeshoptEncoder.encodeGltfBuffer(data, use[2], use[1], 'TRIANGLES'), use[1], use[2], 'TRIANGLES'];
    else if (use && !use[0] && use[1] % 4 === 0 && use[1] <= 256 && use[2] > 0) packed = [MeshoptEncoder.encodeGltfBuffer(data, use[2], use[1], 'ATTRIBUTES'), use[1], use[2], 'ATTRIBUTES'];
    const pad = (4 - (size % 4)) % 4;
    if (pad) { chunks.push(Buffer.alloc(pad)); size += pad; }
    if (packed) {
      const [bytes, stride, count, mode] = packed;
      const v: GltfJson = { buffer: 1, byteOffset: fallback, byteLength: len, extensions: { EXT_meshopt_compression: { buffer: 0, byteOffset: size, byteLength: bytes.length, byteStride: stride, count, mode } } };
      if (mode === 'ATTRIBUTES') v.byteStride = stride;
      if (view.target !== undefined) v.target = view.target;
      chunks.push(Buffer.from(bytes.buffer, bytes.byteOffset, bytes.length));
      size += bytes.length;
      fallback += Math.ceil(len / 4) * 4;
      views[i] = v;
    } else {
      view.buffer = 0;
      view.byteOffset = size;
      chunks.push(Buffer.from(data));
      size += len;
    }
  });
  json.bufferViews = views;
  json.buffers = [{ byteLength: size }, { byteLength: fallback, extensions: { EXT_meshopt_compression: { fallback: true } } }];
  json.extensionsUsed = ['EXT_meshopt_compression'];
  json.extensionsRequired = ['EXT_meshopt_compression'];
  return [json, Buffer.concat(chunks, size)];
}
