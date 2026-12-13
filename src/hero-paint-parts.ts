/* The parts of a hero's model in the recolour (src/hero-paint-service.ts, src/paint-recipe.ts): each
 * colour texture is a part, the materials drawn from it carry its masks (the material: metalness,
 * gloss, shine, rim), and the window shows each part as a small picture with the colour zones in it.
 * From main's looks/hero_paint_parts.rs.
 */
import { readLoadoutMaterial } from './loadout-material.ts';
import { partOf, zoneShares, ZONES } from './paint-recipe.ts';
import { composeArt, decodeRgba, shrinkPng } from './paint-art.ts';
import { pngFromVtex } from './vtex.ts';
import type { VpkIndex } from './vpk.ts';

/** A material drawn from a colour texture: its file (no _c, as the 3D preview names it) and its
 *  masks, as compiled paths; null where it has none and so no material to change. */
export interface MaterialOf { vmat: string; masks1: string | null; masks2: string | null }

const compiled = (p: string) => { const l = p.toLowerCase().replace(/\\/g, '/'); return l.endsWith('_c') ? l : `${l}_c`; };
/** The folder of a path, with its slash. */
export const dirOf = (p: string): string => p.slice(0, p.lastIndexOf('/') + 1);

/** The materials beside each colour texture that are drawn from it: a model's materials sit in the
 *  folder of their textures. */
export function materialsByColor(index: Pick<VpkIndex, 'read' | 'paths'>, colors: string[]): Map<string, MaterialOf[]> {
  const want = new Set(colors);
  const dirs = new Set(colors.map(dirOf).filter(Boolean));
  const out = new Map<string, MaterialOf[]>();
  const vmats = [...index.paths()].filter((p) => p.endsWith('.vmat_c') && dirs.has(dirOf(p))).slice(0, 400);
  for (const p of vmats) {
    const m = readLoadoutMaterial(index.read(p));
    if (!m) continue;
    const tex = (k: string) => (m.textures[k] ? compiled(m.textures[k]) : null);
    const color = tex('g_tColor');
    if (!color || !want.has(color)) continue;
    if (!out.has(color)) out.set(color, []);
    out.get(color)!.push({ vmat: p.replace(/_c$/, ''), masks1: tex('g_tMasks1'), masks2: tex('g_tMasks2') });
  }
  return out;
}

/** A part of a model layer as the window lists it. */
export interface PartView { id: string; file: string; materials: string[]; masks: boolean }

/** The parts of a model layer: each texture's part, its file, the materials drawn from it (for the
 *  3D preview to paint) and whether it has masks to change. Two textures of one name are one part,
 *  as the build paints them: the first one's picture, the materials of both. */
export function partsView(files: string[], mats: Map<string, MaterialOf[]>): PartView[] {
  const parts = new Map<string, PartView>();
  for (const f of files) {
    const own = mats.get(f) ?? [];
    const id = partOf(f);
    if (!parts.has(id)) parts.set(id, { id, file: f, materials: [], masks: false });
    const part = parts.get(id)!;
    for (const m of own) if (!part.materials.includes(m.vmat)) part.materials.push(m.vmat);
    part.masks ||= own.some((m) => m.masks1 !== null || m.masks2 !== null);
  }
  return [...parts.values()];
}

/** A part's picture for the window, and the zones in it. */
export interface PartPicture { picture: string; zones: [string, number, string][] }

/** Each colour texture as a small picture, and the zones in it, by file. A texture it could not read
 *  is left out and named to `log`. */
export async function partPictures(index: Pick<VpkIndex, 'read'>, files: string[], art: (file: string) => Buffer | null,
  decode: (vtex: Buffer) => Promise<Buffer>, log: (msg: string) => void): Promise<Record<string, PartPicture>> {
  const out: Record<string, PartPicture> = {};
  for (const f of files.filter((x) => x.startsWith('materials/') && x.endsWith('.vtex_c')).slice(0, 32)) {
    try {
      const file = index.read(f);
      if (!file) throw new Error('not in the game');
      let png = pngFromVtex(file) ?? await decode(file);
      // the player's drawing is part of the picture: its colours get zones too
      const drawn = art(f);
      if (drawn) png = composeArt(png, drawn);
      const small = shrinkPng(png, 256) ?? png;
      const zones = zoneShares(decodeRgba(small).rgba).map(([z, share, hex]): [string, number, string] => [ZONES[z], share, hex]);
      out[f] = { picture: `data:image/png;base64,${small.toString('base64')}`, zones };
    } catch (err) {
      log(`hero paint: no picture of ${f}: ${(err as Error).message}`);
    }
  }
  return out;
}
