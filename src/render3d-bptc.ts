/* BC6H and BC7 blocks (the BPTC formats) made plain on the CPU: Direct3D 11's description of
 * them, for src/render3d-decode.ts. Each block function writes its 4x4 pixels at `base` of `out`,
 * `row` bytes a row: four bytes a pixel for BC7, four half floats for BC6H. */

/** Which of two subsets each pixel is in, a bit a pixel, for the 64 partitions (BC6H uses the first 32). */
const PARTITIONS2 = [
  0xcccc, 0x8888, 0xeeee, 0xecc8, 0xc880, 0xfeec, 0xfec8, 0xec80, 0xc800, 0xffec, 0xfe80, 0xe800, 0xffe8, 0xff00, 0xfff0, 0xf000,
  0xf710, 0x008e, 0x7100, 0x08ce, 0x008c, 0x7310, 0x3100, 0x8cce, 0x088c, 0x3110, 0x6666, 0x366c, 0x17e8, 0x0ff0, 0x718e, 0x399c,
  0xaaaa, 0xf0f0, 0x5a5a, 0x33cc, 0x3c3c, 0x55aa, 0x9696, 0xa55a, 0x73ce, 0x13c8, 0x324c, 0x3bdc, 0x6996, 0xc33c, 0x9966, 0x0660,
  0x0272, 0x04e4, 0x4e40, 0x2720, 0xc936, 0x936c, 0x39c6, 0x639c, 0x9336, 0x9cc6, 0x817e, 0xe718, 0xccf0, 0x0fcc, 0x7744, 0xee22,
];

/** Which of three subsets each pixel is in, a digit a pixel, for the 64 partitions. */
const PARTITIONS3 = [
  '0011001102212222', '0001001122112221', '0000200122112211', '0222002200110111', '0000000011221122', '0011001100220022', '0022002211111111', '0011001122112211',
  '0000000011112222', '0000111111112222', '0000111122222222', '0012001200120012', '0112011201120112', '0122012201220122', '0011011211221222', '0011200122002220',
  '0001001101121122', '0111001120012200', '0000112211221122', '0022002200221111', '0111011102220222', '0001000122212221', '0000001101220122', '0000110022102210',
  '0122012200110000', '0012001211222222', '0110122112210110', '0000011012211221', '0022110211020022', '0110011020022222', '0011012201220011', '0000200022112221',
  '0000000211221222', '0222002200120011', '0011001200220222', '0120012001200120', '0000111122220000', '0120120120120120', '0120201212010120', '0011220011220011',
  '0011112222000011', '0101010122222222', '0000000021212121', '0022112200221122', '0022001100220011', '0220122102201221', '0101222222220101', '0000212121212121',
  '0101010101012222', '0222011102220111', '0002111200021112', '0000211221122112', '0222011101110222', '0002111211120002', '0110011001102222', '0000000021122112',
  '0110011022222222', '0022001100110022', '0022112211220022', '0000000000002112', '0002000100020001', '0222122202221222', '0101222222222222', '0111201122012220',
].map((s) => [...s].map(Number));

/** The pixel of the second subset whose index has a bit fewer, by partition. */
const ANCHOR2 = [
  15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 2, 8, 2, 2, 8, 8, 15, 2, 8, 2, 2, 8, 8, 2, 2,
  15, 15, 6, 8, 2, 8, 15, 15, 2, 8, 2, 2, 2, 15, 15, 6, 6, 2, 6, 8, 15, 15, 2, 2, 15, 15, 15, 15, 15, 2, 2, 15,
];
/** The same for the second and the third of three subsets. */
const ANCHOR3A = [
  3, 3, 15, 15, 8, 3, 15, 15, 8, 8, 6, 6, 6, 5, 3, 3, 3, 3, 8, 15, 3, 3, 6, 10, 5, 8, 8, 6, 8, 5, 15, 15,
  8, 15, 3, 5, 6, 10, 8, 15, 15, 3, 15, 5, 15, 15, 15, 15, 3, 15, 5, 5, 5, 8, 5, 10, 5, 10, 8, 13, 15, 12, 3, 3,
];
const ANCHOR3B = [
  15, 8, 8, 3, 15, 15, 3, 8, 15, 15, 15, 15, 15, 15, 15, 8, 15, 8, 15, 3, 15, 8, 15, 8, 3, 15, 6, 10, 15, 15, 10, 8,
  15, 3, 15, 10, 10, 8, 9, 10, 6, 15, 8, 15, 3, 6, 6, 8, 15, 3, 15, 15, 15, 15, 15, 15, 15, 15, 15, 15, 3, 15, 15, 8,
];

