/* The sequences and clips inside a `.vmdl_c`, and the bones at a moment of one (main's mm-render
 * animation.rs). Values are rounded to float32 as main's are. */
import { readKv3, type Kv3Block, type Kv3Node } from './kv3.ts';
import { resourceBlocks } from './resource.ts';
import { floats, get, items, number, text, truth, whole } from './render3d-kv.ts';
import type { Bone } from './render3d-model.ts';

/** A named sequence: what the game plays it for, whether it loops, the clips it blends. */
export interface Sequence { name: string; activities: string[]; looping: boolean; clips: number[] }

interface FrameBlock { first: number; last: number; segments: number[] }

/** A clip; `delta` clips add to another pose, they are not one by themselves. */
export interface Clip { name: string; fps: number; frames: number; looping: boolean; delta: boolean; blocks: FrameBlock[] }

/** Where a bone stands within its parent; rotation is x, y, z, w. */
export interface Stand { position: number[]; rotation: number[]; scale: number }

type Target = { kind: 'position' | 'rotation' | 'scale' | 'shape'; thing: number };
type Decoder = 'staticFloat' | 'fullFloat' | 'staticVector' | 'staticFullVector' | 'animVector' | 'deltaVector' | 'fullVector' | 'staticTurn' | 'animTurn' | 'fullTurn' | 'other';

const DECODERS: Record<string, Decoder> = {
  CCompressedStaticFloat: 'staticFloat', CCompressedFullFloat: 'fullFloat', CCompressedStaticVector3: 'staticVector',
  CCompressedStaticFullVector3: 'staticFullVector', CCompressedAnimVector3: 'animVector', CCompressedDeltaVector3: 'deltaVector',
  CCompressedFullVector3: 'fullVector', CCompressedStaticQuaternion: 'staticTurn', CCompressedAnimQuaternion: 'animTurn',
  CCompressedFullQuaternion: 'fullTurn',
};

const f = Math.fround;

/** A half float's value. */
export function half(bits: number): number {
  const sign = bits & 0x8000 ? -1 : 1;
  const power = (bits >> 10) & 31, rest = (bits & 1023) / 1024;
  if (power === 0) return f(sign * rest * 2 ** -14);
  if (power === 31) return rest === 0 ? sign * Infinity : NaN;
  return f(sign * (1 + rest) * 2 ** (power - 15));
}

/** Six bytes: the three smaller parts of a unit quaternion in 15 bits each, and in the top bits
 *  which part was left out and its sign. */
export function packedTurn(b: Buffer, at: number): number[] {
  const raw = (i: number) => b.readUInt16LE(at + i * 2);
  const part = (i: number) => f(f(f((raw(i) & 0x7fff) - 16384) * f(Math.SQRT1_2)) / 16383);
  const top = (i: number) => (raw(i) & 0x8000) !== 0;
  const x = part(0), y = part(1), z = part(2);
  const rest = f(Math.sqrt(Math.max(0, f(f(f(1 - f(x * x)) - f(y * y)) - f(z * z)))));
  const w = top(2) ? -rest : rest;
  if (top(0) && top(1)) return [y, z, w, x];
  if (top(0)) return [z, w, x, y];
  if (top(1)) return [w, x, y, z];
  return [x, y, z, w];
}

function value(d: Decoder, data: Buffer, thing: number, of: number, frame: number): number[] | null {
  const place = frame * of + thing;
  const ok = (at: number, n: number) => at + n <= data.length;
  const float = (at: number) => (ok(at, 4) ? data.readFloatLE(at) : null);
  const vector = (at: number) => (ok(at, 12) ? [data.readFloatLE(at), data.readFloatLE(at + 4), data.readFloatLE(at + 8)] : null);
  const halves = (at: number) => (ok(at, 6) ? [half(data.readUInt16LE(at)), half(data.readUInt16LE(at + 2)), half(data.readUInt16LE(at + 4))] : null);
  const three = (v: number[] | null) => (v ? [v[0], v[1], v[2], 0] : null);
  switch (d) {
    case 'staticFloat': { const v = float(thing * 4); return v === null ? null : [v, 0, 0, 0]; }
    case 'fullFloat': { const v = float(place * 4); return v === null ? null : [v, 0, 0, 0]; }
    case 'staticVector': return three(halves(thing * 6));
    case 'staticFullVector': return three(vector(thing * 12));
    case 'animVector': return three(halves(place * 6));
    case 'deltaVector': {
      const base = vector(thing * 12), step = halves(of * 12 + place * 6);
      return base && step ? [f(base[0] + step[0]), f(base[1] + step[1]), f(base[2] + step[2]), 0] : null;
    }
    case 'fullVector': return three(vector(place * 12));
    case 'staticTurn': return ok(thing * 6, 6) ? packedTurn(data, thing * 6) : null;
    case 'animTurn': return ok(place * 6, 6) ? packedTurn(data, place * 6) : null;
    case 'fullTurn': { const v = vector(place * 16), w = float(place * 16 + 12); return v && w !== null ? [v[0], v[1], v[2], w] : null; }
    default: return null;
  }
}

