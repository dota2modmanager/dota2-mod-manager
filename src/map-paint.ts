/* A catalog terrain that is a pak of materials, as the Optimization window's 3D map takes it (main's
 * looks/map_paint.rs): the default map stays loaded and only its materials change, so picking LowPoly
 * or Mossy Cobblestone is a few pictures rather than a whole map exported again.
 *
 * The pak's materials sort four ways: those on the fog of war's shader (or see-through at no opacity),
 * which the game draws as nothing; waters, whose numbers the window's water takes; terrain blends,
 * whose layers go to the ground; and every other one, a picture and a tint. The window matches each
 * by its material's path to the map's own.
 */
import { readLoadoutMaterial, type NativeMaterial } from './loadout-material.ts';
import { toLinear } from './map-world-node.ts';
import type { VpkIndex } from './vpk-read.ts';

type Rgb = [number, number, number];
/** One layer of a terrain blend: its picture as the material names it, its tint (linear) and its UV scale. */
export type GroundLayer = [string, Rgb, number];

/** What a pak does to the map's materials, by each material's path ("materials/x/y.vmat"). */
export interface PakLook {
  /** drawn as nothing */
  hidden: string[];
  /** a picture, a tint (linear) and how many times the picture goes into one UV unit */
  plain: Map<string, [string | null, Rgb, number]>;
  /** a terrain blend's layers */
  grounds: Map<string, GroundLayer[]>;
  /** a water's numbers, for the window's water to take in place of the map's own */
  waters: Map<string, NativeMaterial>;
}

const tintOf = (v: number[] | undefined): Rgb => (v && v.length >= 3 ? [toLinear(v[0]), toLinear(v[1]), toLinear(v[2])] : [1, 1, 1]);

/** A terrain blend's colour layers (main's map_ground.rs layers_of): up to four, each picture, tint and scale. */
export function layersOf(m: NativeMaterial): GroundLayer[] {
  const out: GroundLayer[] = [];
  for (let k = 0; k < 4; k++) {
    const tex = m.textures[`g_tColor${k}`];
    if (!tex) break;
    out.push([tex.toLowerCase(), tintOf(m.vectors[`g_vColorTint${k}`]), m.floats[`g_flTexCoordScale${k}`] ?? 1]);
  }
  return out;
}

/** The pak's materials read. */
export function pakLook(pak: VpkIndex): PakLook {
  const out: PakLook = { hidden: [], plain: new Map(), grounds: new Map(), waters: new Map() };
  for (const p of [...pak.paths()].filter((x) => x.endsWith('.vmat_c'))) {
    const name = p.replace(/(_c)+$/, '');
    const m = readLoadoutMaterial(pak.read(p));
    if (!m) continue;
    const shader = m.shader.toLowerCase();
    // a see-through material at no opacity draws nothing in the game either: LowPoly's puddles
    const unseen = (m.ints.F_TRANSLUCENT ?? 0) !== 0 && m.floats.g_flOpacityScale === 0;
    if (shader.includes('dota_fow') || unseen) out.hidden.push(name);
    else if (shader.includes('water')) out.waters.set(name, m);
    else if (shader.includes('multiblend')) {
      const layers = layersOf(m);
      if (layers.length) out.grounds.set(name, layers);
    } else {
      const tex = (m.textures.g_tColor ?? m.textures.g_tColor0)?.toLowerCase() ?? null;
      const uv = m.vectors.g_vTexCoordScale?.[0];
      out.plain.set(name, [tex, tintOf(m.vectors.g_vColorTint), uv !== undefined && uv > 0 ? uv : 1]);
    }
  }
  return out;
}

/** Every picture the look needs, each once. */
export function lookTextures(look: PakLook): string[] {
  const all = [...[...look.plain.values()].flatMap(([t]) => (t ? [t] : [])), ...[...look.grounds.values()].flat().map((l) => l[0])];
  return [...new Set(all)];
}

/**
 * decor:paint's answer for a pak: what it hides, each other material's picture (PNG bytes), tint and
 * UV scale, each ground's layers (a ground with a picture missing is left out whole), and each
 * water's numbers under the names the map's own materials carry them.
 */
export function paintAnswer(look: PakLook, pictures: Record<string, Buffer | null>) {
  const png = (t: string | null) => (t ? pictures[t] ?? null : null);
  const grounds: Record<string, { png: Buffer; tint: Rgb; scale: number }[]> = {};
  for (const [n, layers] of look.grounds) {
    const list = layers.flatMap(([t, tint, scale]) => { const p = png(t); return p ? [{ png: p, tint, scale }] : []; });
    if (list.length === layers.length) grounds[n] = list;
  }
  return {
    kind: 'pak' as const, hidden: look.hidden,
    plain: Object.fromEntries([...look.plain].map(([n, [t, tint, uv]]) => [n, { png: png(t), tint, uv }])),
    grounds,
    waters: Object.fromEntries([...look.waters].map(([n, m]) => [n, { FloatParams: m.floats, VectorParams: m.vectors, IntParams: m.ints }])),
  };
}
