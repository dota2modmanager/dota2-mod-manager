/* The channels of the window for a hero's portrait in the hero picker (src/hero-portrait-service.ts):
 * every hero and what of his is on, one hero's sizes and movies, and a portrait put on or taken off. */
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerPortraitsIpc({ heroPortraits, afterDeployMaster, blocked }: Pick<AppContext, 'heroPortraits' | 'afterDeployMaster' | 'blocked'>): void {
  const { ipcMain } = electron();
  const answer = <T extends object>(fn: () => T) => {
    try { return { ok: true, ...fn() }; } catch (err) { return { error: errorText(err) }; }
  };
  ipcMain.handle('portraits:state', () => answer(() => heroPortraits.state()));
  ipcMain.handle('portraits:hero', (e, hero: string) => answer(() => heroPortraits.hero(hero)));
  ipcMain.handle('portraits:set', (e, hero: string, stills: { path: string; png: Uint8Array }[], movie: Uint8Array | null, drop: string[], source: string | null) => {
    const stop = blocked('install');
    if (stop) return stop;
    return answer(() => {
      // [{ path, png }] as the window sends them, by path
      const byPath = Object.fromEntries((stills || []).map((s) => [s.path, Buffer.from(s.png)]));
      const record = heroPortraits.set(hero, byPath, movie ? Buffer.from(movie) : null, drop || [], source || '');
      afterDeployMaster();
      return { record };
    });
  });
}
