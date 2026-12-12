/* The older binary KV3, magic `VKV\x03`, which versions 1 to 5 replaced (main's #800). The game
 * still ships it: all 338 such blocks in pak01 are particle snapshots (`.vsnap_c`), and read as
 * nothing they left an effect drawn along a snapshot (a weapon's glowing edge) out of the preview.
 *
 * After the magic come two GUIDs, the encoding and the format, then the data: block compressed (a
 * 24-bit size, then 16-bit masks of literal bytes and back references), LZ4, or stored as it is.
 * The data is the strings (a count and each with its zero), then the tree in one stream: a value's
 * type byte (and flag) and its bytes inline, an object member's name before its type, and in the
 * game's files a trailer of four 0xff. That is the KV3 walk over a single lane (src/kv3-walk.ts,
 * version 0), so every reader of readKv3 takes these blocks too, and a block changed in one is
 * written back as a newer block (version 2, src/kv3-write.ts), which the game reads as well.
 * The layout follows ValveResourceFormat's BinaryKV3.cs (MIT).
 */
import { lz4Decode } from './lz4.ts';
import { walkKv3, type Lane } from './kv3-walk.ts';
import { writeKv3 } from './kv3-write.ts';
import type { Kv3Block } from './kv3.ts';

/** The older block's magic, `VKV\x03`. */
export const OLDER_MAGIC = Buffer.from('VKV\x03', 'latin1');
const BLOCK = Buffer.from([0x46, 0x1a, 0x79, 0x95, 0xbc, 0x95, 0x6c, 0x4f, 0xa7, 0x0b, 0x05, 0xbc, 0xa1, 0xb7, 0xdf, 0xd2]);
const PLAIN = Buffer.from([0x00, 0x05, 0x86, 0x1b, 0xd8, 0xf7, 0xc1, 0x40, 0xad, 0x82, 0x75, 0xa4, 0x82, 0x67, 0xe7, 0x14]);
const LZ4_BLOCK = Buffer.from([0x8a, 0x34, 0x47, 0x68, 0xa1, 0x63, 0x5c, 0x4f, 0xa1, 0x97, 0x53, 0x80, 0x6f, 0xd9, 0xb1, 0x19]);

/**
 * The older block compression: a 24-bit size (the top byte's high bit: stored as it is), then
 * 16-bit masks, each bit a literal byte or a back reference of 12-bit distance and 4-bit length.
 * @param src the data after the block's header
 */
export function blockDecompress(src: Buffer): Buffer {
  if (src.length < 4) throw new Error('kv3: a short block header');
  const size = src[0] | (src[1] << 8) | (src[2] << 16);
  if (src[3] & 0x80) return Buffer.from(src.subarray(4));
  const out = Buffer.alloc(size);
  let n = 0;
  let pos = 4;
  const byte = () => {
    if (pos >= src.length) throw new Error('kv3: compressed data ends early');
    return src[pos++];
  };
  while (n < size) {
    const mask = byte() | (byte() << 8);
    for (let bit = 0; bit < 16 && n < size; bit++) {
      if (mask & (1 << bit)) {
        const word = byte() | (byte() << 8);
        const back = ((word & 0xfff0) >> 4) + 1;
        const len = (word & 0xf) + 3;
        if (back > n) throw new Error('kv3: a reference before the start');
        for (let k = 0; k < len && n < size; k++, n++) out[n] = out[n - back];
      } else {
        out[n++] = byte();
      }
    }
  }
  return out;
}

/**
 * Read an older KV3 block into the same tree a newer one gives (version 0).
 * @param block the resource's DATA block, magic included
 */
export function readOlderKv3(block: Buffer): Kv3Block {
  if (block.length < 36 || !block.subarray(0, 4).equals(OLDER_MAGIC)) throw new Error('kv3: not an older KV3 block');
  const encoding = block.subarray(4, 20);
  const rest = block.subarray(36);
  let data: Buffer;
  if (encoding.equals(BLOCK)) data = blockDecompress(rest);
  else if (encoding.equals(PLAIN)) data = Buffer.from(rest);
  else if (encoding.equals(LZ4_BLOCK)) data = lz4Decode(rest.subarray(4), rest.readUInt32LE(0));
  else throw new Error('kv3: an older KV3 block of an unknown encoding');
  const n = data.readInt32LE(0);
  if (n < 0 || n > 1 << 20) throw new Error('kv3: a string count out of range');
  const strings: string[] = [];
  let at = 4;
  for (let s = 0; s < n; s++) {
    const z = data.indexOf(0, at);
    if (z < 0) throw new Error('kv3: a string with no end');
    strings.push(data.toString('utf8', at, z));
    at = z + 1;
  }
  const one: Lane = { buf: 0, at, end: data.length };
  const lanes = { l1: one, l2: one, l4: one, l8: one };
  const walked = walkKv3({ version: 0, buffers: [data], strings, main: lanes, aux: lanes, types: one, objectLengths: null, blobLengths: null, typesBuf: data, blobData: Buffer.alloc(0) });
  // the stream ends with the tree, or with a trailer of four 0xff after it, as the game's do
  const left = data.subarray(one.at);
  if (!(left.length === 0 || (left.length === 4 && left.every((b) => b === 0xff)))) throw new Error('kv3: the walk did not end where the data does');
  const kv: Kv3Block = {
    version: 0,
    format: Buffer.from(block.subarray(20, 36)),
    buffers: [data],
    strings,
    root: walked.root,
    arrays: walked.arrays,
    blobs: walked.blobs,
    // written as a newer block: the game reads those as well
    encode: () => writeKv3(kv),
  };
  return kv;
}
