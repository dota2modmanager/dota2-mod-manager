/* A KV3 node copied out of its block to be added elsewhere in the tree (main's formats/kv3.rs
 * detached and looks/highground_vmdl.rs set_num): every number of the copy carries its own bytes
 * (`raw`) instead of pointing into the block's buffers, so changing the copy leaves the node it was
 * made from as it was, and src/kv3-write.ts writes the copy's own values. */
import { setNumber, type Kv3Block, type Kv3Node } from './kv3.ts';

type Num = Extract<Kv3Node, { kind: 'number' }>;

/** A deep copy of `node` whose numbers carry their own bytes. */
export function detached(kv: Kv3Block, node: Kv3Node): Kv3Node {
  switch (node.kind) {
    case 'number': {
      const raw = node.raw ?? (node.cell ? Buffer.from(kv.buffers[node.cell.buffer].subarray(node.cell.offset, node.cell.offset + node.cell.width)) : undefined);
      return { kind: 'number', type: node.type, cell: null, typeAt: null, ...(raw ? { raw: Buffer.from(raw) } : {}), ...(node.flag !== undefined ? { flag: node.flag } : {}) };
    }
    case 'object': return { ...node, members: new Map([...node.members].map(([k, n]) => [k, detached(kv, n)])) };
    case 'array': return { ...node, items: node.items.map((n) => detached(kv, n)) };
    default: return { ...node };
  }
}

/** Each number type and the bytes a value of it is written as; a type held by its type byte alone
 * (0s and 1s) turns into the plain type of its width. */
const AS: Record<number, [number, (v: number) => Buffer]> = (() => {
  const b = (n: number, w: (buf: Buffer, v: number) => void) => (v: number) => { const x = Buffer.alloc(n); w(x, v); return x; };
  const f32: [number, (v: number) => Buffer] = [19, b(4, (x, v) => x.writeFloatLE(v))];
  const f64: [number, (v: number) => Buffer] = [5, b(8, (x, v) => x.writeDoubleLE(v))];
  const i32: [number, (v: number) => Buffer] = [11, b(4, (x, v) => x.writeInt32LE(Math.trunc(v) | 0))];
  const u32: [number, (v: number) => Buffer] = [12, b(4, (x, v) => x.writeUInt32LE(Math.trunc(v) >>> 0))];
  const i64: [number, (v: number) => Buffer] = [3, b(8, (x, v) => x.writeBigInt64LE(BigInt(Math.trunc(v))))];
  return {
    19: f32, 5: f64, 17: f64, 18: f64, 11: i32, 12: u32, 26: u32, 27: u32, 3: i64, 15: i64, 16: i64,
    4: [4, b(8, (x, v) => x.writeBigUInt64LE(BigInt(Math.max(0, Math.trunc(v)))))],
    20: [20, b(2, (x, v) => x.writeInt16LE(Math.trunc(v)))], 21: [21, b(2, (x, v) => x.writeUInt16LE(Math.trunc(v) & 0xffff))],
    22: [22, b(1, (x, v) => x.writeInt8(Math.trunc(v)))], 23: [23, b(1, (x, v) => x.writeUInt8(Math.trunc(v) & 0xff))],
  };
})();

/** Set a number where it lies, or, for a detached or type-only one, give it bytes of its own. */
export function setNum(kv: Kv3Block, node: Kv3Node, v: number): void {
  if (node.kind !== 'number') throw new Error('highground: expected KV3 number node');
  const n = node as Num;
  if (n.cell) { setNumber(kv, n, v); return; }
  const as = AS[n.type];
  if (!as) throw new Error(`highground: unsupported KV3 number type ${n.type}`);
  n.type = as[0];
  n.typeAt = null;
  n.raw = as[1](v);
}

/** Set each of a vector's three numbers. */
export function setVec3(kv: Kv3Block, node: Kv3Node | undefined, v: [number, number, number]): void {
  if (node?.kind === 'array') node.items.slice(0, 3).forEach((x, i) => setNum(kv, x, v[i]));
}

/** Set a boolean: a byte where it has one, else its type (13 true, 14 false). */
export function setBool(node: Kv3Node, v: boolean): void {
  const n = node as Kv3Node & { kind: 'other'; type: number; value?: number };
  if (node.kind === 'other' && n.type === 2) { n.value = v ? 1 : 0; return; }
  const flag = node.flag;
  for (const k of Object.keys(node)) delete (node as Record<string, unknown>)[k];
  Object.assign(node, { kind: 'other', type: v ? 13 : 14 }, flag !== undefined ? { flag } : {});
}
