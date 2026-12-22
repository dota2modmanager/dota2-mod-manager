/* The channels of match mode (src/match-mode.ts): its state for the status bar's pill and dialog,
 * the switch, Restart & play, "Plan to play as", and the heads-up's switch. What Dota reports comes
 * back as match:changed, a finished restart's build as match:built. */
import { electron } from './electron.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerMatchIpc({ matchMode }: Pick<AppContext, 'matchMode'>): void {
  const { ipcMain } = electron();
  // true: the dialog opening or the window coming forward, which reads Steam's options again
  ipcMain.handle('match:state', (e, check) => matchMode.state(check === true));
  ipcMain.handle('match:setEnabled', (e, on) => matchMode.setEnabled(on === true));
  ipcMain.handle('match:restart', (e, force) => matchMode.restart(force === true));
  ipcMain.handle('match:plan', (e, heroes) => matchMode.plan(heroes));
  ipcMain.handle('match:setPlanStock', (e, on) => matchMode.setPlanStock(on === true));
  ipcMain.handle('match:setNotify', (e, on) => matchMode.setNotify(on === true));
}
