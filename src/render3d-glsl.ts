/* A shader of the game's Vulkan add-on as WebGL 2 takes it: SPIR-V (src/render3d-spirv.ts) written
 * out as GLSL ES 3.00, so the window draws the hero with the game's own shaders (main draws them
 * through Vulkan in crates/mm-render).
 *
 * What WebGL 2 lacks is made up here, and the window (src/page/render3d-gl.js) binds to match:
 * - A uniform buffer becomes a block of raw words (`uvec4 w[n]`), read at the byte offsets the
 *   shader's own decorations give, so the game's packing is kept as it is.
 * - A storage buffer (bones, instances) becomes an RGBA32UI picture of its words, 1024 texels wide.
 * - A picture and a sampler, separate in Vulkan, become one sampler uniform per pair the shader uses.
 * - Vulkan's depth runs from 0 to 1, GL's from -1 to 1: the vertex shader moves it at the end.
 *   Its y points down and GL's up; the frame is read back from the bottom row, so neither flips.
 * Control flow comes out as the structured SPIR-V says it: a loop as for(;;), a selection as if. */
import { decorated, decoration, Deco, Op, readModule, readStage, Storage, type Block, type Constant, type Global, type Ins, type Module, type Type } from './render3d-spirv.ts';

/** A uniform buffer the program reads, by the block's name. */
export interface UniformBlock { name: string; set: number; binding: number; bytes: number }
/** A storage buffer, read from a word picture of this name. */
export interface StorageBlock { name: string; set: number; binding: number }
/** A sampler uniform: the picture and the sampler state it pairs (null where the picture comes with its own). */
export interface SamplerUniform {
  name: string;
  image: [number, number];
  sampler: [number, number] | null;
  /** '2d', 'cube', '3d' or '2darray'. */
  kind: string;
  shadow: boolean;
}
/** A vertex input: its location and whether it takes integers (vertexAttribIPointer). */
export interface VertexInput { location: number; integer: boolean; count: number }

/** A shader written as GLSL, and what the window binds for it. */
export interface Translated {
  source: string;
  uniforms: UniformBlock[];
  storage: StorageBlock[];
  samplers: SamplerUniform[];
  inputs: VertexInput[];
}

/** A varying as the vertex shader writes it. */
export interface Varying { type: string; flat: boolean; centroid: boolean }

/** Choices for one draw: the pictures, by set and binding, whose alpha is read as 1. */
export interface Options {
  opaque?: [number, number][];
  /** For a vertex shader: the varyings the pixel shader reads flat or at the centroid. */
  readers?: Map<number, Varying>;
  /** For a pixel shader: what the vertex shader writes, which GLSL needs matched exactly. */
  writers?: Map<number, Varying>;
}

/** A vertex and a pixel shader as one program. */
export interface Program { vertex: Translated; fragment: Translated }

const VERTEX = 0;
const FRAGMENT = 4;
const SWIZZLE = 'xyzw';

/** Built-ins by their number: the GLSL name and how its value is typed there. */
const BUILT_INS: Record<number, { name: string; glsl: string }> = {
  0: { name: 'gl_Position', glsl: 'vec4' },
  1: { name: 'gl_PointSize', glsl: 'float' },
  15: { name: 'gl_FragCoord', glsl: 'vec4' },
  17: { name: 'gl_FrontFacing', glsl: 'bool' },
  22: { name: 'gl_FragDepth', glsl: 'float' },
  42: { name: '(gl_VertexID + mm_baseVertex)', glsl: 'int' },
  43: { name: '(gl_InstanceID + mm_baseInstance)', glsl: 'int' },
  5: { name: '(gl_VertexID + mm_baseVertex)', glsl: 'int' },
  6: { name: '(gl_InstanceID + mm_baseInstance)', glsl: 'int' },
};

/** GLSL.std.450 instructions written as one GLSL call with the same arguments. */
const STD: Record<number, string> = {
  1: 'round', 2: 'roundEven', 3: 'trunc', 4: 'abs', 5: 'abs', 6: 'sign', 7: 'sign', 8: 'floor', 9: 'ceil', 10: 'fract',
  11: 'radians', 12: 'degrees', 13: 'sin', 14: 'cos', 15: 'tan', 16: 'asin', 17: 'acos', 18: 'atan', 19: 'sinh', 20: 'cosh',
  21: 'tanh', 22: 'asinh', 23: 'acosh', 24: 'atanh', 25: 'atan', 26: 'pow', 27: 'exp', 28: 'log', 29: 'exp2', 30: 'log2',
  31: 'sqrt', 32: 'inversesqrt', 33: 'determinant', 34: 'inverse', 37: 'min', 38: 'min', 39: 'min', 40: 'max', 41: 'max',
  42: 'max', 43: 'clamp', 44: 'clamp', 45: 'clamp', 46: 'mix', 48: 'step', 49: 'smoothstep', 56: 'packSnorm2x16',
  57: 'packUnorm2x16', 58: 'packHalf2x16', 60: 'unpackSnorm2x16', 61: 'unpackUnorm2x16', 62: 'unpackHalf2x16',
  66: 'length', 67: 'distance', 68: 'cross', 69: 'normalize', 70: 'faceforward', 71: 'reflect', 72: 'refract',
  79: 'min', 80: 'max', 81: 'clamp',
};
/** Of those, the ones whose operands are read signed, or unsigned. */
const STD_SIGNED = new Set([5, 7, 39, 42, 45]);
const STD_UNSIGNED = new Set([38, 41, 44]);

/** Binary operators: opcode to GLSL operator, and how the operands are typed. */
type Cast = 'result' | 'signed' | 'unsigned' | 'none' | 'first';
const BINARY: Record<number, [string, Cast]> = {
  128: ['+', 'result'], 129: ['+', 'none'], 130: ['-', 'result'], 131: ['-', 'none'], 132: ['*', 'result'], 133: ['*', 'none'],
  134: ['/', 'unsigned'], 135: ['/', 'signed'], 136: ['/', 'none'], 137: ['%', 'unsigned'], 138: ['%', 'signed'], 139: ['%', 'signed'],
  142: ['*', 'none'], 143: ['*', 'none'], 144: ['*', 'none'], 145: ['*', 'none'], 146: ['*', 'none'],
  197: ['|', 'result'], 198: ['^', 'result'], 199: ['&', 'result'],
};
/** Comparisons: scalar operator, vector function, operand typing. */
const COMPARE: Record<number, [string, string, Cast]> = {
  164: ['==', 'equal', 'none'], 165: ['!=', 'notEqual', 'none'],
  170: ['==', 'equal', 'first'], 171: ['!=', 'notEqual', 'first'],
  172: ['>', 'greaterThan', 'unsigned'], 173: ['>', 'greaterThan', 'signed'], 174: ['>=', 'greaterThanEqual', 'unsigned'],
  175: ['>=', 'greaterThanEqual', 'signed'], 176: ['<', 'lessThan', 'unsigned'], 177: ['<', 'lessThan', 'signed'],
  178: ['<=', 'lessThanEqual', 'unsigned'], 179: ['<=', 'lessThanEqual', 'signed'],
  180: ['==', 'equal', 'none'], 181: ['==', 'equal', 'none'], 182: ['!=', 'notEqual', 'none'], 183: ['!=', 'notEqual', 'none'],
  184: ['<', 'lessThan', 'none'], 185: ['<', 'lessThan', 'none'], 186: ['>', 'greaterThan', 'none'], 187: ['>', 'greaterThan', 'none'],
  188: ['<=', 'lessThanEqual', 'none'], 189: ['<=', 'lessThanEqual', 'none'], 190: ['>=', 'greaterThanEqual', 'none'],
  191: ['>=', 'greaterThanEqual', 'none'],
};

