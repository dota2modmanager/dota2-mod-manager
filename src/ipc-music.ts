/* The channels of the window for background music of the user's own (src/own-music-service.ts):
 * the songs on now, a song kept for the build, and the build with Valve's compiler, which runs in
 * its own process, so the window's other channels go on meanwhile. */
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerMusicIpc({ ownMusic, afterDeployMaster, blocked }: Pick<AppContext, 'ownMusic' | 'afterDeployMaster' | 'blocked'>): void {
  const { ipcMain } = electron();
  ipcMain.handle('music:state', () => ({ ok: true, ...ownMusic.state() }));
  ipcMain.handle('music:keep', (e, song) => {
    try { return { ok: true, id: ownMusic.keep(Buffer.from(song)) }; } catch (err) { return { error: errorText(err) }; }
  });
  ipcMain.handle('music:install', async (e, songs, menu, game) => {
    const stop = blocked('install');
    if (stop) return stop;
    try {
      const record = await ownMusic.install(songs, { menu: menu === true, game: game === true });
      afterDeployMaster();
      return { ok: true, record };
    } catch (err) {
      return { error: errorText(err) };
    }
  });
}
