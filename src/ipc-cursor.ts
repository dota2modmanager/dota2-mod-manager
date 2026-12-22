/* The channels of the window for a cursor set of the user's own (src/cursor-maker-service.ts): the
 * game's cursors to draw over, and the set built from what the window drew. */
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import { drawnOf, type SentCursor } from './cursor-maker.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerCursorIpc({ cursorMaker, blocked, diag }: Pick<AppContext, 'cursorMaker' | 'blocked' | 'diag'>): void {
  const { ipcMain } = electron();
  ipcMain.handle('cursor:state', () => {
    try { return { ok: true, ...cursorMaker.state() }; } catch (err) { return { error: errorText(err) }; }
  });
  ipcMain.handle('cursor:install', (e, design, drawn: SentCursor[], pictures: { id: string; png: Uint8Array }[]) => {
    const stop = blocked('install');
    if (stop) return stop;
    try {
      const record = cursorMaker.install(design ?? {}, drawnOf(drawn), pictures.map((p) => ({ id: p.id, png: Buffer.from(p.png) })));
      return { ok: true, record };
    } catch (err) {
      diag(`own cursor: ${errorText(err)}`);
      return { error: errorText(err) };
    }
  });
}