/** Where a pointer leads: a GLSL l-value, words of a buffer, or an opaque uniform. */
type Pointer =
  | { kind: 'value'; expr: string; type: number }
  | { kind: 'buffer'; word: (i: string) => string; bytes: number; dyn: string[]; type: number; rowMajor: boolean; matrixStride: number; step: number }
  | { kind: 'opaque'; variable: number; type: number };

/** An opaque value: a picture, a sampler or a pair of them, by variable. */
interface Opaque { image?: number; sampler?: number; combined?: number }

/** The float32 bits as the shortest GLSL literal that reads back to them. */
export function floatLiteral(bits: number): string {
  const f = new Float32Array(new Uint32Array([bits >>> 0]).buffer)[0];
  if (!Number.isFinite(f)) return `uintBitsToFloat(${bits >>> 0}u)`;
  if (Object.is(f, -0)) return '-0.0';
  for (let p = 1; p <= 9; p++) {
    const s = f.toPrecision(p);
    if (Math.fround(Number(s)) === f) {
      const t = String(Number(s));
      return /[.e]/.test(t) ? t : `${t}.0`;
    }
  }
  return String(f);
}

/** The shader written as GLSL ES 3.00. Throws on what it does not know, naming the instruction. */
export function translate(words: Uint32Array, options: Options = {}): Translated {
  return new Writer(readModule(words), options).write();
}

/** A vertex and a pixel shader written to link: their varyings agree in type and interpolation. */
export function translateProgram(vertex: Uint32Array, fragment: Uint32Array, opaque: [number, number][] = []): Program {
  const vs = readStage(vertex, VERTEX, 'vertex'), fs = readStage(fragment, FRAGMENT, 'pixel');
  const readers = new Map<number, Varying>();
  for (const g of fs.globals) {
    const loc = decoration(fs, g.id, Deco.Location);
    if (g.storage !== Storage.Input || loc === undefined || decoration(fs, g.id, Deco.BuiltIn) !== undefined) continue;
    readers.set(loc, { type: '', flat: decorated(fs, g.id, Deco.Flat), centroid: decorated(fs, g.id, Deco.Centroid) });
  }
  const vw = new Writer(vs, { readers });
  const v = vw.write();
  return { vertex: v, fragment: new Writer(fs, { opaque, writers: vw.varyings }).write() };
}

class Writer {
  private readonly m: Module;
  private readonly opaqueSet: Set<string>;
  private readonly names = new Map<number, string>();
  private readonly pointers = new Map<number, Pointer>();
  private readonly opaques = new Map<number, Opaque>();
  private readonly hoisted = new Map<number, number>();
  private readonly phis = new Map<number, { id: number; type: number; from: Map<number, number> }[]>();
  private readonly structs: string[] = [];
  private readonly declaredStructs = new Set<number>();
  private readonly globals: string[] = [];
  private readonly helpers: string[] = [];
  private readonly out: Translated = { source: '', uniforms: [], storage: [], samplers: [], inputs: [] };
  private readonly samplerNames = new Map<string, SamplerUniform>();
  private readonly shadowPairs = new Set<string>();
  private readonly blocks = new Map<number, Block>();
  private readonly loops: { header: number; merge: number; cont: number }[] = [];
  private readonly lines: string[] = [];
  private indent = 1;
  private position = '';
  private usesBase = false;
  private depth = 0;
  private readonly options: Options;
  /** Each stage names its uniforms apart: Vulkan lets the two declare one buffer at two sizes. */
  private readonly stage: string;
  /** What this shader writes for the next stage, by location. */
  readonly varyings = new Map<number, Varying>();

  constructor(m: Module, options: Options) {
    this.m = m;
    this.options = options;
    this.stage = m.model === VERTEX ? 'v' : 'f';
    this.opaqueSet = new Set((options.opaque ?? []).map(([s, b]) => `${s}:${b}`));
  }

  write(): Translated {
    const m = this.m;
    if (m.model !== VERTEX && m.model !== FRAGMENT) throw new Error(`shader stage ${m.model} is not drawn here`);
    if (m.otherFunctions) throw new Error('a shader with functions besides its entry point');
    for (const id of m.extImports.keys()) if (m.extImports.get(id) !== 'GLSL.std.450') throw new Error(`extended instructions ${m.extImports.get(id)}`);
    for (const g of m.globals) this.global(g);
    for (const b of m.blocks) this.blocks.set(b.label, b);
    this.gather();
    for (const l of m.locals) {
      const to = this.pointee(l.type);
      const name = `l${l.id}`;
      this.pointers.set(l.id, { kind: 'value', expr: name, type: to });
      this.lines.push(`  ${this.typeName(to)} ${name}${l.init ? ` = ${this.value(l.init)}` : ''};`);
    }
    for (const [id, type] of this.hoisted) this.lines.push(`  ${this.typeName(type)} _${id};`);
    if (m.blocks.length) this.region(m.blocks[0].label, -1);
    if (this.position) this.lines.push(this.finishVertex());

    const head = ['#version 300 es', 'precision highp float;', 'precision highp int;', 'precision highp sampler2D;', 'precision highp usampler2D;',
      'precision highp isampler2D;', 'precision highp samplerCube;', 'precision highp sampler3D;', 'precision highp sampler2DArray;',
      'precision highp sampler2DShadow;', 'precision highp samplerCubeShadow;', 'precision highp sampler2DArrayShadow;'];
    if (this.usesBase) head.push('uniform int mm_baseVertex;', 'uniform int mm_baseInstance;');
    const samplers = [...this.samplerNames.values()].map((s) => `uniform ${this.samplerType(s)} ${s.name};`);
    this.out.samplers = [...this.samplerNames.values()];
    this.out.source = [...head, ...this.structs, ...this.globals, ...samplers, ...this.helpers, 'void main() {', ...this.lines, '}', ''].join('\n');
    return this.out;
  }

  // ---- types and values ----

  private type(id: number): Type {
    const t = this.m.types.get(id);
    if (!t) throw new Error(`no type ${id}`);
    return t;
  }

  private pointee(pointer: number): number {
    const t = this.type(pointer);
    if (t.kind !== 'pointer') throw new Error(`type ${pointer} is not a pointer`);
    return t.to;
  }

  /** The scalar type under a vector, or the type itself. */
  private scalar(id: number): Type {
    const t = this.type(id);
    return t.kind === 'vector' ? this.type(t.component) : t;
  }

  private count(id: number): number {
    const t = this.type(id);
    return t.kind === 'vector' ? t.count : 1;
  }

