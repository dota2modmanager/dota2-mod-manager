/* A shader variant out of the game's `.vcs` files (main's mm-render vcs.rs).
 *
 * A `.vcs` is a Source 2 resource whose DATA lists the switches ("combos") a shader was compiled
 * for, followed by zstd frames of SPIR-V. A variant's number is the sum of each switch's value
 * times its weight: the static number picks a frame, the dynamic one a shader inside it. The
 * frames are packed against a dictionary that only the game's materialsystem2 library holds. */
import zlib from 'node:zlib';
import { readKv3 } from './kv3.ts';
import { dataBlock } from './resource.ts';
import { combos, Fields, rules, settle, signatures, unpackPlace, variables, type Combo, type Input, type Place, type Rule, type Variable } from './render3d-tables.ts';

const ZSTD_FRAME = Buffer.from([0x28, 0xb5, 0x2f, 0xfd]);
const ZSTD_DICTIONARY = 0xec30a437;
const DICTIONARY_SIZE = 65536;
/** Ahead of each frame: the packing (-5 for zstd with the dictionary), the size unpacked and packed. */
const FRAME_HEADER = 12;
const SPIRV_MAGIC = 0x07230203;

/** The id of the dictionary a zstd frame was packed against, 0 for none. */
export function frameDictionary(frame: Uint8Array): number {
  const d = frame[4];
  if (d === undefined) return 0;
  const at = d & 0x20 ? 5 : 6;
  const n = [0, 1, 2, 4][d & 3];
  if (frame.length < at + n) return 0;
  let id = 0;
  for (let i = n - 1; i >= 0; i--) id = id * 256 + frame[at + i];
  return id;
}

/** The dictionary with that id out of the game's materialsystem2 library, the only copy of it in the game. */
export function findDictionary(library: Buffer, id: number): Buffer | null {
  const head = Buffer.alloc(8);
  head.writeUInt32LE(ZSTD_DICTIONARY, 0);
  head.writeUInt32LE(id >>> 0, 4);
  const at = library.indexOf(head);
  return at < 0 || at + DICTIONARY_SIZE > library.length ? null : library.subarray(at, at + DICTIONARY_SIZE);
}

interface Variant { constants: number; places: Place[]; chunk: number; dynamicIds: number[]; index: number[]; signatures: number[] }
interface Chunk { at: number; size: number; inner: number[] }

/** One variant of a shader: its code, how many bytes its constants take and where its variables are. */
export interface Compiled {
  /** In the order of the list in the file, which is by name and says nothing of the locations. */
  inputs: Input[];
  spirv: Uint32Array;
  constants: number;
  places: Place[];
}

/** A shader file with its metadata read, and the dictionary its variants are packed against. */
export class ShaderFile {
  private readonly frames: number;
  private readonly staticCombos: Combo[];
  private readonly dynamicCombos: Combo[];
  private readonly rules: Rule[];
  /** The shader's variables, which places count. */
  readonly variables: Variable[];
  private readonly staticIds: number[];
  private readonly variants: Variant[];
  private readonly chunks: Chunk[];
  private readonly signatures: Input[][];
  private readonly dictionary: Buffer;
  private readonly unpacked = new Map<number, Buffer>();
  private readonly file: Buffer;

  /** `library` is the player's own materialsystem2 (`bin/win64/materialsystem2.dll` or the Linux `.so`). */
  constructor(file: Buffer, library: Buffer) {
    this.file = file;
    const kv = readKv3(dataBlock(file).data);
    const root = new Fields(kv, kv.root);
    this.variants = root.list('m_staticComboData').map((v) => ({
      constants: v.number('m_nConstantBufferSize'),
      places: (v.child('m_allVars')?.numbers('m_indexAndRegisterOffsetArray') ?? []).map(unpackPlace),
      chunk: v.number('m_nByteCodeDataIdx'),
      dynamicIds: v.numbers('m_dynamicComboIDs'),
      index: v.numbers('m_byteCodeIndex'),
      signatures: v.numbers('m_vsInputSignatureIndexArray'),
    }));
    this.chunks = root.list('m_byteCodeData').map((c) => ({ at: c.number('m_nOffs'), size: c.number('m_nSize'), inner: c.numbers('m_offs') }));
    this.staticCombos = combos(root, 'm_staticComboArray');
    this.dynamicCombos = combos(root, 'm_dynamicComboArray');
    this.rules = [
      ...rules(root, 'm_staticComboRuleArray', this.staticCombos, this.dynamicCombos),
      ...rules(root, 'm_dynamicComboRuleArray', this.staticCombos, this.dynamicCombos),
    ];
    this.variables = variables(root);
    this.staticIds = root.numbers('m_staticComboIDs');
    this.signatures = signatures(root);

    this.frames = file.readUInt32LE(0);
    const first = file.subarray(this.frames + FRAME_HEADER);
    if (!first.subarray(0, 4).equals(ZSTD_FRAME)) throw new Error('no compiled shaders after the metadata');
    const id = frameDictionary(first);
    const dictionary = findDictionary(library, id);
    if (!dictionary) throw new Error(`no zstd dictionary ${id} in materialsystem2`);
    this.dictionary = Buffer.from(dictionary);
  }

