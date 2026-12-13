/* The app's pak over a catalog menu background (src/background-fit.ts), kept in step: at start,
 * after the repair a patch brings, and after every channel that can change which background is in
 * force. Not while Dota or Steam holds the game, nor with the mods' master switch off: the next
 * turn looks again. */
import fs from 'node:fs';
import { syncBackgroundFit } from './background-fit.ts';
import { errorText } from './error-text.ts';
import { readAppState, steamWork } from './steam-appstate.ts';
import type { Settings } from './settings.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

/** The channels after which another menu background may be the one in force. */
export const BACKGROUND_CHANGES = new Set([
  'mods:install', 'mods:update', 'mods:importDialog', 'mods:importPaths', 'mods:importBuffers',
  'mods:setEnabled', 'mods:setEnabledMany', 'mods:remove', 'mods:removeMany', 'mods:move', 'mods:reorder',
  'packs:combine', 'presets:apply', 'background:install', 'game:bisectStart', 'game:bisectRestore',
]);

type Handler = (e: unknown, ...args: never[]) => unknown;

/**
 * @param deps.settings   read for the game folder
 * @param deps.steamBusy  what Steam is doing to the game, or null: by default, its app state says
 */
export function createBackgroundFit({ installer, library, settings, steamBusy = () => steamWork(readAppState(settings.get('dotaGamePath'))), diag, after = () => {} }: {
  installer: Parameters<typeof syncBackgroundFit>[0]['installer'] & { masterIsOff(): boolean };
  library: Pick<Library, 'list' | 'add' | 'update' | 'removeRecord'>;
  settings: Pick<Settings, 'get'>;
  steamBusy?: () => unknown;
  diag: (msg: string) => void;
  /** after each pass that could write: the menu panels' pak follows the background (src/menu-panels-service.ts) */
  after?: () => void;
}) {
  // why the game's files may not be written now (Dota open): the window's gate, once it is up
  let blocked: () => unknown = () => null;
  const mine = (): LibRecord | null => library.list().find((r) => (r.generated as { backgroundFit?: unknown } | undefined)?.backgroundFit !== undefined) ?? null;

  /** One pass; whether it changed anything. */
  function sync(): boolean {
    const game = settings.get('dotaGamePath');
    if (!game || blocked() || steamBusy() || installer.masterIsOff()) return false;
    let changed = false;
    try {
      changed = syncBackgroundFit({ installer, library, game, readFile: (f) => fs.readFileSync(f) });
      if (changed) diag('menu background: fitted to the game as it is now');
    } catch (err) {
      diag(`menu background: could not fit it to the game: ${errorText(err)}`);
    }
    after();
    return changed;
  }

  return {
    sync,
    /** The gate the channels use; until it is set, the start's step asks whether Dota runs itself. */
    gateWith(gate: () => unknown): void { blocked = gate; },
    /** The repair after a patch asks the app's own paks to be built again: this one is a pass. */
    rebuild(ids: string[]): string[] {
      const own = mine();
      if (!own || !ids.includes(own.id)) return [];
      sync();
      return mine() ? [own.id] : [];
    },
    /** A pass after each channel that can change the background, from every handler registered
     *  on `ipcMain` from now on. */
    follow(ipcMain: { handle: (channel: string, fn: Handler) => void }): void {
      const handle = ipcMain.handle.bind(ipcMain);
      ipcMain.handle = (channel, fn) => {
        if (!BACKGROUND_CHANGES.has(channel)) return handle(channel, fn);
        return handle(channel, async (e, ...args) => {
          try { return await fn(e, ...args); } finally { sync(); }
        });
      };
    },
  };
}
