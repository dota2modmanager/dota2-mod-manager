/* The older binary KV3, `VKV\x03` (src/kv3-legacy.ts): blocks built here byte for byte the way the
 * game's particle snapshots are, stored, block compressed and LZ4, read through readKv3 itself. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { readKv3, numberOf, setNumber, type Kv3Node } from '../src/kv3.ts';
import { blockDecompress } from '../src/kv3-legacy.ts';
import { lz4Literals } from '../src/lz4.ts';

const BLOCK = [0x46, 0x1a, 0x79, 0x95, 0xbc, 0x95, 0x6c, 0x4f, 0xa7, 0x0b, 0x05, 0xbc, 0xa1, 0xb7, 0xdf, 0xd2];
const PLAIN = [0x00, 0x05, 0x86, 0x1b, 0xd8, 0xf7, 0xc1, 0x40, 0xad, 0x82, 0x75, 0xa4, 0x82, 0x67, 0xe7, 0x14];
const LZ4 = [0x8a, 0x34, 0x47, 0x68, 0xa1, 0x63, 0x5c, 0x4f, 0xa1, 0x97, 0x53, 0x80, 0x6f, 0xd9, 0xb1, 0x19];
const FORMAT = Buffer.alloc(16, 7);

const i32 = (n: number) => { const b = Buffer.alloc(4); b.writeInt32LE(n); return b; };
const f64 = (n: number) => { const b = Buffer.alloc(8); b.writeDoubleLE(n); return b; };

/** The data of a snapshot-shaped block: { num_particles: 3, m_flScale: 1.5, name: "rope", pts: [1, 2], blob, on: true } */
function stream(trailer = true): Buffer {
  const strings = ['num_particles', 'm_flScale', 'name', 'rope', 'pts', 'raw', 'on'];
  const head = Buffer.concat([i32(strings.length), ...strings.map((s) => Buffer.from(`${s}\0`))]);
  const member = (name: number, ...value: Buffer[]) => Buffer.concat([i32(name), ...value]);
  const tree = Buffer.concat([
    Buffer.from([9]), i32(6),
    member(0, Buffer.from([11]), i32(3)),
    member(1, Buffer.from([5]), f64(1.5)),
    member(2, Buffer.from([0x86, 1]), i32(3)), // a string with the resource flag after its type
    member(4, Buffer.from([10]), i32(2), Buffer.from([11]), i32(1), i32(2)),
    member(5, Buffer.from([7]), i32(3), Buffer.from('abc')),
    member(6, Buffer.from([13])),
  ]);
  return Buffer.concat([head, tree, trailer ? Buffer.alloc(4, 0xff) : Buffer.alloc(0)]);
}

const block = (encoding: number[], data: Buffer) => Buffer.concat([Buffer.from('VKV\x03', 'latin1'), Buffer.from(encoding), FORMAT, data]);

/** The older block compression, literals and back references, as the game's compiler writes it. */
function compress(data: Buffer): Buffer {
  const out: number[] = [data.length & 0xff, (data.length >> 8) & 0xff, (data.length >> 16) & 0xff, 0];
  let i = 0;
  while (i < data.length) {
    const maskAt = out.length;
    out.push(0, 0);
    let mask = 0;
    for (let bit = 0; bit < 16 && i < data.length; bit++) {
      let best = 0;
      let dist = 0;
      for (let back = 1; back <= Math.min(i, 4096); back++) {
        let n = 0;
        while (n < 18 && i + n < data.length && data[i + n - back] === data[i + n]) n++;
        if (n > best) { best = n; dist = back; }
      }
      if (best >= 3) {
        mask |= 1 << bit;
        const word = ((dist - 1) << 4) | (best - 3);
        out.push(word & 0xff, word >> 8);
        i += best;
      } else {
        out.push(data[i++]);
      }
    }
    out[maskAt] = mask & 0xff;
    out[maskAt + 1] = mask >> 8;
  }
  return Buffer.from(out);
}

const member = (n: Kv3Node, name: string) => (n.kind === 'object' ? n.members.get(name) : undefined);
/** A member that is a number. */
const numberAt = (n: Kv3Node, name: string) => member(n, name) as Extract<Kv3Node, { kind: 'number' }>;

function check(kv: ReturnType<typeof readKv3>) {
  assert.equal(kv.version, 0);
  assert.equal(numberOf(kv, numberAt(kv.root, 'num_particles')), 3);
  assert.equal(numberOf(kv, numberAt(kv.root, 'm_flScale')), 1.5);
  const name = member(kv.root, 'name')!;
  assert.equal(name.kind === 'string' && name.value, 'rope');
  assert.equal(name.flag, 1);
  const pts = member(kv.root, 'pts')!;
  assert.deepEqual(pts.kind === 'array' && pts.items.map((x) => numberOf(kv, x as Extract<Kv3Node, { kind: 'number' }>)), [1, 2]);
  assert.equal(kv.blobs[0].data.toString(), 'abc');
  assert.deepEqual(member(kv.root, 'on'), { kind: 'other', type: 13 });
  assert.deepEqual(kv.arrays.map((a) => a.key), ['pts']);
}

test('a stored older block reads into the same tree a newer one gives, with or without the trailer', () => {
  check(readKv3(block(PLAIN, stream())));
  check(readKv3(block(PLAIN, stream(false))));
});

test('a block-compressed one reads through its literals and back references, and so does an LZ4 one', () => {
  const data = stream();
  const packed = compress(data);
  assert.ok(packed.length < data.length + 8, 'the strings repeat enough to use a reference');
  assert.deepEqual(blockDecompress(packed), data);
  check(readKv3(block(BLOCK, packed)));
  const stored = Buffer.concat([Buffer.from([data.length & 0xff, data.length >> 8, 0, 0x80]), data]);
  check(readKv3(block(BLOCK, stored)));
  check(readKv3(block(LZ4, Buffer.concat([i32(data.length), lz4Literals(data)]))));
});

test('a broken or unknown older block is refused, never half read', () => {
  assert.throws(() => readKv3(block(Array(16).fill(1), stream())), /unknown encoding/);
  assert.throws(() => readKv3(block(PLAIN, Buffer.concat([stream(false), Buffer.from([1, 2])]))), /did not end/);
  assert.throws(() => readKv3(block(PLAIN, i32(-1))), /string count/);
  assert.throws(() => readKv3(block(PLAIN, Buffer.concat([i32(1), Buffer.from('no end')]))), /no end/);
  assert.throws(() => blockDecompress(Buffer.from([4, 0])), /short/);
  assert.throws(() => blockDecompress(Buffer.from([8, 0, 0, 0, 0, 0, 1])), /ends early/);
  assert.throws(() => blockDecompress(Buffer.from([8, 0, 0, 0, 1, 0, 0x10, 0])), /before the start/);
});

test('a number changed in an older block is written back as a newer block the readers take', () => {
  const kv = readKv3(block(PLAIN, stream()));
  setNumber(kv, numberAt(kv.root, 'num_particles'), 9);
  const again = readKv3(kv.encode());
  assert.ok(again.version >= 1, 'written as a newer block');
  assert.equal(numberOf(again, numberAt(again.root, 'num_particles')), 9);
  assert.equal(numberOf(again, numberAt(again.root, 'm_flScale')), 1.5);
});
