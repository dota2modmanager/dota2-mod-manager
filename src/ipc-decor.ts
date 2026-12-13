/* The channels of the window for the map without its decor: what is off the map now and how much
 * each group takes on this map, and the groups taken off. The thinking is in src/map-decor.ts; a
 * build reads the map and copies one of the game's materials, no tools. */
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import { sharedLargeAnswers } from './large-answer.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerDecorIpc({ mapDecor, mapTerrain, modLook, afterDeployMaster, blocked }: Pick<AppContext, 'mapDecor' | 'mapTerrain' | 'modLook' | 'afterDeployMaster' | 'blocked'>): void {
  const { ipcMain } = electron();
  ipcMain.handle('decor:state', async () => {
    try { return { ok: true, ...(await mapDecor.state()), ...mapTerrain.stateExtras() }; } catch (err) { return { error: errorText(err) }; }
  });
  ipcMain.handle('decor:install', async (e, groups) => {
    const stop = blocked('install');
    if (stop) return stop;
    try {
      const record = await mapDecor.install(groups);
      afterDeployMaster();
      return { ok: true, record };
    } catch (err) {
      return { error: errorText(err) };
    }
  });
  // the game's whole map in 3D: made light once per build (minutes the first time), then its bytes (src/map-terrain.ts)
  ipcMain.handle('decor:scene', (e, map?: string) => mapTerrain.scene(map));
  ipcMain.handle('decor:map', async (e, map?: string) => sharedLargeAnswers.pack(await mapTerrain.bytes(map)));
  // another of the game's maps' ground on the 3D map, in facets if asked (src/map-ground.ts)
  ipcMain.handle('decor:ground', async (e, word?: string, facets?: string) => sharedLargeAnswers.pack(await mapTerrain.ground(word, facets)));
  // a catalog terrain on the 3D map: a whole map with its zones' light, or a pak's materials on the default map
  ipcMain.handle('decor:paint', async (e, file: string) => sharedLargeAnswers.pack(await mapTerrain.paint(file)));
  // a catalog Trees mod on the map's 3D view, before it goes in (src/map-mod-trees.ts), and one of its models
  ipcMain.handle('decor:modTrees', (e, file: string) => modLook.trees(file));
  ipcMain.handle('decor:modModel', async (e, file: string, model: string) => sharedLargeAnswers.pack(await modLook.treeModel(file, model)));
}
