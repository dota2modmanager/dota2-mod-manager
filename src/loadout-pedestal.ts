/* A pedestal of its own for one hero, sewn into the hero's loadout animation. The game draws one
 * pedestal under every hero on its loadout screen (BASE_PEDESTAL, named in its own code) and only an
 * item worn can swap it, through items_game. Here the hero's model brings it: each loadout clip of
 * the model (ANIM) gets an event on its first frame that creates a particle drawing the chosen
 * pedestal model where the hero stands, turned with the hero. Outside the loadout no clip of these
 * plays, so a match never sees it.
 *
 * The clips loop, and an event fires on each pass: the particle lives as long as one pass of its
 * clip and a little more, so the next pass takes over with no gap and copies do not pile up. Every
 * length of clip gets a particle of its own.
 *
 * The particle is a copy of one of the game's that draws a model (PARTICLE_BASE), cut down to a
 * single particle at the hero's origin.
 *
 * The Tauri build's crates/mm-core/src/models/loadout_pedestal.rs, ported.
 */
import { numberOf, readKv3, type Kv3Block, type Kv3Node } from './kv3.ts';
import { writeKv3 } from './kv3-write.ts';
import { resourceBlock, resourceBlocks, withReferences } from './resource.ts';
import { modelSequences } from './model-loadout.ts';
import { readGlb, writeGlb } from './glb-embed.ts';

/** The pedestal the game puts under every hero on the loadout screen. */
export const BASE_PEDESTAL = 'models/heroes/pedestal/loadout_pedestal_2023.vmdl';
/** A model that draws nothing, which the game itself puts in a pedestal's place (a style of
 *  Vengeful Spirit's arcana): the base pedestal hidden. */
export const EMPTY_MODEL = 'models/development/invisiblebox.vmdl';
/** A particle of the game that draws one model, the one each pedestal's particle is made from. */
export const PARTICLE_BASE = 'particles/econ/items/arc_warden/arc_warden_ti9_immortal/arc_warden_ti9_wraith_prj_model.vpcf_c';
/** The highest and lowest a pedestal is moved from the hero's feet, in the game's units. */
export const LIFT_MAX = 64;
/** The control point setup the event asks for by name: the particle at the hero's feet. */
const CONFIG = 'mm_pedestal';
/** How much longer than its clip a pedestal stays, so the next pass of the clip takes over. */
const OVERLAP = 0.15;
/** Pedestal models face away from where a hero looks: turned round to face the camera with it. */
const TURN = 180;

const int = (v: number): Kv3Node => { const raw = Buffer.alloc(4); raw.writeInt32LE(v); return { kind: 'number', type: 11, cell: null, typeAt: null, raw }; };
const double = (v: number): Kv3Node => { const raw = Buffer.alloc(8); raw.writeDoubleLE(v); return { kind: 'number', type: 5, cell: null, typeAt: null, raw }; };
const bool = (b: boolean): Kv3Node => ({ kind: 'other', type: b ? 13 : 14 });
const text = (value: string): Kv3Node => ({ kind: 'string', value });
/** A string that names a resource. */
const resourceName = (value: string): Kv3Node => ({ kind: 'string', value, flag: 1 });
const obj = (entries: [string, Kv3Node][]): Kv3Node => ({ kind: 'object', members: new Map(entries) });
const typed = (items: Kv3Node[], type: number): Kv3Node => ({ kind: 'array', items, element: { type }, type: 10 });

const member = (n: Kv3Node | undefined, key: string) => (n?.kind === 'object' ? n.members.get(key) : undefined);
const itemsOf = (n: Kv3Node | undefined) => (n?.kind === 'array' ? n.items : null);
const stringOf = (n: Kv3Node | undefined) => (n?.kind === 'string' ? n.value : '');
const num = (kv: Kv3Block, n: Kv3Node | undefined) => {
  if (n?.kind !== 'number') return 0;
  if (n.raw) return n.raw.length === 8 ? (n.type === 5 ? n.raw.readDoubleLE(0) : Number(n.raw.readBigInt64LE(0))) : n.type === 5 ? n.raw.readFloatLE(0) : n.raw.readInt32LE(0);
  return numberOf(kv, n);
};

