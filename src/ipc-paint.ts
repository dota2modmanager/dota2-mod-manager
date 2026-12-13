/* The channels of the window for a hero recoloured part by part (issue #422): the hero's layers with
 * the colours on now, the abilities' icons to show them on, and the hero put on in a colour per layer. The pak is built from the game's
 * own pak01 a step at a time (src/hero-paint-service.ts), so the window stays drawn meanwhile. A model's
 * parts are shown as pictures with their colour zones, and the player can draw over each (src/paint-art.ts). */
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerPaintIpc({ heroPaint, gameIcons, afterDeployMaster, blocked }: Pick<AppContext, 'heroPaint' | 'gameIcons' | 'afterDeployMaster' | 'blocked'>): void {
  const { ipcMain } = electron();
  ipcMain.handle('paint:state', (e, hero, items) => {
    try { return { ok: true, ...heroPaint.state(hero, items) }; } catch (err) { return { error: errorText(err) }; }
  });
  // the abilities' icons, the pictures the window shows each colour on
  ipcMain.handle('paint:icons', async (e, abilities) => {
    try { return await gameIcons.abilityIcons(abilities); } catch { return {}; }
  });
  // each model part as a small picture with its colour zones, the part's drawing laid on
  ipcMain.handle('paint:parts', async (e, files: string[], hero: string | null, layer: string | null) => {
    try { return await heroPaint.parts(files, hero || '', layer || ''); } catch { return {}; }
  });
  // the player's drawings over the parts (src/paint-art.ts): every one of a hero, a part's texture to draw on, one kept
  ipcMain.handle('paint:art', (e, hero: string) => heroPaint.art(hero));
  ipcMain.handle('paint:art:base', async (e, file: string) => {
    try { return { ok: true, picture: await heroPaint.artBase(file) }; } catch (err) { return { error: errorText(err) }; }
  });
  ipcMain.handle('paint:art:save', (e, hero: string, key: string, url: string | null) => {
    try { heroPaint.saveArt(hero, key, url ?? null); return { ok: true }; } catch (err) { return { error: errorText(err) }; }
  });
  ipcMain.handle('paint:install', async (e, hero, colors, label, items) => {
    const stop = blocked('install');
    if (stop) return stop;
    try {
      const record = await heroPaint.install(hero, colors, label, items);
      afterDeployMaster();
      return { ok: true, record };
    } catch (err) {
      return { error: errorText(err) };
    }
  });
}
