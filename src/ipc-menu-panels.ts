/* The channels of the main menu's panel switches (src/menu-panels-service.ts, #1046): what the menu
 * has that can be hidden, and a pak with the chosen ones off. */
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerMenuPanelsIpc({ menuPanels, afterDeployMaster, blocked }: Pick<AppContext, 'menuPanels' | 'afterDeployMaster' | 'blocked'>): void {
  const { ipcMain } = electron();
  ipcMain.handle('menupanels:state', () => {
    try { return { ok: true, ...menuPanels.state() }; } catch (err) { return { error: errorText(err) }; }
  });
  ipcMain.handle('menupanels:apply', (e, hidden: string[]) => {
    const stop = blocked('install');
    if (stop) return stop;
    try {
      const record = menuPanels.install(hidden);
      afterDeployMaster();
      return { ok: true, record };
    } catch (err) {
      return { error: errorText(err) };
    }
  });
}
