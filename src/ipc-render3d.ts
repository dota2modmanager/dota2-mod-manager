/* The channels of the hero drawn by Dota's own shaders (main's src-tauri/src/render3d.rs). The
 * preload draws (src/page/render3d-gl.js): render3d:open answers with the scene as well, which it
 * keeps, and render3d:frame becomes render3d:pose here, the moment's bones and camera. */
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerRender3dIpc({ render3d, diag }: Pick<AppContext, 'render3d' | 'diag'>): void {
  const { ipcMain } = electron();
  ipcMain.handle('render3d:ready', () => render3d.ready());
  ipcMain.handle('render3d:prepare', () => {
    try { render3d.prepare(); } catch (err) { diag(`render 3d: prepare: ${errorText(err)}`); }
    return null;
  });
  ipcMain.handle('render3d:open', async (_e, hero, slots) => {
    try {
      return await render3d.open(String(hero ?? ''), Array.isArray(slots) ? slots : []);
    } catch (err) {
      diag(`render 3d: ${hero}: ${errorText(err)}`);
      return { ok: false, error: errorText(err) };
    }
  });
  ipcMain.handle('render3d:pose', (_e, id, shot) => render3d.pose(Number(id), shot && typeof shot === 'object' ? shot : {}));
  // the preload draws the frame and asks for render3d:pose; a window without it gets this
  ipcMain.handle('render3d:frame', () => { throw new Error('render3d:frame: the frame is drawn in the window'); });
  ipcMain.handle('render3d:close', (_e, id) => { render3d.close(Number(id)); return null; });
}
