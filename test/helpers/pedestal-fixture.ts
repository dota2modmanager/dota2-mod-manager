/* A hero's model with loadout clips and the game's particle that draws one model, shaped like the
 * game's, for the pedestal tests (test/loadout-pedestal.test.ts, test/hero-pedestals.test.ts). */
import { encodeKv3, resource, rerl, type V } from './kv3-build.ts';

/** One animation clip: its name, activities, length and events. */
export const clip = (name: string, acts: string[], frames: number, fps = 30, events: V[] = []): [string, V][] => [
  ['m_name', { str: name }],
  ['fps', { dbl: fps }],
  ['m_pData', { obj: [['m_nFrames', { int: frames }]] }],
  ['m_activityArray', { objs: acts.map((a): [string, V][] => [['m_name', { str: a }]]) }],
  ['m_eventArray', { arr: events }],
];

/** A hero's model: a loadout clip, its entrance with the loadout modifier, a run and the statue's pose. */
export const heroModel = () => resource([['RERL', rerl(['models/heroes/x/x.vmesh'])], ['ANIM', encodeKv3({ obj: [['m_animArray', { objs: [
  clip('loadout_default', ['ACT_DOTA_LOADOUT'], 40, 30, [{ obj: [['m_sEventName', { str: 'AE_CL_PLAYSOUND' }]] }]),
  clip('spawn_loadout', ['ACT_DOTA_SPAWN', 'loadout'], 40),
  clip('run', ['ACT_DOTA_RUN'], 20),
  clip('statue', ['ACT_DOTA_LOADOUT_STATUE'], 1),
  clip('broken', ['ACT_DOTA_LOADOUT'], 0),
] }]] })]]);

/** The game's particle that draws one model, as the pedestal's is made from. */
export const modelParticle = () => resource([['RERL', rerl(['models/a.vmdl'])], ['DATA', encodeKv3({ obj: [
  ['_class', { str: 'CParticleSystemDefinition' }],
  ['m_nMaxParticles', { int: 16 }],
  ['m_ConstantColor', { i32s: [10, 20, 30, 40] }],
  ['m_Renderers', { objs: [[['_class', { str: 'C_OP_RenderModels' }], ['m_ModelList', { objs: [[['m_model', { ref: 'models/a.vmdl' }]]] }]]] }],
  ['m_Operators', { objs: [[['_class', { str: 'C_OP_Decay' }]]] }],
  ['m_Initializers', { objs: [[['_class', { str: 'C_INIT_RandomLifeTime' }]]] }],
] })]]);
