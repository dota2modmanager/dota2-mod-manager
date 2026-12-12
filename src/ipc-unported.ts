/* Handlers for the channels this build does not do yet (src/unported-channels.ts): each answers
 * with an error that says so, or, for the few asked at every start, with "nothing here". The
 * first failed call to each goes to the log, so a run shows which of them the window reached. */
import { electron } from './electron.ts';
import { UNPORTED, UNPORTED_MESSAGE, UNPORTED_QUIET } from './unported-channels.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerUnportedIpc({ diag }: Pick<AppContext, 'diag'>): void {
  const { ipcMain } = electron();
  const seen = new Set<string>();
  for (const channel of UNPORTED) {
    ipcMain.handle(channel, () => {
      if (Object.hasOwn(UNPORTED_QUIET, channel)) return structuredClone(UNPORTED_QUIET[channel]);
      if (!seen.has(channel)) { seen.add(channel); diag(`unported: ${channel}`); }
      throw new Error(`${channel}: ${UNPORTED_MESSAGE}`);
    });
  }
}
