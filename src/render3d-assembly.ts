/* A scene out of the game's files: the meshes of the hero and of what it wears, each drawn with the
 * shaders, constants and pictures its material asks for (main's mm-render assembly.rs). The window
 * draws it with WebGL (src/page/render3d-gl.js); formats and states keep Vulkan's names. */
import type { Moved } from './render3d-face.ts';
import type { Library } from './render3d-library.ts';
import { defaultFrame, Material, type Program, type Sampler } from './render3d-material.ts';
import { lookMaterial, near, shown as shownByGroups, type Mesh, type MeshDraw, type Model, type VertexBuffer } from './render3d-model.ts';
import type { Rows } from './render3d-pose.ts';
import { shaderInterface, type Interface, type Shape as SpirvShape } from './render3d-spirv.ts';
import { lightBuffer, viewBuffer, type Stage } from './render3d-stage.ts';
import type { Input } from './render3d-tables.ts';
import { layers, readTexture, type Image, type Shape } from './render3d-texture.ts';

/** The sets the shaders expect: the vertex shader's own, the pixel shader's own, and the frame's. */
const VERTEX = 0;
const PIXEL = 1;
const FRAME = 3;
const BONES = 30;
const INSTANCES = 40;
/** Ahead of an instance's bones lie its scale and its place in the picture of the faces. */
const BEFORE_BONES = 2;
/** The game marks the bone offsets so; the shaders read the 24 bits below. */
const OFFSET_MARK = 0x7f000000;
const UNTOUCHED = 0xffffffff;
/** The stream of what a whole instance shares: its number, then a zero and a white for the fields
 *  a shader asks for and a mesh does not have. */
const SHARED = 15;
const ZERO_AT = 16;
const WHITE_AT = 32;
const SHARED_SIZE = 48;
/** The stream of a vertex's number in its mesh, for a mesh with a face. */
const NUMBERS = 14;
/** Where the vertex shader looks for the faces, in its own set. */
const FACES = 33;

/** The buffers of a scene that change from frame to frame: the camera's, and the bones of all figures. */
export const VIEW_BUFFER = 1;
/** The buffer of every figure's bones, rewritten each frame. */
export const BONES_BUFFER = 3;
/** The picture that does too: the faces of all figures. */
export const FACES_IMAGE = 0;

/** Where the files come from. Paths are the game's own, with forward slashes. */
export interface Files { game: (path: string) => Buffer | null }

/** A model where it stands. */
export interface Figure {
  model: Model;
  /** The bone matrices of each mesh, as src/render3d-pose.ts skin gives them. */
  skins: Rows[][];
  /** How far the vertices of each mesh move for its face; null for a mesh at rest or without one. */
  faces: (Moved | null)[];
  /** Which of the model's material groups it wears. */
  look: number;
  /** The meshes not drawn, by name in lower case; null leaves it to the model's own choice. */
  hidden: string[] | null;
}

/** A shader stage of a draw: its SPIR-V. */
export interface Shader { spirv: Uint32Array; entry: string; /** the shader's file and stage, for the log */ name: string }
/** A vertex buffer; `binding` is the number the attributes name it by. */
export interface Stream { binding: number; buffer: number; stride: number; perInstance: boolean }
/** One input of a vertex shader: its location, the stream it reads, the format and where in the vertex. */
export interface Attribute { location: number; binding: number; format: string; offset: number }
/** What a set and binding hold. An image's format can differ from the picture's own: the game reads its masks without sRGB. */
export type Resource =
  | { kind: 'uniform'; buffer: number } | { kind: 'storage'; buffer: number }
  | { kind: 'image'; image: number; format: string; opaque: boolean } | { kind: 'sampler'; sampler: number };
/** What a shader's (set, binding) slot is given. */
export interface Binding { set: number; binding: number; resource: Resource }
/** Source and destination factors for the colour and for alpha. */
export interface Blend { color: [string, string]; alpha: [string, string] }
/** How a draw is drawn: where on the target, which faces, whether it writes depth, how it blends. */
export interface State { viewport: [number, number, number, number]; cullBack: boolean; depthWrite: boolean; blend: Blend | null }
/** One draw of the scene: its programs, streams, bindings, state and the triangles it draws. */
export interface Draw {
  vertexShader: number;
  pixelShader: number;
  streams: Stream[];
  attributes: Attribute[];
  indexBuffer: number;
  /** 2 or 4 bytes an index. */
  indexWidth: number;
  indexCount: number;
  instances: number;
  bindings: Binding[];
  state: State;
}
/** What to draw: buffers, pictures and shaders in lists, and draw calls naming them by place. */
export interface Scene { width: number; height: number; buffers: Buffer[]; images: Image[]; samplers: Sampler[]; shaders: Shader[]; draws: Draw[] }

