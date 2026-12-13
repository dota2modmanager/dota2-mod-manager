/* The account's channels beyond likes and follows (src/cloud-account.ts): author names, the
 * profile page, the badges and the profile's numbers, for the window (main's owner_account.rs). */
import { electron } from './electron.ts';
import { createAccount } from './cloud-account.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerAccountIpc({ social, settings, usage, diag }: Pick<AppContext, 'social' | 'settings' | 'usage' | 'diag'>): void {
  const { ipcMain, app } = electron();
  let made: ReturnType<typeof createAccount> | null = null;
  const account = () => (made ||= createAccount({ social, userData: app.getPath('userData'), settings: { get: (k) => settings.get(k as never) }, usage, log: diag }));
  const on = (channel: string) => (e: unknown, ...args: unknown[]) => account().handle(channel, args);
  ipcMain.handle('authors:list', on('authors:list'));
  ipcMain.handle('authors:mine', on('authors:mine'));
  ipcMain.handle('authors:claim', on('authors:claim'));
  ipcMain.handle('authors:unclaim', on('authors:unclaim'));
  ipcMain.handle('authors:pending', on('authors:pending'));
  ipcMain.handle('authors:decide', on('authors:decide'));
  ipcMain.handle('people:mine', on('people:mine'));
  ipcMain.handle('people:save', on('people:save'));
  ipcMain.handle('people:get', on('people:get'));
  ipcMain.handle('badges:events', on('badges:events'));
  ipcMain.handle('badges:saveEvent', on('badges:saveEvent'));
  ipcMain.handle('badges:grant', on('badges:grant'));
  ipcMain.handle('badges:revoke', on('badges:revoke'));
  ipcMain.handle('badges:setLevel', on('badges:setLevel'));
  ipcMain.handle('badges:claimPumpkin', on('badges:claimPumpkin'));
  ipcMain.handle('badges:claimEvent', on('badges:claimEvent'));
  ipcMain.handle('profile:syncStats', on('profile:syncStats'));
  ipcMain.handle('profile:readStats', on('profile:readStats'));
}