/** The shorter way between two turns. */
function between(a: number[], b: number[], t: number): number[] {
  const side = f(f(f(f(a[0] * b[0]) + f(a[1] * b[1])) + f(a[2] * b[2])) + f(a[3] * b[3])) < 0 ? -1 : 1;
  const mixed = a.map((x, i) => f(f(x * f(1 - t)) + f(f(b[i] * side) * t)));
  const length = f(Math.sqrt(mixed.reduce((s, v) => f(s + f(v * v)), 0)));
  return mixed.map((v) => f(v / length));
}

/** The models whose clips a model plays besides its own, `models/....vmdl`: each of Tiny's sets is a body without clips. */
export function includedModels(file: Buffer): string[] {
  try {
    const b = resourceBlocks(file).find((x) => x.name === 'DATA');
    if (!b) return [];
    return items(get(readKv3(file.subarray(b.at, b.at + b.size)).root, 'm_refAnimIncludeModels')).map(text);
  } catch {
    return [];
  }
}

/** A model's animations. */
export class Animations {
  sequences: Sequence[] = [];
  clips: Clip[] = [];
  /** The bones the clips were made for; a model's own may be fewer or in another order. */
  bones: Bone[] = [];
  /** What moves the faces, by name. */
  shapes: string[] = [];
  private targets = new Map<number, Target>();
  private decoders: Decoder[] = [];
  private segments: Buffer[] = [];

  /** The animations in a `.vmdl_c`; none where it has no AGRP and ANIM. */
  static read(file: Buffer): Animations {
    const blocks = resourceBlocks(file);
    const tree = (name: string): Kv3Block | null => {
      const b = blocks.find((x) => x.name === name);
      if (!b) return null;
      if (b.at + b.size > file.length) throw new Error('animation: a block past the end');
      return readKv3(file.subarray(b.at, b.at + b.size));
    };
    const out = new Animations();
    const group = tree('AGRP'), anim = tree('ANIM');
    if (!group || !anim) return out;
    const key = get(group.root, 'm_decodeKey');
    out.bones = items(get(key, 'm_boneArray')).map((b) => ({
      name: text(get(b, 'm_name')),
      parent: whole(group, get(b, 'm_parent')) ?? null,
      position: floats(group, get(b, 'm_pos'), 3) ?? [0, 0, 0],
      rotation: floats(group, get(b, 'm_quat'), 4) ?? [0, 0, 0, 1],
    }));
    const channels = items(get(key, 'm_dataChannelArray'));
    out.shapes = channels.filter((c) => text(get(c, 'm_szChannelClass')) === 'MorphChannel').flatMap((c) => items(get(c, 'm_szElementNameArray')).map(text));
    for (const channel of channels) {
      const cls = text(get(channel, 'm_szChannelClass')), name = text(get(channel, 'm_szVariableName'));
      const kind = cls === 'BoneChannel' ? ({ Position: 'position', Angle: 'rotation', Scale: 'scale' } as const)[name] : cls === 'MorphChannel' && name === 'data' ? 'shape' : undefined;
      if (!kind) continue;
      const numbers = items(get(channel, 'm_nElementIndexArray'));
      items(get(channel, 'm_szElementNameArray')).forEach((n, i) => {
        if (i >= numbers.length) return;
        const thingName = text(n);
        const thing = cls === 'BoneChannel' ? out.bones.findIndex((b) => b.name.toLowerCase() === thingName.toLowerCase()) : out.shapes.indexOf(thingName);
        const at = whole(group, numbers[i]);
        if (thing >= 0 && at !== undefined) out.targets.set(at & 0xffff, { kind, thing });
      });
    }
    out.clips = items(get(anim.root, 'm_animArray')).map((c) => readClip(anim, c));
    out.decoders = items(get(anim.root, 'm_decoderArray')).map((d) => DECODERS[text(get(d, 'm_szName'))] ?? 'other');
    out.segments = items(get(anim.root, 'm_segmentArray')).map((s) => { const c = get(s, 'm_container'); return c?.kind === 'blob' ? c.data : Buffer.alloc(0); });
    const seq = tree('ASEQ');
    if (seq) out.sequences = out.namedBy(seq);
    return out;
  }