/** How far between two endpoints each index lies, in 64ths. */
const WEIGHTS: Record<number, number[]> = {
  2: [0, 21, 43, 64],
  3: [0, 9, 18, 27, 37, 46, 55, 64],
  4: [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64],
};
const lerp = (a: number, b: number, w: number) => ((64 - w) * a + w * b + 32) >> 6;

/** The 128 bits of a block, read from the lowest. */
class Bits {
  private at = 0;
  private readonly src: Buffer;
  private readonly base: number;
  constructor(src: Buffer, base: number) { this.src = src; this.base = base; }
  read(n: number): number {
    let v = 0;
    for (let i = 0; i < n; i++, this.at++) v |= ((this.src[this.base + (this.at >> 3)] >> (this.at & 7)) & 1) << i;
    return v;
  }
  get position(): number { return this.at; }
  seek(at: number): void { this.at = at; }
}

/** The subset of each pixel and whether its index is a bit short, for a block of `subsets` in `partition`. */
const layouts = new Map<number, { subset: number[]; anchor: boolean[] }>();
function layout(subsets: number, partition: number): { subset: number[]; anchor: boolean[] } {
  const key = subsets * 64 + partition;
  let known = layouts.get(key);
  if (known) return known;
  const subset = Array.from({ length: 16 }, (_, i) => (subsets === 1 ? 0 : subsets === 2 ? (PARTITIONS2[partition] >> i) & 1 : PARTITIONS3[partition][i]));
  const anchors = subsets === 1 ? [0] : subsets === 2 ? [0, ANCHOR2[partition]] : [0, ANCHOR3A[partition], ANCHOR3B[partition]];
  known = { subset, anchor: Array.from({ length: 16 }, (_, i) => anchors.includes(i)) };
  layouts.set(key, known);
  return known;
}

/** BC7's modes: subsets, partition bits, rotation bits, index selection bit, colour bits, alpha bits,
 *  a p-bit per endpoint, a p-bit per subset, index bits, second index bits. */
const BC7_MODES = [
  [3, 4, 0, 0, 4, 0, 1, 0, 3, 0],
  [2, 6, 0, 0, 6, 0, 0, 1, 3, 0],
  [3, 6, 0, 0, 5, 0, 0, 0, 2, 0],
  [2, 6, 0, 0, 7, 0, 1, 0, 2, 0],
  [1, 0, 2, 1, 5, 6, 0, 0, 2, 3],
  [1, 0, 2, 0, 7, 8, 0, 0, 2, 2],
  [1, 0, 0, 0, 7, 7, 1, 0, 4, 0],
  [2, 6, 0, 0, 5, 5, 1, 0, 2, 0],
];

const widen = (v: number, bits: number) => { const x = v << (8 - bits); return x | (x >> bits); };

const first = new Array<number>(16), second = new Array<number>(16), px = [0, 0, 0, 0];

/** One BC7 block as sixteen RGBA8 pixels. */
export function bc7Block(src: Buffer, at: number, out: Uint8Array, row: number, base: number): void {
  const bits = new Bits(src, at);
  let mode = 0;
  while (mode < 8 && !bits.read(1)) mode++;
  if (mode === 8) {
    // no mode: Direct3D says transparent black
    for (let i = 0; i < 16; i++) out.fill(0, base + (i >> 2) * row + (i & 3) * 4, base + (i >> 2) * row + (i & 3) * 4 + 4);
    return;
  }
  const [subsets, partitionBits, rotationBits, selectionBits, colorBits, alphaBits, endpointP, sharedP, indexBits, index2Bits] = BC7_MODES[mode];
  const partition = bits.read(partitionBits), rotation = bits.read(rotationBits), selection = bits.read(selectionBits);
  // endpoints[subset * 2 + end][channel]
  const ends = Array.from({ length: subsets * 2 }, () => [0, 0, 0, 255]);
  for (let c = 0; c < 3; c++) for (const e of ends) e[c] = bits.read(colorBits);
  if (alphaBits) for (const e of ends) e[3] = bits.read(alphaBits);
  let cb = colorBits, ab = alphaBits;
  if (endpointP || sharedP) {
    const p = endpointP ? ends.map(() => bits.read(1)) : Array.from({ length: subsets }, () => bits.read(1)).flatMap((x) => [x, x]);
    ends.forEach((e, i) => { for (let c = 0; c < (alphaBits ? 4 : 3); c++) e[c] = (e[c] << 1) | p[i]; });
    cb++;
    if (ab) ab++;
  }
  for (const e of ends) {
    for (let c = 0; c < 3; c++) e[c] = widen(e[c], cb);
    if (ab) e[3] = widen(e[3], ab);
  }
  const { subset, anchor } = layout(subsets, partition);
  for (let i = 0; i < 16; i++) first[i] = bits.read(indexBits - (anchor[i] ? 1 : 0));
  if (index2Bits) for (let i = 0; i < 16; i++) second[i] = bits.read(index2Bits - (i === 0 ? 1 : 0));
  // mode 4's selection bit swaps which indices colour and alpha take
  const [colors, cw, alphas, aw] = !index2Bits ? [first, indexBits, first, indexBits]
    : selection ? [second, index2Bits, first, indexBits] : [first, indexBits, second, index2Bits];
  for (let i = 0; i < 16; i++) {
    const s = subset[i], e0 = ends[s * 2], e1 = ends[s * 2 + 1], w = WEIGHTS[cw][colors[i]];
    for (let c = 0; c < 3; c++) px[c] = lerp(e0[c], e1[c], w);
    px[3] = lerp(e0[3], e1[3], WEIGHTS[aw][alphas[i]]);
    if (rotation) [px[3], px[rotation - 1]] = [px[rotation - 1], px[3]];
    out.set(px, base + (i >> 2) * row + (i & 3) * 4);
  }
}

