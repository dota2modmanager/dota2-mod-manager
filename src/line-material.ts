/* The material a ground line wears (main's looks/highground_vmdl.rs pick_tinted_material): a solid
 * opaque white or neutral material of pak01, copied under a path of the app's own and tinted, so
 * neither a terrain's pak nor Optimization's groups overwrite or hide it. */
import { readKv3, numberOf, setNumber } from './kv3.ts';
import { writeKv3 } from './kv3-write.ts';
import { resourceBlock, resourceBlocks } from './resource.ts';
import { ntroVectors, readLoadoutMaterial } from './loadout-material.ts';
import { itemsOf, member, textOf } from './map-entities.ts';
import { HIGHGROUND_LINE, tintOf, type LineStyle, type Rgb } from './map-line-style.ts';
import type { VpkIndex } from './vpk.ts';

/** The high-ground line's own material. */
export const LINE_MATERIAL = 'materials/d2mm_highground_line.vmat';
/** The high-ground line's red-orange, before the brightness. */
export const LINE_SRGB: Rgb = [0.95, 0.16, 0.12];

/** Stock solid opaque materials of pak01 tried in order before materials/dev/ is searched. */
const STOCK_WHITE = ['materials/dev/primary_white.vmat_c', 'materials/dev/white.vmat_c', 'materials/dev/reflectivity_90.vmat_c',
  'materials/dev/reflectivity_80.vmat_c', 'materials/dev/reflectivity_70.vmat_c', 'materials/dev/reflectivity_60.vmat_c',
  'materials/dev/reflectivity_50.vmat_c', 'materials/dev/white_unlit.vmat_c', 'materials/default/default.vmat_c', 'materials/tools/toolswhite.vmat_c'];
const NOT_WHITE = ['black', 'transparent', 'nodraw', 'clip', 'fog', 'shadow', 'checker', 'grid', 'error'];

/** A line's material: the path its model names, the bytes to bundle (none for the map's own), whether
 * it is an overlay (F_OVERLAY), and the tint its draw call carries (white when the material holds it). */
export interface LineMaterial { path: string; bytes: Buffer | null; overlay: boolean; tintLinear: Rgb }

/** sRGB (0..1) in linear light, for a draw call's m_vTintColor. */
export const srgbToLinear = (c: Rgb): Rgb => c.map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)) as Rgb;

/** Every g_vColorTint of a material set to `srgb`, the material renamed; whether a tint was written. */
export function setMaterialColor(file: Buffer, name: string, srgb: Rgb): [Buffer, boolean] {
  if (resourceBlocks(file).some((b) => b.name === 'NTRO')) {
    const block = resourceBlock(file, 'DATA');
    const data = Buffer.from(block.data);
    let any = false;
    for (const [n, at] of ntroVectors(file)) {
      if (!n.startsWith('g_vColorTint')) continue;
      srgb.forEach((v, c) => { if (at + c * 4 + 4 <= data.length) { data.writeFloatLE(v, at + c * 4); any = true; } });
    }
    return any ? [block.replace(data), true] : [file, false];
  }
  const block = resourceBlock(file, 'DATA');
  const kv = readKv3(block.data);
  let any = false;
  for (const p of itemsOf(member(kv.root, 'm_vectorParams'))) {
    if (!textOf(member(p, 'm_name'))?.startsWith('g_vColorTint')) continue;
    itemsOf(member(p, 'm_value')).slice(0, 3).forEach((x, c) => { if (x.kind === 'number' && Number.isFinite(numberOf(kv, x))) any = setNumber(kv, x, srgb[c]) || any; });
  }
  const mn = member(kv.root, 'm_materialName');
  if (mn?.kind === 'string') mn.value = name;
  return [block.replace(writeKv3(kv)), any];
}

/** A solid opaque white material of pak01 copied to `path` (no _c) and tinted to `tinted` (sRGB, the
 * brightness in); null when pak01 has none. */
export function pickTintedMaterial(pak: VpkIndex, path: string, tinted: Rgb, fallbackLinear: Rgb): LineMaterial | null {
  const accept = (raw: Buffer): [boolean, boolean] | null => {
    const m = readLoadoutMaterial(raw);
    if (!m) return null;
    const shader = m.shader.toLowerCase();
    if (/dota_fow|water|sky/.test(shader) || (m.ints.F_TRANSLUCENT ?? 0) !== 0) return null;
    const overlay = (m.ints.F_OVERLAY ?? 0) !== 0;
    return [/simple|generic|unlit/.test(shader) || overlay, overlay];
  };
  let chosen: [Buffer, boolean] | null = null;
  for (const p of STOCK_WHITE) {
    const raw = pak.read(p);
    const ok = raw && accept(raw);
    if (raw && ok) { chosen = [raw, ok[1]]; break; }
  }
  if (!chosen) {
    for (const p of pak.paths()) {
      if (!p.endsWith('.vmat_c') || !(p.startsWith('materials/dev/') || p.startsWith('materials/default/')) || NOT_WHITE.some((b) => p.includes(b))) continue;
      const raw = pak.read(p);
      const ok = raw && accept(raw);
      if (raw && ok?.[0]) { chosen = [raw, ok[1]]; break; }
    }
  }
  if (!chosen) return null;
  let tintedBytes = chosen[0], inMaterial = false;
  try { [tintedBytes, inMaterial] = setMaterialColor(chosen[0], path, tinted); } catch { /* the copy as it was */ }
  return { path, bytes: tintedBytes, overlay: chosen[1], tintLinear: inMaterial ? [1, 1, 1] : fallbackLinear };
}

/** The high-ground line's material, in the style's colour. */
export function pickLineMaterial(pak: VpkIndex, style: LineStyle): LineMaterial | null {
  const tinted = tintOf(style, HIGHGROUND_LINE, LINE_SRGB);
  return pickTintedMaterial(pak, LINE_MATERIAL, tinted, srgbToLinear(tinted));
}