const meshShows = (figure: Figure, mesh: Mesh) => (figure.hidden
  ? near(mesh) && !figure.hidden.includes(mesh.name.toLowerCase())
  : shownByGroups(mesh, figure.model.meshGroups));

/** The meshes that are drawn, each with its bones and its face. */
function shownOf(figure: Figure): [Mesh, Rows[], Moved | null][] {
  return figure.model.meshes.flatMap((m, i) => (meshShows(figure, m) ? [[m, figure.skins[i] ?? [], figure.faces[i] ?? null] as [Mesh, Rows[], Moved | null]] : []));
}

/** The size of the picture of the faces: they lie under one another, the normals in the right half. */
export function facesSize(figures: Figure[]): [number, number] {
  const all = figures.flatMap(shownOf).flatMap(([m]) => (m.face ? [m.face] : []));
  const wide = all.reduce((w, x) => Math.max(w, x.width), 0) || 1;
  return [wide * 2, Math.max(1, all.reduce((h, x) => h + x.height, 0))];
}

/** The nearest half float towards zero; one too small for it is zero. */
export function halfToward(v: number): number {
  const b = Buffer.alloc(4);
  b.writeFloatLE(v);
  const bits = b.readUInt32LE(0);
  const sign = (bits >>> 16) & 0x8000;
  const power = ((bits >>> 23) & 0xff) - 112;
  if (power < 1) return sign;
  if (power >= 31) return sign | 0x7bff;
  return sign | (power << 10) | ((bits >>> 13) & 0x3ff);
}

/** The faces of every mesh drawn, as the vertex shader reads them: half floats, four to a pixel. */
export function facesPicture(figures: Figure[]): Buffer {
  const [wide, tall] = facesSize(figures);
  const out = Buffer.alloc(wide * tall * 8);
  let top = 0;
  for (const [mesh, , moved] of figures.flatMap(shownOf)) {
    const face = mesh.face;
    if (!face) continue;
    (moved ?? []).forEach((values, side) => {
      for (let i = 0; i * 4 < values.length; i++) {
        if (!values[i * 4] && !values[i * 4 + 1] && !values[i * 4 + 2] && !values[i * 4 + 3]) continue;
        const at = ((top + Math.floor(i / face.width)) * wide + (side * wide) / 2 + (i % face.width)) * 8;
        for (let k = 0; k < 4; k++) out.writeUInt16LE(halfToward(values[i * 4 + k]), at + k * 2);
      }
    });
    top += face.height;
  }
  return out;
}

const floats = (values: number[]) => {
  const b = Buffer.alloc(values.length * 4);
  values.forEach((v, i) => b.writeFloatLE(v, i * 4));
  return b;
};

/** The bones of every mesh drawn, as the shaders read them. */
export function bonesBuffer(figures: Figure[]): Buffer {
  const parts: Buffer[] = [];
  let top = 0;
  for (const [mesh, skin] of figures.flatMap(shownOf)) {
    const before = [Array<number>(12).fill(0), Array<number>(12).fill(0)];
    before[0][2] = 1; before[0][3] = 1;
    if (mesh.face) { before[1][3] = mesh.face.width; before[1][7] = top; top += mesh.face.height; }
    parts.push(floats(before.flat()), floats(skin.flat()));
  }
  return Buffer.concat(parts);
}

/** The `TEXCOORD` that carries the instance's number. */
const INSTANCE_FIELD = 13;

/** The order the game's shaders declare the fields of a vertex in, which is the order of their locations. */
const ORDER: [string, number][] = [
  ['POSITION', 0], ['TEXCOORD', 0], ['COLOR', 0], ['NORMAL', 0], ['TANGENT', 0], ['TEXCOORD', 1], ['TEXCOORD', 2],
  ['TEXCOORD', 3], ['BLENDINDICES', 0], ['BLENDWEIGHT', 0], ['TEXCOORD', INSTANCE_FIELD], ['TEXCOORD', INSTANCE_FIELD + 1],
];
const rank = (input: Input) => { const i = ORDER.findIndex(([s, n]) => s === input.semantic && n === input.index); return i < 0 ? ORDER.length : i; };

