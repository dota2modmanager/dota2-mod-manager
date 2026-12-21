/* The fog of war's edge for the Optimization window (src/map-optimize.ts, group "fowEdge"; main's
 * looks/map_fow.rs): the frame's last pass swapped for the game's own pass that draws the fog's edge
 * as a line, its blur at 0. */
import { readKv3, numberOf, setNumber, type Kv3Node } from './kv3.ts';
import { writeKv3 } from './kv3-write.ts';
import { references, resourceBlock, setReferences } from './resource.ts';
import { itemsOf, member, textOf } from './map-entities.ts';
import type { VpkIndex } from './vpk.ts';

/** The material the game draws the frame's last pass with, the fog of war among it. */
export const FOW_MATERIAL = 'materials/dev/deferred_post_process.vmat_c';
/** The game's material on the pass that draws the fog's edge as a line (the Aghanim's Labyrinth's). */
export const FOW_FROM = 'materials/dev/deferred_post_process_aghanim.vmat_c';
// Item 18713 in items_game uses the Battle Pass variant. Keep its lighting and height fade.
export const FOW_BP = 'materials/dev/deferred_post_process_aghanim_bp.vmat_c';

export function aghanimFow(pak: VpkIndex): Buffer {
  const file = pak.read(FOW_BP);
  if (!file || references(file).some((path) => !pak.has(path + '_c'))) throw new Error('Missing Aghanim fog assets');
  const data = resourceBlock(file, 'DATA');
  const kv = readKv3(data.data);
  const name = member(kv.root, 'm_materialName');
  if (name?.kind === 'string') name.value = FOW_MATERIAL.replace(/_c$/, '');
  return data.replace(writeKv3(kv));
}

/** Its numbers for a fog that looks like the game's own: dark, no stars, no vignette, a thin line at
 * its edge, the blur and the line's wobble at 0 (benched in main, 2026-12-11). */
export const FOW_FLOATS: [string, number][] = [
  ['g_flBackgroundBrightness', 20], ['g_flBoundarySeparation', 1], ['g_flBoundaryStrength', 8],
  ['g_flBoundaryWobbleSpeed', 1], ['g_flBoundaryWobbleStrength', 0], ['g_flFOWDarkening', 0.4],
  ['g_flFOWSoftness', 0], ['g_flHeightFadeDistance', 500], ['g_flHeightFadeStart', -1000],
  ['g_flSparklyBrightness', 0.05], ['g_flVignetteStrength', 0],
];
/** The starfield and the nebula as the game's plain black, its alpha 1. */
export const FOW_TEXTURES: [string, string][] = [
  ['g_tFog', 'materials/dev/primary_black_color_tga_8d793cce.vtex'],
  ['g_Nebula', 'materials/dev/primary_black_color_tga_8d793cce.vtex'],
];

/** The frame's last pass on the fog of war's line, its edge sharp: the game's Aghanim material with
 * FOW_FLOATS and FOW_TEXTURES, named as the pass's own material. */
export function sharpFow(pak: VpkIndex): Buffer {
  const file = pak.read(FOW_FROM);
  if (!file) throw new Error(`no ${FOW_FROM}`);
  for (const [, tex] of FOW_TEXTURES) if (!pak.has(`${tex}_c`)) throw new Error(`no ${tex}_c`);
  const data = resourceBlock(file, 'DATA');
  const kv = readKv3(data.data);
  const nameOf = (p: Kv3Node) => textOf(member(p, 'm_name'));
  let set = 0;
  for (const p of itemsOf(member(kv.root, 'm_floatParams'))) {
    const v = FOW_FLOATS.find(([n]) => n === nameOf(p))?.[1];
    if (v === undefined) continue;
    // the value's key differs between material versions, as src/loadout-material.ts reads it
    for (const key of ['m_flValue', 'm_value']) {
      const x = member(p, key);
      if (x?.kind === 'number' && Number.isFinite(numberOf(kv, x)) && setNumber(kv, x, v)) set++;
    }
  }
  for (const p of itemsOf(member(kv.root, 'm_vectorParams')).filter((q) => nameOf(q) === 'g_vSparklyColor')) {
    for (const key of ['m_value', 'm_vValue']) for (const x of itemsOf(member(p, key))) if (x.kind === 'number') setNumber(kv, x, 1);
  }
  const gone: string[] = [];
  for (const p of itemsOf(member(kv.root, 'm_textureParams'))) {
    const to = FOW_TEXTURES.find(([n]) => n === nameOf(p))?.[1];
    if (!to) continue;
    for (const key of ['m_pValue', 'm_value']) {
      const n = member(p, key);
      if (n?.kind !== 'string') continue;
      gone.push(n.value.replace(/_c$/, ''));
      n.value = n.value.endsWith('_c') ? `${to}_c` : to;
    }
  }
  const name = member(kv.root, 'm_materialName');
  if (name?.kind === 'string') name.value = FOW_MATERIAL.replace(/_c$/, '');
  if (set !== FOW_FLOATS.length || gone.length !== FOW_TEXTURES.length) {
    throw new Error(`${FOW_FROM}: ${set} numbers and ${gone.length} pictures of the fog found`);
  }
  const out = data.replace(writeKv3(kv));
  const names = references(out).filter((n) => !gone.includes(n));
  for (const [, tex] of FOW_TEXTURES) if (!names.includes(tex)) names.push(tex);
  return setReferences(out, names);
}
