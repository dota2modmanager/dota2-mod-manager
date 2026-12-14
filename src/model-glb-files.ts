/* The files of the models cache (src/model-glb.ts): where a model's GLB and a texture's picture land
 * under an export folder, the toolchain's arguments, and the little game folder a lone model or a
 * mod's loose files are exported from. */
import fs from 'node:fs';
import path from 'node:path';
import { CUBE_FACES, cubeStrip } from './png-strip.ts';

/** A model path as the game names it, compiled or not, or null for one that is not a model. */
export function modelFile(model: string): string | null {
  const m = /^(models\/[\w/.-]+?)\.vmdl(_c)?$/i.exec(String(model || '').replace(/\\/g, '/').trim());
  return m && !m[1].includes('..') ? `${m[1].toLowerCase()}.vmdl_c` : null;
}

/** Where the toolchain puts a model's GLB under its output folder: the archive's layout, .glb for .vmdl_c. */
export function glbAt(root: string, file: string): string {
  return path.join(root, ...file.replace(/\.vmdl_c$/, '.glb').split('/'));
}

/**
 * The GLB a model's export left, or null. Asked for one model, the toolchain names the file after
 * -o; but a body that brings its physics along is two files, and then -o is a folder holding the
 * archive's layout: abaddon.glb/models/heroes/abaddon/abaddon.glb. Read as a file, that folder
 * failed the whole 3D preview (2026-11-04).
 */
export function foundGlb(root: string, file: string): string | null {
  const at = glbAt(root, file);
  const stat = fs.statSync(at, { throwIfNoEntry: false });
  if (stat?.isFile()) return at;
  const inside = stat?.isDirectory() ? glbAt(at, file) : null;
  return inside && fs.statSync(inside, { throwIfNoEntry: false })?.isFile() ? inside : null;
}

/** A gameinfo.gi that sends the toolchain to this game folder for what a lone file refers to; with
 *  `first`, a mod's loose folder searched before the game, so its own materials and pictures win. */
export const gameInfo = (dota: string, first?: string) => {
  const games = [...(first ? [first] : []), dota].map((d) => `\t\t\tGame\t"${d.replace(/\\/g, '/')}"\n`).join('');
  return `"GameInfo"\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n${games}\t\t}\n\t}\n}\n`;
};

/** Where a mod's game files lie loose under a folder of looseRoot's (main's map_mod_trees.rs source_of). */
export const sourceOf = (root: string) => path.join(root, 'source', 'game', 'mm');

/** A texture path a mod may name: under any folder its author chose, but never out of it. */
export function looseTexture(t: string): boolean {
  return t.endsWith('.vtex') && !t.startsWith('/') && !t.split('/').some((x) => !x || x === '.' || x === '..') && !/[\x00-\x1f\\:*?"<>|]/.test(t);
}

/** A clip name no model has: the bones without any animation (exportArgs). */
const NO_CLIP = 'mm-no-clip';

/** The toolchain's arguments for these models out of this archive into this folder. */
export function exportArgs(pakFile: string, out: string, files: string[], clips: string[] | 'all', materials = false): string[] {
  // a body for its clips alone: the window has its pictures already, and Axe's 75 clips are one 11 MB file in 1.6 s
  if (clips === 'all') return ['-i', pakFile, '-o', out, '-d', '-f', files.join(','), '--gltf_export_format', 'glb', '--gltf_export_animations', ...(materials ? ['--gltf_export_materials'] : [])];
  const args = ['-i', pakFile, '-o', out, '-d', ...(files.length ? ['-f', files.join(',')] : []), '--gltf_export_format', 'glb', '--gltf_export_materials'];
  // the toolchain writes a model's bones only with its clips; a wearable gets its bones and a list
  // that names no clip, so it follows the body's bones without a file full of its own animations
  args.push('--gltf_export_animations', '--gltf_animation_list', clips.length ? clips.join(',') : NO_CLIP);
  return args;
}

/** Where a texture's picture landed: the file itself, or the largest frame of its sheet. */
export function spriteAt(root: string, texture: string): string | null {
  const base = path.join(root, texture.replace(/\.vtex$/, ''));
  if (fs.existsSync(`${base}.png`)) return `${base}.png`;
  let names: string[] = [];
  try { names = fs.readdirSync(path.dirname(base)); } catch { return null; }
  // a sheet comes out as frames of its first sequence (name_seq0_3.png), or a picture per sequence
  // (name_seq12.png: Crystal Maiden's fleks3, 64 specks); missed, its systems drew solid dots
  const stem = path.basename(base).toLowerCase();
  const frame = (n: string) => n.toLowerCase().startsWith(`${stem}_seq`) && /_seq(0_\d+|\d+)\.png$/i.test(n.slice(stem.length));
  const frames = names.filter(frame).map((n) => path.join(path.dirname(base), n));
  return frames.sort((a, b) => fs.statSync(b).size - fs.statSync(a).size)[0] || null;
}

/**
 * A cube texture's picture: the toolchain writes its six faces apart (name_rt.png…), and the preview
 * reads them as one strip (src/png-strip.ts), made here once and kept beside them as name.png.
 */
export function cubeAt(root: string, texture: string): string | null {
  const base = path.join(root, texture.replace(/\.vtex$/, ''));
  const faces = CUBE_FACES.map((f) => `${base}_${f}.png`);
  if (!faces.every((f) => fs.existsSync(f))) return null;
  const strip = cubeStrip(faces.map((f) => fs.readFileSync(f)));
  if (!strip) return null;
  fs.writeFileSync(`${base}.png`, strip);
  return `${base}.png`;
}