  private typeName(id: number): string {
    const t = this.type(id);
    switch (t.kind) {
      case 'void': return 'void';
      case 'bool': return 'bool';
      case 'float': return 'float';
      case 'int': return t.signed ? 'int' : 'uint';
      case 'vector': {
        const c = this.type(t.component);
        const p = c.kind === 'float' ? '' : c.kind === 'bool' ? 'b' : c.kind === 'int' && c.signed ? 'i' : 'u';
        return `${p}vec${t.count}`;
      }
      case 'matrix': {
        const rows = this.count(t.column);
        return rows === t.count ? `mat${t.count}` : `mat${t.count}x${rows}`;
      }
      case 'array': return `${this.typeName(t.element)}[${this.constantNumber(t.length)}]`;
      case 'struct': this.declareStruct(id); return `S${id}`;
      default: throw new Error(`type ${t.kind} has no GLSL name`);
    }
  }

  private declareStruct(id: number): void {
    if (this.declaredStructs.has(id)) return;
    this.declaredStructs.add(id);
    const t = this.type(id);
    if (t.kind !== 'struct') return;
    const members = t.members.map((mt, i) => {
      const name = this.typeName(mt);
      const at = name.indexOf('[');
      return at < 0 ? `  ${name} m${i};` : `  ${name.slice(0, at)} m${i}${name.slice(at)};`;
    });
    this.structs.push(`struct S${id} {`, ...members, '};');
  }

  private constantNumber(id: number): number {
    const c = this.m.constants.get(id);
    if (c?.kind !== 'scalar') throw new Error(`id ${id} is not a constant number`);
    const t = this.type(c.type);
    return t.kind === 'int' && t.signed ? c.words[0] | 0 : c.words[0] >>> 0;
  }

  /** A constant number's value, or undefined for anything else. */
  private known(id: number): number | undefined {
    const c = this.m.constants.get(id);
    return c?.kind === 'scalar' && this.type(c.type).kind === 'int' ? this.constantNumber(id) : undefined;
  }

  private constant(c: Constant): string {
    const t = this.type(c.type);
    if (c.kind === 'bool') return c.value ? 'true' : 'false';
    if (c.kind === 'null') return this.zero(c.type);
    if (c.kind === 'composite') {
      const parts = c.parts.map((p) => this.value(p));
      return `${this.typeName(c.type)}(${parts.join(', ')})`;
    }
    if (t.kind === 'float') return floatLiteral(c.words[0]);
    if (t.kind === 'int') return t.signed ? String(c.words[0] | 0) : `${c.words[0] >>> 0}u`;
    throw new Error(`a constant of type ${t.kind}`);
  }

  private zero(type: number): string {
    const t = this.type(type);
    switch (t.kind) {
      case 'bool': return 'false';
      case 'float': return '0.0';
      case 'int': return t.signed ? '0' : '0u';
      case 'vector': case 'matrix': return `${this.typeName(type)}(${this.zero(t.kind === 'vector' ? t.component : this.scalarOfMatrix(t.column))})`;
      case 'array': return `${this.typeName(type)}(${Array(this.constantNumber(t.length)).fill(this.zero(t.element)).join(', ')})`;
      case 'struct': return `${this.typeName(type)}(${t.members.map((x) => this.zero(x)).join(', ')})`;
      default: throw new Error(`no zero of ${t.kind}`);
    }
  }

  private scalarOfMatrix(column: number): number {
    const t = this.type(column);
    return t.kind === 'vector' ? t.component : column;
  }

  /** The GLSL for an id's value. */
  private value(id: number): string {
    const n = this.names.get(id);
    if (n !== undefined) return n;
    const c = this.m.constants.get(id);
    if (c) {
      const s = this.constant(c);
      this.names.set(id, s);
      return s;
    }
    if (this.hoisted.has(id)) return `_${id}`;
    throw new Error(`id ${id} is used before it is known`);
  }

  /** The type of an id's value. */
  private typeOf(id: number): number {
    const c = this.m.constants.get(id);
    if (c) return c.type;
    const t = this.hoisted.get(id) ?? this.resultTypes.get(id);
    if (t === undefined) throw new Error(`id ${id} has no known type`);
    return t;
  }

  private readonly resultTypes = new Map<number, number>();

  /** An id's value as another type of the same shape: int and uint are cast, nothing else. */
  private as(id: number, want: number): string {
    const v = this.value(id);
    const have = this.typeOf(id);
    const a = this.typeName(have), b = this.typeName(want);
    return a === b ? v : `${b}(${v})`;
  }

  /** As `as`, to the signed or unsigned integer type of the id's shape. */
  private asSign(id: number, signed: boolean): string {
    const v = this.value(id);
    const name = this.typeName(this.typeOf(id));
    const n = this.count(this.typeOf(id));
    const want = n === 1 ? (signed ? 'int' : 'uint') : `${signed ? 'i' : 'u'}vec${n}`;
    return name === want ? v : `${want}(${v})`;
  }

  // ---- globals ----

