/* A material (`.vmat_c`) turned into what its shader takes: the variant, the constants, the
 * textures and how they are sampled (main's mm-render material.rs). */
import { readLoadoutMaterial, type NativeMaterial } from './loadout-material.ts';
import { attributeToken, materialExpressions, type Expression } from './material.ts';
import { evaluate, type Inputs, type Value } from './render3d-expression.ts';
import type { Combo, Input, Variable } from './render3d-tables.ts';
import type { ShaderFile } from './render3d-vcs.ts';

/** Where the shaders' texture and sampler slots start among the bindings of a descriptor set. */
const TEXTURES = 30;
const SAMPLERS = 14;
/** What the game filters textures with unless a shader asks otherwise; its setting goes up to 16. */
const ANISOTROPY = 4;

/** How a picture is read, in Vulkan's terms. */
export interface Sampler {
  filter: 'linear' | 'nearest';
  mipFilter: 'linear' | 'nearest';
  address: ['repeat' | 'mirror' | 'clamp' | 'border', 'repeat' | 'mirror' | 'clamp' | 'border', 'repeat' | 'mirror' | 'clamp' | 'border'];
  /** 0 is no anisotropic filtering. */
  anisotropy: number;
  /** A shadow sampler compares instead of reading. */
  compare: 'lequal' | null;
  border: 'transparentBlack' | 'opaqueWhite';
}

/** What the game's code decides and the material does not. */
export interface Frame {
  /** Values by the name the shaders ask for (`$cloakfactor`). One nobody gives is zero where the
   *  shader takes it as it is, and the material's own number where an expression asks first. */
  values: [string, Value][];
  /** Switches that are not the material's: `S_MODE_FORWARD`, `S_SHADER_QUALITY`, the `D_...` ones. */
  switches: [string, number][];
  time: number;
}

/** A hero no spell is drawn over. */
export const defaultFrame = (): Frame => ({ values: [['$detail2tint', [0, 0, 0, 0]]], switches: [], time: 0 });

/** Where a texture comes from: a `.vtex` of the game, the shader's own colour, or the game's code. */
export type TextureFrom = { kind: 'file'; path: string } | { kind: 'plain'; value: Value } | { kind: 'code'; name: string };

/** A texture slot of a stage. */
export interface TextureSlot { set: number; binding: number; from: TextureFrom; srgb: boolean }

/** One stage of a material, ready for a draw. */
export interface Program {
  spirv: Uint32Array;
  /** The constant buffer, binding 0 of the stage's own set; empty when the variant has none. */
  constants: Buffer;
  textures: TextureSlot[];
  samplers: [number, number, Sampler][];
  /** For a vertex shader, the fields it takes of a vertex. */
  inputs: Input[];
}

const usualSampler = (): Sampler => ({
  filter: 'linear', mipFilter: 'linear', address: ['repeat', 'repeat', 'repeat'], anisotropy: ANISOTROPY, compare: null, border: 'transparentBlack',
});

/** One state of a sampler, in the numbers the shader files use (Direct3D's, for the filter). */
function setState(s: Sampler, v: Variable): void {
  const value = Math.trunc(v.default[0]) >>> 0;
  const unknown = () => new Error(`sampler state ${v.name} = ${value} is not known here yet`);
  switch (v.bits) {
    case 0:
      s.filter = value & 4 ? 'linear' : 'nearest';
      s.mipFilter = value & 1 ? 'linear' : 'nearest';
      s.anisotropy = value & 0x40 ? ANISOTROPY : 0;
      return;
    case 1: case 2: case 3: {
      const mode = (['repeat', 'mirror', 'clamp', 'border'] as const)[value];
      if (!mode) throw unknown();
      s.address[v.bits - 1] = mode;
      return;
    }
    case 4: if (v.default[0] > 0.5) s.border = 'opaqueWhite'; return;
    case 10: if (value === 3) { s.compare = 'lequal'; return; } throw unknown();
    default:
  }
}

/** A material as its shader takes it. */
export class Material {
  private readonly given: NativeMaterial;
  /** Parameters a program of the material's own works out. */
  private readonly expressions: Expression[];

