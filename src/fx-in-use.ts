/* The particles Optimization may not silence (src/map-optimize.ts), because something that plays
 * uses them (main's looks/fx_in_use.rs).
 *
 * Optimization takes whole folders of effects out (the events', the couriers', the rain's) and the
 * map's own ambience, each made a particle that shows nothing, in a pak that loads early. A file of
 * those folders is not always ambience: the item table swaps a gameplay effect for one of them (a
 * teleport, the bottle, Mjollnir's shield of an event), an ability's effect names one as a child,
 * and a mod of the catalog builds its abilities out of them. Silenced, the teleport did not show,
 * and a hero mod's abilities played with pieces of their effects missing.
 *
 * So a particle stays when anything outside what is being silenced reaches it, child after child:
 * any other particle of the game, the item table's swap of an effect that is not itself silenced,
 * or a mod the user has installed (its own particles and every particle they name). */
import fs from 'node:fs';
import { openVpkIndex, type VpkIndex } from './vpk.ts';
import { references } from './resource.ts';
import { PAUSE } from './steps.ts';

/** The game's particles and the particles each names, and the item table's swaps of one for another;
 * every path compiled ("particles/x.vpcf_c") and in lower case. */
export interface FxGraph { refs: Map<string, string[]>; swaps: [string, string][] }

/** A particle path as the archive holds it. */
export function compiled(p: string): string {
  const l = p.replace(/\\/g, '/').toLowerCase();
  return l.endsWith('.vpcf') ? `${l}_c` : l;
}

function particlesNamed(file: Buffer): string[] {
  try { return references(file).map(compiled).filter((r) => r.endsWith('.vpcf_c')); } catch { return []; }
}

/** The item table's "asset" particle swapped for its "modifier" particle. */
export function swapsOf(itemsGame: Buffer | string): [string, string][] {
  const text = typeof itemsGame === 'string' ? itemsGame : itemsGame.toString('latin1');
  const re = /"asset"\s*"(particles\/[^"]+?\.vpcf)"\s*"modifier"\s*"(particles\/[^"]+?\.vpcf)"/gi;
  return [...text.matchAll(re)].map((m) => [compiled(m[1]), compiled(m[2])]);
}

/** Every particle of `pak` and what it names; a pause after each stretch of files. */
export function* graphOfSteps(pak: VpkIndex): Generator<typeof PAUSE, FxGraph> {
  const refs = new Map<string, string[]>();
  let n = 0;
  for (const p of pak.paths()) {
    if (!p.endsWith('.vpcf_c')) continue;
    const file = pak.read(p);
    refs.set(p.toLowerCase(), file ? particlesNamed(file) : []);
    if (++n % 500 === 0) yield PAUSE;
  }
  const items = pak.read('scripts/items/items_game.txt');
  return { refs, swaps: items ? swapsOf(items) : [] };
}

let kept: { key: string; graph: FxGraph } | null = null;

/** The game's graph, read once per version of pak01 (Dota's update makes a new one). */
export function* graphSteps(pak: VpkIndex, dirPath: string): Generator<typeof PAUSE, FxGraph> {
  let key = dirPath;
  try { const st = fs.statSync(dirPath); key = `${dirPath}|${st.size}|${st.mtimeMs}`; } catch { /* the path alone */ }
  if (kept?.key === key) return kept.graph;
  const graph = yield* graphOfSteps(pak);
  kept = { key, graph };
  return graph;
}

/** Of the particles `silenced` would take out, those something else uses: reached from any particle
 * of the game not in it, from the item table's swap of one not in it, or from `more` (a mod's own
 * particles and those they name), and on from each through what it names. */
export function inUse(graph: FxGraph, silenced: Set<string>, more: Iterable<string>): Set<string> {
  const queue: string[] = [];
  for (const [p, named] of graph.refs) if (!silenced.has(p)) queue.push(...named.filter((r) => silenced.has(r)));
  for (const [asset, modifier] of graph.swaps) if (!silenced.has(asset) && silenced.has(modifier)) queue.push(modifier);
  for (const r of more) if (silenced.has(r)) queue.push(r);
  const used = new Set<string>();
  while (queue.length) {
    const p = queue.pop()!;
    if (used.has(p)) continue;
    used.add(p);
    for (const r of graph.refs.get(p) ?? []) if (silenced.has(r) && !used.has(r)) queue.push(r);
  }
  return used;
}

/** The particles the user's installed mods bring and name: each of their VPKs read for its particles'
 * paths and the particles those name. A pak that cannot be read gives nothing. */
export function modsParticles(paks: string[]): Set<string> {
  const out = new Set<string>();
  for (const p of paks) {
    let ix: VpkIndex;
    try { ix = openVpkIndex(p); } catch { continue; }
    for (const x of ix.paths()) {
      if (!x.endsWith('.vpcf_c')) continue;
      out.add(x.toLowerCase());
      const b = ix.read(x);
      if (b) for (const r of particlesNamed(b)) out.add(r);
    }
  }
  return out;
}