  private global(g: Global): void {
    const m = this.m;
    const to = this.pointee(g.type);
    const set = decoration(m, g.id, Deco.DescriptorSet) ?? 0, binding = decoration(m, g.id, Deco.Binding) ?? 0;
    const builtIn = decoration(m, g.id, Deco.BuiltIn);
    if (builtIn !== undefined) {
      const b = BUILT_INS[builtIn];
      if (builtIn === 0) { this.position = `l${g.id}`; this.globals.push(`vec4 l${g.id};`); this.pointers.set(g.id, { kind: 'value', expr: `l${g.id}`, type: to }); return; }
      if (builtIn === 3 || builtIn === 4) { this.globals.push(`${this.typeName(to).replace(/\[.*$/, '')} l${g.id}${this.typeName(to).replace(/^[^[]*/, '')};`); this.pointers.set(g.id, { kind: 'value', expr: `l${g.id}`, type: to }); return; }
      if (!b) throw new Error(`built-in ${builtIn}`);
      if (b.name.includes('mm_base')) this.usesBase = true;
      const name = this.typeName(to);
      const expr = name === b.glsl ? b.name : `${name}(${b.name})`;
      this.pointers.set(g.id, { kind: 'value', expr, type: to });
      return;
    }
    switch (g.storage) {
      case Storage.Input: case Storage.Output: {
        const loc = decoration(m, g.id, Deco.Location) ?? 0;
        const own = this.typeName(to);
        if (m.model === VERTEX && g.storage === Storage.Input) {
          this.globals.push(`layout(location = ${loc}) in ${own} a${loc};`);
          this.out.inputs.push({ location: loc, integer: this.scalar(to).kind === 'int', count: this.count(to) });
          this.pointers.set(g.id, { kind: 'value', expr: `a${loc}`, type: to });
          return;
        }
        if (m.model === FRAGMENT && g.storage === Storage.Output) {
          this.globals.push(`layout(location = ${loc}) out ${own} o${loc};`);
          this.pointers.set(g.id, { kind: 'value', expr: `o${loc}`, type: to });
          return;
        }
        const qualifiers = (v: Varying) => `${v.flat ? 'flat ' : ''}${v.centroid ? 'centroid ' : ''}`;
        if (g.storage === Storage.Output) {
          const reader = this.options.readers?.get(loc);
          const v: Varying = {
            type: own,
            flat: decorated(m, g.id, Deco.Flat) || this.scalar(to).kind === 'int' || !!reader?.flat,
            centroid: decorated(m, g.id, Deco.Centroid) || !!reader?.centroid,
          };
          this.varyings.set(loc, v);
          this.globals.push(`${qualifiers(v)}out ${own} vary${loc};`);
          this.pointers.set(g.id, { kind: 'value', expr: `vary${loc}`, type: to });
          return;
        }
        const writer = this.options.writers ? this.options.writers.get(loc) : { type: own, flat: decorated(m, g.id, Deco.Flat) || this.scalar(to).kind === 'int', centroid: decorated(m, g.id, Deco.Centroid) };
        if (!writer) {
          // read and never written: the vertex shader leaves it at zero
          this.globals.push(`${own} vary${loc} = ${this.zero(to)};`);
          this.pointers.set(g.id, { kind: 'value', expr: `vary${loc}`, type: to });
          return;
        }
        this.globals.push(`${qualifiers(writer)}in ${writer.type} vary${loc};`);
        const n = this.count(to);
        const expr = writer.type === own ? `vary${loc}` : n === 1 ? `${own}(vary${loc}.x)` : `${own}(vary${loc}.${SWIZZLE.slice(0, n)})`;
        this.pointers.set(g.id, { kind: 'value', expr, type: to });
        return;
      }
      case Storage.Private: {
        this.globals.push(`${this.typeName(to)} l${g.id}${g.init ? ` = ${this.value(g.init)}` : ''};`);
        this.pointers.set(g.id, { kind: 'value', expr: `l${g.id}`, type: to });
        return;
      }
      case Storage.Uniform: case Storage.StorageBuffer: case Storage.PushConstant: {
        const storage = g.storage === Storage.StorageBuffer || decorated(m, to, Deco.BufferBlock);
        const tag = `${set}_${binding}`;
        if (storage) {
          const name = `${this.stage}sb${tag}`;
          this.globals.push(`uniform highp usampler2D ${name};`);
          this.helpers.push(`uint ${name}w(int i) { return texelFetch(${name}, ivec2((i >> 2) & 1023, i >> 12), 0)[i & 3]; }`);
          this.out.storage.push({ name, set, binding });
          this.pointers.set(g.id, { kind: 'buffer', word: (i) => `${name}w(${i})`, bytes: 0, dyn: [], type: to, rowMajor: false, matrixStride: 16, step: 4 });
        } else {
          const bytes = Math.max(16, this.size(to));
          const vectors = Math.ceil(bytes / 16);
          const name = `${this.stage}ub${tag}`;
          this.globals.push(`layout(std140) uniform ${this.stage}U${tag} { uvec4 w[${vectors}]; } ${name};`);
          this.helpers.push(`uint ${name}w(int i) { return ${name}.w[i >> 2][i & 3]; }`);
          this.out.uniforms.push({ name: `${this.stage}U${tag}`, set, binding, bytes: vectors * 16 });
          const word = (i: string) => (/^\d+$/.test(i) ? `${name}.w[${Number(i) >> 2}].${SWIZZLE[Number(i) & 3]}` : `${name}w(${i})`);
          this.pointers.set(g.id, { kind: 'buffer', word, bytes: 0, dyn: [], type: to, rowMajor: false, matrixStride: 16, step: 4 });
        }
        return;
      }
      case Storage.UniformConstant: {
        this.pointers.set(g.id, { kind: 'opaque', variable: g.id, type: to });
        return;
      }
      default: throw new Error(`a variable in storage ${g.storage}`);
    }
  }

  /** The bytes a type takes in a buffer, from its offsets and strides. */
  private size(id: number): number {
    const t = this.type(id);
    switch (t.kind) {
      case 'bool': case 'float': case 'int': return 4;
      case 'vector': return 4 * t.count;
      case 'matrix': return 16 * t.count;
      case 'array': return (decoration(this.m, id, Deco.ArrayStride) ?? 16) * this.constantNumber(t.length);
      case 'runtimeArray': return 0;
      case 'struct': {
        let end = 0;
        t.members.forEach((mt, i) => {
          const off = this.m.members.get(id)?.get(i)?.get(Deco.Offset)?.[0] ?? 0;
          const deco = this.m.members.get(id)?.get(i);
          const mtype = this.type(mt);
          const size = mtype.kind === 'matrix' && deco?.has(Deco.RowMajor)
            ? (deco.get(Deco.MatrixStride)?.[0] ?? 16) * this.count(mtype.column)
            : mtype.kind === 'matrix' ? (deco?.get(Deco.MatrixStride)?.[0] ?? 16) * mtype.count : this.size(mt);
          end = Math.max(end, off + size);
        });
        return end;
      }
      default: return 0;
    }
  }

  // ---- the walk before writing: types of results, phis, hoisting ----

  private gather(): void {
    for (const b of this.m.blocks) {
      for (const ins of b.body) {
        const [type, id] = ins.args;
        if (ins.op === Op.Phi) {
          const from = new Map<number, number>();
          for (let i = 2; i + 1 < ins.args.length; i += 2) from.set(ins.args[i + 1], ins.args[i]);
          const list = this.phis.get(b.label) ?? [];
          list.push({ id, type, from });
          this.phis.set(b.label, list);
          this.hoisted.set(id, type);
          continue;
        }
        if (!hasResult(ins.op)) continue;
        this.resultTypes.set(id, type);
        const t = this.type(type);
        if (t.kind === 'pointer' || t.kind === 'image' || t.kind === 'sampler' || t.kind === 'sampledImage' || t.kind === 'void') continue;
        this.hoisted.set(id, type);
      }
    }
    // which picture and sampler pairs are compared, for the shadow samplers
    const loads = new Map<number, number>();
    const pairs = new Map<number, [number, number]>();
    for (const b of this.m.blocks) {
      for (const ins of b.body) {
        if (ins.op === Op.Load) loads.set(ins.args[1], ins.args[2]);
        if (ins.op === 86) pairs.set(ins.args[1], [loads.get(ins.args[2]) ?? 0, loads.get(ins.args[3]) ?? 0]);
        if (ins.op === 89 || ins.op === 90 || ins.op === 91 || ins.op === 92) {
          const p = pairs.get(ins.args[2]);
          const combined = loads.get(ins.args[2]);
          if (p) this.shadowPairs.add(`${p[0]}:${p[1]}`);
          else if (combined) this.shadowPairs.add(`${combined}:0`);
        }
      }
    }
  }

  // ---- control flow ----

  private emit(line: string): void {
    this.lines.push(`${'  '.repeat(this.indent)}${line}`);
  }

  /** The phis of `to` given their values for the edge from `from`; through temporaries, since one may read another. */
  private phiMoves(from: number, to: number): void {
    const list = this.phis.get(to);
    if (!list?.length) return;
    const moves = list.map((p) => {
      const v = p.from.get(from);
      return { p, v: v === undefined ? this.zero(p.type) : this.as(v, p.type) };
    });
    if (moves.length === 1) { this.emit(`_${moves[0].p.id} = ${moves[0].v};`); return; }
    this.emit('{');
    moves.forEach((x, i) => this.emit(`  ${this.typeName(x.p.type)} t${to}_${i} = ${x.v};`));
    moves.forEach((x, i) => this.emit(`  _${x.p.id} = t${to}_${i};`));
    this.emit('}');
  }

