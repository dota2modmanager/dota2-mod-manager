/* Faces: how far each vertex of a mesh moves for a smile, a raised brow, an open jaw (main's
 * mm-render face.rs).
 *
 * The `MRPH` block of a `.vmdl_c` names the shapes of a mesh. A shape is a rectangle in a picture of
 * the model's (`..._vmorf.vtex`), once for the places of the vertices and once for their normals. A
 * clip moves controllers ("the jaw is down this much"), small programs turn those into the weights
 * of the shapes, and the weighted shapes added up are the picture the vertex shader looks into, at
 * the pixel with the vertex's number. */
import { readKv3, type Kv3Block, type Kv3Node } from './kv3.ts';
import { floats, get, items, number, text, whole } from './render3d-kv.ts';
import type { Image } from './render3d-texture.ts';

/** One operation of a weight's program; `part` cuts one controller into several. */
export type FlexOp =
  | { op: 'const'; value: number } | { op: 'fetch'; index: number } | { op: 'part'; index: number }
  | { op: 'add' | 'sub' | 'mul' | 'div' | 'min' | 'max' };

interface Source { at: [number, number]; offset: number[]; range: number[] }
/** A rectangle of a shape: where it goes, and where in the picture it lies, in parts of its size. */
interface Part { to: [number, number]; size: [number, number]; from: Source[] }
interface Shape { parts: Part[]; weight: FlexOp[] }

/** The same for every vertex of a mesh, a row of the picture after another: places, then normals, four floats each. */
export type Moved = [Float32Array, Float32Array];

const OPS: Record<string, FlexOp['op']> = {
  FLEX_OP_CONST: 'const', FLEX_OP_FETCH1: 'fetch', FLEX_OP_ADD: 'add', FLEX_OP_SUB: 'sub', FLEX_OP_MUL: 'mul',
  FLEX_OP_DIV: 'div', FLEX_OP_MIN: 'min', FLEX_OP_MAX: 'max', FLEX_OP_NWAY: 'part',
};

function readOp(kv: Kv3Block, o: Kv3Node): FlexOp | null {
  const data = Math.trunc(number(kv, get(o, 'm_Data')) ?? 0);
  const op = OPS[text(get(o, 'm_OpCode'))];
  if (!op) return null;
  // the bits of a float, written as a whole number
  if (op === 'const') return { op, value: new Float32Array(new Int32Array([data]).buffer)[0] };
  if (op === 'fetch' || op === 'part') return { op, index: data };
  return { op };
}

/** A program's weight; null for a program that takes more than there is. */
export function runFlex(ops: FlexOp[], controls: number[]): number | null {
  const control = (i: number) => controls[i] ?? 0;
  const stack: number[] = [];
  const pop = () => { if (!stack.length) throw new RangeError(); return stack.pop()!; };
  try {
    for (const o of ops) {
      let value: number;
      if (o.op === 'const') value = o.value;
      else if (o.op === 'fetch') value = control(o.index);
      else if (o.op === 'part') {
        const v = control(Math.trunc(pop()));
        const end = pop(), less = pop(), full = pop(), start = pop();
        const part = v <= start || v >= end ? 0 : v < full ? (v - start) / (full - start) : v > less ? (end - v) / (end - less) : 1;
        value = Math.fround(part * control(o.index));
      } else {
        const b = pop(), a = pop();
        value = o.op === 'add' ? a + b : o.op === 'sub' ? a - b : o.op === 'mul' ? a * b : o.op === 'div' ? (b > 0.0001 ? a / b : 0) : o.op === 'min' ? Math.min(a, b) : Math.max(a, b);
      }
      stack.push(Math.fround(value));
    }
  } catch (e) {
    if (e instanceof RangeError) return null;
    throw e;
  }
  return stack.length ? stack.pop()! : null;
}

/** The face of a mesh. */
export class Face {
  width = 0;
  height = 0;
  /** The picture the shapes lie in, by its path in the game. */
  picture = '';
  /** What a clip moves, by name. */
  controllers: string[] = [];
  private shapes: Shape[] = [];

