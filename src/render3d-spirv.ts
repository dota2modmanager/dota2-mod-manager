/* A compiled shader read: its types, constants, decorations, variables and the blocks of its entry
 * point, and what it says of itself (main's mm-render spirv.rs): entry point, the places of its
 * vertex inputs and the shapes of the pictures it reads. src/render3d-glsl.ts turns it into GLSL. */

/** The opcodes this reader and the translator name. */
export const Op = {
  Undef: 1, Name: 5, ExtInstImport: 11, ExtInst: 12, EntryPoint: 15, ExecutionMode: 16,
  TypeVoid: 19, TypeBool: 20, TypeInt: 21, TypeFloat: 22, TypeVector: 23, TypeMatrix: 24, TypeImage: 25, TypeSampler: 26,
  TypeSampledImage: 27, TypeArray: 28, TypeRuntimeArray: 29, TypeStruct: 30, TypePointer: 32, TypeFunction: 33,
  ConstantTrue: 41, ConstantFalse: 42, Constant: 43, ConstantComposite: 44, ConstantNull: 46,
  SpecConstantTrue: 48, SpecConstantFalse: 49, SpecConstant: 50, SpecConstantComposite: 51,
  Function: 54, FunctionParameter: 55, FunctionEnd: 56, FunctionCall: 57, Variable: 59, Load: 61, Store: 62, CopyMemory: 63,
  AccessChain: 65, InBoundsAccessChain: 66, Decorate: 71, MemberDecorate: 72,
  Label: 248, Phi: 245, LoopMerge: 246, SelectionMerge: 247, Branch: 249, BranchConditional: 250, Switch: 251,
  Kill: 252, Return: 253, ReturnValue: 254, Unreachable: 255, TerminateInvocation: 4416, DemoteToHelperInvocation: 5380,
} as const;

/** Storage classes by their number. */
export const Storage = { UniformConstant: 0, Input: 1, Uniform: 2, Output: 3, Private: 6, Function: 7, PushConstant: 9, StorageBuffer: 12 } as const;

/** Decorations by their number. */
export const Deco = {
  RelaxedPrecision: 0, Block: 2, BufferBlock: 3, RowMajor: 4, ColMajor: 5, ArrayStride: 6, MatrixStride: 7, BuiltIn: 11,
  NoPerspective: 13, Flat: 14, Centroid: 16, Location: 30, Binding: 33, DescriptorSet: 34, Offset: 35,
} as const;

/** A type, as the module declares it. */
export type Type =
  | { kind: 'void' } | { kind: 'bool' } | { kind: 'sampler' } | { kind: 'function' }
  | { kind: 'int'; signed: boolean; width: number }
  | { kind: 'float'; width: number }
  | { kind: 'vector'; component: number; count: number }
  | { kind: 'matrix'; column: number; count: number }
  | { kind: 'image'; sampled: number; dim: number; depth: number; arrayed: boolean; multisampled: boolean }
  | { kind: 'sampledImage'; image: number }
  | { kind: 'array'; element: number; length: number }
  | { kind: 'runtimeArray'; element: number }
  | { kind: 'struct'; members: number[] }
  | { kind: 'pointer'; storage: number; to: number };

/** A constant: scalar bits, the parts of a composite, or zero. */
export type Constant =
  | { kind: 'scalar'; type: number; words: number[] }
  | { kind: 'bool'; type: number; value: boolean }
  | { kind: 'composite'; type: number; parts: number[] }
  | { kind: 'null'; type: number };

/** One instruction in a function: opcode and the words after its head. */
export interface Ins { op: number; args: number[] }

/** A block of the entry point: its label, its instructions with the merge and branch last. */
export interface Block { label: number; body: Ins[] }

/** A global variable. */
export interface Global { id: number; type: number; storage: number; init?: number }

/** What a variable is drawn from: a picture's shape. A volume says one slice. */
export type Shape = 'flat' | 'cube' | 'volume';