  private namedBy(seq: Kv3Block): Sequence[] {
    const names = items(get(seq.root, 'm_localSequenceNameArray')).map(text);
    const clip = (n: Kv3Node) => {
      const i = whole(seq, n);
      const name = i === undefined ? undefined : names[i];
      return name === undefined ? -1 : this.clips.findIndex((c) => c.name.toLowerCase() === name.toLowerCase());
    };
    return items(get(seq.root, 'm_localS1SeqDescArray')).map((s) => ({
      name: text(get(s, 'm_sName')),
      activities: items(get(s, 'm_activityArray')).map((a) => text(get(a, 'm_name'))),
      looping: truth(get(get(s, 'm_flags'), 'm_bLooping')),
      clips: items(get(get(s, 'm_fetch'), 'm_localReferenceArray')).map(clip).filter((i) => i >= 0),
    }));
  }

  /** A clip by name, any case. */
  clip(name: string): Clip | undefined {
    return this.clips.find((c) => c.name.toLowerCase() === name.toLowerCase());
  }

  private static moment(clip: Clip, seconds: number): [number, number] {
    const last = Math.max(0, clip.frames - 1);
    let at = Math.max(0, f(seconds * clip.fps));
    if (clip.looping && last > 0) at = f(at % last);
    at = Math.min(at, last);
    const frame = Math.floor(at);
    return [frame, f(at - frame)];
  }

  /** The face controllers' values at a moment, by `shapes`. */
  shape(clip: Clip, seconds: number): number[] {
    const [frame, part] = Animations.moment(clip, seconds);
    const at = (fr: number) => {
      const out = this.shapes.map(() => 0);
      this.each(clip, fr, (t, v) => { if (t.kind === 'shape') out[t.thing] = v[0]; });
      return out;
    };
    const now = at(frame);
    if (part === 0) return now;
    const next = at(frame + 1);
    return now.map((a, i) => f(a + f(f(next[i] - a) * part)));
  }

  /** Each of `bones` at a moment of the clip. */
  stand(clip: Clip, seconds: number): Stand[] {
    const [frame, part] = Animations.moment(clip, seconds);
    const now = this.frame(clip, frame);
    if (part === 0) return now;
    const next = this.frame(clip, frame + 1);
    return now.map((a, k) => {
      const b = next[k];
      return {
        position: a.position.map((x, i) => f(x + f(f(b.position[i] - x) * part))),
        rotation: between(a.rotation, b.rotation, part),
        scale: f(a.scale + f(f(b.scale - a.scale) * part)),
      };
    });
  }

  /** Each of `bones` at a frame of the clip. */
  frame(clip: Clip, frame: number): Stand[] {
    const out: Stand[] = this.bones.map((b) => (clip.delta
      ? { position: [0, 0, 0], rotation: [0, 0, 0, 1], scale: 1 }
      : { position: [...b.position], rotation: [...b.rotation], scale: 1 }));
    this.each(clip, frame, (t, v) => {
      if (t.kind === 'position') out[t.thing].position = [v[0], v[1], v[2]];
      else if (t.kind === 'rotation') out[t.thing].rotation = v;
      else if (t.kind === 'scale') out[t.thing].scale = v[0];
    });
    return out;
  }

  private each(clip: Clip, frame: number, put: (t: Target, v: number[]) => void): void {
    const block = clip.blocks.find((b) => frame >= b.first && frame <= b.last);
    if (!block) return;
    for (const s of block.segments) {
      const segment = this.segments[s];
      if (segment) this.apply(segment, frame - block.first, put);
    }
  }

  private apply(segment: Buffer, frame: number, put: (t: Target, v: number[]) => void): void {
    if (segment.length < 8) return;
    const decoder = this.decoders[segment.readUInt16LE(0)];
    if (!decoder) return;
    const count = segment.readUInt16LE(4);
    if (8 + count * 2 > segment.length) return;
    const data = segment.subarray(8 + count * 2);
    for (let thing = 0; thing < count; thing++) {
      const target = this.targets.get(segment.readUInt16LE(8 + thing * 2));
      if (!target) continue;
      const v = value(decoder, data, thing, count, frame);
      if (!v) return;
      put(target, v);
    }
  }
}

function readClip(anim: Kv3Block, c: Kv3Node): Clip {
  const data = get(c, 'm_pData');
  const flag = (name: string) => truth(get(get(c, 'm_flags'), name));
  return {
    name: text(get(c, 'm_name')),
    fps: f(number(anim, get(c, 'fps')) ?? 30),
    frames: whole(anim, get(data, 'm_nFrames')) ?? 0,
    looping: flag('m_bLooping'),
    delta: flag('m_bDelta'),
    blocks: items(get(data, 'm_frameblockArray')).map((b) => ({
      first: whole(anim, get(b, 'm_nStartFrame')) ?? 0,
      last: whole(anim, get(b, 'm_nEndFrame')) ?? 0,
      segments: items(get(b, 'm_segmentIndexArray')).map((n) => whole(anim, n)).filter((n): n is number => n !== undefined),
    })),
  };
}
