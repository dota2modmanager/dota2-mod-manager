/* Settings, the Discord account, and asking the catalog for a refresh.
 *
 * Both settings handlers answer with the whole view rather than the bare store, because the
 * renderer caches whatever it is handed - see src/settings-view.ts for what that cost once.
 */
import * as convars from './gameinfo-convars.ts';
import { picturesIn } from './preview-cache.ts';
import path from 'node:path';

import { setLang, t } from './i18n.ts';
import { betaState } from './beta.ts';
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import { choose, counted, due, readPrompt } from './support-prompt.ts';
import { setDownloadProxy, testDownloadProxy, validateDownloadProxy } from './download-proxy.ts';
import type { AppContext } from './app-context.ts';

/** The settings the item table is built from: a change builds it again (the Tauri build's owner_settings.rs list,
 *  as far as this build acts on them). */
const REBUILDS = new Set(['everyoneWearsMine', 'everyoneExcluded', 'stockLookOn', 'stockLookExcluded', 'stockWards', 'stockCouriers', 'heroPortraitsStock', 'heroPedestals', 'heroPedestalHeights', 'pedestalHideBase']);

/** Register this module's channels, over the services and callbacks src/main.ts hands it. */
export function registerSettingsIpc({
  // The four read late are main-process state that changes while the app runs; setPresenceView
  // writes one back. Passing values here would freeze them at registration time.
  applyPresenceSetting, applyBackground, catalog, previewStore, discordAuth, findDotaGamePath, moveLangFolder,
  refreshPresence, remoteConfig, social, cloudApi, telemetry, schemaService, settings, settingsView, validateGamePath,
  langFolder, keepModFolder, patchWatcher, setPresenceView, updater, win, dotaIsRunning, diag, wardRings, installer,
}: Pick<AppContext, 'installer' | 'dotaIsRunning' | 'diag' | 'wardRings' | 'applyPresenceSetting' | 'applyBackground' | 'catalog' | 'previewStore' | 'discordAuth' | 'findDotaGamePath' | 'moveLangFolder' | 'refreshPresence' | 'remoteConfig' | 'social' | 'cloudApi' | 'telemetry' | 'schemaService' | 'settings' | 'settingsView' | 'validateGamePath' | 'langFolder' | 'keepModFolder' | 'patchWatcher' | 'setPresenceView' | 'updater' | 'win'>): void {
  const { dialog, ipcMain } = electron();
  /* The beta channel, from the switch in settings and the list in the signed config.
   *
   * Read rather than remembered: an account taken off the list, or signed out of Discord, is back
   * on the stable channel at the next check without anybody touching their machine. src/beta.ts
   * holds the rule, src/updater.ts does the aiming, and neither is asked whether the user is
   * "allowed" anywhere else - this is who is offered the build, not who can run it. */
  const beta = () => betaState({
    discordId: (settings.get('account') || {}).id || null,
    beta: remoteConfig.beta(),
    wanted: settings.get('betaChannel') === true,
  });

  ipcMain.handle('beta:state', () => beta());

  ipcMain.handle('beta:set', (e, on) => {
    settings.set('betaChannel', on === true);
    const state = beta();
    // look now rather than in four hours: switching this on is a question the user just asked
    updater()?.recheck();
    return state;
  });

  /* The window asking for support. The launch is counted on the first question of the run rather
   * than at start, so a launch that never got as far as the window does not count, and a reload of
   * the window does not count twice. */
  let launchCounted = false;
  ipcMain.handle('support:state', () => {
    let p = readPrompt(settings.get('supportPrompt'));
    if (!launchCounted) {
      launchCounted = true;
      p = counted(p);
      settings.set('supportPrompt', p);
    }
    return { due: due(p, Date.now()) };
  });

  ipcMain.handle('support:choose', (e, choice) => {
    settings.set('supportPrompt', choose(readPrompt(settings.get('supportPrompt')), choice, Date.now()));
    return { ok: true };
  });

  ipcMain.handle('settings:get', () => settingsView({ consumeMigration: true }));

  ipcMain.handle('settings:set', (e, key, value) => {
    // keep main-process strings (dialogs, errors) in sync with the UI language
    if (key === 'uiLang') setLang(value);
    if (key === 'downloadProxy') {
      const checked = validateDownloadProxy(value);
      if (!checked.ok) return { error: checked.error };
      settings.set('downloadProxy', checked.value || '');
      setDownloadProxy(checked.value);
      return settingsView();
    }
    settings.set(key, value);
    // the folder the mods are kept in, kept now rather than at the next start
    if (key === 'langFolderLock') return keepModFolder().then(() => settingsView());
    // the status text is localized, so a language change has to redraw it too
    if (key === 'discordPresence' || key === 'uiLang') applyPresenceSetting();
    // the tray's menu speaks the language too, and the switch is the tray itself
    if (key === 'runInBackground' || key === 'uiLang') applyBackground();
    // the table is what the switch changes; the bar at the bottom counts the build
    if (REBUILDS.has(key)) void schemaService.refreshInBackground();
    // Dota Plus and the emoticons are lines in gameinfo.gi, which Dota holds open while it runs
    if ((convars.SETTINGS as readonly string[]).includes(key)) {
      return dotaIsRunning().then((running) => {
        if (running) diag('gameinfo convars: Dota is running, applying on next start');
        else {
          try { convars.reconcile(settings.get('dotaGamePath'), settings, diag, () => installer.masterIsOff()); } catch (e) { diag(`gameinfo convars: ${errorText(e)}`); }
        }
        return settingsView();
      });
    }
    // off drops what was counted and asks the service to forget this install's pings (src/telemetry.ts)
    if (key === 'telemetry') telemetry.switched(settings.get('telemetry') !== false);
    // the rings are a pak in the language folder, which Dota holds open while it runs
    if (key === 'wardRings') {
      return dotaIsRunning().then((running) => {
        if (running) diag('ward rings: Dota is running, applying on next start');
        else {
          try { wardRings.sync(settings.get('wardRings') === true); } catch (e) { diag(`ward rings: ${errorText(e)}`); }
        }
        return settingsView();
      });
    }
    return settingsView();
  });

  ipcMain.handle('settings:testProxy', async (e, value) => testDownloadProxy(value));

  // ----- Discord presence -----
  // the renderer tells us which tab is open; everything else comes from the library
  ipcMain.handle('presence:view', (e, view) => {
    setPresenceView(typeof view === 'string' ? view : 'catalog');
    refreshPresence();
  });

  // ----- account (Discord) -----
  ipcMain.handle('account:signIn', async () => {
    try {
      // through the catalog's account service once the config names it: the same Discord
      // account, and a session for likes and follows (src/cloud-social.ts)
      const api = cloudApi();
      const account = api
        ? await social.signIn(api, (url) => electron().shell.openExternal(url))
        : await discordAuth.signIn();
      settings.set('account', account);
      const w = win();
      if (!w.isDestroyed()) { w.show(); w.focus(); }
      return { ok: true, account };
    } catch (err) {
      return { error: errorText(err) };
    }
  });

  ipcMain.handle('account:signOut', async () => {
    settings.set('account', null);
    // the service's session too: it is one request
    await social.signOut(cloudApi());
    // no account, nobody to check against the list: back to the channel everybody else reads
    updater()?.recheck();
    return { ok: true };
  });

  // rescue mods sitting in a folder the game does not mount (our old dota_123, another
  // tool's dota_minify, or whatever the audio language used to be)
  ipcMain.handle('settings:moveLangFiles', (e, fromSuffix) => {
    const game = settings.get('dotaGamePath');
    if (!game) return { error: t('Путь к Dota 2 не задан') };
    const moved = moveLangFolder(game, String(fromSuffix || ''), langFolder());
    return { moved, to: langFolder() };
  });

  ipcMain.handle('settings:detectDota', async () => {
    const found = await findDotaGamePath();
    if (found) {
      settings.set('dotaGamePath', found);
      // the watcher is holding handles on the folder that was current a moment ago
      patchWatcher()?.rearm();
    }
    return found;
  });

  ipcMain.handle('settings:browseDota', async () => {
    const res = await dialog.showOpenDialog(win(), {
      title: t('Выбери папку game внутри dota 2 beta'),
      properties: ['openDirectory'],
    });
    if (res.canceled || !res.filePaths[0]) return null;
    let p = res.filePaths[0];
    // allow picking "dota 2 beta" root as well
    if (!validateGamePath(p) && validateGamePath(path.join(p, 'game'))) p = path.join(p, 'game');
    if (!validateGamePath(p)) return { error: t('В этой папке нет файлов Dota 2 — нужна папка game внутри dota 2 beta') };
    settings.set('dotaGamePath', p);
    patchWatcher()?.rearm();
    return { path: p };
  });

  // ----- catalog -----
  ipcMain.handle('catalog:load', async (e, force) => {
    try {
      const data = await catalog.load({ forceRefresh: !!force });
      // the catalog just answered, so the network is up: the rest of its pictures come in behind it
      void previewStore.warm(picturesIn(data.mods, data.constants)).catch(() => {});
      return data;
    } catch (err) {
      /* The kind of failure travels with the words. "fetch failed" is Node's way of saying it
         could not open a socket, and printing that at somebody who turned their wifi off is
         the same as printing nothing. src/net.ts marks a failure to connect; the screen turns
         that into a sentence and keeps the technical half for the diagnostics report. */
      return { error: errorText(err), offline: !!(err as { offline?: boolean }).offline };
    }
  });
  // while the window is open it asks every ten minutes; only a changed ETag makes it load again
  ipcMain.handle('catalog:changed', async () => {
    try {
      return { changed: await catalog.changedUpstream() };
    } catch (err) {
      return { error: errorText(err) };
    }
  });
}
