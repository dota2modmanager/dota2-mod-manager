/* The items inside a hero pack, each with a switch (src/mod-parts.ts): `mods:parts` reads them, and
 * `mods:setParts` writes the pack again without the ones switched off. The Library's record menu
 * opens the dialog (renderer/views/library/mod-parts.ts). */
import path from 'node:path';
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import { t } from './i18n.ts';
import { modParts, setModParts, sweepPartsStash, type PartsDeps } from './mod-parts.ts';
import { sharedVpkIndex } from './vpk.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerModPartsIpc({ blocked, installer, library, schemaService }: Pick<AppContext, 'blocked' | 'installer' | 'library' | 'schemaService'>): void {
  const { ipcMain, app } = electron();
  const deps: PartsDeps = {
    get userData() { return app.getPath('userData'); },
    langFolder: () => installer.langFolder(),
    table: () => schemaService.vanilla(),
    pak01: () => {
      const game = installer.getGamePath();
      if (!game) throw new Error(t('Путь к Dota 2 не задан'));
      return sharedVpkIndex(path.join(game, 'dota', 'pak01_dir.vpk'));
    },
    library,
    log: installer.log,
  };
  ipcMain.handle('mods:parts', (e, id) => {
    const rec = library.find(id);
    if (!rec) return { error: t('Мод не найден') };
    try {
      sweepPartsStash(deps);
      return { ok: true, parts: modParts(deps, rec) };
    } catch (err) { return { error: errorText(err) }; }
  });
  ipcMain.handle('mods:setParts', (e, id, off) => {
    const stop = blocked('toggle'); // Dota open: it holds the files
    if (stop) return stop;
    const rec = library.find(id);
    if (!rec) return { error: t('Мод не найден') };
    try {
      return { ok: true, parts: setModParts(deps, rec, new Set(off as string[])) };
    } catch (err) { return { error: errorText(err) }; }
  });
}
