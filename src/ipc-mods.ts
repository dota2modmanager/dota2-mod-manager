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
import { hasMap } from './terrain-age.ts';
import { catalogInstallFor } from './catalog-install.ts';
import { createNoticeText } from './notice-text.ts';
import { createModsListing } from './mods-listing.ts';
import { screamGuardFor } from './scream-guard.ts';
import { touchesSchema } from './presets-service.ts';
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services and callbacks src/main.ts hands it. */
export function registerModsIpc({
  applyMasterToCursors, blocked, catalog, countInstall, diag, disableOtherCursors, downloadStats, fingerprints, importVpkBuffers, importVpkPaths, installer, isCursorRecord, library, refreshPresence, schemaService, sendProgress, settings, updateImpact, verifyStuck, win, deployAndApply, staleCarry, setPatchRepair,
}: Pick<AppContext, 'staleCarry' | 'setPatchRepair' | 'applyMasterToCursors' | 'blocked' | 'catalog' | 'countInstall' | 'diag' | 'disableOtherCursors' | 'downloadStats' | 'fingerprints' | 'importVpkBuffers' | 'importVpkPaths' | 'installer' | 'isCursorRecord' | 'library' | 'refreshPresence' | 'schemaService' | 'sendProgress' | 'settings' | 'updateImpact' | 'verifyStuck' | 'win' | 'deployAndApply'>): void {
  const { dialog, ipcMain } = electron();
  // `win` arrives as a getter, not as the window. These are registered before the window
  // is created, so a value captured here would be undefined forever - which is exactly
  // what win:isMaximized did on the first run after this file was split out.

  // whole-map terrains against the game's own map (src/terrain-age.ts)
  // a catalog mod's install, shared with the event's rewards (src/catalog-install.ts)
  const { install: installMod, terrainAges, switchOff } = catalogInstallFor({
    applyMasterToCursors, blocked, countInstall, diag, disableOtherCursors, installer, library, schemaService, sendProgress, settings, deployAndApply, staleCarry, setPatchRepair,
  });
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
  ipcMain.handle('mods:install', (e, payload) => installMod(payload));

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
