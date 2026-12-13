/* Installing, removing, switching and importing mods: the channels the Library screen and
 * the catalog's install buttons reach for. What My mods is drawn from (mods:list) is built in
 * src/mods-listing.ts.
 *
 * Everything the handlers use arrives as an argument, so the list at the top of the function is
 * an honest answer to "what does managing a mod actually touch".
 */
import fs from 'node:fs';
import path from 'node:path';

import { t } from './i18n.ts';
import { updateMod } from './mod-update.ts';
import { fetchMirrored } from './net.ts';
import { fileUrl } from './installer-downloads.ts';
import { hasMap, terrainAgesFor, TAIL_BYTES } from './terrain-age.ts';
import { disableOtherBackgrounds, isMenuBackground } from './background-choice.ts';
import { createNoticeText } from './notice-text.ts';
import { createModsListing } from './mods-listing.ts';
import { screamGuardFor } from './scream-guard.ts';
import { touchesSchema } from './presets-service.ts';
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import { FileTx } from './file-tx.ts';
import { autoPackOn, makeRoom, packed } from './shared-pack.ts';
import { zoneFor } from './slot-zones.ts';
import type { AppContext } from './app-context.ts';
import type { LibRecord } from './types.ts';

/** Register this module's channels, over the services and callbacks src/main.ts hands it. */
export function registerModsIpc({
  applyMasterToCursors, blocked, catalog, countInstall, diag, disableOtherCursors, downloadStats, fingerprints, importVpkBuffers, importVpkPaths, installer, isCursorRecord, library, refreshPresence, schemaService, sendProgress, settings, updateImpact, verifyStuck, win, deployAndApply, staleCarry, setPatchRepair,
}: Pick<AppContext, 'staleCarry' | 'setPatchRepair' | 'applyMasterToCursors' | 'blocked' | 'catalog' | 'countInstall' | 'diag' | 'disableOtherCursors' | 'downloadStats' | 'fingerprints' | 'importVpkBuffers' | 'importVpkPaths' | 'installer' | 'isCursorRecord' | 'library' | 'refreshPresence' | 'schemaService' | 'sendProgress' | 'settings' | 'updateImpact' | 'verifyStuck' | 'win' | 'deployAndApply'>): void {
  const { dialog, ipcMain } = electron();
  // `win` arrives as a getter, not as the window. These are registered before the window
  // is created, so a value captured here would be undefined forever - which is exactly
  // what win:isMaximized did on the first run after this file was split out.

  // whole-map terrains against the game's own map (src/terrain-age.ts)
  const terrainAges = terrainAgesFor(installer, async (categoryId, file) => {
    // the same address an install downloads from
    const res = await fetchMirrored(fileUrl(categoryId, file), { headers: { Range: `bytes=-${TAIL_BYTES}` } });
    return res.ok ? Buffer.from(await res.arrayBuffer()) : null;
  });
  const switchOff = (rec: LibRecord) => FileTx.run(() => {
    installer.setEnabled(rec.files, false, rec.id);
    library.setEnabled(rec.id, false);
  }, diag);
  // the anti-cheat notice in plain words (src/notice-text.ts)
  const notice = createNoticeText({ gamePath: () => (installer.getGamePath ? installer.getGamePath() : null), langDir: () => installer.langFolder(), diag });
  // the pumpkin's mod on an install that did not open the pumpkin (src/scream-guard.ts)
  const guard = screamGuardFor({ installer, library, settings: { get: (k) => settings.get(k as never) }, 
    afterOff: (rec) => { if (touchesSchema(rec)) void schemaService.refreshInBackground(); }, log: diag });
  const listMods = createModsListing({ installer, library, fingerprints, schemaService, updateImpact, terrainAges, notice, diag, refreshPresence, verifyStuck, guard });
  // the pre-patch mark taken off one mod by hand (src/update-impact.ts)
  ipcMain.handle('mods:clearPrePatch', (e, id) => {
    if (typeof id !== 'string' || !library.find(id)) return { error: t('Мод не найден') };
    updateImpact.clear(id);
    return { ok: true };
  });
  /* A catalog mod brought to the version the catalog has now (src/mod-update.ts), in its own slot
     and with its own switch. The item blocks it lifted belonged to the old file, so they are lifted
     again from the new one and the table is rebuilt. */
  ipcMain.handle('mods:update', async (e, id) => {
    const stop = blocked('install');
    if (stop) return stop;
    const rec = typeof id === 'string' ? library.find(id) : null;
    if (!rec) return { error: t('Мод не найден') };
    try {
      const hadSchema = Array.isArray(rec.schema) && rec.schema.length > 0;
      const updated = await updateMod({ installer, library, rec, log: diag });
      // the item pictures the user took out stay out of the new version too
      if (rec.noItemIcons && updated) {
        const files = updated.files.map((f) => ({ ...f }));
        if (installer.dropItemIcons(files)) library.update(updated.id, { files, noItemIcons: true });
      }
      // a whole-map terrain's stored date is read before its archive: left as it was, an updated
      // terrain stayed marked stale for good. The new archive is at hand, so it is asked now, and
      // an upload still built for the old map stays off, as on install (issue #122)
      let staleOff: string[] = [];
      if (updated && hasMap(updated)) {
        library.update(updated.id, { mapBuiltAt: terrainAges.builtAtOf({ ...updated, mapBuiltAt: undefined }) });
        const made = library.find(updated.id) || updated;
        if (terrainAges.isStaleRecord(made)) { switchOff(made); staleOff = [made.name]; }
      }
      const harvest = schemaService.harvest(updated);
      if (hadSchema || (harvest && harvest.deltas)) schemaService.refresh();
      if (installer.masterIsOff()) {
        try { installer.setMasterEnabled(false); } catch { /* noop */ }
      }
      sendProgress({ type: 'done', label: rec.name });
      return { ok: true, record: library.find(rec.id), staleOff };
    } catch (err) {
      sendProgress({ type: 'error', label: rec.name, message: errorText(err) });
      return { error: errorText(err) };
    }
  });
  ipcMain.handle('mods:install', async (e, payload) => {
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
  });

  ipcMain.handle('mods:exportSingle', async (e, id) => {
    const rec = library.find(id);
    if (!rec) return { error: t('Мод не найден') };
    try {
      // a cursor set is loose files, not a pak — it travels as the zip the catalog uses
      const cursor = isCursorRecord(rec);
      const buf = cursor ? installer.cursorZip(rec) : installer.mergeToSingleVpk(rec, rec.schema);
      const safe = rec.name.replace(/[<>:"/\\|?*]/g, '_') || 'mod';
      const res = await dialog.showSaveDialog(win(), {
        title: cursor ? t('Сохранить курсор архивом') : t('Сохранить мод одним .vpk файлом'),
        defaultPath: `${safe}.${cursor ? 'zip' : 'vpk'}`,
        filters: [cursor
          ? { name: t('Архив курсора'), extensions: ['zip'] }
          : { name: t('VPK мод'), extensions: ['vpk'] }],
      });
      if (res.canceled || !res.filePath) return { cancelled: true };
      fs.writeFileSync(res.filePath, buf);
      return { ok: true, path: res.filePath, size: buf.length };
    } catch (err) {
      return { error: errorText(err) };
    }
  });

  // The other half of "pack a folder": hand the author back the files themselves, so a mod
  // can be opened, changed and dropped in again without any other tool.
  ipcMain.handle('mods:unpackToFolder', async (e, id) => {
    const rec = library.find(id);
    if (!rec) return { error: t('Мод не найден') };
    try {
      const res = await dialog.showOpenDialog(win(), {
        title: t('Куда распаковать мод'),
        properties: ['openDirectory', 'createDirectory'],
      });
      if (res.canceled || !res.filePaths.length) return { cancelled: true };
      const safe = rec.name.replace(/[<>:"/\\|?*]/g, '_') || 'mod';
      const dest = path.join(res.filePaths[0], safe);
      fs.mkdirSync(dest, { recursive: true });
      const out = installer.unpackToFolder(rec, dest);
      return { ok: true, path: dest, ...out };
    } catch (err) {
      return { error: errorText(err) };
    }
  });

  ipcMain.handle('mods:importDialog', async () => {
    const res = await dialog.showOpenDialog(win(), {
      title: t('Выбери .vpk файлы модов или .zip с ними'),
      properties: ['openFile', 'multiSelections'],
      filters: [{ name: t('Моды (.vpk, .zip)'), extensions: ['vpk', 'zip'] }],
    });
    if (res.canceled || !res.filePaths.length) return { cancelled: true };
    return importVpkPaths(res.filePaths);
  });

  // folder picker — Windows can't offer files and folders in one dialog, so a pack that
  // unzipped to a whole game tree (Skinchanger) gets its own entry point
  ipcMain.handle('mods:importFolderDialog', async () => {
    const res = await dialog.showOpenDialog(win(), {
      title: t('Выбери папку с модами'),
      properties: ['openDirectory'],
    });
    if (res.canceled || !res.filePaths.length) return { cancelled: true };
    return importVpkPaths(res.filePaths);
  });

  ipcMain.handle('mods:importPaths', (e, paths) => importVpkPaths(Array.isArray(paths) ? paths : []));
  ipcMain.handle('mods:importBuffers', (e, items) => importVpkBuffers(items));

  ipcMain.handle('mods:list', () => listMods());

  /* Once per map the game has: a whole-map terrain older than it goes off, and the window says
   * which. Asked at start and after the game updates (renderer/core/terrain-age.ts). */
  ipcMain.handle('mods:switchOffStaleTerrains', () => {
    try {
      return { names: terrainAges.switchOffStale(library.list(), switchOff) };
    } catch (err) {
      return { names: [], error: errorText(err) };
    }
  });

  // When each whole-map terrain in the catalog was built, for the mark on its card.
  // hits still waiting to go to the download counter leave as the app does; nothing waits for them
  const { app } = electron();
  if (typeof app?.on === 'function') app.on('before-quit', () => { void downloadStats.flush(); });
  // how many times each catalog mod was downloaded (src/download-stats.ts): {} when nobody can say
  ipcMain.handle('catalog:downloadCounts', () => downloadStats.get().catch(() => ({})));
  // the catalog mods a Dota update reached after their upload (src/patch-impact.ts)
  ipcMain.handle('catalog:patchImpact', () => staleCarry.marks(true));
  ipcMain.handle('catalog:terrainAges', async () => {
    try {
      const c = await catalog.load();
      const data = (c.mods?.modsData || c.mods || {}) as Record<string, unknown>;
      const terrains = (data.terrains as { file?: string }[] | undefined) || [];
      return await terrainAges.forCatalog(terrains, (file) => catalog.publishedHash('terrains', file));
    } catch (err) {
      return { mapAt: null, ages: {}, stale: {}, error: errorText(err) };
    }
  });
}
