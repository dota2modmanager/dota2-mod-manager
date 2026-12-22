/* Reading a compiled model's KV3 trees the way main's mm-render model.rs does: lists, text, flags,
 * whole numbers, 64-bit masks and fixed-length lists of floats, each with a quiet default. */
import { numberOf, type Kv3Block, type Kv3Node } from './kv3.ts';

/** A member of an object node. */
export const get = (n: Kv3Node | undefined, key: string): Kv3Node | undefined => (n?.kind === 'object' ? n.members.get(key) : undefined);

/** The items of a list, none where it is not one. */
export const items = (n: Kv3Node | undefined): Kv3Node[] => (n?.kind === 'array' ? n.items : []);

/** A string node's text, '' for anything else. */
export const text = (n: Kv3Node | undefined): string => (n?.kind === 'string' ? n.value : '');

/** Whether a node is true. */
export const truth = (n: Kv3Node | undefined): boolean => n?.kind === 'other' && (n.type === 13 || (n.type === 2 && n.value === 1));

/** A number node's value. */
export function number(kv: Kv3Block, n: Kv3Node | undefined): number | undefined {
  if (n?.kind === 'number') return numberOf(kv, n);
  if (n?.kind === 'other' && n.value !== undefined && n.type !== 13 && n.type !== 14 && n.type !== 2) return n.value;
  return undefined;
}

/** A number that counts or places something; -1 and nothing at all are undefined. */
export function whole(kv: Kv3Block, n: Kv3Node | undefined): number | undefined {
  const v = number(kv, n);
  return v !== undefined && v >= 0 && Number.isInteger(v) ? v : undefined;
}

/** All 64 bits of a mask; a missing one is all ones. */
export function mask(kv: Kv3Block, n: Kv3Node | undefined): bigint {
  if (!n) return 0xffffffffffffffffn;
  if (n.kind === 'number' && n.cell?.width === 8 && !n.cell.float) {
    return kv.buffers[n.cell.buffer].readBigUInt64LE(n.cell.offset);
  }
  const v = number(kv, n);
  if (v === undefined) return 0xffffffffffffffffn;
  return BigInt.asUintN(64, BigInt(Math.trunc(v)));
}

/** A list of exactly `count` floats, as float32. */
export function floats(kv: Kv3Block, n: Kv3Node | undefined, count: number): number[] | undefined {
  const all = items(n).map((x) => number(kv, x)).filter((x): x is number => x !== undefined).map(Math.fround);
  return all.length === count ? all : undefined;
}
