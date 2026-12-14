/* A number taken out of its block keeps its value and its kind (src/kv3-nodes.ts): model merging
 * moves rows and morph rules between files and reads them again there. */
import test from 'node:test';
import assert from 'node:assert/strict';
import { numberLike, val } from '../src/kv3-nodes.ts';
import type { Kv3Block, Kv3Node } from '../src/kv3.ts';

const none = {} as Kv3Block;
const like = (type: number, width: number): Extract<Kv3Node, { kind: 'number' }> => ({ kind: 'number', type, cell: null, typeAt: null, raw: Buffer.alloc(width) });

test('a number made like another reads back as written, signed, unsigned and floating', () => {
  for (const [type, width, v] of [[11, 4, -7], [12, 4, 4_000_000_000], [20, 2, -300], [21, 2, 65_000], [22, 1, -5], [23, 1, 250], [19, 4, 0.25], [5, 8, -1.5], [3, 8, -9]] as const) {
    assert.equal(val(none, numberLike(like(type, width), v)), v, `type ${type}`);
  }
});

test('a 0 or 1 stored as its type alone makes a plain 32-bit number', () => {
  const made = numberLike({ kind: 'number', type: 15, cell: null, typeAt: null }, 42);
  assert.equal(made.type, 11);
  assert.equal(val(none, made), 42);
});
