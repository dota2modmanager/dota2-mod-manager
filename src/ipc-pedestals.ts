/* The hero builder's Pedestal tab (renderer/catalog/builder/PedestalPane.tsx): every pedestal of
 * the game to choose from (src/hero-pedestals.ts), and the pictures the window drew of them, kept in
 * the app's folder (src/pedestal-pictures.ts). What is chosen is a setting, which builds the table
 * again (src/ipc-settings.ts). */
import path from 'node:path';
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import { t } from './i18n.ts';
import { pedestalOptions } from './hero-pedestals.ts';
import { keepPicture, keptPicture } from './pedestal-pictures.ts';
import { backdropPicture, keepBackdrop } from './hero-backdrop.ts';
import { sharedLargeAnswers } from './large-answer.ts';
import { sharedVpkIndex } from './vpk.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerPedestalsIpc({ schemaService, settings }: Pick<AppContext, 'schemaService' | 'settings'>): void {
  const { ipcMain, app } = electron();
  ipcMain.handle('cosmetics:pedestals', () => {
    try {
      const game = settings.get('dotaGamePath');
      if (!game) return { error: t('Путь к Dota 2 не задан') };
      const pak01 = sharedVpkIndex(path.join(game as string, 'dota', 'pak01_dir.vpk'));
      return { options: pedestalOptions(schemaService.vanilla(), pak01.paths()) };
    } catch (err) {
      return { error: errorText(err) };
    }
  });
  // a pedestal's picture the window drew before, as a data URI, or null
  ipcMain.handle('preview3d:pedestalPicture', (e, model) => {
    const kept = keptPicture(app.getPath('userData'), model);
    return kept ? `data:image/webp;base64,${kept.toString('base64')}` : null;
  });
  ipcMain.handle('preview3d:keepPedestalPicture', (e, model, webp) => {
    try { keepPicture(app.getPath('userData'), model, webp); return { ok: true }; } catch (err) { return { error: errorText(err) }; }
  });
  // the painted picture behind a hero (src/hero-backdrop.ts): the small copy the window made, else the game's 4K JPEG for it to shrink
  ipcMain.handle('preview3d:backdrop', (e, image) => {
    const game = settings.get('dotaGamePath');
    const read = (p: string) => { try { return game ? sharedVpkIndex(path.join(game as string, 'dota', 'pak01_dir.vpk')).read(p) : null; } catch { return null; } };
    return sharedLargeAnswers.pack(backdropPicture(app.getPath('userData'), image, read));
  });
  ipcMain.handle('preview3d:keepBackdrop', (e, image, webp) => {
    try { keepBackdrop(app.getPath('userData'), image, webp); return { ok: true }; } catch (err) { return { error: errorText(err) }; }
  });
}
