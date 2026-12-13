/* The small programs that work out a shader's constants from a material's parameters: rotate the
 * texture coordinates, take a colour out of sRGB, prefer what the game's code supplies (main's
 * mm-render expression.rs).
 *
 * A program is bytes for a stack machine; every value on the stack is four floats. The opcode
 * numbers are the ones ValveResourceFormat's VfxEval.cs lists. Values are rounded to float32 as
 * main's are. */

/** Four floats. */
export type Value = [number, number, number, number];

/** What a program can read. Names are hashed (src/material.ts attributeToken). */
export interface Inputs {
  /** A parameter of the material, or the shader's default for it. */
  parameter(token: number): Value | undefined;
  /** A value the game's code supplies while it runs; undefined when nobody did. */
  attribute(token: number): Value | undefined;
  /** A material switch (`F_...`) by its place in the shader's list. */
  feature(index: number): number;
  time?(): number;
}

const f = Math.fround;
const map = (a: Value, fn: (v: number) => number): Value => [f(fn(a[0])), f(fn(a[1])), f(fn(a[2])), f(fn(a[3]))];
const zip = (a: Value, b: Value, fn: (x: number, y: number) => number): Value => [f(fn(a[0], b[0])), f(fn(a[1], b[1])), f(fn(a[2], b[2])), f(fn(a[3], b[3]))];
const dot = (a: Value, b: Value, n: number): Value => {
  let s = 0;
  for (let i = 0; i < n; i++) s = f(s + f(a[i] * b[i]));
  return [s, s, s, s];
};
const truth = (v: boolean) => (v ? 1 : 0);

