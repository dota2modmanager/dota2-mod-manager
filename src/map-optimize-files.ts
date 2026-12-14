/* What goes in place of a file Optimization takes (src/map-optimize.ts; main's looks/map_optimize.rs):
 * the game's dev/transparent, one silent particle, another of the game's models, a ground material
 * with its colour tints made darker, or bytes built from a file of the map. */
import { readKv3, numberOf, setNumber, type Kv3Node } from './kv3.ts';
import { writeKv3 } from './kv3-write.ts';
import { resourceBlock, resourceBlocks } from './resource.ts';
import { renamed } from './resource-rename.ts';
import { ntroVectors } from './loadout-material.ts';
import { itemsOf, member, textOf } from './map-entities.ts';
import type { VpkIndex } from './vpk.ts';

/** What goes in place of a file. */
export type Fill =
  | { kind: 'material' } // the game's dev/transparent
  | { kind: 'particle' } // the silent particle
  | { kind: 'model'; from: string } // another compiled model of the game, by its path
  | { kind: 'darken'; k: number } // the material itself with its colour tints times this
  | { kind: 'bytes'; data: Buffer }; // compiled bytes built from a file of the map/game

/** The fill of a material that draws nothing. */
export const MATERIAL: Fill = { kind: 'material' };
/** The fill of a particle that shows nothing. */
export const PARTICLE: Fill = { kind: 'particle' };

/** Whether two fills are the same, as main's Fill compares. */
export function sameFill(a: Fill, b: Fill): boolean {
  if (a.kind !== b.kind) return false;
  if (a.kind === 'model') return a.from === (b as typeof a).from;
  if (a.kind === 'darken') return a.k === (b as typeof a).k;
  if (a.kind === 'bytes') return a.data.equals((b as typeof a).data);
  return true;
}

/** A material with every g_vColorTint (g_vColorTint0..3 of a terrain blend) times `k`, the alpha left. */
export const darkenMaterial = (file: Buffer, k: number) => tintMaterial(file, [k, k, k]);

/** The same, each channel by its own factor: the ground in a colour of the user's. */
export function tintMaterial(file: Buffer, k: [number, number, number]): Buffer {
  // an older material is a C struct: its tints are float32s at the offsets its NTRO block gives
  if (resourceBlocks(file).some((b) => b.name === 'NTRO')) {
    const block = resourceBlock(file, 'DATA');
    const data = Buffer.from(block.data);
    let any = false;
    for (const [name, at] of ntroVectors(file)) {
      if (!name.startsWith('g_vColorTint')) continue;
      k.forEach((kc, c) => {
        const p = at + c * 4;
        if (p + 4 > data.length) return;
        data.writeFloatLE(Math.fround(data.readFloatLE(p) * Math.fround(kc)), p);
        any = true;
      });
    }
    if (!any) throw new Error('no colour tint to darken');
    return block.replace(data);
  }
  const block = resourceBlock(file, 'DATA');
  const kv = readKv3(block.data);
  let any = false;
  for (const p of itemsOf(member(kv.root, 'm_vectorParams'))) {
    if (!textOf(member(p, 'm_name'))?.startsWith('g_vColorTint')) continue;
    itemsOf(member(p, 'm_value')).slice(0, 3).forEach((x, c) => {
      if (x.kind === 'number') any = setNumber(kv, x, numberOf(kv, x) * k[c]) || any;
    });
  }
  if (!any) throw new Error('no colour tint to darken');
  return block.replace(writeKv3(kv));
}

/** Material shared between Radiant bushes (the world node's aggregate and nature props) and cuttable
 * oaks (tree_oak_01/01b, skin 5): kept out of every material group so trees keep their leaves; the
 * world node's bush models carrying it are rewritten in `grass` instead. */
export const SHARED_BUSH_MATERIAL = 'materials/models/props_tree/tree_oak_leaves_05.vmat';
const TRANSPARENT_MAT = 'materials/dev/transparent.vmat';

/** A compiled model with every reference to `mat` (RERL and the KV3 blocks) pointing at the
 * transparent material, its draw calls and geometry intact. */
export function hideModelMaterial(file: Buffer, mat: string): Buffer {
  const low = mat.toLowerCase();
  return renamed(file, (s) => (s.toLowerCase() === low ? TRANSPARENT_MAT : undefined));
}

/** A particle that starts, shows nothing and ends: `file` with every renderer, emitter, operator,
 * initializer and child taken out. What it names stays named: those are the game's own files. */
export function silentParticle(file: Buffer): Buffer {
  const block = resourceBlock(file, 'DATA');
  const kv = readKv3(block.data);
  for (const key of ['m_Renderers', 'm_Emitters', 'm_Operators', 'm_Initializers', 'm_Children', 'm_ForceGenerators', 'm_Constraints', 'm_PreEmissionOperators']) {
    const n: Kv3Node | undefined = member(kv.root, key);
    if (n?.kind === 'array') n.items.length = 0;
  }
  return block.replace(writeKv3(kv));
}

/** The silent particle, made from the smallest particle of the plan that reads and writes back. */
export function silentFrom(pak: VpkIndex, particles: string[]): Buffer {
  const tried: [number, string][] = [];
  for (const p of particles.slice(0, 400)) {
    const d = pak.read(p);
    if (d) tried.push([d.length, p]);
  }
  tried.sort((a, b) => a[0] - b[0] || (a[1] < b[1] ? -1 : a[1] > b[1] ? 1 : 0));
  for (const [, p] of tried.slice(0, 20)) {
    const file = pak.read(p);
    if (!file) continue;
    try { return silentParticle(file); } catch { /* the next */ }
  }
  throw new Error('no particle of the game could be made silent');
}
