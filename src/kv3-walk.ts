/* The walk over a binary KV3 block's lanes (src/kv3.ts reads the header and the buffers; the older
 * VKV3 of src/kv3-legacy.ts is the same walk over a single lane, version 0). It builds the tree,
 * keeping where each number lies, and leaves the lanes where it stopped for the caller to check. */
import type { Kv3Array, Kv3Cell, Kv3Node } from './kv3.ts';

/** A run of one buffer the walk takes values of one width from. */
export interface Lane { buf: 0 | 1; at: number; end: number }
/** The four widths' lanes. */
export type Lanes = { l1: Lane; l2: Lane; l4: Lane; l8: Lane };

/** What the walk needs: the block's version, buffers, strings and lanes, and its blobs. */
export interface WalkInput {
  version: number; buffers: Buffer[]; strings: string[];
  main: Lanes; aux: Lanes; types: Lane; objectLengths: Lane | null; blobLengths: Lane | null;
  typesBuf: Buffer; blobData: Buffer;
}

/** What the walk built. */
export interface WalkOutput {
  root: Kv3Node; arrays: Kv3Array[]; blobs: Extract<Kv3Node, { kind: 'blob' }>[]; originals: Buffer[];
  inline: { at: number; lengthAt: number }[]; blobRead: number;
}

/**
 * Walk a block's tree from its root type, every value from its lane in order.
 * @param w the block's version, buffers, strings, lanes and blobs
 */
export function walkKv3({ version, buffers, strings, main, aux, types, objectLengths, blobLengths, typesBuf, blobData }: WalkInput): WalkOutput {
  const buf = (l: Lane) => buffers[l.buf];
  const take = (l: Lane, width: number): number => { const at = l.at; l.at += width; if (l.at > l.end) throw new Error('kv3: a lane ran out'); return at; };
  const cell = (l: Lane, width: 1 | 2 | 4 | 8, signed: boolean, float = false): Kv3Cell => ({ buffer: l.buf, offset: take(l, width), width, signed, ...(float ? { float } : {}) });
  /** the next type, where its byte is, and the flag after it (0: none) */
  const readType = (): [number, Kv3Cell, number] => {
    const at: Kv3Cell = { buffer: types.buf, offset: types.at, width: 1, signed: false };
    let t = buf(types)[take(types, 1)];
    const flag = t & 0x80 ? buf(types)[take(types, 1)] : 0;
    if (version >= 3) {
      if (t & 0x40) take(types, 1); // no known writer sets this; readers skip the byte after it
      t &= 0x3f;
    } else t &= 0x7f;
    return [t, at, flag];
  };
  const int4 = (l: Lane) => buf(l).readInt32LE(take(l, 4));
  const arrays: Kv3Array[] = [];
  const blobs: Extract<Kv3Node, { kind: 'blob' }>[] = [];
  const originals: Buffer[] = [];
  /** before version 2: where each blob's bytes and its length lie in the first buffer */
  const inline: { at: number; lengthAt: number }[] = [];
  let blobRead = 0;
  const num = (type: number, c: Kv3Cell | null, typeAt: Kv3Cell | null): Kv3Node => ({ kind: 'number', type, cell: c, typeAt });

  const value = (t: number, typeAt: Kv3Cell | null, lanes: typeof main, key: string, path: string, flag = 0): Kv3Node => {
    const node = read(t, typeAt, lanes, key, path);
    if (flag) node.flag = flag;
    return node;
  };
  const read = (t: number, typeAt: Kv3Cell | null, lanes: typeof main, key: string, path: string): Kv3Node => {
    switch (t) {
      // 0 or 1, stored in the type alone: int64 (15, 16), double (17, 18), and uint32 (26, 27), which
      // newer compilers write (a model built with today's workshop tools has m_nFlags so)
      case 15: case 16: case 17: case 18: case 26: case 27: return num(t, null, typeAt);
      case 1: case 13: case 14: return { kind: 'other', type: t };
      case 2: return { kind: 'other', type: t, value: buf(lanes.l1)[take(lanes.l1, 1)] };
      case 22: case 23: return num(t, cell(lanes.l1, 1, t === 22), typeAt);
      case 20: case 21: return num(t, cell(lanes.l2, 2, t === 20), typeAt);
      case 11: case 12: return num(t, cell(lanes.l4, 4, t === 11), typeAt);
      case 19: return num(t, cell(lanes.l4, 4, true, true), typeAt);
      case 3: case 4: return num(t, cell(lanes.l8, 8, t === 3), typeAt);
      case 5: return num(t, cell(lanes.l8, 8, true, true), typeAt);
      case 6: return { kind: 'string', value: strings[int4(main.l4)] ?? '' };
      case 7: {
        let data: Buffer;
        if (version < 2) {
          const n = int4(main.l4);
          const at = take(main.l1, n);
          data = Buffer.from(buf(main.l1).subarray(at, at + n));
          inline.push({ at, lengthAt: main.l4.at - 4 });
        } else {
          if (!blobLengths) throw new Error('kv3: a blob with no blob table');
          const n = typesBuf.readInt32LE(take(blobLengths, 4));
          data = Buffer.from(blobData.subarray(blobRead, blobRead + n));
          blobRead += n;
        }
        const node = { kind: 'blob' as const, data };
        blobs.push(node);
        originals.push(data);
        return node;
      }
      case 8: case 10: case 24: case 25: {
        const n = t === 8 || t === 10 ? int4(main.l4) : buf(main.l1)[take(main.l1, 1)];
        const items: Kv3Node[] = [];
        let element: { type: number; flag?: number } | undefined;
        if (t === 8) {
          for (let k = 0; k < n; k++) { const [et, eat, ef] = readType(); items.push(value(et, eat, main, key, `${path}[${k}]`, ef)); }
        } else {
          const [sub, , sf] = readType();
          element = sf ? { type: sub, flag: sf } : { type: sub };
          const elementLanes = t === 25 ? aux : main;
          for (let k = 0; k < n; k++) items.push(value(sub, null, elementLanes, key, `${path}[${k}]`));
        }
        if (items.every((x) => x.kind === 'number')) arrays.push({ key, path, cells: items.map((x) => (x as { cell: Kv3Cell | null }).cell) });
        return element ? { kind: 'array', items, element, type: t } : { kind: 'array', items, type: t };
      }
      case 9: {
        const n = objectLengths ? int4(objectLengths) : int4(main.l4);
        const members = new Map<string, Kv3Node>();
        for (let k = 0; k < n; k++) {
          // the older stream (version 0) names a member before its type
          const named = version === 0 ? strings[int4(main.l4)] ?? '' : null;
          const [ty, tat, tf] = readType();
          const name = named ?? strings[int4(main.l4)] ?? '';
          members.set(name, value(ty, tat, main, name, `${path}.${name}`, tf));
        }
        return { kind: 'object', members };
      }
      default: throw new Error(`kv3: value type ${t} at ${path || 'the root'}`);
    }
  };
  const [rootType, rootAt, rootFlag] = readType();
  const root = value(rootType, rootAt, main, '', '', rootFlag);
  return { root, arrays, blobs, originals, inline, blobRead };
}
