/* The channels of the Optimization window: what is off the map now and how much each group takes on
 * this map, the groups taken off (src/map-decor.ts), and the map of one's own built (src/map-make.ts);
 * the game's maps in 3D for the window to show. */
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import { sharedLargeAnswers } from './large-answer.ts';
import { lineStyleJson, lineStyleOf } from './map-line-style.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerDecorIpc({ mapDecor, mapMake, mapInstall, mapTerrain, modLook, settings, afterDeployMaster, blocked }: Pick<AppContext, 'mapDecor' | 'mapMake' | 'mapInstall' | 'mapTerrain' | 'modLook' | 'settings' | 'afterDeployMaster' | 'blocked'>): void {
  const { ipcMain } = electron();
  ipcMain.handle('decor:state', async () => {
    try {
      const lineStyle = lineStyleJson(lineStyleOf(settings.get('mapLineStyle')));
      return { ok: true, ...(await mapDecor.state()), ...mapTerrain.stateExtras(), map: mapMake.state(), lineStyle };
    } catch (err) { return { error: errorText(err) }; }
  });
  // Optimization's groups, or with "map" fourth the map record's names, its ground's tint and polygons (src/map-make-install.ts)
  ipcMain.handle('decor:install', async (e, names, tint?: string | null, facets?: string | null, kind?: string | null) => {
    const stop = blocked('install');
    if (stop) return stop;
    try {
      const record = kind === 'map' ? await mapInstall.installMap(names, tint, facets) : await mapInstall.installDecor(names);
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
