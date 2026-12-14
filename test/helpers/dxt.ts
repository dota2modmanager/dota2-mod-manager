/* A compiled texture holding a DXT1, DXT5 or BGRA8888 picture, for src/vtex.ts rgbaFromVtex (from
 * main's TypeScript core, #648): the resource header with one DATA block, the texture's own header
 * in it, and the pixels after, a fixed spread of bytes. `fill` adds the "fill to power of two"
 * extra data that names the picture's own size inside the texture. */
export function dxtTexture(format: number, width: number, height: number, ycocg = false, mips = 1, fill?: [number, number]): Buffer {
  const note = ycocg ? Buffer.from('Texture Compiler Version Image YCoCg Conversion', 'latin1') : Buffer.alloc(0);
  const head = Buffer.alloc(80);
  const extra = Buffer.alloc(fill ? 20 : 0);
  if (fill) {
    head.writeUInt32LE(8, 72); // the extra data table at 80, 8 bytes on from this field
    head.writeUInt32LE(1, 76);
    extra.writeUInt32LE(3, 0); // fill to power of two
    extra.writeUInt32LE(8, 4); // its data at 92, 8 bytes on from this field
    extra.writeUInt32LE(6, 8);
    extra.writeUInt16LE(fill[0], 14);
    extra.writeUInt16LE(fill[1], 16);
  }
  const size = 80 + extra.length + note.length;
  head.writeUInt32LE(size, 0);
  head.writeUInt16LE(12, 4);
  head.writeUInt32LE(8, 8); // the block table, 8 bytes on from this field
  head.writeUInt32LE(1, 12);
  head.write('DATA', 16, 'latin1');
  head.writeUInt32LE(20, 20); // the DATA block at 40, 20 bytes on from this field
  head.writeUInt32LE(40, 24);
  head.writeUInt16LE(width, 60);
  head.writeUInt16LE(height, 62);
  head.writeUInt16LE(1, 64);
  head[66] = format;
  head[67] = mips;
  const blocks = format === 28 ? width * height * 4 : Math.ceil(width / 4) * Math.ceil(height / 4) * (format === 1 ? 8 : 16);
  const pixels = Buffer.from(Array.from({ length: blocks }, (_, i) => (i * 97 + (i >> 3) * 41 + 13) % 256));
  return Buffer.concat([head, extra, note, pixels]);
}
