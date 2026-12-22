/*
 * Dota 2 Mod Manager
 * Copyright (C) 2026 TheFleece
 *
 * Free software under the GNU General Public License, version 3 or later. It comes with no
 * warranty whatsoever. LICENSE holds the terms; NOTICE holds the additional terms this
 * repository adds under section 7 of that License, about credit and the program's name.
 */

/* The main process: the order the app starts in, and nothing else.
 *
 * Every subject lives in a module of its own under src/. This file builds the services once the
 * app is ready (src/services.ts), puts the game folder right (src/game-upkeep.ts), hands every IPC module the same
 * AppContext (src/app-context.ts) and opens the window. Because each module takes a Pick of that
 * one type, a name a module needs and this file forgot is a type error rather than an
 * "x is not a function" the first time somebody clicks.
 */
import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';

import { electron } from './electron.ts';
import { createServices } from './services.ts';
import { SCHEME } from './preset-link.ts';
import * as discordAuth from './discord-auth.ts';
import { findDotaGamePath, validateGamePath } from './steam.ts';
import * as portableUpdater from './portable-update.ts';
import { createUpdater, type UpdaterLike } from './updater.ts';
import { releasePageUpdater } from './updater-mac.ts';
import { channelFor } from './beta.ts';
import { createPatchWatcher } from './patch-watch.ts';
import { moveLangFolder } from './gamelang.ts';
import { uninstallFlow } from './uninstall-window.ts';
import { isUninstallRun } from './uninstall-args.ts';
import { lockOnceFreed, startedHidden } from './tray.ts';
import { startBackground } from './background.ts';
import { startDota } from './ipc-launch.ts';
import { cliBusy, cliCommand, exitWithCli } from './cli.ts';
import { createGate } from './feature-gate.ts';
import { settingsViewFor } from './settings-view.ts';
import { registerIpc } from './ipc.ts';
import { guardTheApp } from './window-guard.ts';
import { PRIVILEGED_SCHEME, servePreviews } from './preview-cache.ts';
import { jailLogTo, jailRoots, jailThisRun } from './write-jail.ts';
import { createAppLog } from './app-log.ts';
import { releaseNotes } from './release-notes.ts';
import { firstLink, macOpened, focusRestart, handleDeepLink, installDesktopEntry } from './deep-links.ts';
import { matchModeForApp, type MatchMode } from './match-app.ts';
import { createMainWindow, clampZoom, workAreaFrom } from './main-window.ts';
import { attachDevHarness } from './dev-harness.ts';
import { createGameUpkeep, dotaIsRunning } from './game-upkeep.ts';
import { createBackgroundFit } from './background-fit-service.ts';
import { carryOverFor } from './hud-repatch.ts';
import { watchGame } from './game-launch.ts';
import { createBisect } from './bisect-service.ts';
import { recordCrash } from './crash-log.ts';
import type { AppContext, AppProgress } from './app-context.ts';
import type { BrowserWindow } from 'electron';

const { app, ipcMain, net, session, protocol } = electron();

// a sandbox run (--write-jail=<folder>) writes nowhere else, from its first write on (src/write-jail.ts)
jailThisRun(process.argv, process.env);
protocol.registerSchemesAsPrivileged([PRIVILEGED_SCHEME]); // before the app is ready, or the window will not know the address

/** electron-updater, which a development checkout may not have installed yet. */
type AutoUpdater = UpdaterLike & { quitAndInstall(): void };
let autoUpdater: AutoUpdater | null = null;
try {
  ({ autoUpdater } = createRequire(import.meta.url)('electron-updater') as { autoUpdater: AutoUpdater });
} catch { /* dev environment without the dependency installed yet */ }
if (process.platform === 'darwin') autoUpdater = releasePageUpdater({ current: app.getVersion(), get: (url, init) => net.fetch(url, init) }); // looks only (src/updater-mac.ts)

/* Portable mode (issue #2).
 *
 * electron-builder's portable target unpacks the app into a temp folder and runs it from there,
 * setting PORTABLE_EXECUTABLE_DIR to the folder the exe was actually launched from. Without using
 * that, "portable" would only mean "no installer": the settings, the library and the cache would
 * still sit in %APPDATA%. So the data goes next to the exe. A folder that cannot be written to
 * (the exe dropped into Program Files) falls back to the ordinary location rather than failing.
 */
