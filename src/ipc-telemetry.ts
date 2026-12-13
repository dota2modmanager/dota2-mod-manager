/* The usage statistics' two channels (src/telemetry.ts, main's owner_telemetry.rs): the exact
 * ping that would go, for Settings → Privacy, and starting the install over under a new id. */
import { electron } from './electron.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerTelemetryIpc({ telemetry }: Pick<AppContext, 'telemetry'>): void {
  const { ipcMain } = electron();
  ipcMain.handle('telemetry:preview', () => telemetry.preview());
  ipcMain.handle('telemetry:newId', () => telemetry.newId());
}
