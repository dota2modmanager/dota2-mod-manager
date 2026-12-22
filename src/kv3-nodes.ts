/* Nodes of a read KV3 block (src/kv3.ts), taken apart and put into another: what model merging
 * (src/model-merge.ts) and morph fitting (src/model-morph.ts) share. A number moved to another file
 * cannot keep its place in this one's buffers, so it carries its bytes (`raw`) and is read from them.
 */
import { numberOf, type Kv3Block, type Kv3Node } from './kv3.ts';

/** KV3's type of a plain 32-bit number. */
const INT32 = 11;
/** A number node. */
export type Num = Extract<Kv3Node, { kind: 'number' }>;
/** An array node. */
export type Arr = Extract<Kv3Node, { kind: 'array' }>;

/** A member of an object node, if it is one. */
export const member = (n: Kv3Node | undefined, key: string) => (n?.kind === 'object' ? n.members.get(key) : undefined);
/** An array node's items, none for anything else. */
export const items = (n: Kv3Node | undefined) => (n?.kind === 'array' ? n.items : []);
/** The node as an array, null for anything else. */
export const array = (n: Kv3Node | undefined): Arr | null => (n?.kind === 'array' ? n : null);
/** KV3's floating types: a 32-bit and a 64-bit one. */
const FLOATS = new Set([5, 19]);

/** A number's value, read where it lies or from the bytes it was given (a node of another file, detached). */
export function val(kv: Kv3Block, n: Kv3Node | undefined): number {
  if (n?.kind !== 'number') return 0;
  if (n.cell || !n.raw) return numberOf(kv, n) ?? 0;
  const r = n.raw;
  if (FLOATS.has(n.type)) return r.length === 4 ? r.readFloatLE(0) : r.readDoubleLE(0);
  if (r.length === 1) return n.type === 22 ? r.readInt8(0) : r.readUInt8(0);
  if (r.length === 2) return n.type === 20 ? r.readInt16LE(0) : r.readUInt16LE(0);
  if (r.length === 4) return n.type === 12 ? r.readUInt32LE(0) : r.readInt32LE(0);
  return Number(n.type === 4 ? r.readBigUInt64LE(0) : r.readBigInt64LE(0));
}

/** A number of the same kind as `like`, holding `v`. */
export function numberLike(like: Num, v: number): Num {
  // a 0 or a 1 written as a type alone holds no bytes to copy the width of
  if (!like.cell && !like.raw) return { kind: 'number', type: INT32, cell: null, typeAt: null, raw: Buffer.from(new Int32Array([v]).buffer) };
  const width = like.cell?.width ?? like.raw?.length ?? 4;
  const raw = Buffer.alloc(width);
  if (like.cell?.float || FLOATS.has(like.type)) { if (width === 4) raw.writeFloatLE(v); else raw.writeDoubleLE(v); }
  // the bits of a signed or an unsigned number alike, so neither kind is out of range
  else if (width === 1) raw.writeUInt8(v & 0xff);
  else if (width === 2) raw.writeUInt16LE(v & 0xffff);
  else if (width === 4) raw.writeUInt32LE(v >>> 0);
  else raw.writeBigInt64LE(BigInt(Math.trunc(v)));
  return { ...like, cell: null, typeAt: null, raw };
}

/** A node of another file, standing by itself: a number keeps its bytes, not a place in that file. */
export function detached(kv: Kv3Block, n: Kv3Node): Kv3Node {
  if (n.kind === 'number') {
    const c = n.cell;
    return { ...n, cell: null, typeAt: null, raw: n.raw ?? (c ? Buffer.from(kv.buffers[c.buffer].subarray(c.offset, c.offset + c.width)) : undefined) };
  }
  if (n.kind === 'array') return { ...n, items: n.items.map((x) => detached(kv, x)) };
  if (n.kind === 'object') return { ...n, members: new Map([...n.members].map(([k, v]) => [k, detached(kv, v)])) };
  return n;
}

/** A string member of a node, '' when it has none. */
export const nameOf = (n: Kv3Node | undefined, key: string) => { const v = member(n, key); return v?.kind === 'string' ? v.value : ''; };