  /** The switches as the game would set them: `wanted` answers for each one, and the shader's own
   *  rules turn off what does not go together. */
  switches(wanted: (c: Combo) => number): [string, number][] {
    const on: [string, number][] = [...this.staticCombos, ...this.dynamicCombos]
      .map((c) => [c.name, Math.min(Math.max(wanted(c), c.min), Math.max(c.max, c.min))]);
    settle(on, this.rules);
    return on;
  }

  /** The variant with these switches; one not named is at its lowest value. */
  compiled(switches: [string, number][]): Compiled {
    const all = [...this.staticCombos, ...this.dynamicCombos];
    for (const [name, value] of switches) {
      const c = all.find((x) => x.name === name);
      if (!c) throw new Error(`no switch ${name}`);
      if (value < c.min || value > c.max) throw new Error(`${name} goes from ${c.min} to ${c.max}`);
    }
    const id = (list: Combo[]) => list.reduce((sum, c) => sum + c.weight * (switches.find(([n]) => n === c.name)?.[1] ?? c.min), 0);
    const fixed = id(this.staticCombos), dynamic = id(this.dynamicCombos);
    const variant = this.variants[this.staticIds.indexOf(fixed)];
    if (!variant) throw new Error(`static variant ${fixed} was never compiled`);
    const slot = variant.dynamicIds.length ? variant.dynamicIds.indexOf(dynamic) : dynamic;
    const signature = slot >= 0 ? variant.signatures[slot] : undefined;
    const inputs = (signature !== undefined && signature >= 0 && this.signatures[signature]) || [];
    const index = slot >= 0 ? variant.index[slot] : undefined;
    if (index === undefined || index < 0) throw new Error(`dynamic variant ${dynamic} was never compiled`);
    const chunk = this.chunks[variant.chunk];
    if (!chunk) throw new Error('no such byte code');

    const frame = this.unpack(variant.chunk, chunk);
    const at = chunk.inner[index];
    if (at === undefined) throw new Error('no such shader in the frame');
    // kind, length, SPIR-V, then the names of the constants, which nothing here reads
    const size = frame.readUInt32LE(at + 4);
    if (at + 8 + size > frame.length) throw new Error('the shader runs past its frame');
    const code = Buffer.from(frame.subarray(at + 8, at + 8 + size));
    const spirv = new Uint32Array(code.buffer, code.byteOffset, size >>> 2);
    if (spirv[0] !== SPIRV_MAGIC) throw new Error('not SPIR-V: is this a shader of the Vulkan add-on?');
    return { inputs, spirv, constants: variant.constants, places: variant.places };
  }

  private unpack(n: number, chunk: Chunk): Buffer {
    const kept = this.unpacked.get(n);
    if (kept) return kept;
    const at = this.frames + chunk.at;
    if (at + chunk.size > this.file.length) throw new Error('the byte code runs past the file');
    const out = zlib.zstdDecompressSync(this.file.subarray(at + FRAME_HEADER, at + chunk.size), { dictionary: this.dictionary } as zlib.ZstdOptions);
    this.unpacked.set(n, out);
    return out;
  }
}

/** The names of the material's switches (`F_...`) in the order the other files count them, out of
 *  the shader's `_features.vcs`. */
export function features(file: Buffer): string[] {
  const kv = readKv3(dataBlock(file).data);
  const root = new Fields(kv, kv.root);
  return combos(root.child('m_programData') ?? root, 'm_staticComboArray').map((c) => c.name);
}
