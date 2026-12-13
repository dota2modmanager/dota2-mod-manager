/* Ground from another of the game's maps for the Optimization window (main's looks/map_ground.rs):
 * each terrain blend of the map in force (materials/blends/...) becomes the one another map uses in
 * the same role, so the winter map's snow lies where the default map has grass and its frozen paths
 * where the paths are. A map names its blends after itself (mod_dire_winter_path_000 for
 * mod_dire_path_000): the role is the name without "mod_", without the other map's own word and
 * without the number. A role the other map has not got falls back to a broader one
 * (radiant_path_destruction to radiant_path to radiant), and a ground no role fits stays as it is.
 * Lava stays lava. Every map's blends are in pak01; the maps themselves only name them.
 */
import fs from 'node:fs';
import path from 'node:path';
import type { VpkIndex } from './vpk-read.ts';

/** How many of the map's grounds another map must have a role for to be offered at all. */
export const GROUND_AT_LEAST = 3;

/** The game's maps that are terrains: dota_<word>.vpk beside the default dota.vpk, by word. */
export function terrainMaps(mapsDir: string): [string, string][] {
  let names: string[] = [];
  try { names = fs.readdirSync(mapsDir); } catch { return []; }
  const out: [string, string][] = [];
  for (const n of names) {
    const m = /^dota_([a-z0-9]+)\.vpk$/.exec(n.toLowerCase());
    // the editor's and the tools' maps are no terrains to play on
    if (m && !['loadout', 'sfm', 'vr'].includes(m[1])) out.push([m[1], path.join(mapsDir, n)]);
  }
  return out.sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0));
}

/** The terrain blends a map names, without the `.vmat_c` of the compiled file. */
export function blendsOf(map: VpkIndex): string[] {
  const out = new Set<string>();
  for (const p of [...map.paths()]) {
    const data = map.read(p);
    if (!data) continue;
    for (const m of data.toString('latin1').matchAll(/materials\/blends\/[A-Za-z0-9_/]+?\.vmat/g)) out.add(m[0].toLowerCase());
  }
  return [...out].sort();
}

/** A blend's role: its name without "mod_", the map's own word and the trailing number. */
export function roleOf(material: string, word: string): string {
  let name = material.split('/').pop()!;
  if (name.endsWith('.vmat')) name = name.slice(0, -5);
  if (name.startsWith('mod_')) name = name.slice(4);
  return name.split('_').filter((t) => t && t !== word && !/^\d+$/.test(t)).join('_');
}

/** Each of `ours` that `theirs` (another map's, its word `word`) has a ground for, and that ground. */
export function groundPairs(ours: string[], theirs: string[], word: string): Map<string, string> {
  // a map that keeps some of the default map's grounds beside its own: its own win their role
  const own = (x: string) => !!word && x.includes(word);
  const byRole = new Map<string, string>();
  for (const m of theirs.filter((x) => !x.includes('lava'))) {
    const role = roleOf(m, word), was = byRole.get(role);
    if (was === undefined || (!own(was) && own(m))) byRole.set(role, m);
  }
  const out = new Map<string, string>();
  for (const m of ours.filter((x) => !x.includes('lava'))) {
    let role = roleOf(m, '');
    for (;;) {
      const t = byRole.get(role);
      if (t !== undefined) {
        // a ground the map in force has itself is none of the other map's to give
        if (t !== m && !ours.includes(t)) out.set(m, t);
        break;
      }
      const i = role.lastIndexOf('_');
      if (i < 0) break;
      role = role.slice(0, i);
    }
  }
  return out;
}

/** Each of the game's terrains with a ground to give the map whose blends are `ours`, and its pairs. */
export function groundsFor(ours: string[], mapsDir: string, open: (file: string) => VpkIndex): [string, Map<string, string>][] {
  const out: [string, Map<string, string>][] = [];
  for (const [word, file] of terrainMaps(mapsDir)) {
    let theirs: string[];
    try { theirs = blendsOf(open(file)); } catch { continue; }
    const pairs = groundPairs(ours, theirs, word);
    if (pairs.size >= GROUND_AT_LEAST) out.push([word, pairs]);
  }
  return out;
}