/** A shader module read. */
export interface Module {
  /** Vertex 0, fragment 4. */
  model: number;
  entry: string;
  entryId: number;
  types: Map<number, Type>;
  constants: Map<number, Constant>;
  decorations: Map<number, Map<number, number[]>>;
  members: Map<number, Map<number, Map<number, number[]>>>;
  globals: Global[];
  extImports: Map<number, string>;
  /** The entry point's local variables, then its blocks in the order of the file. */
  locals: Global[];
  blocks: Block[];
  /** Ids of functions other than the entry point: the translator takes none. */
  otherFunctions: number;
}

const text = (words: number[]) => {
  const bytes: number[] = [];
  for (const w of words) for (let i = 0; i < 4; i++) bytes.push((w >>> (8 * i)) & 0xff);
  const end = bytes.indexOf(0);
  return Buffer.from(end < 0 ? bytes : bytes.slice(0, end)).toString('utf8');
};

/** One stage of a program, read: an error when the words are not SPIR-V, have no entry point with
 *  code (a module cut short before it once came out as an empty shader that drew nothing), or are of
 *  another stage than `model`. */
export function readStage(words: Uint32Array, model: number, what: string): Module {
  if (words[0] !== 0x07230203) throw new Error(`the ${what} shader is not SPIR-V`);
  const m = readModule(words);
  if (!m.entryId || !m.blocks.length) throw new Error(`the ${what} shader has no entry point`);
  if (m.model !== model) throw new Error(`the ${what} shader is of stage ${m.model}`);
  return m;
}

/** The words of a module, read. A shader cut short says what it had time to say. */
export function readModule(words: Uint32Array): Module {
  const m: Module = {
    model: 0, entry: '', entryId: 0, types: new Map(), constants: new Map(), decorations: new Map(), members: new Map(),
    globals: [], extImports: new Map(), locals: [], blocks: [], otherFunctions: 0,
  };
  let fn = 0;
  let block: Block | null = null;
  for (let at = 5; at < words.length;) {
    const head = words[at];
    const size = Math.max(1, head >>> 16);
    if (at + size > words.length) break;
    const op = head & 0xffff;
    const a = Array.from(words.subarray(at + 1, at + size));
    at += size;
    if (fn) {
      if (op === Op.FunctionEnd) { fn = 0; block = null; continue; }
      if (fn !== m.entryId) continue;
      if (op === Op.Label) { block = { label: a[0], body: [] }; m.blocks.push(block); continue; }
      if (op === Op.Variable && !block) { m.locals.push({ type: a[0], id: a[1], storage: a[2], init: a[3] }); continue; }
      if (op === Op.Variable && block && m.blocks[0] === block) { m.locals.push({ type: a[0], id: a[1], storage: a[2], init: a[3] }); continue; }
      block?.body.push({ op, args: a });
      continue;
    }
    switch (op) {
      case Op.EntryPoint: m.model = a[0]; m.entryId = a[1]; m.entry = text(a.slice(2)); break;
      case Op.ExtInstImport: m.extImports.set(a[0], text(a.slice(1))); break;
      case Op.Decorate: {
        const d = m.decorations.get(a[0]) ?? new Map<number, number[]>();
        d.set(a[1], a.slice(2));
        m.decorations.set(a[0], d);
        break;
      }
      case Op.MemberDecorate: {
        const s = m.members.get(a[0]) ?? new Map<number, Map<number, number[]>>();
        const d = s.get(a[1]) ?? new Map<number, number[]>();
        d.set(a[2], a.slice(3));
        s.set(a[1], d);
        m.members.set(a[0], s);
        break;
      }
      case Op.TypeVoid: m.types.set(a[0], { kind: 'void' }); break;
      case Op.TypeBool: m.types.set(a[0], { kind: 'bool' }); break;
      case Op.TypeInt: m.types.set(a[0], { kind: 'int', width: a[1], signed: a[2] === 1 }); break;
      case Op.TypeFloat: m.types.set(a[0], { kind: 'float', width: a[1] }); break;
      case Op.TypeVector: m.types.set(a[0], { kind: 'vector', component: a[1], count: a[2] }); break;
      case Op.TypeMatrix: m.types.set(a[0], { kind: 'matrix', column: a[1], count: a[2] }); break;
      case Op.TypeImage: m.types.set(a[0], { kind: 'image', sampled: a[1], dim: a[2], depth: a[3], arrayed: a[4] === 1, multisampled: a[5] === 1 }); break;
      case Op.TypeSampler: m.types.set(a[0], { kind: 'sampler' }); break;
      case Op.TypeSampledImage: m.types.set(a[0], { kind: 'sampledImage', image: a[1] }); break;
      case Op.TypeArray: m.types.set(a[0], { kind: 'array', element: a[1], length: a[2] }); break;
      case Op.TypeRuntimeArray: m.types.set(a[0], { kind: 'runtimeArray', element: a[1] }); break;
      case Op.TypeStruct: m.types.set(a[0], { kind: 'struct', members: a.slice(1) }); break;
      case Op.TypePointer: m.types.set(a[0], { kind: 'pointer', storage: a[1], to: a[2] }); break;
      case Op.TypeFunction: m.types.set(a[0], { kind: 'function' }); break;
      case Op.ConstantTrue: case Op.SpecConstantTrue: m.constants.set(a[1], { kind: 'bool', type: a[0], value: true }); break;
      case Op.ConstantFalse: case Op.SpecConstantFalse: m.constants.set(a[1], { kind: 'bool', type: a[0], value: false }); break;
      case Op.Constant: case Op.SpecConstant: m.constants.set(a[1], { kind: 'scalar', type: a[0], words: a.slice(2) }); break;
      case Op.ConstantComposite: case Op.SpecConstantComposite: m.constants.set(a[1], { kind: 'composite', type: a[0], parts: a.slice(2) }); break;
      case Op.ConstantNull: case Op.Undef: m.constants.set(a[1], { kind: 'null', type: a[0] }); break;
      case Op.Variable: m.globals.push({ type: a[0], id: a[1], storage: a[2], init: a[3] }); break;
      case Op.Function:
        fn = a[1];
        if (fn !== m.entryId) m.otherFunctions++;
        break;
      default:
    }
  }
  return m;
}

