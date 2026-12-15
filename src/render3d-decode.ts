/* The game's block-compressed pictures made plain on the CPU, for a GPU whose WebGL lacks the
 * extension a format needs (S3TC, RGTC or BPTC: a Mac, ANGLE on Direct3D 9, SwiftShader, some
 * laptops). Main's Vulkan reads every one of them; here the window says which it cannot
 * (src/page/render3d-gl.js) and the host decodes those before the scene goes over
 * (src/render3d-host.ts). The blocks follow Direct3D 11's description of BC1 to BC7, checked
 * against a GPU's own decoder by test/render3d-decode.test.ts on blocks of every mode.
 *
 * A decoded picture is four to eight times its compressed size, so its mips over PLAIN_SIDE are
 * left out: the preview is rarely a thousand pixels tall, and a picture that big is not
 * drawn larger than that on it. */
import { bc6hBlock, bc7Block } from './render3d-bptc.ts';
import { depthAt, layers, type Image } from './render3d-texture.ts';

/** The largest side a decoded picture keeps: its larger mips are left out while a smaller one is there. */
export const PLAIN_SIDE = 1024;

/** What each block format becomes, in the formats the window uploads without an extension. */
export const DECODED: Readonly<Record<string, string>> = {
  BC1_RGBA_UNORM_BLOCK: 'R8G8B8A8_UNORM', BC1_RGBA_SRGB_BLOCK: 'R8G8B8A8_SRGB',
  BC3_UNORM_BLOCK: 'R8G8B8A8_UNORM', BC3_SRGB_BLOCK: 'R8G8B8A8_SRGB',
  BC4_UNORM_BLOCK: 'R8_UNORM', BC5_UNORM_BLOCK: 'R8G8_UNORM',
  BC6H_UFLOAT_BLOCK: 'R16G16B16A16_SFLOAT',
  BC7_UNORM_BLOCK: 'R8G8B8A8_UNORM', BC7_SRGB_BLOCK: 'R8G8B8A8_SRGB',
};

/** Bytes of one block, and of one pixel once decoded. */
const BLOCK: Record<string, [number, number]> = {
  BC1: [8, 4], BC3: [16, 4], BC4: [8, 1], BC5: [16, 2], BC6H: [16, 8], BC7: [16, 4],
};

type Decoder = (src: Buffer, at: number, out: Uint8Array, row: number, base: number) => void;

/** A picture in a block format as plain pixels; any other picture as it is. */
export function decodeImage(image: Image): Image {
  const format = DECODED[image.format];
  if (!format) return image;
  const family = image.format.slice(0, image.format.indexOf('_'));
  const [blockBytes, pixelBytes] = BLOCK[family];
  const decode = DECODERS[family];
  let first = 0;
  while (first < image.mips.length - 1 && Math.max(image.width, image.height) >> first > PLAIN_SIDE) first++;
  const mips: Buffer[] = [];
  for (let level = first; level < image.mips.length; level++) {
    const w = Math.max(1, image.width >> level), h = Math.max(1, image.height >> level);
    const bw = Math.ceil(w / 4), bh = Math.ceil(h / 4);
    const parts = layers(image.shape) * depthAt(image.shape, level);
    const src = image.mips[level];
    if (src.length < parts * bw * bh * blockBytes) throw new Error('a mip shorter than its blocks');
    // a whole number of blocks each way, cut to the mip's size after
    const row = bw * 4 * pixelBytes;
    const block = new Uint8Array(row * bh * 4);
    const out = Buffer.alloc(parts * w * h * pixelBytes);
    for (let p = 0; p < parts; p++) {
      for (let by = 0; by < bh; by++) {
        for (let bx = 0; bx < bw; bx++) decode(src, ((p * bh + by) * bw + bx) * blockBytes, block, row, by * 4 * row + bx * 4 * pixelBytes);
      }
      for (let y = 0; y < h; y++) out.set(block.subarray(y * row, y * row + w * pixelBytes), (p * h + y) * w * pixelBytes);
    }
    mips.push(out);
  }
  return { format, shape: image.shape, width: Math.max(1, image.width >> first), height: Math.max(1, image.height >> first), mips };
}

