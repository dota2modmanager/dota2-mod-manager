/* A KV3 block packed with zstd before version 5 (src/kv3.ts), the way about thirty heroes'
 * animations are: the buffer and then the blobs, in zstd frames one after another, the trailer
 * after them. Made here from a block of version 2, since Valve's own cannot be committed. */
import test from 'node:test';
import assert from 'node:assert/strict';
import zlib from 'node:zlib';
import { encodeKv3 } from './helpers/kv3-build.ts';
import { readKv3 } from '../src/kv3.ts';
import { writeKv3 } from '../src/kv3-write.ts';

const TRAILER = Buffer.from([0x00, 0xdd, 0xee, 0xff]);
/** Where a version 2 header keeps the compression, and the packed size; and where it ends. */
const METHOD = 20, CMP = 52, HEADER = 64;

/** `lz4` (a version 2 block) packed again as zstd: one frame for the buffer, one for the blobs. */
function asZstd(lz4: Buffer, frames: 1 | 2 = 2): Buffer {
  const kv = readKv3(lz4);
  const blobs = Buffer.concat(kv.blobs.map((b) => b.data));
  const packed = frames === 2 ? Buffer.concat([zlib.zstdCompressSync(kv.buffers[0]), zlib.zstdCompressSync(blobs)]) : zlib.zstdCompressSync(Buffer.concat([kv.buffers[0], blobs]));
  const head = Buffer.from(lz4.subarray(0, HEADER));
  head.writeUInt32LE(2, METHOD);
  head.writeInt32LE(packed.length, CMP);
  return Buffer.concat([head, packed, TRAILER]);
}

const source = () => encodeKv3({ obj: [['m_name', { str: 'loadout' }], ['m_nFrames', { int: 40 }], ['m_frames', { blob: Buffer.from('the frames of every clip') }]] }, 2);

test('a zstd block before version 5 is read with its blobs, in two frames or in one', () => {
  for (const frames of [1, 2] as const) {
    const kv = readKv3(asZstd(source(), frames));
    assert.equal(kv.blobs.length, 1);
    assert.equal(kv.blobs[0].data.toString(), 'the frames of every clip');
    assert.ok(kv.strings.includes('loadout'));
  }
});

test('such a block is not packed again as it came, and is written anew to the same values', () => {
  const kv = readKv3(asZstd(source()));
  assert.throws(() => kv.encode(), /written with writeKv3/);
  const again = readKv3(writeKv3(kv));
  assert.equal(again.blobs[0].data.toString(), 'the frames of every clip');
  const root = again.root as Extract<typeof again.root, { kind: 'object' }>;
  assert.deepEqual(root.members.get('m_name'), { kind: 'string', value: 'loadout' });
});

test('a zstd buffer shorter than the header says is refused', () => {
  const block = asZstd(source());
  block.writeInt32LE(block.readInt32LE(48) + 4096, 48);
  assert.throws(() => readKv3(block), /zstd buffer of another size/);
});
