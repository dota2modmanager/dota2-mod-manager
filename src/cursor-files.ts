/* The files Dota's cursors are made of, in game\dota\resource\cursor: no compiler, no pak.
 *
 * Each cursor ("cursor_default", "cursor_spell_enemy"...) is a `.ani` (a RIFF ACON with one 32x32
 * frame, the hotspot in its icon entry), a `.bmp` of 32x32, or four `_vsz0..3.bmp` of 32, 48, 72
 * and 96 for the cursor sizes in the game's settings. The BMPs are 32-bit BGRA bottom-up with
 * straight alpha. Their hotspots are in `cursor.res`, by the BMP's name without the extension, or
 * by the cursor's own name for every size at once. From main's formats/cursor_files.rs.
 */

/** The pixel sizes of `_vsz0` to `_vsz3`. */
export const VSZ = [32, 48, 72, 96] as const;

/** A cursor's hotspot in pixels. */
export type Spot = [number, number];

function infoHeader(w: number, h: number, image: number): Buffer {
  const b = Buffer.alloc(40);
  b.writeUInt32LE(40, 0);
  b.writeInt32LE(w, 4);
  b.writeInt32LE(h, 8);
  b.writeUInt16LE(1, 12);
  b.writeUInt16LE(32, 14);
  b.writeUInt32LE(image, 20);
  b.writeUInt32LE(2835, 24);
  b.writeUInt32LE(2835, 28);
  return b;
}

function bgraBottomUp(rgba: Uint8Array, w: number, h: number): Buffer {
  const out = Buffer.alloc(w * h * 4);
  let o = 0;
  for (let y = h - 1; y >= 0; y--) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4;
      out[o++] = rgba[i + 2]; out[o++] = rgba[i + 1]; out[o++] = rgba[i]; out[o++] = rgba[i + 3];
    }
  }
  return out;
}

/** RGBA, top row first, as a 32-bit BMP the way Valve's are written. */
export function bmpFromRgba(rgba: Uint8Array, w: number, h: number): Buffer {
  const image = w * h * 4;
  const head = Buffer.alloc(14);
  head.write('BM', 0, 'latin1');
  head.writeUInt32LE(54 + image, 2);
  head.writeUInt32LE(54, 10);
  return Buffer.concat([head, infoHeader(w, h, image), bgraBottomUp(rgba, w, h)]);
}

/** A 32-bit (or 24-bit) uncompressed BMP back to RGBA, top row first, with its size. */
export function rgbaFromBmp(d: Buffer): { rgba: Buffer; width: number; height: number } {
  if (d.length < 14 || d.toString('latin1', 0, 2) !== 'BM') throw new Error('not a BMP');
  if (d.length < 14 + 20) throw new Error('short BMP');
  const off = d.readUInt32LE(10);
  const w = d.readInt32LE(18);
  const hs = d.readInt32LE(22);
  const bpp = d.readUInt16LE(28);
  const comp = d.readUInt32LE(30);
  if (w <= 0 || hs === 0 || w > 4096 || Math.abs(hs) > 4096 || !(comp === 0 || comp === 3) || !(bpp === 32 || bpp === 24)) {
    throw new Error(`a BMP this app cannot read (${w}x${hs}, ${bpp} bits, compression ${comp})`);
  }
  const topDown = hs < 0;
  const h = Math.abs(hs);
  const px = bpp / 8;
  const stride = Math.ceil((w * px) / 4) * 4;
  const out = Buffer.alloc(w * h * 4);
  let anyAlpha = false;
  for (let y = 0; y < h; y++) {
    const at = off + (topDown ? y : h - 1 - y) * stride;
    if (at + w * px > d.length) throw new Error('short BMP');
    for (let x = 0; x < w; x++) {
      const p = at + x * px;
      const a = px === 4 ? d[p + 3] : 255;
      if (a) anyAlpha = true;
      const o = (y * w + x) * 4;
      out[o] = d[p + 2]; out[o + 1] = d[p + 1]; out[o + 2] = d[p]; out[o + 3] = a;
    }
  }
  // a 32-bit BMP with nothing in its alpha byte is an opaque picture
  if (!anyAlpha) for (let i = 3; i < out.length; i += 4) out[i] = 255;
  return { rgba: out, width: w, height: h };
}

