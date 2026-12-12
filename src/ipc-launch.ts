/* Play. Launches Dota through Steam so the user's own launch options apply (-novid, -fps max,
 * -language russian all differ per user): rungameid is what pressing Play in Steam does. The
 * tray's Play (src/background.ts) is the same launch. */
import { electron } from './electron.ts';
import { launchWarning } from './steam-appstate.ts';
import type { AppContext } from './app-context.ts';

type LaunchDeps = Pick<AppContext, 'schemaService' | 'settings' | 'gameLaunched'>;

/** Register game:launch. */
export function registerLaunchIpc({ schemaService, settings, gameLaunched, matchMode }: Pick<AppContext, 'schemaService' | 'settings' | 'gameLaunched' | 'matchMode'>): void {
  const { ipcMain } = electron();
  // while match mode closes, builds and starts Dota itself, Play waits for it (src/match-plan.ts)
  ipcMain.handle('game:launch', () => matchMode.restarting() ?? startDota({ schemaService, settings, gameLaunched }));
}

/** Put the game right and start it; answers what Steam may still be doing. */
export async function startDota({ schemaService, settings, gameLaunched }: LaunchDeps): Promise<{ ok: true; warning: string | null }> {
  // an item table still being built (a pick a moment ago, a base just come) goes in first
  await schemaService.settled();
  // a Dota update wipes the search-path patch and moves the item table underneath our build:
  // the launch button is the last chance to notice before the game starts
  schemaService.heal();
  // a close seconds from now is a crash worth naming (src/crash-watch.ts)
  gameLaunched();
  void electron().shell.openExternal('steam://rungameid/570');
  return { ok: true, warning: launchWarning(settings.get('dotaGamePath')) };
}