/** BC6H's fields, in the order its bits come: the endpoint and channel ('w', 'x', 'y', 'z' and
 *  'r', 'g', 'b'), then the first and last bit, read upward unless the first is the larger. 'd' is
 *  the partition. */
const BC6H_FIELDS: Record<number, string> = {
  0x00: 'gy4 by4 bz4 rw0-9 gw0-9 bw0-9 rx0-4 gz4 gy0-3 gx0-4 bz0 gz0-3 bx0-4 bz1 by0-3 ry0-4 bz2 rz0-4 bz3 d0-4',
  0x01: 'gy5 gz4 gz5 rw0-6 bz0 bz1 by4 gw0-6 by5 bz2 gy4 bw0-6 bz3 bz5 bz4 rx0-5 gy0-3 gx0-5 gz0-3 bx0-5 by0-3 ry0-5 rz0-5 d0-4',
  0x02: 'rw0-9 gw0-9 bw0-9 rx0-4 rw10 gy0-3 gx0-3 gw10 bz0 gz0-3 bx0-3 bw10 bz1 by0-3 ry0-4 bz2 rz0-4 bz3 d0-4',
  0x06: 'rw0-9 gw0-9 bw0-9 rx0-3 rw10 gz4 gy0-3 gx0-4 gw10 gz0-3 bx0-3 bw10 bz1 by0-3 ry0-3 bz0 bz2 rz0-3 gy4 bz3 d0-4',
  0x0a: 'rw0-9 gw0-9 bw0-9 rx0-3 rw10 by4 gy0-3 gx0-3 gw10 bz0 gz0-3 bx0-4 bw10 by0-3 ry0-3 bz1 bz2 rz0-3 bz4 bz3 d0-4',
  0x0e: 'rw0-8 by4 gw0-8 gy4 bw0-8 bz4 rx0-4 gz4 gy0-3 gx0-4 bz0 gz0-3 bx0-4 bz1 by0-3 ry0-4 bz2 rz0-4 bz3 d0-4',
  0x12: 'rw0-7 gz4 by4 gw0-7 bz2 gy4 bw0-7 bz3 bz4 rx0-5 gy0-3 gx0-4 bz0 gz0-3 bx0-4 bz1 by0-3 ry0-5 rz0-5 d0-4',
  0x16: 'rw0-7 bz0 by4 gw0-7 gy5 gy4 bw0-7 gz5 bz4 rx0-4 gz4 gy0-3 gx0-5 gz0-3 bx0-4 bz1 by0-3 ry0-4 bz2 rz0-4 bz3 d0-4',
  0x1a: 'rw0-7 bz1 by4 gw0-7 by5 gy4 bw0-7 bz5 bz4 rx0-4 gz4 gy0-3 gx0-4 bz0 gz0-3 bx0-5 by0-3 ry0-4 bz2 rz0-4 bz3 d0-4',
  0x1e: 'rw0-5 gz4 bz0 bz1 by4 gw0-5 gy5 by5 bz2 gy4 bw0-5 gz5 bz3 bz5 bz4 rx0-5 gy0-3 gx0-5 gz0-3 bx0-5 by0-3 ry0-5 rz0-5 d0-4',
  0x03: 'rw0-9 gw0-9 bw0-9 rx0-9 gx0-9 bx0-9',
  0x07: 'rw0-9 gw0-9 bw0-9 rx0-8 rw10 gx0-8 gw10 bx0-8 bw10',
  0x0b: 'rw0-9 gw0-9 bw0-9 rx0-7 rw11-10 gx0-7 gw11-10 bx0-7 bw11-10',
  0x0f: 'rw0-9 gw0-9 bw0-9 rx0-3 rw15-10 gx0-3 gw15-10 bx0-3 bw15-10',
};

