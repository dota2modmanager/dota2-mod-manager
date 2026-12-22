/* Compiled map pieces built by hand in the shapes the game's have, for the high-ground line's and
 * the ground marks' tests: a navigation grid, a height grid, a world-node overlay model, a world node
 * and a white material. */
import type { VpkIndex } from '../../src/vpk.ts';
import { encodeKv3, resource, rerl, type V } from './kv3-build.ts';

export const fake = (files: Record<string, Buffer>): VpkIndex => ({ size: 0, has: (p) => p in files, read: (p) => files[p] ?? null, paths: () => Object.keys(files) });
/** A navigation grid `w` x `h` of 64-unit cells from (0,0), every cell `flag` unless `cell` says. */
export function gnv(w: number, h: number, cell: (x: number, y: number) => number = () => 1): Buffer {
  const b = Buffer.alloc(32 + w * h);
  b.writeUInt32LE(0xfadebead, 0); b.writeFloatLE(64, 4);
  b.writeInt32LE(w, 16); b.writeInt32LE(h, 20);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) b[32 + y * w + x] = cell(x, y);
  return b;
}
/** A height grid of `nx` x `ny` coarse cells of 128, each subdivided 5x5, its height z(x, y). */
export function vhcg(nx: number, ny: number, z: (x: number, y: number) => number): Buffer {
  const head = Buffer.alloc(36);
  head.write('vhcg', 0, 'latin1');
  head.writeUInt32LE(36, 8); head.writeUInt32LE(nx, 12); head.writeUInt32LE(ny, 16); head.writeUInt32LE(5, 20);
  head.writeFloatLE(128, 24);
  const coarse = Buffer.alloc(nx * ny * 9);
  for (let i = 0; i < nx * ny; i++) coarse[i * 9 + 8] = 1;
  const fine = Buffer.alloc(nx * ny * 25 * 4);
  for (let cy = 0; cy < ny; cy++) for (let cx = 0; cx < nx; cx++) for (let iy = 0; iy < 5; iy++) for (let ix = 0; ix < 5; ix++) {
    fine.writeFloatLE(z(cx * 128 + ix * 32, cy * 128 + iy * 32), ((cy * nx + cx) * 25 + iy * 5 + ix) * 4);
  }
  return Buffer.concat([head, coarse, fine]);
}
/** An embedded-mesh world-node model as the map's flat overlays are laid out. */
export function template(size = 20, fields = ['POSITION', 'TEXCOORD', 'NORMAL']): Buffer {
  const dc = (m: string): V => ({ obj: [['m_vTintColor', { f64s: [0.5, 0.5, 0.5] }], ['m_flAlpha', { dbl: 0.5 }], ['m_nBaseVertex', { int: 3 }],
    ['m_nVertexCount', { int: 9 }], ['m_nStartIndex', { int: 3 }], ['m_nIndexCount', { int: 9 }], ['m_material', { ref: m }], ['m_rootBvhNodes', { arr: [{ int: 1 }] }]] });
  return resource([
    ['RERL', rerl(['materials/overlay.vmat'])],
    ['DATA', encodeKv3({ obj: [['m_name', { str: 'maps/dota/worldnodes/n0_lr4_mesh_overlay4.vmdl' }]] })],
    ['CTRL', encodeKv3({ obj: [['embedded_meshes', { arr: [{ obj: [
      ['m_vertexBuffers', { arr: [{ obj: [['m_nElementCount', { int: 9 }], ['m_nElementSizeInBytes', { int: size }], ['m_bMeshoptCompressed', { yes: true }],
        ['m_inputLayoutFields', { arr: fields.map((s, i): V => ({ obj: [['m_pSemanticName', { str: s }], ['m_nOffset', { int: [0, 12, 16][i] ?? 0 }]] })) }]] }] }],
      ['m_indexBuffers', { arr: [{ obj: [['m_nElementCount', { int: 9 }], ['m_nElementSizeInBytes', { int: 2 }], ['m_bMeshoptCompressed', { bool: true }], ['m_nBlockIndex', { int: 1 }]] }] }],
    ] }] }]] })],
    ['MDAT', encodeKv3({ obj: [['m_sceneObjects', { arr: [{ obj: [['m_vMinBounds', { f64s: [0, 0, 0] }], ['m_vMaxBounds', { f64s: [1, 1, 1] }],
      ['m_drawCalls', { arr: [dc('materials/overlay.vmat'), dc('materials/other.vmat')] }], ['m_drawBounds', { arr: [{ int: 1 }] }]] }] }]] })],
    ['MVTX', Buffer.alloc(180)], ['MIDX', Buffer.alloc(18)],
  ]);
}

export const so = (flags: V, model: string): V => ({ obj: [['m_renderableModel', { ref: model }], ['m_nObjectTypeFlags', flags],
  ['m_vTransform', { arr: [{ f64s: [2, 0, 0, 5] }, { f64s: [0, 2, 0, 6] }, { f64s: [0, 0, 2, 7] }] }], ['m_flFadeStartDistance', { dbl: 100 }],
  ['m_vLightingOrigin', { f64s: [1, 2, 3] }], ['m_vTintColor', { f64s: [0.2, 0.3, 0.4, 1] }], ['m_skin', { str: 'winter' }]] });
export const worldNode = (objs: V[] = [so({ str: 'OBJECT_TYPE_OVERLAY' }, 'models/overlay.vmdl'), so({ int: 1032 }, 'models/rock.vmdl')]) => resource([
  ['RERL', rerl(['models/rock.vmdl'])],
  ['DATA', encodeKv3({ obj: [['m_sceneObjects', { arr: objs }], ['m_sceneObjectLayerIndices', { arr: objs.map((): V => ({ int: 2 })) }]] })],
]);
/** A white material of pak01, its tint white, in KV3. */
export const whiteMaterial = (shader = 'simple.vfx', ints: [string, number][] = []) => resource([['RERL', rerl([])], ['DATA', encodeKv3({ obj: [
  ['m_materialName', { str: 'materials/dev/primary_white.vmat' }], ['m_shaderName', { str: shader }],
  ['m_intParams', { objs: ints.map(([n, v]): [string, V][] => [['m_name', { str: n }], ['m_nValue', { int: v }]]) }],
  ['m_vectorParams', { arr: [{ obj: [['m_name', { str: 'g_vColorTint' }], ['m_value', { f64s: [1, 1, 1, 1] }]] }] }],
] })]]);

