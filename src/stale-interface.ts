/* A catalog mod whose interface files are older than the game, put on after the patch.
 *
 * The repair after a patch (src/game-repair.ts) carries over the mods that were on when it landed:
 * it compares the game with a note taken before the update. A mod installed afterwards was in no
 * such note, and an old layout of it stops Dota at start all the same ("Unable to find child ... in
 * layout file play.xml"). The catalog's comparison (src/patch-impact.ts) knows those mods by name:
 * uploaded before a build that changed layouts or scripts they replace. It says how many, not which,
 * so a pak loses them only when the build changed as many as the mod has: then every one of them is
 * old. A mod with more of them than that is left as it is. Menu backgrounds are fitted instead of cut
 * (src/background-fit.ts). A second pass finds nothing to take out. From main's
 * `crates/mm-core/src/game/stale_interface.rs`. */
import fs from 'node:fs';
import path from 'node:path';
import { errorText } from './error-text.ts';
import { FileTx } from './file-tx.ts';
import { swapPak, type PakInstaller } from './generated-pak.ts';
import { repatchEntries } from './hud-repatch.ts';
import { updatable } from './mod-update.ts';
import { buildVpk, entryPath, fingerprintVpk, readVpkEntries, sharedVpkIndex } from './vpk.ts';
import type { Installer } from './installer.ts';
import type { Library } from './library.ts';
import type { PatchMark } from './patch-impact.ts';
import type { LibRecord } from './types.ts';

/** What a pass did, by the mods' names: the old interface files taken out with the mod still on,
 *  and the mods with nothing left without them, switched off. */
export interface Stale { carried: string[]; off: string[] }

/** How many interface files of this record's the catalog's marks say are older than the game, or null. */
export function markedLayouts(marks: Record<string, PatchMark>, rec: Pick<LibRecord, 'categoryId' | 'name' | 'styleLabel'>): number | null {
  if (rec.categoryId === 'backgrounds') return null;
  const mark = marks[`${rec.categoryId}|${rec.name}|`];
  if (mark?.level !== 'layout') return null;
  // a build that reached only some looks of a mod says which
  const look = String(rec.styleLabel ?? '');
  if (mark.looks?.length && look && !mark.looks.includes(look)) return null;
  return mark.layout || 0;
}

const interfaceCode = (p: string) => p.startsWith('panorama/') && (p.endsWith('.vxml_c') || p.endsWith('.vjs_c'));

type Inst = PakInstaller & Pick<Installer, 'langFileOnDisk' | 'masterIsOff' | 'log'>;

/** null: the mod has no such file, or more than the build changed. true: they are out and the mod
 *  stays on. false: there was nothing else, and the mod is off. */
function carry(installer: Inst, library: Pick<Library, 'update' | 'setEnabled'>, game: string, rec: LibRecord, changed: number): boolean | null {
  // the pak is replaced as a whole: a mod of more than one is left as it is
  const paks = rec.files.filter((f) => f.root === 'lang' && /_dir\.vpk$/i.test(f.relPath));
  if (paks.length !== 1) return null;
  const dir = installer.langFileOnDisk(paks[0].relPath);
  const buf = fs.readFileSync(dir);
  const entries = readVpkEntries(buf, dir);
  const pak01 = sharedVpkIndex(path.join(game, 'dota', 'pak01_dir.vpk'));
  const old = entries.map((e) => entryPath(e).toLowerCase()).filter((p) => interfaceCode(p) && pak01.has(p));
  if (!old.length || old.length > changed) return null;
  const { kept } = repatchEntries(entries, old, (p) => pak01.read(p));
  if (!kept.length) {
    FileTx.run(() => { installer.setEnabled(rec.files, false, rec.id); library.setEnabled(rec.id, false); }, installer.log);
    return false;
  }
  const files = swapPak(installer, rec, buildVpk(kept), false);
  // the catalog still knows the mod by the file it gave, or it would offer an update for ever
  library.update(rec.id, { files, ...(rec.fpOriginal ? {} : { fpOriginal: fingerprintVpk(buf) }) });
  return true;
}

/** Take the old interface files out of every marked catalog mod that is on. */
export function carryStale({ installer, library, game, marks, diag }: {
  installer: Inst;
  library: Pick<Library, 'list' | 'update' | 'setEnabled'>;
  game: string;
  marks: Record<string, PatchMark>;
  diag: (msg: string) => void;
}): Stale {
  const out: Stale = { carried: [], off: [] };
  if (installer.masterIsOff()) return out;
  for (const rec of library.list().filter((r) => r.enabled !== false && updatable(r) && markedLayouts(marks, r) !== null)) {
    try {
      const r = carry(installer, library, game, rec, markedLayouts(marks, rec) ?? 0);
      if (r === true) out.carried.push(rec.name); else if (r === false) out.off.push(rec.name);
    } catch (err) {
      diag(`old interface files: ${rec.name}: ${errorText(err)}`);
    }
  }
  if (out.carried.length || out.off.length) diag(`old interface files: taken out of ${out.carried.length} mod(s), ${out.off.length} switched off`);
  return out;
}