/** A decoration's first word, if the id has it. */
export function decoration(m: Module, id: number, deco: number): number | undefined {
  return m.decorations.get(id)?.get(deco)?.[0];
}

/** Whether the id has the decoration. */
export function decorated(m: Module, id: number, deco: number): boolean {
  return m.decorations.get(id)?.has(deco) ?? false;
}

/** What a compiled shader says of itself. */
export interface Interface {
  entry: string;
  /** The locations of the inputs, the lowest first. */
  inputs: number[];
  /** Set, binding and shape of each picture. */
  pictures: [number, number, Shape][];
}

/** The entry point, the input locations and the pictures of a shader. */
export function shaderInterface(words: Uint32Array): Interface {
  const m = readModule(words);
  const out: Interface = { entry: m.entry, inputs: [], pictures: [] };
  for (const v of m.globals) {
    const pointer = m.types.get(v.type);
    if (v.storage === Storage.Input) {
      // the built-in ones have no location
      const loc = decoration(m, v.id, Deco.Location);
      if (loc !== undefined) out.inputs.push(loc);
      continue;
    }
    const set = decoration(m, v.id, Deco.DescriptorSet), binding = decoration(m, v.id, Deco.Binding);
    const image = pointer?.kind === 'pointer' ? m.types.get(pointer.to) : undefined;
    if (set === undefined || binding === undefined || image?.kind !== 'image') continue;
    out.pictures.push([set, binding, image.dim === 2 ? 'volume' : image.dim === 3 ? 'cube' : 'flat']);
  }
  out.inputs.sort((x, y) => x - y);
  return out;
}