const IS_PORTABLE = !!process.env.PORTABLE_EXECUTABLE_DIR;
if (IS_PORTABLE) {
  try {
    const beside = path.join(process.env.PORTABLE_EXECUTABLE_DIR!, 'Dota 2 Mod Manager Data');
    fs.mkdirSync(beside, { recursive: true });
    fs.accessSync(beside, fs.constants.W_OK);
    app.setPath('userData', beside);
  } catch { /* read-only folder: the default userData still works */ }
}

/* Asked to put up the removal window, unless this is an update wearing the same clothes.
 *
 * The uninstaller runs the app once with --uninstall to ask what should go along with it, and
 * reads the exit code for the answer (build/installer.nsh). An update must never land here: it
 * would ask somebody merely updating whether to delete their mods. Both locks against that and
 * the reasoning are in src/uninstall-args.ts. */
const IS_UNINSTALL = isUninstallRun(process.argv);
const CLI = cliCommand(process.argv); // --apply, --list, --disable-all: no window (src/cli.ts)

// A small rotating log every install keeps, so a support report does not depend on reproducing
// the problem live (src/app-log.ts). MM_DIAG mirrors it for the screenshot harness.
const appLog = createAppLog({ dir: () => app.getPath('userData'), mirror: process.env.MM_DIAG || null });
const diag = (msg: string) => appLog.diag(msg);
jailLogTo(diag);

process.on('uncaughtException', (err) => {
  diag(`uncaughtException: ${err?.stack || err}`);
  // kept for the next start: counted in the statistics, and offered as a report (src/crash-log.ts)
  try { recordCrash(app.getPath('userData'), app.getVersion(), 'main', String(err?.stack || err)); } catch { /* the log has it */ }
});
process.on('unhandledRejection', (reason) => diag(`unhandledRejection: ${(reason as Error | null)?.stack || reason}`));

let win: BrowserWindow | undefined;
let applyBackground = () => {}; // the tray and the sign-in entry, once the window exists (src/background.ts)
const windowOpen = () => (win && !win.isDestroyed() ? win : null);

// Presets take a link that arrives before the rest of the app is up; until then there is nothing
// to park it in. Assigned once the services exist.
let presets: ReturnType<typeof createServices>['presets'] | null = null;

// A preset or mod link clicked anywhere on the system (src/deep-links.ts): a preset is parked in
// Presets, a mod opens in the catalog, and nothing is installed from the link itself.
const takeLink = (url: string | null | undefined) => handleDeepLink(url, {
  importPresetLink: (code) => presets?.importPresetLink(code) ?? null,
  importPresetFile: (file) => presets?.importPresetFile(file) ?? null,
  win: windowOpen,
});

// One running copy only: two instances writing manifest.json would race each other, and a link
// clicked while the app is open must reach the window that already exists.
// A copy in the tray (src/tray.ts) holding the lock gives way to the uninstaller's run, which waits for it.
const osOpened = macOpened({ ready: () => !!presets && windowOpen()?.webContents.isLoading() === false, take: takeLink });
const firstLock = app.requestSingleInstanceLock();
const locked = firstLock ? Promise.resolve(true) : IS_UNINSTALL ? lockOnceFreed(app) : Promise.resolve(false);
if (!firstLock && !IS_UNINSTALL) {
  if (CLI) cliBusy(app); else app.quit();
} else {
  app.on('second-instance', (e, argv) => {
    if (isUninstallRun(argv)) { app.quit(); return; }
    const w = windowOpen();
    if (w) {
      if (w.isMinimized()) w.restore();
      w.show();
      w.focus();
    }
    takeLink(firstLink(argv));
  });
  app.on('open-url', osOpened.on); // macOS: a link, and a double-clicked .d2mm below
  app.on('open-file', osOpened.on);
}

Promise.all([locked, app.whenReady()]).then(([ok]) => (ok ? start() : app.quit())).catch((e) => diag(`whenReady FAIL: ${(e as Error)?.stack || e}`));
app.on('window-all-closed', () => app.quit());

