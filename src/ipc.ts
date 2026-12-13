/* Every IPC module, registered in one place over the context src/main.ts builds. A new
 * src/ipc-*.ts module is imported and called here; test/ipc-contract.test.js fails until it is.
 */
import type { AppContext } from './app-context.ts';
import { registerPresetsIpc } from './ipc-presets.ts';
import { registerModsIpc } from './ipc-mods.ts';
import { registerLibraryIpc } from './ipc-library.ts';
import { registerForeignIpc } from './ipc-foreign.ts';
import { registerPacksIpc } from './ipc-packs.ts';
import { registerWindowIpc } from './ipc-window.ts';
import { registerMiscIpc } from './ipc-misc.ts';
import { registerSettingsIpc } from './ipc-settings.ts';
import { registerGameIpc } from './ipc-game.ts';
import { registerLaunchIpc } from './ipc-launch.ts';
import { registerCompilerIpc } from './ipc-compiler.ts';
import { registerDiagnosticsIpc } from './ipc-diagnostics.ts';
import { registerPumpkinIpc } from './ipc-pumpkin.ts';
import { registerGridIpc } from './ipc-grid.ts';
import { registerSoundsIpc } from './ipc-sounds.ts';
import { registerPreview3dIpc } from './ipc-preview3d.ts';
import { registerPedestalsIpc } from './ipc-pedestals.ts';
import { registerBackgroundIpc } from './ipc-background.ts';
import { registerHudIpc } from './ipc-hud.ts';
import { registerEffectsIpc } from './ipc-effects.ts';
import { registerRankIpc } from './ipc-rank.ts';
import { registerDecorIpc } from './ipc-decor.ts';
import { registerPaintIpc } from './ipc-paint.ts';
import { registerIconsIpc } from './ipc-icons.ts';
import { registerCreatorIpc } from './ipc-creator.ts';
import { registerLooksIpc } from './ipc-looks.ts';
import { registerMatchIpc } from './ipc-match.ts';
import { registerModPartsIpc } from './ipc-mod-parts.ts';
import { registerBisectIpc } from './ipc-bisect.ts';
import { registerDressIpc } from './ipc-dress.ts';
import { registerMenuPanelsIpc } from './ipc-menu-panels.ts';
import { registerMusicIpc } from './ipc-music.ts';
import { registerCursorIpc } from './ipc-cursor.ts';
import { registerPortraitsIpc } from './ipc-portraits.ts';
import { registerUnportedIpc } from './ipc-unported.ts';

/** Register every channel the window can call. */
export function registerIpc(ctx: AppContext): void {
  registerWindowIpc(ctx);
  registerSettingsIpc(ctx);
  registerModsIpc(ctx);
  registerGameIpc(ctx);
  registerLaunchIpc(ctx);
  registerCompilerIpc(ctx);
  registerLibraryIpc(ctx);
  registerForeignIpc(ctx);
  registerPacksIpc(ctx);
  registerPresetsIpc(ctx);
  registerMiscIpc(ctx);
  registerDiagnosticsIpc(ctx);
  registerPumpkinIpc(ctx);
  registerGridIpc(ctx);
  registerSoundsIpc(ctx);
  registerPreview3dIpc(ctx);
  registerPedestalsIpc(ctx);
  registerBackgroundIpc(ctx);
  registerHudIpc(ctx);
  registerEffectsIpc(ctx);
  registerRankIpc(ctx);
  registerDecorIpc(ctx);
  registerPaintIpc(ctx);
  registerIconsIpc(ctx);
  registerCreatorIpc(ctx);
  registerLooksIpc(ctx);
  registerMatchIpc(ctx);
  registerModPartsIpc(ctx);
  registerBisectIpc(ctx);
  registerDressIpc(ctx);
  registerMenuPanelsIpc(ctx);
  registerMusicIpc(ctx);
  registerCursorIpc(ctx);
  registerPortraitsIpc(ctx);
  registerUnportedIpc(ctx);
}
