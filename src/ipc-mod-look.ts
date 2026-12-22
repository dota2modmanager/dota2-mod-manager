/* The channels of the mod window's 3D stage (src/mod-look-service.ts): the hero a catalog mod is
 * for, the hero with the mod's files over the game's, and a mod of the world (a ward, a tower...).
 * The models come back packed for preview3d:slice, as preview3d:models' do. */
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import { sharedLargeAnswers } from './large-answer.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerModLookIpc({ modLook, diag }: Pick<AppContext, 'modLook' | 'diag'>): void {
  const { ipcMain } = electron();
  ipcMain.handle('preview3d:modHero', (e, category: string, file: string, hint: string) => modLook.hero(category, file, hint));
  ipcMain.handle('preview3d:modModels', async (e, category: string, file: string, hero: string, slots) => {
    try { return sharedLargeAnswers.pack(await modLook.models(category, file, hero, slots)); } catch (err) {
      diag(`mod look: ${errorText(err)}`);
      return { ok: false, reason: 'no-body', error: errorText(err) };
    }
  });
  ipcMain.handle('preview3d:modProps', async (e, category: string, file: string, index?: number) => {
    try { return sharedLargeAnswers.pack(await modLook.props(category, file, index ?? 0)); } catch (err) {
      diag(`mod look: ${errorText(err)}`);
      return { ok: false, reason: 'no-mod', error: errorText(err) };
    }
  });
}
