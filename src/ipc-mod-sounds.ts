/* The channels of the mod window that let a catalog mod be heard or seen before it goes in
 * (src/mod-sounds-service.ts): a sound mod's list of sounds, one sound, and a menu background's
 * movie. A sound or a movie bigger than one message is fetched in slices over preview3d:slice,
 * the channel src/page/api.js asks for every answer's large pieces. */
import { electron } from './electron.ts';
import { sharedLargeAnswers } from './large-answer.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerModSoundsIpc({ modSounds }: Pick<AppContext, 'modSounds'>): void {
  const { ipcMain } = electron();
  ipcMain.handle('catalog:modSounds', (e, category: string, file: string) => modSounds.list(category, file));
  ipcMain.handle('catalog:modSound', async (e, category: string, file: string, at: string) => sharedLargeAnswers.pack(await modSounds.sound(category, file, at)));
  ipcMain.handle('catalog:modMovie', async (e, file: string) => sharedLargeAnswers.pack(await modSounds.movie(file)));
}