/** Each mode: whether the other endpoints are differences from the first, endpoint bits, and the
 *  differences' bits for red, green and blue. Two subsets unless the mode's low bits are 11. */
const BC6H_MODES: Record<number, [boolean, number, number, number, number]> = {
  0x00: [true, 10, 5, 5, 5], 0x01: [true, 7, 6, 6, 6], 0x02: [true, 11, 5, 4, 4], 0x06: [true, 11, 4, 5, 4],
  0x0a: [true, 11, 4, 4, 5], 0x0e: [true, 9, 5, 5, 5], 0x12: [true, 8, 6, 5, 5], 0x16: [true, 8, 5, 6, 5],
  0x1a: [true, 8, 5, 5, 6], 0x1e: [false, 6, 6, 6, 6], 0x03: [false, 10, 10, 10, 10], 0x07: [true, 11, 9, 9, 9],
  0x0b: [true, 12, 8, 8, 8], 0x0f: [true, 16, 4, 4, 4],
};

/** A field's place in `fields`: d, then r, g and b of w, x, y and z. */
const FIELD = (name: string) => (name === 'd' ? 0 : 1 + 'wxyz'.indexOf(name[1]) * 3 + 'rgb'.indexOf(name[0]));
/** Each mode's bits as the field and the bit of it each one is, in order. */
const BC6H_STEPS = new Map<number, Int32Array>(Object.entries(BC6H_FIELDS).map(([mode, text]) => [Number(mode), Int32Array.from(text.split(' ').flatMap((f) => {
  const [, name, from, to] = /^(d|[rgb][wxyz])(\d+)(?:-(\d+))?$/.exec(f)!;
  const a = Number(from), b = to === undefined ? a : Number(to);
  const step = a <= b ? 1 : -1;
  return Array.from({ length: Math.abs(b - a) + 1 }, (_, k) => [FIELD(name), a + k * step]).flat();
}))]));

const signed = (v: number, bits: number) => (v & (1 << (bits - 1)) ? v - (1 << bits) : v);

function unquantize(v: number, bits: number): number {
  if (bits >= 15) return v;
  if (v === 0) return 0;
  if (v === (1 << bits) - 1) return 0xffff;
  return ((v << 16) + 0x8000) >> bits;
}

// one block's fields and its endpoints' red, green and blue, reused from block to block
const fields = new Int32Array(13), ends = new Int32Array(12);
let view: DataView | null = null;

/** One BC6H block (unsigned) as sixteen half-float pixels, alpha one. */
export function bc6hBlock(src: Buffer, at: number, out: Uint8Array, row: number, base: number): void {
  const bits = new Bits(src, at);
  let mode = bits.read(2);
  if (mode > 1) mode |= bits.read(3) << 2;
  const steps = BC6H_STEPS.get(mode);
  if (view?.buffer !== out.buffer || view.byteOffset !== out.byteOffset) view = new DataView(out.buffer, out.byteOffset, out.byteLength);
  if (!steps) {
    // a reserved mode: Direct3D says black
    for (let i = 0; i < 16; i++) {
      const o = base + (i >> 2) * row + (i & 3) * 8;
      for (let c = 0; c < 3; c++) view.setUint16(o + c * 2, 0, true);
      view.setUint16(o + 6, 0x3c00, true);
    }
    return;
  }
  const [transformed, endBits, ...deltaBits] = BC6H_MODES[mode];
  fields.fill(0);
  for (let k = 0; k < steps.length; k += 2) fields[steps[k]] |= bits.read(1) << steps[k + 1];
  const subsets = (mode & 3) === 3 ? 1 : 2;
  for (let e = 0; e < subsets * 2; e++) {
    for (let c = 0; c < 3; c++) {
      let v = fields[1 + e * 3 + c];
      if (e && transformed) v = (fields[1 + c] + signed(v, deltaBits[c])) & ((1 << endBits) - 1);
      ends[e * 3 + c] = unquantize(v, endBits);
    }
  }
  const indexBits = subsets === 1 ? 4 : 3;
  bits.seek(subsets === 1 ? 65 : 82);
  const { subset, anchor } = layout(subsets, subsets === 1 ? 0 : fields[0]);
  for (let i = 0; i < 16; i++) {
    const w = WEIGHTS[indexBits][bits.read(indexBits - (anchor[i] ? 1 : 0))];
    const e = subset[i] * 6, o = base + (i >> 2) * row + (i & 3) * 8;
    for (let c = 0; c < 3; c++) view.setUint16(o + c * 2, (lerp(ends[e + c], ends[e + 3 + c], w) * 31) >> 6, true);
    view.setUint16(o + 6, 0x3c00, true);
  }
}
