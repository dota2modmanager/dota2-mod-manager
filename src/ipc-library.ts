/* Managing mods that are already installed: the master switch, one mod's switch, load order,
 * and removal one at a time and in batches. Files somebody put in the folder by hand are
 * src/ipc-foreign.ts.
 *
 * What the channels reach for is a list at the top of the function instead of whatever the
 * enclosing file happened to have in scope.
 */
import fs from 'node:fs';
import path from 'node:path';

import { t } from './i18n.ts';
import { isMinifyPak } from './minify.ts';
import { touchesSchema } from './presets-service.ts';
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import { FileTx } from './file-tx.ts';
import { removeEverything } from './remove-everything.ts';
import { isWardRings } from './ward-rings-service.ts';
import { terrainAgesFor } from './terrain-age.ts';
import { disableOtherBackgrounds, isMenuBackground } from './background-choice.ts';
import { forgetParts } from './mod-parts.ts';
import type { AppContext } from './app-context.ts';
import type { LibRecord } from './types.ts';

/** Register this module's channels, over the services and callbacks src/main.ts hands it. */
export function registerLibraryIpc({
  applyMasterToCursors, blocked, disableOtherCosmetics, disableOtherCursors,
  installer, isCursorRecord, library, matchMode, refreshPresence, schemaService, settings,
}: Pick<AppContext, 'applyMasterToCursors' | 'blocked' | 'disableOtherCosmetics' | 'disableOtherCursors' | 'installer' | 'isCursorRecord' | 'library' | 'matchMode' | 'refreshPresence' | 'schemaService' | 'settings'>): void {
  const { ipcMain, app } = electron();
  ipcMain.handle('mods:masterState', () => {
    try { return { off: installer.masterIsOff() }; } catch { return { off: false }; }
  });

  ipcMain.handle('mods:setMaster', (e, enabled) => {
    const stop = blocked('toggle'); // Dota open: it holds the files
    if (stop) return stop;
    try {
      const r = installer.setMasterEnabled(!!enabled);
      applyMasterToCursors(!!enabled);
      // the item table and the cosmetics in it: taken off with the rest, built again when back on
      void schemaService.refreshInBackground();
      refreshPresence();
      return { ok: true, ...r };
    } catch (err) {
      return { error: errorText(err) };
    }
  });

  // the ward rings' record and its setting say the same: switched or removed here, the setting follows
  const follow = (rec: LibRecord, on: boolean) => { if (isWardRings(rec)) settings.set('wardRings', on); };
  /** A mod's files and its record go together, or neither does; a hero pack's kept copy goes after (src/mod-parts.ts). */
  const removeOne = (rec: LibRecord) => { FileTx.run(() => {
    if (rec.kind === 'pack') installer.removePackFully(rec);
    else installer.remove(rec.files, { recId: rec.id, deployed: rec.enabled !== false });
    library.removeRecord(rec.id);
  }, installer.log); follow(rec, false); forgetParts(() => app.getPath('userData'), rec); };

  // a mod's item pictures out of it, for good: an update takes them out again (src/ipc-mods.ts)
  ipcMain.handle('mods:dropItemIcons', (e, id) => {
    const stop = blocked('toggle'); // Dota open: it holds the files
    const rec = library.find(id);
    if (stop || !rec) return stop || { error: t('Мод не найден') };
    try {
      const files = rec.files.map((f) => ({ ...f }));
      const dropped = installer.dropItemIcons(files);
      if (dropped) library.update(id, { files, noItemIcons: true });
      return { ok: true, dropped };
    } catch (err) { return { error: errorText(err) }; }
  });

  /* A whole-map terrain older than the game's map stays off: the once-per-map pass switched it
     off, and on again it would serve the old map (src/terrain-age.ts, issue #122). */
  const terrainAges = terrainAgesFor(installer);
  const staleRefusal = () => t('Ландшафт собран под карту старше той, что сейчас в игре. С ним могут пропасть деревья, упасть FPS и заблокироваться поиск матча, пока автор его не обновит.');
  ipcMain.handle('mods:setEnabled', async (e, id, enabled) => {
    const stop = blocked('toggle'); // Dota open: it holds the files
    if (stop) return stop;
    const rec = library.find(id);
    if (!rec) return { error: t('Мод не найден') };
    // a copy of the pumpkin's mod this install did not earn stays off (src/scream-guard.ts)
    if (enabled && rec.cheat) return { error: t('Жульничество наказуемо гадостью') };
    if (enabled && terrainAges.isStaleRecord(rec)) return { error: staleRefusal() };
    try {
      // One change: the other set switched off, this one on, and both records. A failure on the
      // last rename leaves the folder and the library as they were, not the old set off and the
      // new one still off too.
      const [replaced, replacedBackgrounds] = FileTx.run(() => {
        // only one cursor set — and only one look per cosmetic slot — can be live at a time
        const others = enabled && isCursorRecord(rec) ? disableOtherCursors(id)
          : enabled && rec.categoryId === 'cosmetic' ? disableOtherCosmetics(rec)
            : [];
        installer.setEnabled(rec.files, enabled, rec.id);
        library.setEnabled(id, enabled);
        // and one menu background: the game reads the first copy of its layouts (src/background-choice.ts)
        return [others, enabled && isMenuBackground(installer, rec) ? disableOtherBackgrounds({ installer, library }, id) : []];
      }, installer.log);
      follow(rec, enabled);
      // not waited for: the switch stood still for the whole build, a 200 MB pak written, and looked
      // as if the click had not taken. The bar says how far it is, and Play waits for it
      if (touchesSchema(rec)) void schemaService.refreshInBackground();
      return { ok: true, replaced, replacedBackgrounds };
    } catch (err) {
      return { error: errorText(err) };
    }
  });

  /* Removing a selection is not the same as removing one mod N times.
   *
   * Every removal that touches the item table rebuilds the whole schema: the game's own
   * 50 MB table read out of its pak, twenty-five thousand items spliced, a VPK built and
   * written. That only has to be right once, at the end, so thirty mods used to pay for it
   * thirty times - which is what made deleting a Skinchanger import feel like the app had
   * hung. Deleting the files themselves was never the slow part: that is about two
   * milliseconds each.
   */
  ipcMain.handle('mods:removeMany', async (e, ids) => {
    const stop = blocked('toggle'); // Dota open: it holds the files
    if (stop) return stop;
    const errors: string[] = [];
    let removed = 0;
    let schemaTouched = false;
    for (const id of Array.isArray(ids) ? ids : []) {
      const rec = library.find(id);
      if (!rec) continue;
      try {
        removeOne(rec);
        if (touchesSchema(rec)) schemaTouched = true;
        removed++;
      } catch (err) {
        errors.push(`${rec.name}: ${errorText(err)}`);
      }
    }
    if (schemaTouched) await schemaService.refreshInBackground();
    return { ok: true, removed, errors };
  });

  /* Settings → "Remove everything the app put into the game": every mod off the disk and the
   * list, and gameinfo with the signatures back as Steam shipped them. The game the way it was
   * before the app, without uninstalling the app (src/remove-everything.ts says why both ask). */
  ipcMain.handle('mods:removeEverything', async () => {
    const stop = blocked('toggle'); // Dota open: it holds the files, gameinfo included
    if (stop) return stop;
    const { errors, removed } = removeEverything(
      { settings, library, installer, schemaService, removeOne },
      { revert: true, mods: true, notice: false },
    );
    installer.log(`removeEverything: removed=${removed} errors=${errors.length}`);
    // match mode's file in the game goes too, and match mode with it
    await matchMode.removedEverything();
    return { ok: true, removed, errors };
  });

  // Same bargain for switching a selection on or off: one rebuild for the batch, not one
  // per mod. Cursors and cosmetics are left out because only one of each can be live and
  // the screen never offers them here.
  ipcMain.handle('mods:setEnabledMany', async (e, ids, enabled) => {
    const stop = blocked('toggle'); // Dota open: it holds the files
    if (stop) return stop;
    const errors: string[] = [];
    let changed = 0;
    let schemaTouched = false;
    for (const id of Array.isArray(ids) ? ids : []) {
      const rec = library.find(id);
      if (!rec || rec.enabled === !!enabled || (enabled && rec.cheat)) continue;
      if (enabled && terrainAges.isStaleRecord(rec)) { errors.push(`${rec.name}: ${staleRefusal()}`); continue; }
      try {
        FileTx.run(() => {
          installer.setEnabled(rec.files, !!enabled, rec.id);
          library.setEnabled(id, !!enabled);
        }, installer.log);
        follow(rec, !!enabled);
        if (touchesSchema(rec)) schemaTouched = true;
        changed++;
      } catch (err) {
        errors.push(`${rec.name}: ${errorText(err)}`);
      }
    }
    if (schemaTouched) await schemaService.refreshInBackground();
    return { ok: true, changed, errors };
  });

  /* Who owns the map archive already sitting in the language folder.
   *
   * A terrain and a Minify map mod are the same file - maps/dota.vpk - because that is the
   * name Dota reads. There is no slot to reserve and no way to keep both: installing one
   * replaces the other. So the app asks this before it writes, and says whose work is about
   * to go, rather than replacing it and letting the user find out in a match.
   *
   * Ours by the library, Minify's by the marker it packs into what it builds, and everything
   * else unknown - a terrain installed by hand is somebody's too.
   */
  ipcMain.handle('mods:mapsOwner', () => {
    try {
      const dir = path.join(installer.langFolder(), 'maps');
      if (!fs.existsSync(dir)) return { present: false };
      const known = new Set(library.knownLangRelPaths().map((r) => String(r).replace(/\\/g, '/').toLowerCase()));
      let unknown = null;
      for (const f of fs.readdirSync(dir)) {
        if (!/\.vpk$/i.test(f)) continue;
        if (known.has(`maps/${f}`.toLowerCase())) continue;   // ours: replacing it is ordinary
        if (isMinifyPak(path.join(dir, f))) return { present: true, owner: 'minify', file: f };
        unknown = unknown || f;
      }
      return unknown ? { present: true, owner: 'unknown', file: unknown } : { present: false };
    } catch {
      return { present: false };
    }
  });

  ipcMain.handle('mods:remove', async (e, id) => {
    const stop = blocked('toggle'); // Dota open: it holds the files
    if (stop) return stop;
    const rec = library.find(id);
    if (!rec) return { error: t('Мод не найден') };
    try {
      removeOne(rec);
      if (touchesSchema(rec)) await schemaService.refreshInBackground();
      return { ok: true };
    } catch (err) {
      return { error: errorText(err) };
    }
  });

  /**
   * Move a mod one step through the load order. The game mounts pakNN_dir.vpk in numeric
   * order and the first copy of a file wins, so the pak number IS the priority - stepping
   * up means trading slots with the mod directly above.
   *
   * This is the whole ordering story now. The app used to work out who covered whom by
   * comparing what every mod ships and then offer to fix it, which was wrong often enough
   * to be worse than useless: mods that merely share a stock file are not fighting, and no
   * amount of filtering told the two cases apart reliably. Which mod wins is a decision
   * only the person looking at the game can make.
   */
  /* The load order has two parts (src/slot-zones.ts, PRIORITY_SLOTS): the categories that load first,
   * then everything else. A mod moves among its own part only, so "load earlier" on the first
   * mod after the shaders stops there instead of trading slots with a shader. */
  // mods that hold a pakNN slot, by that number; a mod without one is not in the order at all
  const numbered = (list: LibRecord[]) => list
    .map((r) => ({ r, n: installer.slotNumber(r) }))
    .filter((x): x is { r: LibRecord; n: number } => x.n != null)
    .sort((a, b) => a.n - b.n);
  const orderOf = (rec: LibRecord) => numbered(library.list()
    .filter((r) => installer.zoneFor(r.categoryId) === installer.zoneFor(rec.categoryId)));

  ipcMain.handle('mods:move', (e, id, dir) => {
    const rec = library.find(id);
    if (!rec) return { error: t('Мод не найден') };
    try {
      const ordered = orderOf(rec);
      const at = ordered.findIndex((x) => x.r.id === id);
      if (at === -1) return { error: t('У мода нет слота pakNN') };
      const to = at + (dir < 0 ? -1 : 1);
      if (to < 0 || to >= ordered.length) return { ok: true, moved: 0 };
      const other = ordered[to].r;
      FileTx.run(() => {
        for (const m of installer.swapSlots(rec, other)) library.update(m.id, { files: m.files });
      }, installer.log);
      return { ok: true, moved: 1, with: other.name };
    } catch (err) {
      return { error: errorText(err) };
    }
  });

  /**
   * Put a mod at a given place in the load order.
   *
   * The arrows moved a mod one slot per press, which is fine for a nudge and absurd for the
   * thing people actually want: a mod that has to load before thirty others took thirty
   * presses. Dragging asks for a destination instead, and this walks the mod there.
   *
   * It walks with the same swap the arrows use rather than renumbering everything itself.
   * A slot is a file name on disk, so every one of these steps renames real files in the
   * game folder, and reusing the operation that has been doing that safely is worth more
   * than saving a few renames. The order is re-read after each step because the swap is what
   * changes it.
   */
  ipcMain.handle('mods:reorder', (e, id, toIndex) => {
    const rec = library.find(id);
    if (!rec) return { error: t('Мод не найден') };
    // toIndex counts the whole list, as the screen shows it; the walk stays inside the mod's part
    const all = () => numbered(library.list());
    const orderNow = () => orderOf(rec);
    try {
      let ordered = orderNow();
      let at = ordered.findIndex((x) => x.r.id === id);
      if (at === -1) return { error: t('У мода нет слота pakNN') };
      const target = all()[Math.max(0, Math.min(all().length - 1, Math.trunc(Number(toIndex))))];
      // a place in the other part means as far as this part goes in that direction
      const inPart = target ? ordered.findIndex((x) => x.r.id === target.r.id) : -1;
      const to = inPart !== -1 ? inPart
        : Math.trunc(Number(toIndex)) < all().findIndex((x) => x.r.id === id) ? 0 : ordered.length - 1;
      // the whole walk is one change: a refusal on the tenth swap does not leave the mod halfway
      const steps = FileTx.run(() => {
        let n = 0;
        while (at !== to && n <= ordered.length) {
          const step = to > at ? 1 : -1;
          for (const m of installer.swapSlots(ordered[at].r, ordered[at + step].r)) {
            library.update(m.id, { files: m.files });
          }
          ordered = orderNow();
          at = ordered.findIndex((x) => x.r.id === id);
          n++;
        }
        return n;
      }, installer.log);
      return { ok: true, moved: steps };
    } catch (err) {
      return { error: errorText(err) };
    }
  });

}