const DXGI: Record<number, string> = {
  2: 'R32G32B32A32_SFLOAT', 6: 'R32G32B32_SFLOAT', 10: 'R16G16B16A16_SFLOAT', 11: 'R16G16B16A16_UNORM', 12: 'R16G16B16A16_UINT',
  13: 'R16G16B16A16_SNORM', 14: 'R16G16B16A16_SINT', 16: 'R32G32_SFLOAT', 28: 'R8G8B8A8_UNORM', 30: 'R8G8B8A8_UINT',
  31: 'R8G8B8A8_SNORM', 34: 'R16G16_SFLOAT', 35: 'R16G16_UNORM', 37: 'R16G16_SNORM', 41: 'R32_SFLOAT', 42: 'R32_UINT',
};

function field(buffer: VertexBuffer, input: Input) {
  return buffer.fields.find((f) => {
    const name = f.semantic.toUpperCase();
    // some files write BLENDWEIGHTS
    return f.index === input.index && (name === input.semantic || (name.endsWith('S') && name.slice(0, -1) === input.semantic));
  });
}

const toShape = (s: SpirvShape): Shape => (s === 'cube' ? { kind: 'cube' } : s === 'volume' ? { kind: 'volume', slices: 1 } : { kind: 'flat' });

/** A picture of one pixel. */
const pixel = (format: string, bytes: number[], shape: Shape): Image => ({
  format, shape, width: 1, height: 1, mips: [Buffer.from(Array.from({ length: layers(shape) }, () => bytes).flat())],
});

const samplerKey = (s: Sampler) => JSON.stringify(s);

/** The number of each vertex of a draw, from its first: they run on from one buffer of the mesh to the next. */
function numbers(mesh: Mesh, buffer: number, at: number, base: number): Buffer {
  const own = mesh.vertexBuffers[buffer];
  const before = mesh.vertexBuffers.slice(0, buffer).reduce((s, b) => s + b.count, 0);
  const first = Math.max(0, Math.floor(at / Math.max(1, own.stride)) + base);
  const out = Buffer.alloc(Math.max(0, own.count - first) * 4);
  for (let i = first; i < own.count; i++) out.writeFloatLE(before + i, (i - first) * 4);
  return out;
}

/** How the pixels of a material go over those behind them, by the material's switches. */
function stateOf(material: Material, viewport: State['viewport']): State {
  const on = (name: string) => material.switch(name) !== 0;
  const over = (to: string): Blend => ({ color: ['SRC_ALPHA', to], alpha: ['SRC_ALPHA', to] });
  const blend = on('F_ADDITIVE_BLEND') ? over('ONE') : on('F_TRANSLUCENT') ? over('ONE_MINUS_SRC_ALPHA') : null;
  return { viewport, cullBack: !on('F_RENDER_BACKFACES'), depthWrite: !blend, blend };
}

class Assembly {
  readonly scene: Scene;
  private readonly files: Files;
  private readonly library: Library;
  private readonly pictures = new Map<string, number>();
  /** Bound the same way in every draw. */
  readonly common: Binding[] = [];
  private readonly viewport: State['viewport'];
  private readonly samplers = new Map<string, number>();

  constructor(files: Files, library: Library, size: [number, number], viewport: State['viewport']) {
    this.files = files;
    this.library = library;
    this.viewport = viewport;
    this.scene = { width: size[0], height: size[1], buffers: [], images: [], samplers: [], shaders: [], draws: [] };
  }

  buffer(bytes: Buffer): number { this.scene.buffers.push(bytes); return this.scene.buffers.length - 1; }
  image(image: Image): number { this.scene.images.push(image); return this.scene.images.length - 1; }

  private sampler(s: Sampler): number {
    const key = samplerKey(s);
    let i = this.samplers.get(key);
    if (i === undefined) { this.scene.samplers.push(s); i = this.scene.samplers.length - 1; this.samplers.set(key, i); }
    return i;
  }

  private shader(program: Program, side: Interface, name: string): number {
    this.scene.shaders.push({ spirv: program.spirv, entry: side.entry, name });
    return this.scene.shaders.length - 1;
  }

