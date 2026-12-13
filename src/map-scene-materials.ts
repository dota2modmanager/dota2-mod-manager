/* What the light copy of the map keeps of each material of the toolchain's export (main's
 * looks/map_scene.rs, its material readers): the tint over a grey colour picture, a terrain blend's
 * layers and tint mask, a glow's colour, a prop's tint mask and specular, the wind's and the water's
 * pictures. Each reads the material's vmat, which the export writes into its extras, and finds a
 * picture among the export's textures by file name.
 */
import { toLinear, type GltfJson } from './map-world-node.ts';

const stem = (p: string) => p.split('/').pop()!.toLowerCase();
const vmatOf = (m: GltfJson) => m?.extras?.vmat;

/** The export's texture whose picture is this vtex (matched by file name), if the export kept it. */
export function textureNamed(vtex: string, textures: GltfJson[], images: GltfJson[]): number | null {
  const want = stem(vtex);
  const i = textures.findIndex((t) => { const n = images[t?.source]?.name; return typeof n === 'string' && stem(n) === want; });
  return i < 0 ? null : i;
}

/** A material's int param from its vmat (F_NORMAL_MAP and the like). */
export const vmatInt = (m: GltfJson, key: string): number | undefined => vmatOf(m)?.IntParams?.[key];

/** A linear colour channel back in sRGB (the inverse of the export's linearisation). */
export function linearToSrgb(c: number): number {
  const x = Math.min(1, Math.max(0, c));
  return x <= 0.0031308 ? x * 12.92 : 1.055 * x ** (1 / 2.4) - 0.055;
}

/** The tint over a material's grey colour picture (`image`, as the export names it): the
 *  g_vColorTint that goes with whichever g_tColor the picture is, linear; null for none or white. */
export function tintOf(material: GltfJson, image: string): [number, number, number] | null {
  const vmat = vmatOf(material);
  if (!vmat) return null;
  const want = stem(image);
  const suffix = Object.entries(vmat.TextureParams ?? {}).find(([k, v]) => k.startsWith('g_tColor') && typeof v === 'string' && stem(v) === want)?.[0].slice('g_tColor'.length) ?? '';
  const v = vmat.VectorParams?.[`g_vColorTint${suffix}`];
  if (!Array.isArray(v)) return null;
  const c = v.slice(0, 3).filter((x: unknown) => typeof x === 'number');
  if (c.length < 3 || c.every((x: number) => Math.abs(x - 1) < 1e-3)) return null;
  return [toLinear(c[0]), toLinear(c[1]), toLinear(c[2])];
}

/** A terrain blend's colour layers (multiblend.vfx: up to four), each as its texture, its tint
 *  linear and its UV scale; none for a material that is no blend, or one whose pictures were left out. */
export function blendLayers(material: GltfJson, textures: GltfJson[], images: GltfJson[]): [number, [number, number, number], number][] {
  const vmat = vmatOf(material);
  if (!vmat || !String(vmat.ShaderName ?? '').includes('multiblend')) return [];
  const out: [number, [number, number, number], number][] = [];
  for (let k = 0; k < 4; k++) {
    const vtex = vmat.TextureParams?.[`g_tColor${k}`];
    if (typeof vtex !== 'string') break;
    const t = textureNamed(vtex, textures, images);
    if (t === null) return [];
    const v = vmat.VectorParams?.[`g_vColorTint${k}`];
    const c = Array.isArray(v) ? v.slice(0, 3).filter((x: unknown) => typeof x === 'number') : [];
    const tint: [number, number, number] = c.length === 3 ? [toLinear(c[0]), toLinear(c[1]), toLinear(c[2])] : [1, 1, 1];
    const scale = vmat.FloatParams?.[`g_flTexCoordScale${k}`];
    out.push([t, tint, typeof scale === 'number' ? scale : 1]);
  }
  return out;
}

/** A texture the vmat names under `key`, when the switch `flag` is on. */
const flagged = (material: GltfJson, flag: string, key: string, textures: GltfJson[], images: GltfJson[]): number | null => {
  const vmat = vmatOf(material);
  if (vmat?.IntParams?.[flag] !== 1) return null;
  const vtex = vmat.TextureParams?.[key];
  return typeof vtex === 'string' ? textureNamed(vtex, textures, images) : null;
};

/** A terrain blend's tint mask (g_tTintMasks under F_TINT_MASK). */
export const tintMask = (m: GltfJson, t: GltfJson[], i: GltfJson[]) => flagged(m, 'F_TINT_MASK', 'g_tTintMasks', t, i);

/** A prop's tint mask (g_tTintMask under F_TINT_MASK): its green picks between g_vColorTint2 and the copy's tint. */
export const propTintMask = (m: GltfJson, t: GltfJson[], i: GltfJson[]) => flagged(m, 'F_TINT_MASK', 'g_tTintMask', t, i);

/** A glow's colour picture (global_lit_simple under F_TRANSLUCENT and F_ADDITIVE_BLEND, no overlay,
 *  with a scroll picture: the Dire's lava pit), which the export swapped for its scroll picture. */
export function glowColour(material: GltfJson, textures: GltfJson[], images: GltfJson[]): number | null {
  const vmat = vmatOf(material);
  const on = (k: string) => vmat?.IntParams?.[k] === 1;
  if (!vmat || !on('F_TRANSLUCENT') || !on('F_ADDITIVE_BLEND') || on('F_OVERLAY') || vmat.TextureParams?.g_tScrollSpeed === undefined) return null;
  const vtex = vmat.TextureParams?.g_tColor;
  return typeof vtex === 'string' ? textureNamed(vtex, textures, images) : null;
}

/** A prop's specular picture (global_lit_simple under F_SPECULAR, g_tSpecular). */
export function propSpecular(material: GltfJson, textures: GltfJson[], images: GltfJson[]): number | null {
  const shader = vmatOf(material)?.ShaderName;
  return typeof shader === 'string' && shader.startsWith('global_lit_simple') ? flagged(material, 'F_SPECULAR', 'g_tSpecular', textures, images) : null;
}

/** Two pictures the vmat names, each its texture or null. */
const pair = (vmat: GltfJson, a: string, b: string, textures: GltfJson[], images: GltfJson[]): [number | null, number | null] => {
  const of = (k: string) => { const v = vmat.TextureParams?.[k]; return typeof v === 'string' ? textureNamed(v, textures, images) : null; };
  return [of(a), of(b)];
};

/** A swaying material's wind mask and noise (under F_ENABLE_WIND); null for one that does not sway. */
export function windPictures(material: GltfJson, textures: GltfJson[], images: GltfJson[]): [number | null, number | null] | null {
  const vmat = vmatOf(material);
  return vmat?.IntParams?.F_ENABLE_WIND === 1 ? pair(vmat, 'g_tWindMask', 'g_tWindNoise', textures, images) : null;
}

/** The game's water's normal and noise (water_dota.vfx); null for a material that is not water. */
export function waterPictures(material: GltfJson, textures: GltfJson[], images: GltfJson[]): [number | null, number | null] | null {
  const vmat = vmatOf(material);
  return typeof vmat?.ShaderName === 'string' && vmat.ShaderName.startsWith('water_dota') ? pair(vmat, 'g_tNormal', 'g_tNoise', textures, images) : null;
}
