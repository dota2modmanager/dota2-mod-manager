/* A catalog Trees mod shown on the Optimization window's map before it goes in (main's
 * looks/map_mod_trees.rs). The mod's archive is the catalog's own download, the one an install
 * would use; the models and materials it carries are unpacked into a little game folder of loose
 * files whose gameinfo.gi sends the toolchain to the mod's files first and the real game after,
 * and each tree model of the mod is exported from there (src/model-glb.ts looseGlb) for the map to
 * stand in place of the game's tree of the same name. The window swaps trees by model name, so the
 * list names the mod's tree models.
 */
import fs from 'node:fs';
import path from 'node:path';

import { openZip, safeJoin } from './safe-zip.ts';
import { openVpkIndex } from './vpk.ts';
import { gameInfo, sourceOf } from './model-glb.ts';
import { isVolume } from './mod-sounds.ts';

/** The list of the mod's tree models, written last: its presence says the unpacking finished. Named
 *  as main names it, so an older unpacking of either build is done again. */
export const LIST = 'trees-3.json';

/** A file of the mod the map may need to draw its models: anything but what a model never names. A
 *  mod keeps its materials where its author likes (dota2pornfx/materials/cone_tree.vmat), so a list
 *  of folders to take would miss them, and the model's material came out empty, drawn white. */
export function wanted(p: string): boolean {
  const l = p.toLowerCase();
  return !['particles/', 'sounds/', 'soundevents/', 'panorama/', 'scripts/', 'resource/', 'maps/'].some((x) => l.startsWith(x));
}

/** The mod's tree models as the window names them ("models/props_tree/tree_pine_01.vmdl"): a tree's
 *  stump and close-up copy are parts the map never shows standing. */
export function treeModels(paths: Iterable<string>): string[] {
  const out = [...paths]
    .map((p) => p.replace(/\\/g, '/').toLowerCase())
    .filter((l) => l.startsWith('models/') && l.endsWith('.vmdl_c') && l.includes('tree') && !l.includes('_stump') && !l.includes('_inspector'))
    .map((l) => l.slice(0, -2));
  return [...new Set(out)].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
}

/** A loose file of the archive as a game path: the part from its "models/" or "materials/" folder on,
 *  whatever folder the author packed it in; null for the rest. */
export function loosePath(rel: string): string | null {
  const low = rel.replace(/\\/g, '/').toLowerCase();
  const at = ['models/', 'materials/'].map((k) => (low.startsWith(k) ? 0 : (low.indexOf(`/${k}`) + 1) || -1)).filter((i) => i >= 0);
  return at.length ? low.slice(Math.min(...at)) : null;
}

function writeAt(source: string, p: string, bytes: Buffer): void {
  const to = safeJoin(source, p);
  fs.mkdirSync(path.dirname(to), { recursive: true });
  fs.writeFileSync(to, bytes);
}

/** The mod's archive unpacked into `root`: the models and materials of every VPK in it and of its
 *  loose files, gameinfo.gi beside them, and the list of its tree models, which it answers. */
export function unpackTrees(zip: string, root: string, dota: string): string[] {
  fs.rmSync(root, { recursive: true, force: true });
  const source = sourceOf(root), vpks = path.join(root, 'vpk');
  fs.mkdirSync(source, { recursive: true });
  fs.mkdirSync(vpks, { recursive: true });
  const written: string[] = [];
  const dirs: string[] = [];
  for (const f of openZip(zip).files) {
    const name = f.path.split('/').pop()!;
    if (name.toLowerCase().endsWith('.vpk')) {
      // the archives side by side under their own names, so a _dir.vpk finds its volumes
      const to = safeJoin(vpks, name);
      fs.writeFileSync(to, f.read());
      if (!isVolume(name)) dirs.push(to);
      continue;
    }
    const p = loosePath(f.path);
    if (p && wanted(p)) { writeAt(source, p, f.read()); written.push(p); }
  }
  for (const dir of dirs) {
    const ix = openVpkIndex(dir);
    for (const p of [...ix.paths()].filter(wanted)) {
      const bytes = ix.read(p);
      if (bytes) { writeAt(source, p, bytes); written.push(p); }
    }
  }
  fs.rmSync(vpks, { recursive: true, force: true });
  fs.writeFileSync(path.join(source, 'gameinfo.gi'), gameInfo(dota, source));
  const models = treeModels(written);
  fs.writeFileSync(path.join(root, LIST), JSON.stringify(models));
  return models;
}

/** The list an earlier unpacking left, if it finished. */
export function listedTrees(root: string): string[] | null {
  try {
    const l: unknown = JSON.parse(fs.readFileSync(path.join(root, LIST), 'utf-8'));
    return Array.isArray(l) ? l.map(String) : null;
  } catch { return null; }
}