/** sRGB to linear light, as the game's shaders take colours. */
export function srgbToLinear(v: number): number {
  return f(v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
}

function linearToSrgb(v: number): number {
  return f(v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055);
}

class Machine {
  readonly stack: Value[] = [];
  readonly locals: Value[] = Array.from({ length: 256 }, () => [0, 0, 0, 0] as Value);

  pop(): Value {
    const v = this.stack.pop();
    if (!v) throw new Error('an expression took more values than it had');
    return v;
  }

  one(fn: (v: number) => number): void {
    this.stack.push(map(this.pop(), fn));
  }

  two(fn: (a: number, b: number) => number): void {
    const b = this.pop(), a = this.pop();
    this.stack.push(zip(a, b, fn));
  }

  call(fn: number, time: number): void {
    switch (fn) {
      case 0x00: return this.one(Math.sin);
      case 0x01: return this.one(Math.cos);
      case 0x02: return this.one(Math.tan);
      case 0x03: return this.one((v) => v - Math.floor(v));
      case 0x04: return this.one(Math.floor);
      case 0x05: return this.one(Math.ceil);
      case 0x06: return this.one((v) => Math.min(Math.max(v, 0), 1));
      case 0x07: {
        const high = this.pop(), low = this.pop(), v = this.pop();
        this.stack.push(v.map((x, i) => Math.min(Math.max(x, low[i]), high[i])) as Value);
        return;
      }
      case 0x08: {
        const t = this.pop(), b = this.pop(), a = this.pop();
        this.stack.push(a.map((x, i) => f(x + f(f(b[i] - x) * t[i]))) as Value);
        return;
      }
      case 0x09: case 0x0a: case 0x0b: {
        const b = this.pop(), a = this.pop();
        this.stack.push(dot(a, b, 4 - (fn - 0x09)));
        return;
      }
      case 0x0c: return this.one(Math.log);
      case 0x0d: return this.one(Math.log2);
      case 0x0e: return this.one(Math.log10);
      case 0x0f: return this.one(Math.exp);
      case 0x10: return this.one((v) => 2 ** v);
      case 0x11: return this.one(Math.sqrt);
      case 0x12: return this.one((v) => 1 / f(Math.sqrt(v)));
      case 0x13: return this.one((v) => (v === 0 ? 0 : Math.sign(v)));
      case 0x14: return this.one(Math.abs);
      case 0x15: return this.two((a, b) => a ** b);
      case 0x16: return this.two((edge, v) => truth(v >= edge));
      case 0x18: case 0x19: case 0x1a: {
        // float4, float3, float2: one component from each value
        const made: Value = [0, 0, 0, 0];
        for (let i = 4 - (fn - 0x18) - 1; i >= 0; i--) made[i] = this.pop()[0];
        this.stack.push(made);
        return;
      }
      case 0x1b: this.stack.push([f(time), f(time), f(time), f(time)]); return;
      case 0x1c: return this.two(Math.min);
      case 0x1d: return this.two(Math.max);
      case 0x1e: return this.one(linearToSrgb);
      case 0x1f: return this.one(srgbToLinear);
      case 0x21: {
        const a = this.pop();
        const length = f(Math.sqrt(dot(a, a, 3)[0]));
        this.stack.push(map(a, (v) => (length > 0 ? v / length : 0)));
        return;
      }
      case 0x22: {
        const a = this.pop();
        this.stack.push(map(dot(a, a, 3), Math.sqrt));
        return;
      }
      case 0x23: return this.one((v) => v * v);
      default: throw new Error(`an expression calls function 0x${fn.toString(16)}, which is not known here yet`);
    }
  }
}

/** The program's answer. A shorter vector leaves the rest of the four at whatever it was made of. */
export function evaluate(code: Buffer, inputs: Inputs): Value {
  const m = new Machine();
  let at = 0;
  const bytes = (from: number, n: number) => {
    if (at + from + n > code.length) throw new Error('an expression is cut short');
    return code.subarray(at + from, at + from + n);
  };
  const word = (from: number) => bytes(from, 2).readUInt16LE(0);
  const token = () => bytes(1, 4).readUInt32LE(0);
  // a program jumps forward only; one that does not is broken, and this stops it
  for (let step = 0; step < Math.max(1, code.length) * 2; step++) {
    if (at >= code.length) break;
    const op = code[at];
    let next = at + 1;
    switch (op) {
      case 0x00: return m.pop();
      case 0x02: next = word(1); break;
      case 0x04: next = word(m.pop()[0] !== 0 ? 1 : 3); break;
      case 0x06: m.call(bytes(1, 2)[0], inputs.time?.() ?? 0); next = at + 3; break;
      case 0x07: { const v = bytes(1, 4).readFloatLE(0); m.stack.push([v, v, v, v]); next = at + 5; break; }
      case 0x08: m.locals[bytes(1, 1)[0]] = m.pop(); next = at + 2; break;
      case 0x09: m.stack.push(m.locals[bytes(1, 1)[0]]); next = at + 2; break;
      case 0x0c: m.one((v) => truth(v === 0)); break;
      case 0x0d: m.two((a, b) => truth(a === b)); break;
      case 0x0e: m.two((a, b) => truth(a !== b)); break;
      case 0x0f: m.two((a, b) => truth(a > b)); break;
      case 0x10: m.two((a, b) => truth(a >= b)); break;
      case 0x11: m.two((a, b) => truth(a < b)); break;
      case 0x12: m.two((a, b) => truth(a <= b)); break;
      case 0x13: m.two((a, b) => a + b); break;
      case 0x14: m.two((a, b) => a - b); break;
      case 0x15: m.two((a, b) => a * b); break;
      case 0x16: m.two((a, b) => a / b); break;
      case 0x17: m.two((a, b) => a % b); break;
      case 0x18: m.one((v) => -v); break;
      case 0x19: m.stack.push(inputs.attribute(token()) ?? [0, 0, 0, 0]); next = at + 5; break;
      case 0x1a: { const v = inputs.feature(bytes(1, 1)[0]); m.stack.push([v, v, v, v]); next = at + 2; break; }
      case 0x1d: {
        const name = token();
        const v = inputs.parameter(name);
        if (!v) throw new Error(`an expression reads parameter 0x${name.toString(16)}, which the shader does not list`);
        m.stack.push(v);
        next = at + 5;
        break;
      }
      case 0x1e: {
        const order = bytes(1, 1)[0], a = m.pop();
        m.stack.push([0, 1, 2, 3].map((i) => a[(order >> (2 * i)) & 3]) as Value);
        next = at + 2;
        break;
      }
      case 0x1f: { const v = truth(inputs.attribute(token()) !== undefined); m.stack.push([v, v, v, v]); next = at + 5; break; }
      default: throw new Error(`an expression has opcode 0x${op.toString(16)}, which is not known here yet`);
    }
    at = next;
  }
  throw new Error('an expression never returns');
}
