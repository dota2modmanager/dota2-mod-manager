/* What the map the Optimization window builds is made from (main's looks/map_base.rs): the game's
 * default map, one of the game's terrains (maps/dota_winter.vpk), or a terrain of the catalog. A
 * catalog terrain is one of two things: a whole maps/dota.vpk ready to go (Dota Effect Studio's: Dota+
 * Winter, the TI terrains), which is the base, or a pak of the game's ground materials redrawn
 * (LowPoly, DarkPoly), which goes over the default map. Either is downloaded as an install would and
 * kept in the user's data, so a build after a Dota update finds it without the network.
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { t } from './i18n.ts';
import { openZip } from './safe-zip.ts';
import { entryPath, openVpkIndex } from './vpk-read.ts';
import { buildVpk, entryAt, type VpkEntry } from './vpk.ts';
import { gameInfo } from './model-glb-files.ts';

/** A base as the record names it: "game:winter", "catalog:LowPoly.zip"; none is the default map. */
export type Base = { game: string } | { catalog: string };

/** A base out of its name, or null for anything else. */
export function parseBase(s: string): Base | null {
  if (s.startsWith('game:')) {
    const w = s.slice(5);
    return /^[A-Za-z0-9]{1,16}$/.test(w) ? { game: w } : null;
  }
  if (!s.startsWith('catalog:')) return null;
  const f = s.slice(8);
  return f && f.length <= 200 && !/[/\\\0]/.test(f) && !f.includes('..') ? { catalog: f } : null;
}

/** A base's name, as parseBase reads it back. */
export const baseName = (b: Base) => ('game' in b ? `game:${b.game}` : `catalog:${b.catalog}`);

/** Where a catalog terrain's map is kept: one folder per archive name. */
export function catalogMap(userData: string, file: string): string {
  const hash = crypto.createHash('sha1').update(file).digest('hex');
  return path.join(userData, 'map-bases', hash.slice(0, 12), 'dota.vpk');
}

/** Where a catalog terrain that is a pak of materials is kept, beside where a map would be. */
export const catalogPak = (userData: string, file: string) => path.join(path.dirname(catalogMap(userData, file)), 'pak.vpk');

/** Whether a catalog terrain has been taken out of its archive, as a map or as a pak. */
export const catalogKept = (userData: string, file: string) => fs.existsSync(catalogMap(userData, file)) || fs.existsSync(catalogPak(userData, file));

/** A gameinfo.gi beside a kept terrain, sending the toolchain to the game for every material the map
 *  names and does not bring; without it a kept map exported with no materials at all. */
export function pointAtGame(game: string, userData: string, file: string): void {
  const gi = path.join(path.dirname(catalogMap(userData, file)), 'gameinfo.gi');
  // written only where there is none ('wx'); one there already, or none that can be written, leaves the export as it is
  try { fs.writeFileSync(gi, gameInfo(path.join(game, 'dota')), { flag: 'wx' }); } catch { /* there already, or the export goes without */ }
}

const notePath = (userData: string, file: string) => path.join(path.dirname(catalogMap(userData, file)), 'base.json');

/** Remember which upload the kept copy was taken from and when its map was built; with neither, nothing is written. */
export function noteKept(userData: string, file: string, sha: string | null, builtAt: number | null): void {
  if (sha === null && builtAt === null) return;
  const note = notePath(userData, file);
  fs.mkdirSync(path.dirname(note), { recursive: true });
  fs.writeFileSync(note, JSON.stringify({ sha256: sha, builtAt }));
}

function readNote(userData: string, file: string): Record<string, unknown> | null {
  try { const v = JSON.parse(fs.readFileSync(notePath(userData, file), 'utf8')); return v && typeof v === 'object' ? v : null; } catch { return null; }
}

/** The published hash the kept copy was taken from; null with no note. */
export function keptSha(userData: string, file: string): string | null {
  const v = readNote(userData, file)?.sha256;
  return typeof v === 'string' ? v : null;
}

/** When the kept copy's map was built, as noted at its download. */
export function keptBuiltAt(userData: string, file: string): number | null {
  const v = readNote(userData, file)?.builtAt;
  return typeof v === 'number' && Number.isFinite(v) ? v : null;
}

/** The archive a base's map is read from; null when it is not there. */
export function baseFile(game: string, userData: string, base: Base | null): string | null {
  const maps = path.join(game, 'dota', 'maps');
  const p = !base ? path.join(maps, 'dota.vpk')
    : 'game' in base ? path.join(maps, `dota_${base.game}.vpk`)
    // a pak of materials goes over the default map
      : fs.existsSync(catalogPak(userData, base.catalog)) ? path.join(maps, 'dota.vpk') : catalogMap(userData, base.catalog);
  return fs.existsSync(p) ? p : null;
}

/** A catalog terrain's pak of materials, as entries for the Optimization pak; none for a map. */
export function catalogEntries(userData: string, base: Base | null): VpkEntry[] {
  if (!base || !('catalog' in base)) return [];
  try {
    const ix = openVpkIndex(catalogPak(userData, base.catalog));
    return [...ix.paths()].flatMap((p) => { const d = ix.read(p); return d ? [entryAt(p, d)] : []; });
  } catch { return []; }
}

/** What the 3D map draws a catalog pak from: the default map with the pak's files in the same archive,
 *  made once beside the pak; the toolchain takes a material from the archive before the game's. */
export function catalogPreview(game: string, userData: string, file: string): string | null {
  const out = path.join(path.dirname(catalogPak(userData, file)), 'preview.vpk');
  if (fs.existsSync(out)) return out;
  try {
    const def = openVpkIndex(path.join(game, 'dota', 'maps', 'dota.vpk'));
    const entries = new Map<string, VpkEntry>();
    for (const p of def.paths()) { const d = def.read(p); if (d) entries.set(p, entryAt(p, d)); }
    for (const e of catalogEntries(userData, { catalog: file })) entries.set(entryPath(e), e);
    const part = `${out}.part`;
    fs.writeFileSync(part, buildVpk([...entries.values()]));
    fs.renameSync(part, out);
    return out;
  } catch { return null; }
}

/** The maps/dota.vpk out of a catalog terrain's archive, written to `to`; an archive with a pak of
 *  materials instead has the pak kept beside it (catalogPak). */
export function takeCatalogMap(zip: string, to: string): void {
  const z = openZip(zip);
  const map = z.files.find((f) => { const l = f.path.replace(/\\/g, '/').toLowerCase(); return l === 'maps/dota.vpk' || l.endsWith('/maps/dota.vpk'); });
  let file = map, dest = to;
  if (!file) {
    file = z.files.find((f) => f.path.toLowerCase().endsWith('.vpk'));
    if (!file) throw new Error(t('в архиве нет .vpk файлов'));
    dest = path.join(path.dirname(to), 'pak.vpk');
  }
  const bytes = file.read();
  fs.mkdirSync(path.dirname(dest), { recursive: true });
  const part = `${dest}.part`;
  fs.writeFileSync(part, bytes);
  fs.renameSync(part, dest);
}
