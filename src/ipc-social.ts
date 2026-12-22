/* Likes on catalog mods and follows of their authors (src/cloud-social.ts), for the window
 * (main's owner_social.rs). */
import { electron } from './electron.ts';
import { t } from './i18n.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerSocialIpc({ social, cloudApi, settings, diag }: Pick<AppContext, 'social' | 'cloudApi' | 'settings' | 'diag'>): void {
  const { ipcMain } = electron();

  // A session is kept but the settings hold no account (or one from before authors and handle
  // were kept): ask the service who it is, once per run.
  async function fillAccount(api: string): Promise<void> {
    if (!social.accountWanted(settings.get('account'))) return;
    try {
      const account = await social.fetchAccount(api);
      // the session may have been ended meanwhile: do not bring the account back
      if (social.signedIn()) settings.set('account', account);
    } catch (err) {
      diag(`cloud account: ${(err as Error).message}`);
    }
  }

  ipcMain.handle('social:state', async () => {
    const api = cloudApi();
    if (api) await fillAccount(api);
    return social.snapshot(api);
  });

  ipcMain.handle('social:mark', async (e, kind, name, on) => {
    const api = cloudApi();
    if (!api) return { error: t('Лайки пока выключены') };
    if (kind !== 'like' && kind !== 'follow') throw new Error('expected like or follow');
    try {
      return await social.mark(api, kind, String(name ?? ''), on === true);
    } catch (err) {
      return { error: (err as Error).message };
    }
  });
}