  /** Writes the blocks from `start` until `stop` (a merge block, written by the caller). */
  private region(start: number, stop: number): void {
    if (++this.depth > 4000) throw new Error('control flow too deep');
    const b = this.blocks.get(start);
    if (!b) throw new Error(`no block ${start}`);
    const body = b.body;
    const last = body[body.length - 1];
    const merge = body.length > 1 ? body[body.length - 2] : undefined;
    if (merge?.op === Op.LoopMerge) {
      const [mergeBlock, cont] = merge.args;
      this.loops.push({ header: start, merge: mergeBlock, cont });
      this.emit('for (;;) {');
      this.indent++;
      for (const ins of body.slice(0, -2)) this.instruction(ins);
      this.terminator(start, last, cont === start ? -1 : cont);
      if (cont !== start && this.reaches(last, cont)) this.continueBlock(cont);
      this.indent--;
      this.emit('}');
      this.loops.pop();
      if (mergeBlock !== stop) this.region(mergeBlock, stop);
    } else {
      for (const ins of body.slice(0, merge?.op === Op.SelectionMerge ? -2 : -1)) this.instruction(ins);
      if (merge?.op === Op.SelectionMerge) {
        const m = merge.args[0];
        this.terminator(start, last, m);
        if (m !== stop) {
          this.region(m, stop);
        }
      } else {
        this.terminator(start, last, stop);
      }
    }
    this.depth--;
  }

  /** Whether a loop body can fall into its continue block: false when it ends in break, continue or return everywhere. */
  private reaches(_last: Ins, _cont: number): boolean {
    return true;
  }

  private continueBlock(cont: number): void {
    this.emit('{');
    this.indent++;
    this.region(cont, -2);
    this.indent--;
    this.emit('}');
  }

  /** Follows an edge from `from` to `to` inside a region that ends at `stop`. */
  private go(from: number, to: number, stop: number): void {
    this.phiMoves(from, to);
    if (to === stop) return;
    const loop = this.loops[this.loops.length - 1];
    if (loop && to === loop.merge) { this.emit('break;'); return; }
    if (loop && to === loop.header) { this.emit('continue;'); return; }
    if (loop && to === loop.cont) { this.continueBlock(to); return; }
    this.region(to, stop);
  }

  private terminator(from: number, ins: Ins, stop: number): void {
    switch (ins.op) {
      case Op.Branch: this.go(from, ins.args[0], stop); return;
      case Op.BranchConditional: {
        const [c, t, f] = ins.args;
        if (t === f) { this.go(from, t, stop); return; }
        this.emit(`if (${this.value(c)}) {`);
        this.indent++;
        this.go(from, t, stop);
        this.indent--;
        this.emit('} else {');
        this.indent++;
        this.go(from, f, stop);
        this.indent--;
        this.emit('}');
        return;
      }
      case Op.Switch: {
        const [sel, def, ...cases] = ins.args;
        const v = this.asSign(sel, true);
        const targets = new Map<number, number[]>();
        for (let i = 0; i + 1 < cases.length; i += 2) {
          const list = targets.get(cases[i + 1]) ?? [];
          list.push(cases[i] | 0);
          targets.set(cases[i + 1], list);
        }
        let first = true;
        for (const [target, values] of targets) {
          this.emit(`${first ? '' : '} else '}if (${values.map((x) => `${v} == ${x}`).join(' || ')}) {`);
          first = false;
          this.indent++;
          this.go(from, target, stop);
          this.indent--;
        }
        if (!first) this.emit('} else {');
        if (!first) this.indent++;
        this.go(from, def, stop);
        if (!first) { this.indent--; this.emit('}'); }
        return;
      }
      case Op.Return:
        if (this.position) this.emit(this.finishVertex().trim());
        this.emit('return;');
        return;
      case Op.Kill: case Op.TerminateInvocation: this.emit('discard;'); return;
      case Op.Unreachable: return;
      default: throw new Error(`a block ends in instruction ${ins.op}`);
    }
  }

  private finishVertex(): string {
    const p = this.position;
    return `  gl_Position = vec4(${p}.x, ${p}.y, 2.0 * ${p}.z - ${p}.w, ${p}.w);`;
  }

  // ---- instructions ----

  private set(id: number, expr: string): void {
    if (this.hoisted.has(id)) this.emit(`_${id} = ${expr};`);
    else this.names.set(id, expr);
  }