/** Whether a clip is one the loadout plays: its activity is the loadout's, or the hero's entrance
 *  (ACT_DOTA_SPAWN) with the loadout modifier. The statue's still pose is not. */
export function isLoadout(acts: string[]): boolean {
  if (acts[0] === 'ACT_DOTA_LOADOUT') return true;
  return acts[0] === 'ACT_DOTA_SPAWN' && acts.some((a) => a.toLowerCase() === 'loadout');
}

/** The event that creates `particle` on a clip's first frame. */
function event(particle: string): Kv3Node {
  return obj([
    ['m_nFrame', int(0)], ['m_nEndFrame', int(-1)], ['m_flCycle', double(0)], ['m_flDuration', double(0)],
    ['m_EventData', obj([
      ['name', resourceName(particle)], ['detach_from_owner', bool(false)], ['always_run', bool(false)],
      ['stop_on_seq_change', bool(false)], ['stop_immediately', bool(false)], ['use_layer_sequence', bool(false)],
      ['tags', text('')], ['config', text(CONFIG)], ['aggregate', bool(false)],
    ])],
    ['m_sOptions', text('')], ['m_sEventName', text('AE_CL_CREATE_PARTICLE_EFFECT_CFG')],
  ]);
}

/** A particle the sewn model creates: its path (no _c), and how long the clips that create it last. */
export interface PedestalParticle { path: string; seconds: number }

/** What sewing a pedestal into a hero's model made: the model, and the particles it creates. */
export interface Sewn { model: Buffer; particles: PedestalParticle[] }

/**
 * The hero's compiled model with an event on the first frame of each loadout clip, creating the
 * particle `particleOf(frames)` names for a clip that many frames long. Null: the model has no
 * loadout clip, or none this code can read.
 */
export function sewIntoLoadout(model: Buffer, particleOf: (frames: number) => string): Sewn | null {
  if (!resourceBlocks(model).some((b) => b.name === 'ANIM')) return null;
  const block = resourceBlock(model, 'ANIM');
  const kv = readKv3(block.data);
  // a model whose clips carry no activity of their own is told by its sequence list (ASEQ)
  const bySequence = new Set(modelSequences(model).filter((s) => isLoadout(s.acts)).map((s) => s.name.toLowerCase()));
  const anims = itemsOf(member(kv.root, 'm_animArray'));
  if (!anims) return null;
  const particles: PedestalParticle[] = [];
  for (const anim of anims) {
    const name = stringOf(member(anim, 'm_name')).toLowerCase();
    const acts = (itemsOf(member(anim, 'm_activityArray')) ?? []).map((a) => stringOf(member(a, 'm_name')));
    if (!isLoadout(acts) && !(acts.length === 0 && bySequence.has(name))) continue;
    const frames = Math.trunc(num(kv, member(member(anim, 'm_pData'), 'm_nFrames')));
    const fps = num(kv, member(anim, 'fps'));
    if (frames <= 0 || !(fps > 0)) continue;
    const events = itemsOf(member(anim, 'm_eventArray'));
    if (!events) continue;
    const path = particleOf(frames);
    // a model sewn before keeps one pedestal event
    const kept = events.filter((e) => stringOf(member(member(e, 'm_EventData'), 'config')) !== CONFIG);
    events.splice(0, events.length, event(path), ...kept);
    if (!particles.some((p) => p.path === path)) particles.push({ path, seconds: frames / fps });
  }
  if (!particles.length) return null;
  const out = block.replace(writeKv3(kv));
  return { model: withReferences(out, particles.map((p) => p.path)), particles };
}