// ---- BC1 to BC5 ----

/** A 5:6:5 colour as eight bits a channel. */
function rgb565(c: number, out: number[], at: number): void {
  const r = (c >> 11) & 31, g = (c >> 5) & 63, b = c & 31;
  out[at] = (r << 3) | (r >> 2);
  out[at + 1] = (g << 2) | (g >> 4);
  out[at + 2] = (b << 3) | (b >> 2);
  out[at + 3] = 255;
}

const palette = new Array<number>(16);

/** BC1's colours; `opaque` is BC2 and BC3's, which never have the transparent fourth. */
function colorBlock(src: Buffer, at: number, out: Uint8Array, row: number, base: number, opaque: boolean): void {
  const c0 = src.readUInt16LE(at), c1 = src.readUInt16LE(at + 2);
  rgb565(c0, palette, 0);
  rgb565(c1, palette, 4);
  for (let c = 0; c < 3; c++) {
    const a = palette[c], b = palette[4 + c];
    if (opaque || c0 > c1) {
      palette[8 + c] = Math.trunc((2 * a + b + 1) / 3);
      palette[12 + c] = Math.trunc((a + 2 * b + 1) / 3);
    } else {
      palette[8 + c] = (a + b + 1) >> 1;
      palette[12 + c] = 0;
    }
  }
  palette[11] = 255;
  palette[15] = opaque || c0 > c1 ? 255 : 0;
  const bits = src.readUInt32LE(at + 4);
  for (let i = 0; i < 16; i++) {
    const k = ((bits >>> (2 * i)) & 3) * 4;
    const o = base + (i >> 2) * row + (i & 3) * 4;
    out[o] = palette[k]; out[o + 1] = palette[k + 1]; out[o + 2] = palette[k + 2];
    if (!opaque) out[o + 3] = palette[k + 3];
  }
}

const ramp = new Array<number>(8);

/** BC4's one channel (BC3's alpha, each of BC5's two), into every `stride`-th byte from `channel`. */
function channelBlock(src: Buffer, at: number, out: Uint8Array, row: number, base: number, stride: number): void {
  const a = src[at], b = src[at + 1];
  ramp[0] = a; ramp[1] = b;
  if (a > b) for (let k = 1; k < 7; k++) ramp[k + 1] = Math.trunc(((7 - k) * a + k * b + 3) / 7);
  else {
    for (let k = 1; k < 5; k++) ramp[k + 1] = Math.trunc(((5 - k) * a + k * b + 2) / 5);
    ramp[6] = 0; ramp[7] = 255;
  }
  // two runs of eight three-bit indices
  for (let half = 0; half < 2; half++) {
    const bits = src[at + 2 + half * 3] | (src[at + 3 + half * 3] << 8) | (src[at + 4 + half * 3] << 16);
    for (let j = 0; j < 8; j++) {
      const i = half * 8 + j;
      out[base + (i >> 2) * row + (i & 3) * stride] = ramp[(bits >> (3 * j)) & 7];
    }
  }
}

const DECODERS: Record<string, Decoder> = {
  BC1: (src, at, out, row, base) => colorBlock(src, at, out, row, base, false),
  BC3: (src, at, out, row, base) => { channelBlock(src, at, out, row, base + 3, 4); colorBlock(src, at + 8, out, row, base, true); },
  BC4: (src, at, out, row, base) => channelBlock(src, at, out, row, base, 1),
  BC5: (src, at, out, row, base) => { channelBlock(src, at, out, row, base, 2); channelBlock(src, at + 8, out, row, base + 1, 2); },
  BC6H: bc6hBlock,
  BC7: bc7Block,
};
