/* The block formats made plain on the CPU (src/render3d-decode.ts, src/render3d-bptc.ts), for a
 * window whose WebGL lacks their extension.
 *
 * The hashes are of 3 584 seeded random blocks a format, each mode of BC6H and BC7 in turn. Their
 * output was compared with two GPUs' own decoders, on 2026-12-15: BC6H and BC7 the same to the bit on
 * an RTX 3060 (ANGLE over OpenGL) and on SwiftShader; BC1 to BC5 within one step of 255 of
 * SwiftShader, which keeps Direct3D's arithmetic (the RTX rounds BC4's in-between values its own way,
 * up to seven steps off it). A change that moves a hash is a change in what the player sees. */
import test from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';

import { decodeImage, PLAIN_SIDE } from '../src/render3d-decode.ts';
import type { Image } from '../src/render3d-texture.ts';

const BC6H_MODES = [0x00, 0x01, 0x02, 0x06, 0x0a, 0x0e, 0x12, 0x16, 0x1a, 0x1e, 0x03, 0x07, 0x0b, 0x0f];

/** Random blocks with every mode of BC6H and BC7 in turn: xorshift from a seed. */
function blocks(format: string, count: number, seed: number): Buffer {
  let s = (seed + format.length * 7919) >>> 0;
  const next = () => { s ^= s << 13; s >>>= 0; s ^= s >>> 17; s ^= s << 5; s >>>= 0; return s; };
  const size = /^BC(1|4)/.test(format) ? 8 : 16;
  const out = Buffer.alloc(count * size);
  for (let i = 0; i < out.length; i++) out[i] = next() & 255;
  for (let b = 0; b < count; b++) {
    const at = b * size;
    if (format.startsWith('BC7')) { const mode = b % 8; out[at] = (out[at] & ~((2 << mode) - 1)) | (1 << mode); }
    if (format.startsWith('BC6H')) { const m = BC6H_MODES[b % 14]; const bits = m < 2 ? 2 : 5; out[at] = (out[at] & ~((1 << bits) - 1)) | m; }
  }
  return out;
}

const flat = (format: string, width: number, height: number, mips: Buffer[]): Image => ({ format, shape: { kind: 'flat' }, width, height, mips });
const hash = (b: Buffer) => crypto.createHash('sha256').update(b).digest('hex').slice(0, 24);

test('every mode of every format decodes as the GPUs do', () => {
  const expected: Record<string, [string, string]> = {
    BC1_RGBA_UNORM_BLOCK: ['R8G8B8A8_UNORM', '471e49cb5a85653cc04940a1'],
    BC3_UNORM_BLOCK: ['R8G8B8A8_UNORM', '32d12b9a8b2a8bdbadc303a1'],
    BC4_UNORM_BLOCK: ['R8_UNORM', 'c3faded1af525e7830f7037c'],
    BC5_UNORM_BLOCK: ['R8G8_UNORM', '9dee3c55c66a7cbbcaa778b6'],
    BC6H_UFLOAT_BLOCK: ['R16G16B16A16_SFLOAT', '0b9eed89aa7403a7affe92e0'],
    BC7_UNORM_BLOCK: ['R8G8B8A8_UNORM', 'cb77b8d92d72f61c73f33d2a'],
  };
  for (const [format, [plain, sum]] of Object.entries(expected)) {
    const d = decodeImage(flat(format, 256, 224, [blocks(format, 3584, 7)]));
    assert.equal(d.format, plain, format);
    assert.equal(hash(d.mips[0]), sum, format);
  }
});

test('BC1 has three colours and a clear one when its first is the smaller', () => {
  // red and blue, every pixel the third colour: two thirds red
  const four = Buffer.from([0x00, 0xf8, 0x1f, 0x00, 0xaa, 0xaa, 0xaa, 0xaa]);
  assert.deepEqual([...decodeImage(flat('BC1_RGBA_UNORM_BLOCK', 4, 4, [four])).mips[0].subarray(0, 4)], [170, 0, 85, 255]);
  // the same two the other way round, every pixel the fourth: transparent black
  const three = Buffer.from([0x1f, 0x00, 0x00, 0xf8, 0xff, 0xff, 0xff, 0xff]);
  assert.deepEqual([...decodeImage(flat('BC1_RGBA_SRGB_BLOCK', 4, 4, [three])).mips[0].subarray(0, 4)], [0, 0, 0, 0]);
});

test('BC4 with its first value the smaller has six steps, then black and white', () => {
  // indices 2, 6, 7 for the first three pixels
  const block = Buffer.from([0, 255, 0b11110010, 0b00000001, 0, 0, 0, 0]);
  const d = decodeImage(flat('BC4_UNORM_BLOCK', 4, 4, [block]));
  assert.equal(d.format, 'R8_UNORM');
  assert.deepEqual([...d.mips[0].subarray(0, 3)], [51, 0, 255]);
});

test('a mip smaller than a block keeps only its own pixels', () => {
  const d = decodeImage(flat('BC3_SRGB_BLOCK', 2, 1, [Buffer.alloc(16)]));
  assert.equal(d.format, 'R8G8B8A8_SRGB');
  assert.equal(d.mips[0].length, 2 * 1 * 4);
});

test('the mips over the plain size are left out, and a cube keeps its six faces', () => {
  const side = PLAIN_SIDE * 2;
  const mips = [side, side / 2, side / 4].map((s) => Buffer.alloc((s / 4) ** 2 * 8 * 6));
  const d = decodeImage({ format: 'BC1_RGBA_UNORM_BLOCK', shape: { kind: 'cube' }, width: side, height: side, mips });
  assert.equal(d.width, PLAIN_SIDE);
  assert.equal(d.mips.length, 2);
  assert.equal(d.mips[0].length, PLAIN_SIDE * PLAIN_SIDE * 4 * 6);
  // a picture with one mip keeps it, however large
  const one = decodeImage(flat('BC4_UNORM_BLOCK', side, 4, [Buffer.alloc((side / 4) * 8)]));
  assert.equal(one.width, side);
});

test('a plain picture is left as it is', () => {
  const image = flat('R8G8B8A8_UNORM', 1, 1, [Buffer.from([1, 2, 3, 4])]);
  assert.equal(decodeImage(image), image);
});