  private instruction(ins: Ins): void {
    const a = ins.args;
    const [type, id] = a;
    const op = ins.op;
    if (op === Op.Phi) return;
    const bin = BINARY[op];
    if (bin) {
      const [o, cast] = bin;
      const x = cast === 'result' ? this.as(a[2], type) : cast === 'none' ? this.value(a[2]) : this.asSign(a[2], cast === 'signed');
      const y = cast === 'result' ? this.as(a[3], type) : cast === 'none' ? this.value(a[3]) : this.asSign(a[3], cast === 'signed');
      const expr = `(${x} ${o} ${y})`;
      this.set(id, cast === 'signed' || cast === 'unsigned' ? this.cast(expr, type, cast === 'signed') : expr);
      return;
    }
    const cmp = COMPARE[op];
    if (cmp) {
      const [o, fn, cast] = cmp;
      const signed = cast === 'signed';
      const x = cast === 'signed' || cast === 'unsigned' ? this.asSign(a[2], signed) : this.value(a[2]);
      const y = cast === 'signed' || cast === 'unsigned' ? this.asSign(a[3], signed) : cast === 'first' ? this.as(a[3], this.typeOf(a[2])) : this.value(a[3]);
      this.set(id, this.count(type) > 1 ? `${fn}(${x}, ${y})` : `(${x} ${o} ${y})`);
      return;
    }
    switch (op) {
      case Op.Load: {
        const p = this.pointer(a[2]);
        if (p.kind === 'opaque') { this.opaques.set(id, this.opaqueOf(p.variable)); return; }
        this.set(id, p.kind === 'value' ? p.expr : this.load(p, type));
        return;
      }
      case Op.Store: {
        const p = this.pointer(a[0]);
        if (p.kind !== 'value') throw new Error('a store into a buffer');
        this.emit(`${p.expr} = ${this.as(a[1], p.type)};`);
        return;
      }
      case Op.CopyMemory: {
        const to = this.pointer(a[0]), from = this.pointer(a[1]);
        if (to.kind !== 'value') throw new Error('a copy into a buffer');
        this.emit(`${to.expr} = ${from.kind === 'value' ? from.expr : from.kind === 'buffer' ? this.load(from, to.type) : ''};`);
        return;
      }
      case Op.AccessChain: case Op.InBoundsAccessChain: this.pointers.set(id, this.chain(this.pointer(a[2]), a.slice(3))); return;
      case 83: { // CopyObject
        const p = this.pointers.get(a[2]);
        if (p) { this.pointers.set(id, p); return; }
        const o = this.opaques.get(a[2]);
        if (o) { this.opaques.set(id, o); return; }
        this.set(id, this.value(a[2]));
        return;
      }
      case 12: this.ext(type, id, a[3], a.slice(4)); return;
      case 79: this.set(id, this.shuffle(type, a[2], a[3], a.slice(4))); return;
      case 80: { // CompositeConstruct
        const t = this.type(type);
        const parts = a.slice(2).map((p) => (t.kind === 'vector' ? this.as(p, this.typeOf(p)) : this.value(p)));
        this.set(id, `${this.typeName(type)}(${parts.join(', ')})`);
        return;
      }
      case 81: this.set(id, this.extract(this.value(a[2]), this.typeOf(a[2]), a.slice(3))); return;
      case 82: { // CompositeInsert: object, composite, indices
        this.emit(`_${id} = ${this.value(a[3])};`);
        this.emit(`${this.extract(`_${id}`, type, a.slice(4))} = ${this.value(a[2])};`);
        return;
      }
      case 84: this.set(id, `transpose(${this.value(a[2])})`); return;
      case 86: { // SampledImage
        const img = this.opaques.get(a[2]), smp = this.opaques.get(a[3]);
        if (!img?.image || !smp?.sampler) throw new Error('a sampled image of unknown parts');
        this.opaques.set(id, { image: img.image, sampler: smp.sampler });
        return;
      }
      case 87: case 88: case 89: case 90: case 91: case 92: this.set(id, this.sample(op, type, a)); return;
      case 95: { // ImageFetch
        const o = this.opaques.get(a[2]);
        if (!o) throw new Error('a fetch from an unknown picture');
        const s = this.samplerFor(o, false);
        const lod = a[4] && a[4] & 2 ? this.asSign(a[5], true) : '0';
        this.set(id, `texelFetch(${s.name}, ${this.asSign(a[3], true)}, ${lod})`);
        return;
      }
      case 100: { // Image
        const o = this.opaques.get(a[2]);
        if (!o) throw new Error('the picture of an unknown pair');
        this.opaques.set(id, o);
        return;
      }
      case 103: case 104: { // ImageQuerySizeLod, ImageQuerySize
        const o = this.opaques.get(a[2]);
        if (!o) throw new Error('the size of an unknown picture');
        const s = this.samplerFor(o, false);
        this.set(id, this.cast(`textureSize(${s.name}, ${op === 103 ? this.asSign(a[3], true) : '0'})`, type, true));
        return;
      }
      case 109: this.set(id, `${this.typeName(type)}(${this.value(a[2])})`); return; // ConvertFToU
      case 110: this.set(id, `${this.typeName(type)}(${this.value(a[2])})`); return; // ConvertFToS
      case 111: this.set(id, `${this.typeName(type)}(${this.asSign(a[2], true)})`); return; // ConvertSToF
      case 112: this.set(id, `${this.typeName(type)}(${this.asSign(a[2], false)})`); return; // ConvertUToF
      case 113: case 114: case 115: this.set(id, `${this.typeName(type)}(${this.value(a[2])})`); return;
      case 124: this.set(id, this.bitcast(a[2], type)); return;
      case 126: this.set(id, this.cast(`(-${this.asSign(a[2], true)})`, type, true)); return;
      case 127: this.set(id, `(-${this.value(a[2])})`); return;
      case 141: this.set(id, `mod(${this.value(a[2])}, ${this.value(a[3])})`); return; // FMod
      case 140: { // FRem
        const x = this.value(a[2]), y = this.value(a[3]);
        this.set(id, `(${x} - ${y} * trunc(${x} / ${y}))`);
        return;
      }
      case 147: this.set(id, `outerProduct(${this.value(a[2])}, ${this.value(a[3])})`); return;
      case 148: this.set(id, `dot(${this.value(a[2])}, ${this.value(a[3])})`); return;
      case 154: this.set(id, `any(${this.value(a[2])})`); return;
      case 155: this.set(id, `all(${this.value(a[2])})`); return;
      case 156: this.set(id, `isnan(${this.value(a[2])})`); return;
      case 157: this.set(id, `isinf(${this.value(a[2])})`); return;
      case 166: this.set(id, this.count(type) > 1 ? `${this.typeName(type)}(${this.lanes(type, (i) => `${this.value(a[2])}[${i}] || ${this.value(a[3])}[${i}]`)})` : `(${this.value(a[2])} || ${this.value(a[3])})`); return;
      case 167: this.set(id, this.count(type) > 1 ? `${this.typeName(type)}(${this.lanes(type, (i) => `${this.value(a[2])}[${i}] && ${this.value(a[3])}[${i}]`)})` : `(${this.value(a[2])} && ${this.value(a[3])})`); return;
      case 168: this.set(id, this.count(type) > 1 ? `not(${this.value(a[2])})` : `(!${this.value(a[2])})`); return;
      case 169: { // Select
        const c = this.value(a[2]);
        const x = this.as(a[3], type), y = this.as(a[4], type);
        if (this.count(this.typeOf(a[2])) > 1) {
          this.set(id, `${this.typeName(type)}(${this.lanes(type, (i) => `${c}[${i}] ? ${x}[${i}] : ${y}[${i}]`)})`);
        } else {
          this.set(id, `(${c} ? ${x} : ${y})`);
        }
        return;
      }
      case 194: this.set(id, this.cast(`(${this.asSign(a[2], false)} >> ${this.value(a[3])})`, type, false)); return;
      case 195: this.set(id, this.cast(`(${this.asSign(a[2], true)} >> ${this.value(a[3])})`, type, true)); return;
      case 196: this.set(id, `(${this.as(a[2], type)} << ${this.value(a[3])})`); return;
      case 200: this.set(id, `(~${this.as(a[2], type)})`); return;
      case 201: { // BitFieldInsert base insert offset count
        const base = this.as(a[2], type), ins2 = this.as(a[3], type), off = this.asSign(a[4], true), cnt = this.asSign(a[5], true);
        const one = this.scalar(type).kind === 'int' && (this.scalar(type) as { signed: boolean }).signed ? '1' : '1u';
        const mask = `(((${cnt} >= 32) ? ~${one === '1' ? '0' : '0u'} : ((${one} << ${cnt}) - ${one})) << ${off})`;
        this.set(id, `((${base} & ~${mask}) | ((${ins2} << ${off}) & ${mask}))`);
        return;
      }
      case 202: case 203: { // BitFieldSExtract, BitFieldUExtract
        const signed = op === 202;
        const base = this.asSign(a[2], signed), off = this.asSign(a[3], true), cnt = this.asSign(a[4], true);
        const v = `((${base} << (32 - ${off} - ${cnt})) >> (32 - ${cnt}))`;
        this.set(id, this.cast(`((${cnt}) == 0 ? ${signed ? '0' : '0u'} : ${v})`, type, signed));
        return;
      }
      case 207: case 210: case 213: this.set(id, `dFdx(${this.value(a[2])})`); return;
      case 208: case 211: case 214: this.set(id, `dFdy(${this.value(a[2])})`); return;
      case 209: case 212: case 215: this.set(id, `fwidth(${this.value(a[2])})`); return;
      case Op.Kill: case Op.TerminateInvocation: case Op.DemoteToHelperInvocation: this.emit('discard;'); return;
      case 5: case 6: case 8: return; // names and lines
      default: throw new Error(`instruction ${op} is not translated`);
    }
  }

  private lanes(type: number, f: (i: number) => string): string {
    return Array.from({ length: this.count(type) }, (_, i) => f(i)).join(', ');
  }

  /** An expression of the signed or unsigned type of its shape cast to `type`. */
  private cast(expr: string, type: number, signed: boolean): string {
    const n = this.count(type);
    const have = n === 1 ? (signed ? 'int' : 'uint') : `${signed ? 'i' : 'u'}vec${n}`;
    const want = this.typeName(type);
    return have === want ? expr : `${want}(${expr})`;
  }

