/* The event's channels (main's owner_event.rs): the gift key from the site's mini game, the road's
 * count, the game's state and one move, all the event Worker's (src/event-api.ts), and the rewards:
 * the manifest and one reward's install (src/event-rewards.ts).
 *
 * A reward's install is the catalog's own (src/catalog-install.ts), so the slots, the shared pack
 * and the transaction are the ones every mod goes through; the record is then marked with its
 * reward id, so the shelf knows it after a restart.
 */
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import { direct } from './net-direct.ts';
import { downloadFile } from './net-download.ts';
import { buildToken } from './download-stats.ts';
import { act, EVENT_API, hit, redeem, road, state } from './event-api.ts';
import { createEventRewards, installReward } from './event-rewards.ts';
import { catalogInstallFor } from './catalog-install.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerEventIpc({
  social, applyMasterToCursors, blocked, countInstall, diag, disableOtherCursors, installer, library, schemaService, sendProgress, settings, deployAndApply, staleCarry, setPatchRepair,
}: Pick<AppContext, 'social' | 'applyMasterToCursors' | 'blocked' | 'countInstall' | 'diag' | 'disableOtherCursors' | 'installer' | 'library' | 'schemaService' | 'sendProgress' | 'settings' | 'deployAndApply' | 'staleCarry' | 'setPatchRepair'>): void {
  const { app, ipcMain } = electron();
  const rewards = createEventRewards({ userData: app.getPath('userData'), direct });
  // a reward's install is the catalog's own, as main hands it to mods:install
  const { install } = catalogInstallFor({
    applyMasterToCursors, blocked, countInstall, diag, disableOtherCursors, installer, library, schemaService, sendProgress, settings, deployAndApply, staleCarry, setPatchRepair,
  });
  const session = () => social.sessionToken();

  ipcMain.handle('event:giftRedeem', (_e, typed) => redeem(direct, EVENT_API, session(), buildToken(), String(typed ?? '')));
  ipcMain.handle('event:road', () => road(direct, EVENT_API));
  ipcMain.handle('event:download', (_e, key) => hit(direct, EVENT_API, session(), buildToken(), String(key ?? '')));
  ipcMain.handle('event:state', () => state(direct, EVENT_API, session()));
  ipcMain.handle('event:act', (_e, action, body) => act(direct, EVENT_API, session(), buildToken(), String(action ?? ''), body));
  ipcMain.handle('event:rewardsManifest', async () => {
    try { return { ok: true, mods: await rewards.list() }; } catch (err) { return { error: errorText(err) }; }
  });
  /* One reward, installed as a catalog mod (src/event-rewards.ts). */
  ipcMain.handle('event:rewardInstall', async (_e, payload) => {
    const stop = blocked('install');
    if (stop) return stop;
    try {
      return await installReward({ rewards, library, installer, install, download: downloadFile, progress: sendProgress }, String(payload?.id ?? ''));
    } catch (err) {
      return { error: errorText(err) };
    }
  });
}