/**
 * A compiled particle drawing `pedestal` (a .vmdl path) at the hero's origin, `lift` units higher
 * (a pedestal's top is made for its own hero's feet: another hero's are set by hand), turned with the
 * hero, for `seconds` and a little more. `base` is PARTICLE_BASE out of the game.
 */
export function pedestalParticle(base: Buffer, pedestal: string, seconds: number, lift: number): Buffer {
  const block = resourceBlock(base, 'DATA');
  const kv = readKv3(block.data);
  if (kv.root.kind !== 'object') throw new Error('the particle the pedestal is made from is not an object');
  const p = kv.root.members;
  const renderer = itemsOf(p.get('m_Renderers'))?.[0];
  if (!renderer || stringOf(member(renderer, '_class')) !== 'C_OP_RenderModels') throw new Error('the particle the pedestal is made from draws no model');
  const list = itemsOf(member(renderer, 'm_ModelList'));
  if (!list) throw new Error('the particle has no model list');
  list.splice(0, list.length, obj([['m_model', resourceName(pedestal)]]));
  p.set('m_nMaxParticles', int(1));
  p.set('m_flConstantRadius', double(1));
  const color = itemsOf(p.get('m_ConstantColor'));
  if (color) color.splice(0, color.length, int(255), int(255), int(255), int(255));
  p.set('m_nConstantSequenceNumber1', int(0));
  const objects = (items: Kv3Node[]) => typed(items, 9);
  p.set('m_Operators', objects([
    obj([['_class', text('C_OP_Decay')]]),
    obj([['_class', text('C_OP_PositionLock')], ['m_nControlPointNumber', int(0)]]),
    obj([['_class', text('C_OP_RemapCPOrientationToYaw')], ['m_nCP', int(0)], ['m_nFieldOutput', int(12)], ['m_flRotOffset', double(TURN)]]),
  ]));
  const up = Number.isFinite(lift) ? Math.min(LIFT_MAX, Math.max(-LIFT_MAX, lift)) : 0;
  const offset = () => typed([double(0), double(0), double(up)], 5);
  p.set('m_Initializers', objects([
    obj([['_class', text('C_INIT_CreateWithinSphere')], ['m_nControlPointNumber', int(0)]]),
    obj([['_class', text('C_INIT_PositionOffset')], ['m_OffsetMin', offset()], ['m_OffsetMax', offset()]]),
    // the lifetime (field 1): the game no longer has C_INIT_RandomLifeTime, and a particle that names it does not load
    obj([['_class', text('C_INIT_InitFloat')],
      ['m_InputValue', obj([['m_nType', text('PF_TYPE_LITERAL')], ['m_flLiteralValue', double(seconds + OVERLAP)]])],
      ['m_nOutputField', int(1)]]),
  ]));
  const driver = obj([['m_iControlPoint', int(0)], ['m_iAttachType', text('PATTACH_ABSORIGIN_FOLLOW')], ['m_entityName', text('self')]]);
  p.set('m_controlPointConfigurations', objects([obj([['m_name', text(CONFIG)], ['m_drivers', objects([driver])]])]));
  return withReferences(block.replace(writeKv3(kv)), [pedestal]);
}

/** A pedestal's GLB for the 3D preview moved `lift` of the game's units up: its scene's roots under
 *  one node that moves them (a GLB is in metres, up its y). */
export function liftedGlb(glb: Buffer, lift: number): Buffer {
  if (!lift || !Number.isFinite(lift)) return glb;
  const { json, bin } = readGlb(glb);
  const doc = json as { scene?: number; scenes?: { nodes?: number[] }[]; nodes?: object[] };
  const scene = doc.scenes?.[doc.scene ?? 0];
  if (!scene || !doc.nodes) throw new Error('a GLB with no nodes');
  doc.nodes.push({ name: 'mm_pedestal_lift', children: scene.nodes ?? [], translation: [0, lift * 0.0254, 0] });
  scene.nodes = [doc.nodes.length - 1];
  return writeGlb(json, bin);
}