  constructor(file: Buffer) {
    const given = readLoadoutMaterial(file);
    if (!given) throw new Error('not a material this reader knows');
    this.given = given;
    this.expressions = materialExpressions(file);
  }

  /** The shader's name without its extension, `hero`. */
  get shader(): string {
    return this.given.shader.replace(/\.vfx$/, '');
  }

  /** A material switch's value, 0 where it sets none. */
  switch(name: string): number {
    return Math.trunc(this.given.ints[name] ?? 0);
  }

  /** The stage `shader` draws this material with. `features` is the list out of the shader's `_features.vcs`. */
  program(shader: ShaderFile, features: string[], frame: Frame): Program {
    const wanted = (c: Combo) => {
      const f = c.feature === null ? undefined : features[c.feature];
      if (f !== undefined) return this.switch(f);
      return frame.switches.find((s) => s[0] === c.name)?.[1] ?? c.min;
    };
    const variant = shader.compiled(shader.switches(wanted));
    const given = new Given(this, shader.variables, features, frame);
    const out: Program = { spirv: variant.spirv, constants: Buffer.alloc(variant.constants), textures: [], samplers: [], inputs: [...variant.inputs] };
    for (const place of variant.places) {
      const v = shader.variables[place.variable];
      if (!v) throw new Error('the shader uses a variable it does not list');
      if (place.at === null) continue;
      if (v.register === 'integer' || v.register === 'float') {
        const value = given.value(v);
        for (let i = 0; i < Math.min(4, v.components); i++) {
          const from = (place.at + i) * 4;
          if (from + 4 > out.constants.length) throw new Error(`${v.name} lies past the constants`);
          if (v.register === 'integer') out.constants.writeInt32LE(Math.trunc(value[i]) | 0, from);
          else out.constants.writeFloatLE(value[i], from);
        }
      } else if (v.register === 'texture') {
        out.textures.push({ set: place.set, binding: TEXTURES + place.at, from: this.texture(v), srgb: (v.bits & 1) !== 0 });
      } else if (v.register === 'sampler') {
        const set = place.set, binding = SAMPLERS + place.at;
        let known = out.samplers.find((s) => s[0] === set && s[1] === binding);
        if (!known) { known = [set, binding, usualSampler()]; out.samplers.push(known); }
        setState(known[2], v);
      }
    }
    return out;
  }

  private texture(v: Variable): TextureFrom {
    if (v.fromCode) return { kind: 'code', name: v.fromCode };
    const t = this.given.textures[v.name];
    return t ? { kind: 'file', path: t } : { kind: 'plain', value: v.default };
  }

  /** The material's own value, or the shader's default. */
  plain(v: Variable, inputs: Inputs): Value {
    // an expression the machine cannot run leaves the number the material was saved with
    const e = this.expressions.find((x) => x.name === v.name);
    if (e) {
      try { return evaluate(e.code, inputs); } catch { /* the saved number */ }
    }
    const x = this.given.floats[v.name] ?? this.given.ints[v.name];
    if (x !== undefined) { const n = Math.fround(x); return [n, n, n, n]; }
    const vec = this.given.vectors[v.name];
    if (vec) return [0, 1, 2, 3].map((i) => Math.fround(vec[i] ?? 0)) as Value;
    return v.default;
  }
}

class Given implements Inputs {
  private readonly material: Material;
  private readonly variables: Variable[];
  private readonly features: string[];
  private readonly frame: Frame;

  constructor(material: Material, variables: Variable[], features: string[], frame: Frame) {
    this.material = material;
    this.variables = variables;
    this.features = features;
    this.frame = frame;
  }

  value(v: Variable): Value {
    if (v.fromCode) return this.attribute(attributeToken(v.fromCode)) ?? [0, 0, 0, 0];
    return v.expression ? evaluate(v.expression, this) : this.material.plain(v, this);
  }

  parameter(token: number): Value | undefined {
    const v = this.variables.find((x) => attributeToken(x.name) === token);
    return v && this.material.plain(v, this);
  }

  attribute(token: number): Value | undefined {
    return this.frame.values.find((v) => attributeToken(v[0]) === token)?.[1];
  }

  feature(index: number): number {
    const f = this.features[index];
    return f === undefined ? 0 : this.material.switch(f);
  }

  time(): number {
    return this.frame.time;
  }
}
