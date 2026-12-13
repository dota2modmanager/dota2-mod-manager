/* The profile page's own numbers (src/usage-stats.ts) and the author's submissions to the catalog
 * (src/catalog-submissions.ts), for the window (main's owner_profile.rs). What the page shows of
 * the account comes through the channels that already carry it; these add what the PC counted and
 * what GitHub says of the author's uploads.
 */
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import { fetchSubmissions } from './catalog-submissions.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerProfileIpc({ usage }: Pick<AppContext, 'usage'>): void {
  const { ipcMain } = electron();
  ipcMain.handle('profile:stats', () => usage.snapshot());
  ipcMain.handle('profile:submissions', async (e, author) => {
    try {
      return { ok: true, items: await fetchSubmissions(String(author ?? '')) };
    } catch (err) {
      return { error: errorText(err) };
    }
  });
}
