/* A catalog mod's install, as mods:install does it, for every channel that installs one: the slots
 * made room for (older mods fold into the shared pack), the cursor set or menu background that
 * steps aside, the record written in the install's own transaction, the item blocks lifted, the
 * master switch obeyed and the download counted. The event's rewards (src/ipc-event.ts) go through
 * the same steps, as main hands them to mods:install.
 */
import { t } from './i18n.ts';
import { fetchMirrored } from './net.ts';
import { fileUrl } from './installer-downloads.ts';
import { terrainAgesFor, TAIL_BYTES } from './terrain-age.ts';
import { disableOtherBackgrounds, isMenuBackground } from './background-choice.ts';
import { errorText } from './error-text.ts';
import { FileTx } from './file-tx.ts';
import { autoPackOn, makeRoom, packed } from './shared-pack.ts';
import { zoneFor } from './slot-zones.ts';
import type { AppContext } from './app-context.ts';
import type { LibRecord } from './types.ts';

/** What a catalog install reads and writes. */
export type CatalogInstallDeps = Pick<AppContext, 'applyMasterToCursors' | 'blocked' | 'countInstall' | 'diag' | 'disableOtherCursors' | 'installer' | 'library'
  | 'schemaService' | 'sendProgress' | 'settings' | 'deployAndApply' | 'staleCarry' | 'setPatchRepair'>;

/** What mods:install is handed: the catalog mod, the look picked, where its archive is and its picture. */
export interface CatalogPayload { categoryId: string; name: string; styleLabel?: string | null; fileRef: string; preview?: string | null }

/**
 * The install, and the two things around it the mods channels use too: the whole-map terrains'
 * ages and switching a record off.
 */
export function catalogInstallFor({
  applyMasterToCursors, blocked, countInstall, diag, disableOtherCursors, installer, library, schemaService, sendProgress, settings, deployAndApply, staleCarry, setPatchRepair,
}: CatalogInstallDeps) {
  const terrainAges = terrainAgesFor(installer, async (categoryId, file) => {
    const res = await fetchMirrored(fileUrl(categoryId, file), { headers: { Range: `bytes=-${TAIL_BYTES}` } });
    return res.ok ? Buffer.from(await res.arrayBuffer()) : null;
  });
  const switchOff = (rec: LibRecord) => FileTx.run(() => {
    installer.setEnabled(rec.files, false, rec.id);
    library.setEnabled(rec.id, false);
  }, diag);

  /** One catalog mod installed: `{ ok, record, ... }`, or `{ error }` (and `already` when it is). */
  async function install(payload: CatalogPayload) {
  // payload: { categoryId, name, styleLabel, fileRef, preview }
  const stop = blocked('install');
  if (stop) return stop;
  try {
    const existing = library.findByKey(payload.categoryId, payload.name, payload.styleLabel) || packed(library, payload.categoryId, payload.name, payload.styleLabel);
    if (existing) return { error: t('Уже установлено'), already: true };
    // the slots running out: older mods fold into the shared pack first (src/shared-pack.ts)
    let folded: string[] = [];
    if (!['tools', 'fonts', 'cursors'].includes(payload.categoryId)) {
      try { folded = makeRoom({ installer, library, deployAndApply }, autoPackOn(settings), zoneFor(payload.categoryId) === 'priority', 1); } catch (err) { diag(`shared pack: could not make room: ${errorText(err)}`); }
      if (folded.length) diag(`shared pack: ${folded.length} mod(s) folded in to free pak slots`);
    }
    // a cursor set is written straight over the one in resource\cursor, so the set that
    // is on has to step aside first — otherwise its files are gone with no way back
    const replaced = payload.categoryId === 'cursors' ? disableOtherCursors(null) : [];
    // the record is written in the install's own transaction: paks without a record, or a
    // record without its paks, is not a state a killed process can leave behind
    let added: LibRecord | null = null;
    const files = await installer.install({
      categoryId: payload.categoryId,
      modName: payload.name,
      fileRef: payload.fileRef,
      record: (written) => { added = library.add({ ...payload, files: written }); },
    });
    const rec = added || library.add({ ...payload, files });
    // a whole-map terrain keeps the date its map was built, while the archive is at hand
    const mapBuiltAt = terrainAges.builtAtOf(rec);
    if (Number.isFinite(mapBuiltAt)) library.update(rec.id, { mapBuiltAt });
    // one built for an older map than the game's goes in off, with the toast the once-per-map
    // pass gives: installed after that pass, it would serve the old map (issue #122)
    const made = library.find(rec.id) || rec;
    const staleOff = terrainAges.isStaleRecord(made) ? (switchOff(made), [made.name]) : [];
    // only one menu background shows: the one just installed takes the others' place (src/background-choice.ts)
    const replacedBackgrounds = payload.categoryId === 'backgrounds' && isMenuBackground(installer, made) ? disableOtherBackgrounds({ installer, library }, rec.id) : [];
    // lift any item-schema changes out of the mod and rebuild the schema pak
    const harvest = schemaService.harvest(rec);
    if (harvest && harvest.deltas) schemaService.refresh();
    // an old interface file of it would stop Dota after a patch (src/stale-carry-service.ts)
    void staleCarry.afterInstall().then((note) => { if (note) setPatchRepair(note); });
    // keep the set's own copy, so it can be switched back on later without a re-download
    if (payload.categoryId === 'cursors') { try { installer.ensureCursorStore(rec.id, files); } catch { /* noop */ } }
    // installed while the master switch is off? sweep the fresh file off too, so the
    // library state stays consistent (all mods off) until the user turns them back on.
    if (installer.masterIsOff()) {
      try { installer.setMasterEnabled(false); } catch { /* noop */ }
      applyMasterToCursors(false);
    }
    sendProgress({ type: 'done', label: payload.name });
    // the catalog's download counter hears of it after the install is done, and never holds it up
    countInstall(payload.categoryId, payload.name, payload.styleLabel);
    return { ok: true, record: library.find(rec.id) || rec, replaced, replacedBackgrounds, folded, staleOff };
  } catch (err) {
    sendProgress({ type: 'error', label: payload.name, message: errorText(err) });
    return { error: errorText(err) };
  }
  }

  return { install, terrainAges, switchOff };
}
