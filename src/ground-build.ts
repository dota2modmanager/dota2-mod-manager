/* The low-poly ground built for the game (main's looks/ground_build.rs): each picture the map's
 * grounds paint with, cut into flat triangles of its own colours (src/ground-facets.ts), compiled by
 * Valve's resource compiler into the game's texture format and put in the map record's pak under the
 * picture's own path, so every ground that paints with it is in polygons and no material changes. The
 * compiler comes with the Workshop Tools, as for a hero's paint, and a picture compiles as the colour
 * of a material of the hero shader: the shader only names it.
 *
 * The pictures come out of the game as PNG through the toolchain (src/model-glb.ts sprites), the same
 * the Optimization window's 3D map shows, so the build is what the window showed. */
import { facetPng, type Facets } from './ground-facets.ts';
import { readLoadoutMaterial } from './loadout-material.ts';
import { layersOf } from './map-paint.ts';
import { entryAt, entryPath, type VpkEntry, type VpkIndex } from './vpk.ts';
import type { CompileJob } from './resource-compiler.ts';

/** Where the pictures are staged for the compiler, and what it names the compiled ones. */
const STAGE = 'materials/d2mm_ground';
const OWN = /^materials\/d2mm_ground\/(t\d+)_png_[0-9a-f]+\.vtex_c$/;

/** The pictures these ground materials paint with (their colour layers), each once, as the material names them. */
export function groundTextures(pak: VpkIndex, materials: string[]): string[] {
  const out: string[] = [];
  for (const m of materials) {
    const mat = readLoadoutMaterial(pak.read(m.endsWith('_c') ? m : `${m}_c`));
    if (!mat) continue;
    for (const [tex] of layersOf(mat)) if (!out.includes(tex)) out.push(tex);
  }
  return out;
}

/** A texture's compiled path. */
export const compiled = (tex: string) => (tex.endsWith('_c') ? tex : `${tex}_c`);

/** What to stage for one compile of these pictures, and which game texture each staged one stands
 * for: a PNG and a hero-shader material naming it per picture. */
export function groundJob(pictures: [string, Buffer][]): [CompileJob, Map<string, string>] {
  const files: CompileJob['files'] = [];
  const compile: string[] = [];
  const names = new Map<string, string>();
  pictures.forEach(([tex, png], n) => {
    const source = `${STAGE}/t${n}.png`, vmat = `${STAGE}/t${n}.vmat`;
    files.push({ path: source, data: png }, { path: vmat, data: Buffer.from(`Layer0\n{\n\tshader "hero.vfx"\n\tTextureColor "${source}"\n}\n`) });
    compile.push(vmat);
    names.set(`t${n}`, compiled(tex));
  });
  return [{ id: 'map_ground', files, compile }, names];
}

/** The compiler's output under the game's paths: a compiled picture of ours in place of the texture
 * it was cut from; the material the compile needed stays out. */
export function placed(out: VpkEntry[], names: Map<string, string>): VpkEntry[] {
  return out.flatMap((e) => {
    const c = OWN.exec(entryPath(e));
    const to = c && names.get(c[1]);
    return to ? [entryAt(to, e.data)] : [];
  });
}

/** The pictures of these grounds in polygons, compiled, as entries of the pak; the compiler's error,
 * written for people, when the Workshop Tools are missing. */
export async function faceted(pak: VpkIndex, materials: string[], facets: Facets,
  sprites: (textures: string[]) => Promise<Record<string, Buffer | null>>,
  compile: (job: CompileJob) => Promise<VpkEntry[]>, log: (msg: string) => void = () => {}): Promise<VpkEntry[]> {
  const textures = groundTextures(pak, materials);
  if (!textures.length) return [];
  const pictures: [string, Buffer][] = [];
  for (const [tex, png] of Object.entries(await sprites(textures))) {
    if (!png) continue;
    try { pictures.push([tex, facetPng(png, facets)]); } catch { /* a picture that does not decode */ }
  }
  // without the toolchain there are no pictures, and the window had no map to show either
  if (!pictures.length) { log('map ground: no pictures to cut, the toolchain is missing'); return []; }
  const [job, names] = groundJob(pictures);
  let out: VpkEntry[];
  // Valve's compiler now and then dies after it has written its output: one more try
  try { out = await compile(job); } catch (err) {
    log(`map ground: compiling again after: ${String((err as Error)?.message ?? err).slice(0, 200)}`);
    out = await compile(job);
  }
  const made = placed(out, names);
  log(`map ground: ${made.length} of ${textures.length} pictures in polygons`);
  return made;
}
