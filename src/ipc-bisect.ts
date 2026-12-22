/* The hunt for the mod that closes Dota right after Play (src/bisect-service.ts): started from the
 * quick-exit banner, stopped from the hunt's bar, and asked for at every start so the bar comes
 * back after a restart. */
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerBisectIpc({ bisect }: Pick<AppContext, 'bisect'>): void {
  const { ipcMain } = electron();
  const guarded = (fn: () => Promise<object>) => async () => { try { return await fn(); } catch (err) { return { error: errorText(err) }; } };
  ipcMain.handle('game:bisectStart', guarded(() => bisect.start()));
  ipcMain.handle('game:bisectRestore', guarded(() => bisect.restore()));
  ipcMain.handle('game:bisectState', () => ({ ok: true, state: bisect.state() }));
}