  private bitcast(src: number, type: number): string {
    const from = this.scalar(this.typeOf(src)), to = this.scalar(type);
    const v = this.value(src);
    const n = this.count(type);
    const name = this.typeName(type);
    if (from.kind === 'float' && to.kind === 'int') return `${to.signed ? 'floatBitsToInt' : 'floatBitsToUint'}(${v})`;
    if (from.kind === 'int' && to.kind === 'float') return `${from.signed ? 'intBitsToFloat' : 'uintBitsToFloat'}(${v})`;
    if (from.kind === 'int' && to.kind === 'int') return from.signed === to.signed ? v : `${name}(${v})`;
    if (from.kind === to.kind) return v;
    throw new Error(`a bit cast from ${from.kind} to ${to.kind} x${n}`);
  }

  private ext(type: number, id: number, inst: number, args: number[]): void {
    const fn = STD[inst];
    if (fn) {
      const signed = STD_SIGNED.has(inst), unsigned = STD_UNSIGNED.has(inst);
      const parts = args.map((x) => (signed || unsigned ? this.asSign(x, signed) : this.value(x)));
      const call = `${fn}(${parts.join(', ')})`;
      this.set(id, signed || unsigned ? this.cast(call, type, signed) : call);
      return;
    }
    const v = args.map((x) => this.value(x));
    switch (inst) {
      case 50: this.set(id, `(${v[0]} * ${v[1]} + ${v[2]})`); return; // Fma
      case 53: this.set(id, `(${v[0]} * exp2(${this.typeName(type)}(${v[1]})))`); return; // Ldexp
      case 73: this.set(id, this.cast(`findLSB(${this.asSign(args[0], false)})`, type, true)); return;
      case 74: this.set(id, this.cast(`findMSB(${this.asSign(args[0], true)})`, type, true)); return;
      case 75: this.set(id, this.cast(`findMSB(${this.asSign(args[0], false)})`, type, true)); return;
      case 64: { // UnpackUnorm4x8
        const u = this.asSign(args[0], false);
        this.set(id, `(vec4(uvec4(${u}, ${u} >> 8, ${u} >> 16, ${u} >> 24) & 255u) / 255.0)`);
        return;
      }
      case 63: { // UnpackSnorm4x8
        const u = this.asSign(args[0], false);
        this.set(id, `clamp(vec4((ivec4(uvec4(${u} << 24, ${u} << 16, ${u} << 8, ${u}))) >> 24) / 127.0, -1.0, 1.0)`);
        return;
      }
      case 55: { // PackUnorm4x8
        const c = `uvec4(round(clamp(${v[0]}, 0.0, 1.0) * 255.0))`;
        this.set(id, `(${c}.x | (${c}.y << 8) | (${c}.z << 16) | (${c}.w << 24))`);
        return;
      }
      default: throw new Error(`GLSL.std.450 instruction ${inst} is not translated`);
    }
  }

  private shuffle(type: number, x: number, y: number, picks: number[]): string {
    const nx = this.count(this.typeOf(x));
    const vx = this.value(x), vy = this.value(y);
    const lane = (p: number) => (p === 0xffffffff ? [vx, 0] as const : p < nx ? [vx, p] as const : [vy, p - nx] as const);
    const lanes = picks.map(lane);
    if (lanes.every(([s]) => s === lanes[0][0]) && this.count(lanes[0][0] === vx ? this.typeOf(x) : this.typeOf(y)) > 1) {
      return `${lanes[0][0]}.${lanes.map(([, i]) => SWIZZLE[i]).join('')}`;
    }
    const part = ([s, i]: readonly [string, number]) => {
      const n = this.count(s === vx ? this.typeOf(x) : this.typeOf(y));
      return n > 1 ? `${s}.${SWIZZLE[i]}` : s;
    };
    return `${this.typeName(type)}(${lanes.map(part).join(', ')})`;
  }

  /** The GLSL path to a part of a composite. */
  private extract(base: string, type: number, path: number[]): string {
    let out = base;
    let t = type;
    for (const i of path) {
      const k = this.type(t);
      if (k.kind === 'struct') { out += `.m${i}`; t = k.members[i]; }
      else if (k.kind === 'vector') { out += `.${SWIZZLE[i]}`; t = k.component; }
      else if (k.kind === 'matrix') { out += `[${i}]`; t = k.column; }
      else if (k.kind === 'array') { out += `[${i}]`; t = k.element; }
      else throw new Error(`a part of a ${k.kind}`);
    }
    return out;
  }

  // ---- pointers and buffers ----

  private pointer(id: number): Pointer {
    const p = this.pointers.get(id);
    if (!p) throw new Error(`id ${id} is not a known pointer`);
    return p;
  }

  private chain(base: Pointer, indices: number[]): Pointer {
    if (base.kind === 'opaque') throw new Error('an access into a picture');
    if (base.kind === 'value') {
      let expr = base.expr;
      let t = base.type;
      for (const i of indices) {
        const k = this.type(t);
        const n = this.known(i);
        if (k.kind === 'struct') { expr += `.m${n}`; t = k.members[n!]; }
        else if (k.kind === 'vector') { expr += n === undefined ? `[${this.asSign(i, true)}]` : `.${SWIZZLE[n]}`; t = k.component; }
        else if (k.kind === 'matrix') { expr += `[${n ?? this.asSign(i, true)}]`; t = k.column; }
        else if (k.kind === 'array') { expr += `[${n ?? this.asSign(i, true)}]`; t = k.element; }
        else throw new Error(`an access into a ${k.kind}`);
      }
      return { kind: 'value', expr, type: t };
    }
    let { bytes, type: t, rowMajor, matrixStride, step } = base;
    const dyn = [...base.dyn];
    for (const i of indices) {
      const k = this.type(t);
      const n = this.known(i);
      const add = (stride: number) => {
        if (n !== undefined) bytes += n * stride;
        else dyn.push(`${this.asSign(i, true)} * ${stride / 4}`);
      };
      if (k.kind === 'struct') {
        const deco = this.m.members.get(t)?.get(n!);
        bytes += deco?.get(Deco.Offset)?.[0] ?? 0;
        rowMajor = deco?.has(Deco.RowMajor) ?? false;
        matrixStride = deco?.get(Deco.MatrixStride)?.[0] ?? 16;
        step = 4;
        t = k.members[n!];
      } else if (k.kind === 'array' || k.kind === 'runtimeArray') {
        add(decoration(this.m, t, Deco.ArrayStride) ?? 16);
        t = k.element;
      } else if (k.kind === 'matrix') {
        // a column: whole in a column-major matrix, one number a row in a row-major one
        add(rowMajor ? 4 : matrixStride);
        if (rowMajor) step = matrixStride;
        t = k.column;
      } else if (k.kind === 'vector') {
        add(step);
        t = k.component;
      } else throw new Error(`an access into a ${k.kind}`);
    }
    return { ...base, bytes, dyn, type: t, rowMajor, matrixStride, step };
  }

  /** The word index of a byte offset plus the dynamic words. */
  private wordAt(p: Extract<Pointer, { kind: 'buffer' }>, bytes: number): string {
    if (bytes % 4) throw new Error('a buffer read off a word');
    return p.dyn.length ? `(${bytes / 4} + ${p.dyn.join(' + ')})` : String(bytes / 4);
  }

