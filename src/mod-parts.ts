/**
 * The items inside an installed hero pack, and the pack without some of them.
 *
 * A pack of cosmetics (a set from Effect Studio, another changer, or one an author compiled by hand)
 * puts items in two places: models at the paths of the hero's slots (`invoker_head.vmdl_c` holding
 * another head, or the invisible box that empties the slot), and items sewn into the hero's body
 * (src/model-merge.ts), often with a copy, or an empty box, left at the slot's path. Which item a
 * piece is comes from its materials: every item of the hero is read out of the game's pak01 and its
 * model's materials are its signature. So one item can be in the body and in its slot at once, and
 * switching it off takes it out of both: its draw calls are cut out of every model of the pack
 * (src/model-parts.ts), a model at one of the game's own paths with nothing left to draw goes, so
 * the game's own item is back there, and so does a slot's empty box once every item of that slot is off.
 *
 * The pack in the game folder is rewritten, as dropping its item pictures does
 * (src/item-icons-drop.ts); the file as it was installed is kept in `userData/mod-parts/` the first
 * time, every change is built from that copy, and with everything on again the copy goes back in
 * byte for byte. The copy stays as long as the mod does. From main's
 * `crates/mm-core/src/install/mod_parts.rs`.
 */
import fs from 'node:fs';
import path from 'node:path';
import { FileTx } from './file-tx.ts';
import { t } from './i18n.ts';
import { MASTER_OFF } from './installer-files.ts';
import { partsOf, trimPack, type Part } from './mod-parts-plan.ts';
import { buildVpk, crc32 } from './vpk-write.ts';
import { readVpkEntries, type VpkIndex } from './vpk-read.ts';
import type { LibRecord } from './types.ts';

export { partsOf, trimPack, type Part } from './mod-parts-plan.ts';
export { heroFolder, isBodyModel, swapsOf } from './mod-parts-game.ts';

/** The folder in userData that keeps each trimmed pack as it was installed. */
export const STASH_DIR = 'mod-parts';

/** The keys of a record's parts that are off. */
export const partsOff = (rec: LibRecord): Set<string> =>
  new Set(Array.isArray(rec.partsOff) ? rec.partsOff.filter((k): k is string => typeof k === 'string') : []);

const safeName = (id: string) => id.replace(/[^A-Za-z0-9_-]/g, '_');

/** Where a trimmed record's pack is kept as it was installed. */
export const partsStash = (userData: string, rec: Pick<LibRecord, 'id'>) => path.join(userData, STASH_DIR, `${safeName(String(rec.id))}.vpk`);

/** What the parts need from the app. */
export interface PartsDeps {
  userData: string;
  langFolder(): string;
  /** the game's item table */
  table(): string;
  pak01(): VpkIndex;
  library: { list(): LibRecord[]; update(id: string, fields: Partial<LibRecord>): unknown };
  log?: (msg: string) => void;
}

/** The record's one pak in the language folder, wherever its switch has it. */
function partsPak(d: PartsDeps, rec: LibRecord): string {
  if (rec.kind === 'pack') throw new Error(t('Это общий пак нескольких модов: предметы в нём не разбираются'));
  const paks = (rec.files ?? []).filter((f) => f.root === 'lang' && /_dir\.vpk$/i.test(f.relPath));
  if (paks.length !== 1) throw new Error(t('У мода не один пак: предметы в нём не разбираются'));
  const base = path.join(d.langFolder(), paks[0].relPath);
  const found = ['', '.off', MASTER_OFF].map((s) => base + s).find((f) => fs.existsSync(f));
  if (!found) throw new Error(t('Файл мода не найден'));
  return found;
}

/** The record's pack as it was installed (the kept copy once one was made), and the parts off in the
 *  file there now. A file that is not the one this wrote last (the mod was updated, or put back by
 *  hand) is the pack as installed again, with every part on; the next change keeps it in place of the old copy. */
function original(d: PartsDeps, rec: LibRecord) {
  const pak = partsPak(d, rec);
  const stash = partsStash(d.userData, rec);
  const wrote = typeof rec.partsCrc === 'number' ? rec.partsCrc : null;
  const ours = fs.existsSync(stash) && wrote !== null && wrote === crc32(fs.readFileSync(pak));
  const from = ours ? stash : pak;
  const bytes = fs.readFileSync(from);
  return { pak, bytes, entries: readVpkEntries(bytes, from), off: ours ? partsOff(rec) : new Set<string>(), fresh: !ours };
}

/** The items inside a record's pack and which of them are on. */
export function modParts(d: PartsDeps, rec: LibRecord): Part[] {
  const o = original(d, rec);
  return partsOf(o.entries, d.table(), d.pak01(), o.off);
}

/** The record's pack written again with the parts in `off` taken out; with none, the pack as it was
 *  installed. The pack and the record change together. */
export function setModParts(d: PartsDeps, rec: LibRecord, off: Set<string>): Part[] {
  const o = original(d, rec);
  const r = trimPack(o.entries, d.table(), d.pak01(), off);
  const bytes = r.off.size ? buildVpk(r.entries) : o.bytes;
  const stash = partsStash(d.userData, rec);
  if (o.fresh || !fs.existsSync(stash)) {
    fs.mkdirSync(path.dirname(stash), { recursive: true });
    fs.writeFileSync(`${stash}.tmp`, o.bytes);
    fs.renameSync(`${stash}.tmp`, stash);
  }
  FileTx.run((tx) => {
    tx.write(o.pak, bytes);
    d.library.update(rec.id, { partsOff: [...r.off].sort(), partsCrc: crc32(bytes) });
  }, d.log);
  return r.parts;
}

/** Kept copies of packs whose record is gone. */
export function sweepPartsStash(d: Pick<PartsDeps, 'userData' | 'library'>): void {
  const dir = path.join(d.userData, STASH_DIR);
  let list: string[];
  try { list = fs.readdirSync(dir); } catch { return; }
  const kept = new Set(d.library.list().map((r) => partsStash(d.userData, r)));
  for (const f of list) if (!kept.has(path.join(dir, f))) fs.rmSync(path.join(dir, f), { force: true });
}

/** A removed record's kept copy, if it had one. */
export function forgetParts(userData: () => string, rec: Pick<LibRecord, 'id'>): void {
  try { fs.rmSync(partsStash(userData(), rec), { force: true }); } catch { /* none kept */ }
}