  /** The face in a `MRPH` block. */
  static read(block: Buffer): Face {
    const kv = readKv3(block);
    const list = (name: string) => items(get(kv.root, name));
    const kinds = list('m_bundleTypes').map(text);
    const order = [kinds.indexOf('MORPH_BUNDLE_TYPE_POSITION_SPEED'), kinds.indexOf('MORPH_BUNDLE_TYPE_NORMAL_WRINKLE')];
    const names = list('m_FlexDesc').map((d) => text(get(d, 'm_szFacs')));
    const weights: FlexOp[][] = names.map(() => []);
    for (const rule of list('m_FlexRules')) {
      const ops = items(get(rule, 'm_FlexOps')).map((o) => readOp(kv, o));
      const i = whole(kv, get(rule, 'm_nFlex'));
      if (i === undefined || i >= weights.length) throw new Error('face: a rule for no shape');
      if (ops.some((o) => !o)) throw new Error('face: an operation this reader does not know');
      weights[i] = ops as FlexOp[];
    }
    const real = (n: Kv3Node, name: string) => { const v = number(kv, get(n, name)); return v === undefined ? undefined : Math.fround(v); };
    const part = (r: Kv3Node): Part | null => {
      const sources = items(get(r, 'm_bundleDatas'));
      const from: Source[] = [];
      for (const i of order) {
        const b = i >= 0 ? sources[i] : undefined;
        if (!b) break;
        const u = real(b, 'm_flULeftSrc'), v = real(b, 'm_flVTopSrc');
        const offset = floats(kv, get(b, 'm_offsets'), 4), range = floats(kv, get(b, 'm_ranges'), 4);
        if (u === undefined || v === undefined || !offset || !range) break;
        from.push({ at: [u, v], offset, range });
      }
      const x = whole(kv, get(r, 'm_nXLeftDst')), y = whole(kv, get(r, 'm_nYTopDst'));
      const w = real(r, 'm_flUWidthSrc'), h = real(r, 'm_flVHeightSrc');
      return x === undefined || y === undefined || w === undefined || h === undefined ? null : { to: [x, y], size: [w, h], from };
    };
    const f = new Face();
    f.width = whole(kv, get(kv.root, 'm_nWidth')) ?? 0;
    f.height = whole(kv, get(kv.root, 'm_nHeight')) ?? 0;
    f.picture = text(get(kv.root, 'm_pTextureAtlas'));
    f.controllers = list('m_FlexControllers').map((c) => text(get(c, 'm_szName')));
    f.shapes = list('m_morphDatas').map((s) => {
      const i = names.indexOf(text(get(s, 'm_name')));
      return { parts: items(get(s, 'm_morphRectDatas')).map(part).filter((p): p is Part => !!p), weight: i >= 0 ? weights[i] : [] };
    });
    return f;
  }

  /** How much of each shape shows, given a value for each controller. */
  weights(controls: number[]): number[] {
    return this.shapes.map((s) => runFlex(s.weight, controls) ?? 0);
  }

  /** The shapes added up, a row after another: first where the vertices go, then their normals. */
  moved(weights: number[], picture: Image): Moved {
    const n = this.width * this.height * 4;
    const out: Moved = [new Float32Array(n), new Float32Array(n)];
    const pixels = picture.mips[0];
    if (!pixels) return out;
    const round = (v: number) => Math.max(0, Math.round(v));
    this.shapes.forEach((shape, k) => {
      const weight = weights[k] ?? 0;
      if (weight === 0) return;
      for (const part of shape.parts) {
        const columns = round(part.size[0] * picture.width), rows = round(part.size[1] * picture.height);
        const starts = part.from.map((s) => [round(s.at[0] * picture.width), round(s.at[1] * picture.height)]);
        for (let y = 0; y < rows; y++) {
          for (let x = 0; x < Math.min(columns, Math.max(0, this.width - part.to[0])); x++) {
            const at = ((part.to[1] + y) * this.width + part.to[0] + x) * 4;
            if (at + 4 > n) continue;
            part.from.forEach((s, side) => {
              if (side > 1) return;
              const p = ((starts[side][1] + y) * picture.width + starts[side][0] + x) * 4;
              if (p + 4 > pixels.length) return;
              for (let i = 0; i < 4; i++) {
                const by = Math.fround(Math.fround(Math.fround(pixels[p + i] / 255) * s.range[i]) + s.offset[i]);
                out[side][at + i] = Math.fround(out[side][at + i] + Math.fround(by * weight));
              }
            });
          }
        }
      }
    });
    return out;
  }
}