  /** Both stages of a material, for a mesh with so many bones to a vertex. */
  private programs(material: Material, mesh: Mesh, packed: boolean): [Program, Program] {
    const shaders = this.library.shaders(material.shader);
    const frame = defaultFrame();
    frame.switches = [
      ['S_MODE_FORWARD', 1], ['D_FORCE_FOG_IN_FORWARD', 1], ['D_BLEND_WEIGHT_COUNT', mesh.weights],
      ['D_MORPH', mesh.face ? 1 : 0], ['D_COMPRESSED_NORMALS_AND_TANGENTS', packed ? 1 : 0],
    ];
    return [material.program(shaders.vertex, shaders.features, frame), material.program(shaders.pixel, shaders.features, frame)];
  }

  draw(mesh: Mesh, draw: MeshDraw, name: string, instance: number): void {
    const file = this.files.game(`${name}_c`);
    if (!file) throw new Error('no such file');
    const material = new Material(file);
    const buffers: [VertexBuffer, Buffer][] = [];
    for (const [i, at] of draw.vertexBuffers) {
      const b = mesh.vertexBuffers[i];
      if (!b) throw new Error('no vertices');
      const start = at + draw.baseVertex * b.stride;
      if (start < 0 || start > b.data.length) throw new Error('the vertices run past their buffer');
      buffers.push([b, b.data.subarray(start)]);
    }
    const packed = buffers.some(([b]) => b.fields.some((f) => f.semantic.toUpperCase() === 'NORMAL' && f.dxgi === 42));
    const [vertex, pixelStage] = this.programs(material, mesh, packed);
    const sides = [shaderInterface(vertex.spirv), shaderInterface(pixelStage.spirv)];

    const attributes = this.attributes(vertex, sides[0], buffers.map(([b]) => b), !!mesh.face);
    const streams: Stream[] = buffers.map(([b, bytes], binding) => ({ binding, buffer: this.buffer(Buffer.from(bytes)), stride: b.stride, perInstance: false }));
    const first = draw.vertexBuffers[0];
    if (mesh.face && first) streams.push({ binding: NUMBERS, buffer: this.buffer(numbers(mesh, first[0], first[1], draw.baseVertex)), stride: 4, perInstance: false });
    const shared = Buffer.alloc(SHARED_SIZE);
    shared.writeUInt32LE(instance >>> 0, 0);
    for (let k = 0; k < 4; k++) shared.writeFloatLE(1, WHITE_AT + k * 4);
    streams.push({ binding: SHARED, buffer: this.buffer(shared), stride: SHARED_SIZE, perInstance: true });

    const indices = mesh.indexBuffers[draw.indexBuffer];
    if (!indices) throw new Error('no indices');
    const from = draw.firstIndex * indices.width, to = from + draw.indexCount * indices.width;
    if (to > indices.data.length) throw new Error('the indices run past their buffer');
    const indexBuffer = this.buffer(Buffer.from(indices.data.subarray(from, to)));

    const bindings = [...this.common];
    this.bind(bindings, VERTEX, vertex, sides[0]);
    this.bind(bindings, PIXEL, pixelStage, sides[1]);
    this.scene.draws.push({
      vertexShader: this.shader(vertex, sides[0], `${material.shader} vertex`),
      pixelShader: this.shader(pixelStage, sides[1], `${material.shader} pixel`),
      streams, attributes, indexBuffer, indexWidth: indices.width, indexCount: draw.indexCount, instances: 1, bindings,
      state: stateOf(material, this.viewport),
    });
  }

  /** Where the vertex shader finds each field it takes. */
  private attributes(program: Program, side: Interface, buffers: VertexBuffer[], numbered: boolean): Attribute[] {
    const inputs = [...program.inputs].sort((a, b) => rank(a) - rank(b));
    if (inputs.length !== side.inputs.length) throw new Error(`the shader names ${JSON.stringify(inputs)} and takes ${JSON.stringify(side.inputs)}`);
    return inputs.map((input, k) => {
      const location = side.inputs[k];
      if (input.semantic === 'TEXCOORD' && input.index === INSTANCE_FIELD) return { location, binding: SHARED, format: 'R32_UINT', offset: 0 };
      if (numbered && input.semantic === 'TEXCOORD' && input.index === INSTANCE_FIELD + 1) return { location, binding: NUMBERS, format: 'R32_SFLOAT', offset: 0 };
      for (const [i, b] of buffers.entries()) {
        const f = field(b, input);
        if (!f) continue;
        const format = DXGI[f.dxgi];
        if (!format) throw new Error(`a vertex field of DXGI format ${f.dxgi}`);
        return { location, binding: i, format, offset: f.offset };
      }
      return { location, binding: SHARED, format: 'R32G32B32A32_SFLOAT', offset: input.semantic === 'COLOR' ? WHITE_AT : ZERO_AT };
    });
  }