/** One frame, as a .cur: the icon directory, the DIB with its doubled height, and the AND mask. */
function cur(rgba: Uint8Array, size: number, hot: Spot): Buffer {
  const image = size * size * 4;
  const maskRow = Math.ceil(size / 32) * 4;
  const mask = maskRow * size;
  const dibLen = 40 + image + mask;
  const dir = Buffer.alloc(22);
  dir.set([0, 0, 2, 0, 1, 0], 0);
  dir[6] = size >= 256 ? 0 : size;
  dir[7] = size >= 256 ? 0 : size;
  dir.writeUInt16LE(Math.min(hot[0], size - 1), 10);
  dir.writeUInt16LE(Math.min(hot[1], size - 1), 12);
  dir.writeUInt32LE(dibLen, 14);
  dir.writeUInt32LE(22, 18);
  const header = infoHeader(size, size * 2, image + mask);
  header.fill(0, 24, 32);
  // the AND mask: a set bit is see-through, bottom row first
  const andMask = Buffer.alloc(mask);
  for (let y = size - 1, r = 0; y >= 0; y--, r++) {
    for (let x = 0; x < size; x++) if (rgba[(y * size + x) * 4 + 3] === 0) andMask[r * maskRow + (x >> 3)] |= 0x80 >> (x % 8);
  }
  return Buffer.concat([dir, header, bgraBottomUp(rgba, size, size), andMask]);
}

function chunk(id: string, body: Buffer): Buffer {
  const head = Buffer.alloc(8);
  head.write(id, 0, 'latin1');
  head.writeUInt32LE(body.length, 4);
  return Buffer.concat([head, body, Buffer.alloc(body.length % 2)]);
}

/** A one-frame animated cursor as Valve writes theirs: RIFF ACON, anih, LIST fram, one icon. */
export function aniFromRgba(rgba: Uint8Array, size: number, hot: Spot): Buffer {
  const anih = Buffer.alloc(36);
  [36, 1, 1, 0, 0, 0, 0, 10, 1].forEach((v, i) => anih.writeUInt32LE(v, i * 4));
  const fram = Buffer.concat([Buffer.from('fram', 'latin1'), chunk('icon', cur(rgba, size, hot))]);
  return chunk('RIFF', Buffer.concat([Buffer.from('ACON', 'latin1'), chunk('anih', anih), chunk('LIST', fram)]));
}

/** The hotspot of an .ani's first frame, as its icon entry gives it. */
export function aniHotspot(d: Buffer): Spot | null {
  const at = d.indexOf('icon', 0, 'latin1');
  if (at < 0 || at + 8 + 14 > d.length) return null;
  const ico = at + 8;
  return d.readUInt16LE(ico + 2) === 2 ? [d.readUInt16LE(ico + 10), d.readUInt16LE(ico + 12)] : null;
}

/** cursor.res: every block with a hotx and a hoty, by name. */
export function parseRes(text: string): Map<string, Spot> {
  const out = new Map<string, Spot>();
  for (const m of text.matchAll(/"?([A-Za-z0-9_]+)"?\s*\{\s*"hotx"\s*"(-?\d+)"\s*"hoty"\s*"(-?\d+)"\s*\}/g)) {
    out.set(m[1], [Math.max(0, Number(m[2])), Math.max(0, Number(m[3]))]);
  }
  return out;
}

/** cursor.res written back, the names sorted. */
export function writeRes(spots: Map<string, Spot>): string {
  let out = '// This file is only needed when using SDL, since it opens the cursors\n// as BMP files instead of loading .ani files.\n"resource/cursor/cursor.res"\n{\n';
  for (const name of [...spots.keys()].sort()) {
    const [x, y] = spots.get(name)!;
    out += `\t${name}\n\t{\n\t\t"hotx"\t\t"${x}"\n\t\t"hoty"\t\t"${y}"\n\t}\n\n`;
  }
  return `${out}}\n`;
}
