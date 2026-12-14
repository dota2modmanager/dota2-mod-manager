/* A compiled texture (`.vtex_c`) as the GPU stores it: the blocks untouched, the largest mip first
 * (main's mm-render texture.rs). Formats keep Vulkan's names; the window maps them to WebGL's. */
import { lz4Decode } from './lz4.ts';
import { dataBlock } from './resource.ts';

const CUBE = 0x10;
const VOLUME = 0x20;
/** The extra data that gives each mip's packed size. */
const PACKED_SIZES = 4;

/** A picture's shape: flat, six faces one after another in each mip, or slices halved with each mip. */
export type Shape = { kind: 'flat' } | { kind: 'cube' } | { kind: 'volume'; slices: number };

/** Faces of a shape. */
export const layers = (s: Shape) => (s.kind === 'cube' ? 6 : 1);
/** Slices of a shape at a mip. */
export const depthAt = (s: Shape, level: number) => (s.kind === 'volume' ? Math.max(1, s.slices >> level) : 1);

/** A picture as the GPU stores it, the largest mip first. */
export interface Image { format: string; shape: Shape; width: number; height: number; mips: Buffer[] }

/** The format read as plain numbers and as sRGB colour, the side of its block and the block's bytes. */
const LAYOUTS: Record<number, [[string, string], number, number]> = {
  1: [['BC1_RGBA_UNORM_BLOCK', 'BC1_RGBA_SRGB_BLOCK'], 4, 8],
  2: [['BC3_UNORM_BLOCK', 'BC3_SRGB_BLOCK'], 4, 16],
  3: [['R8_UNORM', 'R8_UNORM'], 1, 1],
  4: [['R8G8B8A8_UNORM', 'R8G8B8A8_SRGB'], 1, 4],
  10: [['R16G16B16A16_SFLOAT', 'R16G16B16A16_SFLOAT'], 1, 8],
  19: [['BC6H_UFLOAT_BLOCK', 'BC6H_UFLOAT_BLOCK'], 4, 16],
  20: [['BC7_UNORM_BLOCK', 'BC7_SRGB_BLOCK'], 4, 16],
  21: [['BC5_UNORM_BLOCK', 'BC5_UNORM_BLOCK'], 4, 16],
  27: [['BC4_UNORM_BLOCK', 'BC4_UNORM_BLOCK'], 4, 8],
  28: [['B8G8R8A8_UNORM', 'B8G8R8A8_SRGB'], 1, 4],
};

/** The picture, its format the plain or the sRGB one. */
export function readTexture(file: Buffer, srgb: boolean): Image {
  const head = dataBlock(file).data;
  const flags = head.readUInt16LE(2), width = head.readUInt16LE(20), height = head.readUInt16LE(22);
  const depth = head.readUInt16LE(24), format = head[26], mips = Math.max(1, head[27]);
  let shape: Shape;
  if ((flags & (CUBE | VOLUME)) === CUBE) shape = { kind: 'cube' };
  else if ((flags & (CUBE | VOLUME)) === VOLUME) shape = { kind: 'volume', slices: Math.max(1, depth) };
  else if ((flags & (CUBE | VOLUME)) === 0 && depth <= 1) shape = { kind: 'flat' };
  else throw new Error('an array of pictures, which is not read here yet');
  const layout = LAYOUTS[format];
  if (!layout) throw new Error(`format ${format} is not known here yet`);
  const [formats, side, block] = layout;
  if (!width || !height || mips > 16) throw new Error('a picture with no size');
  const blocks = (n: number, m: number) => Math.ceil(Math.max(1, n >> m) / side);
  const full = Array.from({ length: mips }, (_, m) => blocks(width, m) * blocks(height, m) * block * layers(shape) * depthAt(shape, m));

  const packed = [...full];
  const list = 32 + head.readUInt32LE(32);
  for (let i = 0; i < Math.min(16, head.readUInt32LE(36)); i++) {
    const entry = list + i * 12;
    if (head.readUInt32LE(entry) !== PACKED_SIZES) continue;
    // each offset counts from where it is written
    const at = entry + 4 + head.readUInt32LE(entry + 4);
    if (head.readUInt32LE(at) !== 1 || head.readUInt32LE(at + 8) !== mips) continue;
    const sizes = at + 4 + head.readUInt32LE(at + 4);
    for (let m = 0; m < mips; m++) packed[m] = head.readUInt32LE(sizes + m * 4);
  }

  // the pixels lie after the resource, the smallest mip first
  let at = file.readUInt32LE(0);
  const out: Buffer[] = [];
  for (let m = mips - 1; m >= 0; m--) {
    if (at + packed[m] > file.length) throw new Error('the picture is cut short');
    const b = file.subarray(at, at + packed[m]);
    at += packed[m];
    if (packed[m] >= full[m]) { out.push(Buffer.from(b.subarray(0, full[m]))); continue; }
    const whole = lz4Decode(b, full[m]);
    if (whole.length !== full[m]) throw new Error('a mip of another size than its header says');
    out.push(whole);
  }
  out.reverse();
  return { format: formats[srgb ? 1 : 0], shape, width, height, mips: out };
}
