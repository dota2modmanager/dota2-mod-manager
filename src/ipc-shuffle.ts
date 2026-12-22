/* The channels of the shuffle (src/shuffle.ts): the lists and their switches, and the ReShuffle
 * button. shuffle:setSwitch with a list of looks as its third argument is Shuffle all: the looks into
 * the list, the switch on, and a look on what has nothing equipped, as one action. What the app
 * changes by itself, and a build starting or ending, are told to the window as shuffle:changed. */
import { electron } from './electron.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerShuffleIpc({ matchMode }: Pick<AppContext, 'matchMode'>): void {
  const { ipcMain } = electron();
  ipcMain.handle('shuffle:state', () => matchMode.shuffle.state());
  ipcMain.handle('shuffle:member', (e, group, ids, member) => matchMode.shuffle.member(String(group), Array.isArray(ids) ? ids.map(String) : String(ids), member === true));
  ipcMain.handle('shuffle:setSwitch', (e, group, on, all) => (on === true && Array.isArray(all) ? matchMode.shuffle.fill(String(group), all.map(String)) : matchMode.shuffle.setSwitch(String(group), on === true)));
  ipcMain.handle('shuffle:roll', (e, group) => matchMode.shuffle.roll(typeof group === 'string' ? group : undefined));
}