  private bind(out: Binding[], own: number, program: Program, side: Interface): void {
    const free = (set: number, binding: number) => !out.some((b) => b.set === set && b.binding === binding);
    if (program.constants.length) out.push({ set: own, binding: 0, resource: { kind: 'uniform', buffer: this.buffer(program.constants) } });
    for (const [set, binding, spirvShape] of side.pictures) {
      if (!free(set, binding)) continue;
      const shape = toShape(spirvShape);
      if (set === VERTEX && binding === FACES) {
        out.push({ set, binding, resource: { kind: 'image', image: FACES_IMAGE, format: this.scene.images[FACES_IMAGE].format, opaque: false } });
        continue;
      }
      const slot = program.textures.find((t) => t.set === set && t.binding === binding);
      let image: number;
      if (slot?.from.kind === 'file') image = this.picture(slot.from.path, slot.srgb);
      else if (slot?.from.kind === 'plain') {
        const v = slot.from.value;
        image = this.image(pixel('R8G8B8A8_UNORM', v.map((c) => Math.round(Math.min(Math.max(c, 0), 1) * 255)), shape));
      } else if (set === FRAME) {
        // no shadow falls in the loadout: the game gives a map of one pixel, all light
        image = this.image(pixel('D32_SFLOAT', [0, 0, 0x80, 0x3f], shape));
      } else image = this.image(pixel('R8G8B8A8_UNORM', [0, 0, 0, 0], shape));
      out.push({ set, binding, resource: { kind: 'image', image, format: this.scene.images[image].format, opaque: false } });
    }
    for (const [set, binding, sampler] of program.samplers) {
      if (free(set, binding)) out.push({ set, binding, resource: { kind: 'sampler', sampler: this.sampler(sampler) } });
    }
  }

  private picture(name: string, srgb: boolean): number {
    const key = `${name}|${srgb}`;
    const known = this.pictures.get(key);
    if (known !== undefined) return known;
    const file = this.files.game(`${name}_c`);
    if (!file) throw new Error(`the game has no ${name}`);
    const i = this.image(readTexture(file, srgb));
    this.pictures.set(key, i);
    return i;
  }
}

/** The whole frame. `viewport` is the part of the picture to draw in: x, y, width, height. Each
 *  draw that cannot be made is left out and named in `failed`. */
export function assemble(files: Files, library: Library, figures: Figure[], stage: Stage, size: [number, number], viewport: State['viewport']): { scene: Scene; failed: string[] } {
  const a = new Assembly(files, library, size, viewport);
  const sheet = facesSize(figures);
  a.image({ format: 'R16G16B16A16_SFLOAT', shape: { kind: 'flat' }, width: sheet[0], height: sheet[1], mips: [facesPicture(figures)] });
  const view = viewBuffer(stage, size, viewport, sheet, 0);
  // the third is the layer's: its first number turns shadows on
  [lightBuffer(stage), view, floats([0, 0, 0, 1])].forEach((bytes, binding) => {
    a.common.push({ set: FRAME, binding, resource: { kind: 'uniform', buffer: a.buffer(bytes) } });
  });
  const shown: [Figure, Mesh][] = [];
  const instances: number[] = [];
  let offset = 0;
  for (const figure of figures) {
    for (const [mesh, skin] of shownOf(figure)) {
      instances.push(UNTOUCHED, (OFFSET_MARK | offset) >>> 0, offset, UNTOUCHED, UNTOUCHED, 0, 0, 0);
      offset += BEFORE_BONES + skin.length;
      shown.push([figure, mesh]);
    }
  }
  const words = Buffer.alloc(instances.length * 4);
  instances.forEach((w, i) => words.writeUInt32LE(w >>> 0, i * 4));
  for (const [binding, bytes] of [[BONES, bonesBuffer(figures)], [INSTANCES, words]] as const) {
    a.common.push({ set: FRAME, binding, resource: { kind: 'storage', buffer: a.buffer(bytes) } });
  }
  const failed: string[] = [];
  shown.forEach(([figure, mesh], i) => {
    for (const d of mesh.draws) {
      const name = lookMaterial(figure.model, d.material, figure.look);
      try { a.draw(mesh, d, name, i); } catch (e) { failed.push(`${name}: ${(e as Error).message}`); }
    }
  });
  return { scene: a.scene, failed };
}