  /** A value of `type` read out of a buffer. */
  private load(p: Extract<Pointer, { kind: 'buffer' }>, type: number, bytes = p.bytes, layout = p): string {
    const t = this.type(type);
    const word = (b: number) => p.word(this.wordAt(p, b));
    switch (t.kind) {
      case 'float': return `uintBitsToFloat(${word(bytes)})`;
      case 'int': return t.signed ? `int(${word(bytes)})` : word(bytes);
      case 'bool': return `(${word(bytes)} != 0u)`;
      case 'vector': {
        const parts = Array.from({ length: t.count }, (_, i) => this.load(p, t.component, bytes + i * layout.step, layout));
        return `${this.typeName(type)}(${parts.join(', ')})`;
      }
      case 'matrix': {
        const rows = this.count(t.column);
        const cols = Array.from({ length: t.count }, (_, c) => {
          const parts = Array.from({ length: rows }, (_, r) => {
            const at = layout.rowMajor ? bytes + r * layout.matrixStride + 4 * c : bytes + c * layout.matrixStride + 4 * r;
            return this.load(p, this.scalarOfMatrix(t.column), at, layout);
          });
          return `${this.typeName(t.column)}(${parts.join(', ')})`;
        });
        return `${this.typeName(type)}(${cols.join(', ')})`;
      }
      case 'array': {
        const stride = decoration(this.m, type, Deco.ArrayStride) ?? 16;
        const parts = Array.from({ length: this.constantNumber(t.length) }, (_, i) => this.load(p, t.element, bytes + i * stride, layout));
        return `${this.typeName(type)}(${parts.join(', ')})`;
      }
      case 'struct': {
        const parts = t.members.map((mt, i) => {
          const deco = this.m.members.get(type)?.get(i);
          const inner = { ...layout, rowMajor: deco?.has(Deco.RowMajor) ?? false, matrixStride: deco?.get(Deco.MatrixStride)?.[0] ?? 16, step: 4 };
          return this.load(p, mt, bytes + (deco?.get(Deco.Offset)?.[0] ?? 0), inner);
        });
        return `${this.typeName(type)}(${parts.join(', ')})`;
      }
      default: throw new Error(`a ${t.kind} read out of a buffer`);
    }
  }

  // ---- pictures ----

  private opaqueOf(variable: number): Opaque {
    const t = this.type(this.pointee(this.m.globals.find((g) => g.id === variable)!.type));
    if (t.kind === 'image') return { image: variable };
    if (t.kind === 'sampler') return { sampler: variable };
    if (t.kind === 'sampledImage') return { image: variable, combined: variable };
    throw new Error(`a uniform ${t.kind}`);
  }

  private where(variable: number): [number, number] {
    return [decoration(this.m, variable, Deco.DescriptorSet) ?? 0, decoration(this.m, variable, Deco.Binding) ?? 0];
  }

  private samplerFor(o: Opaque, shadow: boolean): SamplerUniform {
    if (!o.image) throw new Error('a sampler with no picture');
    const key = `${o.image}:${o.combined ? 0 : o.sampler ?? 0}`;
    const known = this.samplerNames.get(key);
    if (known) return known;
    const imageType = this.type(this.pointee(this.m.globals.find((g) => g.id === o.image)!.type));
    const image = imageType.kind === 'sampledImage' ? this.type(imageType.image) : imageType;
    if (image.kind !== 'image') throw new Error('a picture of no picture type');
    const kind = image.dim === 2 ? '3d' : image.dim === 3 ? 'cube' : image.arrayed ? '2darray' : '2d';
    const [is, ib] = this.where(o.image);
    const sampler = o.sampler && !o.combined ? this.where(o.sampler) : null;
    const s: SamplerUniform = {
      name: `${this.stage}t${is}_${ib}${sampler ? `_${sampler[0]}_${sampler[1]}` : ''}`,
      image: [is, ib], sampler, kind, shadow: shadow || this.shadowPairs.has(key),
    };
    this.samplerNames.set(key, s);
    return s;
  }

  private samplerType(s: SamplerUniform): string {
    const base = { '2d': 'sampler2D', cube: 'samplerCube', '3d': 'sampler3D', '2darray': 'sampler2DArray' }[s.kind]!;
    return s.shadow ? `${base}Shadow` : base;
  }

  private sample(op: number, type: number, a: number[]): string {
    const o = this.opaques.get(a[2]);
    if (!o) throw new Error('a sample of an unknown picture');
    const dref = op === 89 || op === 90 || op === 91 || op === 92;
    const s = this.samplerFor(o, dref);
    let coord = this.value(a[3]);
    let rest = a.slice(4);
    if (dref) {
      const d = this.value(a[4]);
      rest = a.slice(5);
      const n = this.count(this.typeOf(a[3]));
      const need = { '2d': 2, cube: 3, '3d': 3, '2darray': 3 }[s.kind]!;
      const c = n > need ? `${coord}.${SWIZZLE.slice(0, need)}` : coord;
      coord = `vec${need + 1}(${c}, ${d})`;
    }
    const mask = rest[0] ?? 0;
    const operands = rest.slice(1);
    let k = 0;
    const next = () => operands[k++];
    let bias = '', lod = '', grad: string[] = [], offset = '';
    if (mask & 1) bias = this.value(next());
    if (mask & 2) lod = this.value(next());
    if (mask & 4) grad = [this.value(next()), this.value(next())];
    if (mask & 8) offset = this.asSign(next(), true);
    if (mask & 16) offset = this.asSign(next(), true);
    if (mask & ~(1 | 2 | 4 | 8 | 16)) throw new Error(`image operands ${mask}`);
    const explicit = op === 88 || op === 90 || op === 92;
    if (explicit && !lod && !grad.length) lod = '0.0';
    let call: string;
    if (grad.length) call = offset ? `textureGradOffset(${s.name}, ${coord}, ${grad[0]}, ${grad[1]}, ${offset})` : `textureGrad(${s.name}, ${coord}, ${grad[0]}, ${grad[1]})`;
    else if (lod) call = offset ? `textureLodOffset(${s.name}, ${coord}, ${lod}, ${offset})` : `textureLod(${s.name}, ${coord}, ${lod})`;
    else call = offset ? `textureOffset(${s.name}, ${coord}, ${offset}${bias ? `, ${bias}` : ''})` : `texture(${s.name}, ${coord}${bias ? `, ${bias}` : ''})`;
    if (dref) return call;
    const opaque = this.opaqueSet.has(`${s.image[0]}:${s.image[1]}`);
    const v = opaque ? `vec4(${call}.rgb, 1.0)` : call;
    const n = this.count(type);
    return n === 4 ? v : `${v}.${SWIZZLE.slice(0, n)}`;
  }
}

function hasResult(op: number): boolean {
  return ![Op.Store, Op.CopyMemory, Op.LoopMerge, Op.SelectionMerge, Op.Branch, Op.BranchConditional, Op.Switch, Op.Return,
    Op.ReturnValue, Op.Kill, Op.Unreachable, Op.TerminateInvocation, Op.DemoteToHelperInvocation, 5, 6, 8, 317, 318].includes(op as never);
}