/** Build the services, put the game folder right, register the channels and open the window. */
async function start(): Promise<void> {
  diag('whenReady');
  const userData = app.getPath('userData');
  const appRoot = app.getAppPath();

  // Before any channel is registered or any window opened: every call into this process comes
  // from the top frame of one of the app's two pages, with arguments that fit (src/window-guard.ts).
  const guard = guardTheApp({ app, ipcMain, session, appRoot, devUrl: process.env.MM_DEV_URL, log: diag });
  const sendProgress = (evt: AppProgress) => windowOpen()?.webContents.send('progress', evt);

  const firstRun = !fs.existsSync(path.join(userData, 'settings.json')); // before anything saves it: picks the scale
  const services = createServices({ userData, appVersion: () => app.getVersion(), sendProgress, diag, fetchIcons: net.fetch, systemLanguages: firstRun ? app.getPreferredSystemLanguages() : null });
  guard.countWith((channel) => services.telemetry.count(channel)); services.telemetry.start();
  const {
    settings, catalog, library, fingerprints, installer, presenceStatus, schemaService, updateImpact, cursors, adopt,
    remoteConfig, icons, toolchain, compiler, toolsKeeper, keepTools, gameIcons, modPreviews, arcana,
  } = services;

  // the app's pak over a catalog menu background, after every channel that changes one (src/background-fit-service.ts)
  const backgroundFit = createBackgroundFit({ installer, library, settings, diag, after: () => services.menuPanels.refresh() });
  backgroundFit.follow(ipcMain as never);

  // Put the game folder right before anything is shown: where mods go, what Steam's file check
  // and a patch took while the app was closed, and the migrations older versions left behind.
  const upkeep = createGameUpkeep({
    settings, installer, library, schemaService, updateImpact, reconcileCursors: cursors.reconcileCursors, diag,
    rebuildGenerated: (ids) => [...arcana.rebuild(ids), ...services.mapLooks.rebuild(ids), ...services.menuBackground.rebuild(ids), ...services.menuPanels.rebuild(ids), ...services.ownMusic.rebuildLater(ids), ...services.abilitySounds.rebuildLater(ids), ...services.hudScale.rebuild(ids), ...services.effectEdit.rebuild(ids), ...services.rankLook.rebuild(ids), ...services.mapInstall.rebuild(ids), ...services.heroPaint.rebuild(ids), ...services.abilityIcons.rebuild(ids), ...services.wardRings.rebuild(ids), ...backgroundFit.rebuild(ids)], wardRings: services.wardRings, particleCheck: services.particleCheck, staleCarry: services.staleCarry, backgroundFit,
    send: (repair) => windowOpen()?.webContents.send('patch-repair', repair),
    findGame: findDotaGamePath, validGame: validateGamePath, carryOver: carryOverFor({ installer, library, gamePath: () => settings.get('dotaGamePath') }),
  });
  await upkeep.atStart();

  // Run by the uninstaller rather than by a person: ask what to take along, do it, and go.
  // Nothing below this point belongs to that: no catalog, no auto-update, no patch watcher.
  if (IS_UNINSTALL) {
    uninstallFlow({ settings, library, installer, schemaService, diag, appRoot }).open();
    diag('uninstall window up');
    return;
  }
  if (CLI) return exitWithCli(CLI, { installer, library, schemaService, presets: services.presets, sendProgress, afterDeployMaster: services.afterDeployMaster,
    adoptImportedFiles: adopt.adoptImportedFiles, disableOtherCursors: cursors.disableOtherCursors, blocked: createGate({ remoteConfig, settings }) }, app);

  presets = services.presets;
  servePreviews(session.defaultSession, services.previewStore);
  let updater: ReturnType<typeof createUpdater> | null = null;
  let patchWatcher: ReturnType<typeof createPatchWatcher> | null = null;
  // what the interface last said went wrong, for a report to list apart from the log (diag:rendererError)
  const rendererErrors: unknown[] = [];
  // Play, Dota open or not (the status bar and the gate), closing seconds after Play, and the hunt for why (src/bisect-service.ts)
  let matchMode: MatchMode | null = null; // Dota opening and closing, and Play, are match mode's to hear too
  const bisect = createBisect({ settings, library, installer, schemaService, blocked: (w) => ctx.blocked(w), send: (ch, v) => win?.webContents.send(ch, v), diag, afterStep: () => backgroundFit.sync() });
  const { gameWatch, launched, expectedClose } = watchGame({ settings, library, diag, send: (ch, v) => win?.webContents.send(ch, v), onRunning: (open) => matchMode?.onRunning(open), onVerdict: (crashed) => { if (crashed) services.telemetry.count('crash:dota'); void bisect.outcome(crashed); },
    play: { masterOff: () => installer.masterIsOff(), count: (ms) => services.usage.count({ kind: 'played', ms }) } });
  const gameLaunched = () => { launched(); matchMode?.played(); services.usage.launched(library.list()); };
  matchMode = matchModeForApp({ settings, library, diag, win: windowOpen, schemaService, blocked: (w) => ctx.blocked(w), modsOff: () => installer.masterIsOff(), isRunning: () => dotaIsRunning(), running: () => gameWatch.running(),
    expectClose: expectedClose, launch: () => startDota(ctx), focusRestart: (press) => focusRestart(windowOpen(), press) });

  /* Everything the IPC modules may ask for, in one place. What changes while the app runs (the
     window, the updater, the patch watcher, the upkeep's state) is a function read when needed. */
  const ctx: AppContext = {
    settings, bisect, staleCarry: services.staleCarry, catalog, previewStore: services.previewStore, installer, library, fingerprints, schemaService, updateImpact, icons, gameIcons, modPreviews,
    toolchain, compiler, toolsKeeper, keepTools, remoteConfig, social: services.social, cloudApi: services.cloudApi, usage: services.usage, telemetry: services.telemetry, readyPresets: services.readyPresets, presets, arcana, mapLooks: services.mapLooks, menuBackground: services.menuBackground, menuPanels: services.menuPanels, ownMusic: services.ownMusic, cursorMaker: services.cursorMaker, heroPortraits: services.heroPortraits, modSounds: services.modSounds, modLook: services.modLook, hudScale: services.hudScale, wardRings: services.wardRings, effectEdit: services.effectEdit, effectFinder: services.effectFinder, rankLook: services.rankLook, mapDecor: services.mapDecor, mapMake: services.mapMake, mapInstall: services.mapInstall, mapTerrain: services.mapTerrain, heroPaint: services.heroPaint, abilityIcons: services.abilityIcons, abilitySounds: services.abilitySounds, buildUndo: services.buildUndo, heroPreview: services.heroPreview, render3d: services.render3d, matchMode, discordAuth, portableUpdater, autoUpdater,
    // One gate, handed to every module that guards a channel with it. Two copies is how installing
    // broke once: the call went to one file and the helper stayed in the other.
    blocked: createGate({ remoteConfig, settings, gameOpen: () => gameWatch.running() }),
    settingsView: settingsViewFor({
      settings, library, discordAuth, validateGamePath,
      langFolder: () => upkeep.langFolder(),
      takeMigration: () => upkeep.takeLangMigration(),
      takeSlotMigration: () => upkeep.takeSlotMigration(), tableHeroes: (read) => schemaService.tableHeroes(read),
    }),

    diag, sendProgress, clampZoom, afterDeployMaster: services.afterDeployMaster, deployAndApply: services.deployAndApply,
    dotaIsRunning: () => dotaIsRunning(), gameLaunched,
    refreshPresence: () => presenceStatus.refresh(),
    // follows the setting: turning it off tears the connection down, not just the updates
    applyPresenceSetting: () => presenceStatus.apply(), applyBackground: () => applyBackground(),
    setPresenceView: (view) => presenceStatus.setView(view),
    // the "What's new" text for a version, out of the changelogs shipped with the build
    releaseNotes: (version, lang, seen) => releaseNotes(version, lang, appRoot, seen),
    repairAfterPatch: (reason) => upkeep.repairAfterPatch(reason),
    setPatchRepair: (next) => upkeep.setPatchRepair(next),
    importVpkPaths: services.importVpkPaths, importVpkBuffers: services.importVpkBuffers,
    downloadStats: services.downloadStats, countInstall: services.countInstall,
    adoptImportedFiles: adopt.adoptImportedFiles,
    isCursorRecord: cursors.isCursorRecord,
    disableOtherCursors: cursors.disableOtherCursors,
    disableOtherCosmetics: cursors.disableOtherCosmetics,
    applyMasterToCursors: cursors.applyMasterToCursors,
    findDotaGamePath, validateGamePath, moveLangFolder,

    IS_PORTABLE,
    // every channel is called from the window, so it is open whenever one runs; if that ever
    // stops being true this says so by name
    win: () => { if (!win) throw new Error('the main window is not open yet'); return win; },
    langFolder: () => upkeep.langFolder(), keepModFolder: () => upkeep.keepModFolder(),
    patchWatcher: () => patchWatcher,
    updater: () => updater,
    portableUpdate: () => (updater ? updater.portableVersion() : null),
    patchRepair: () => upkeep.patchRepair(),
    // read late: Steam's file check rewrites this while the app is running
    verifyStuck: () => upkeep.verifyStuck(),
    logFile: () => appLog.file(),
    rendererErrors: () => rendererErrors,
    lastUpdateError: () => (updater ? updater.lastError() : null),
  };

  backgroundFit.gateWith(() => ctx.blocked('install')); // Dota open: it holds the files
  registerIpc(ctx);
  void matchMode.start(); // the listener opened and the file put right, with match mode on

  // only the installed build claims the scheme: a dev run must not point the system's d2mm://
  // handler at a local electron binary
  if (app.isPackaged && !jailRoots().length) {
    installDesktopEntry({ platform: process.platform, exe: process.env.APPIMAGE || process.execPath, home: app.getPath('home'), icon: path.join(appRoot, 'build', 'icon.png'), diag });
    app.setAsDefaultProtocolClient(SCHEME);
  }

  // The window (src/main-window.ts): sized to the screen, locked to the app's page, Ctrl +/-/0
  // scaling its content. Then whichever dev switch is set (src/dev-harness.ts).
  const opened = createMainWindow({ appRoot, settings, diag,
    // dev: MM_WORKAREA=1366x728 stands in for a smaller screen (tools/sim profiles), and
    // MM_QUIET=1 keeps an automated run off the screen of whoever is using the machine
    workArea: workAreaFrom(process.env.MM_WORKAREA),
    quiet: !!process.env.MM_QUIET || startedHidden(process.argv), firstRun, // Windows starting it at sign-in: the tray only
  });
  win = opened;
  applyBackground = startBackground({ win: opened, settings, appRoot, portable: IS_PORTABLE, diag, play: () => { if (!matchMode?.restarting()) void startDota(ctx); } });
  attachDevHarness(opened, { diag, appRoot, quit: () => app.quit() });
  diag('createWindow done');
  opened.webContents.on('did-finish-load', () => { gameWatch.stop(); gameWatch.start(); });
  // launched BY a link or a .d2mm, or handed them by macOS before now: told once the page is up
  const cold = firstLink(process.argv);
  opened.webContents.once('did-finish-load', () => [cold, ...osOpened.drain()].forEach(takeLink));
  presenceStatus.apply();

  /* Auto-update, packaged builds only. src/updater.ts holds it, including which channel this copy
     reads: the stable one, or the beta for an account the signed config names. The channel is a
     function rather than a value, so a tester taken off that list is back on stable at the next
     check. A run held to a sandbox (src/write-jail.ts) is a test, and does not update itself:
     electron-updater keeps its cache in %LOCALAPPDATA%, outside any sandbox. */
  if (autoUpdater && app.isPackaged && !jailRoots().length) {
    updater = createUpdater({
      autoUpdater,
      isPortable: IS_PORTABLE,
      manual: process.platform === 'darwin',
      channel: () => channelFor({
        discordId: settings.get('account')?.id || null,
        beta: remoteConfig.beta(),
        wanted: settings.get('betaChannel') === true,
      }),
      send: (evt) => windowOpen()?.webContents.send('update', evt),
      log: diag,
    });
    updater.start();
  }

  // and from here on, notice a patch the moment it lands rather than at the next start
  patchWatcher = createPatchWatcher({
    getGamePath: () => settings.get('dotaGamePath'),
    onPatch: (evt) => upkeep.repairAfterPatch(evt),
    // safe mode off and the mods on: our search path belongs in the game, so Steam's file check taking it out is a patch too
    expectsPatch: () => settings.get('schemaPatch') === true && !installer.masterIsOff(),
    log: diag,
  });
  patchWatcher.start(settings.get('gameStamp'));
  const watcher = patchWatcher;
  app.on('before-quit', () => {
    upkeep.stop(); watcher.stop(); void matchMode.stop();
  });
}
