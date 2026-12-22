/* Everything the running app hands its IPC modules: the services src/main.ts builds at start, and the
 * callbacks over its own state.
 *
 * Each src/ipc-*.ts takes a Pick of this, so what a module can reach is written at the top of it.
 * Anything src/main.ts keeps changing while the app runs (the window, the patch watcher, the updater,
 * the folder mods go into) is handed over as a function and read when it is needed: a value would
 * be the one the app had at registration, and answer for the wrong moment from then on.
 */
import type { BrowserWindow } from 'electron';
import type { Settings } from './settings.ts';
import type { Catalog } from './catalog.ts';
import type { PreviewStore } from './preview-cache.ts';
import type { Installer, InstallProgress } from './installer.ts';
import type { Library } from './library.ts';
import type { Fingerprints } from './fingerprints.ts';
import type { Icons } from './icons.ts';
import type { ToolProgress, createToolchain } from './toolchain.ts';
import type { ResourceCompiler } from './resource-compiler.ts';
import type { ToolsKeeper } from './workshop-tools.ts';
import type { createSchemaService } from './schema-service.ts';
import type { MatchMode } from './match-mode.ts';
import type { createUpdateImpact } from './update-impact.ts';
import type { createArcanaService } from './arcana-service.ts';
import type { createMapLooks } from './map-looks-service.ts';
import type { createMenuBackground } from './menu-background-service.ts';
import type { createMenuPanels } from './menu-panels-service.ts';
import type { createOwnMusic } from './own-music-service.ts';
import type { createCursorMaker } from './cursor-maker-service.ts';
import type { createHeroPortraits } from './hero-portrait-service.ts';
import type { ModSounds } from './mod-sounds-service.ts';
import type { ModLook } from './mod-look-service.ts';
import type { createHudScale } from './hud-scale-service.ts';
import type { createWardRings } from './ward-rings-service.ts';
import type { createEffectEdit } from './effect-edit-service.ts';
import type { createEffectFinder } from './effect-finder.ts';
import type { createRankLook } from './rank-look-service.ts';
import type { createMapDecor } from './map-decor.ts';
import type { createMapMake } from './map-make.ts';
import type { createMapInstall } from './map-make-install.ts';
import type { createMapTerrain } from './map-terrain.ts';
import type { createHeroPaint } from './hero-paint-service.ts';
import type { createAbilityIcons } from './ability-icons-service.ts';
import type { createAbilitySounds } from './ability-sounds-service.ts';
import type { createBuildUndo } from './build-undo.ts';
import type { createHeroPreview } from './hero-preview.ts';
import type { createRender3d } from './render3d-host.ts';
import type { createGameIcons } from './game-icons.ts';
import type { createModPreviews } from './mod-preview.ts';
import type { createRemoteConfig } from './remote-config.ts';
import type { createReadyPresets } from './ready-presets.ts';
import type { presetsService } from './presets-service.ts';
import type { createGate } from './feature-gate.ts';
import type { createCursors } from './cursors.ts';
import type { createAdopt } from './adopt.ts';
import type { settingsViewFor } from './settings-view.ts';
import type { createPatchWatcher } from './patch-watch.ts';
import type { createUpdater, UpdaterLike } from './updater.ts';
import type { findDotaGamePath, validateGamePath } from './steam.ts';
import type { moveLangFolder } from './gamelang.ts';
import type { LibRecord } from './types.ts';
import type { DownloadStats } from './download-stats.ts';
import type { PatchRepair } from './game-upkeep.ts';
import type * as discordAuthModule from './discord-auth.ts';
import type * as portableUpdateModule from './portable-update.ts';

/** Every kind of event the bar at the bottom of the window is sent. */
export type AppProgress =
  | InstallProgress
  | ToolProgress
  // cancel: the bar offers Cancel, and says whose build it stops (src/build-undo.ts)
  | { type: 'count'; label: string; done: number; total: number; cancel?: 'schema' }
  | { type: 'done'; label?: string }
  | { type: 'error'; label: string; message: string };

type Cursors = ReturnType<typeof createCursors>;
type Adopt = ReturnType<typeof createAdopt>;
type ImportAnswer = Awaited<ReturnType<Adopt['registerImportResults']>> | { error: string };

export interface AppContext {
  // ---- the services ----
  settings: Settings;
  catalog: Catalog;
  /** the catalog's pictures on this disk (src/preview-cache.ts) */
  previewStore: PreviewStore;
  installer: Installer;
  library: Library;
  fingerprints: Fingerprints;
  schemaService: ReturnType<typeof createSchemaService>;
  /** which installed mods a Dota update reached */
  updateImpact: ReturnType<typeof createUpdateImpact>;
  /** the arcana built out of the game's own files (src/arcana-service.ts) */
  arcana: ReturnType<typeof createArcanaService>;
  /** towers and trees from the game's own looks (src/map-looks-service.ts) */
  mapLooks: ReturnType<typeof createMapLooks>;
  /** a movie of the user's own behind the main menu (src/menu-background-service.ts) */
  menuBackground: ReturnType<typeof createMenuBackground>;
  menuPanels: ReturnType<typeof createMenuPanels>;
  ownMusic: ReturnType<typeof createOwnMusic>;
  cursorMaker: ReturnType<typeof createCursorMaker>;
  heroPortraits: ReturnType<typeof createHeroPortraits>;
  modSounds: ModSounds;
  modLook: ModLook;
  /** the in-game HUD smaller or larger (src/hud-scale-service.ts) */
  hudScale: ReturnType<typeof createHudScale>;
  /** rings around placed wards, as the wardRings setting says (src/ward-rings-service.ts) */
  wardRings: ReturnType<typeof createWardRings>;
  effectEdit: ReturnType<typeof createEffectEdit>;
  effectFinder: ReturnType<typeof createEffectFinder>;
  /** the rank medal and hero levels of the player's own screen (src/rank-look-service.ts) */
  rankLook: ReturnType<typeof createRankLook>;
  /** the map without its decor (src/map-decor.ts) */
  mapDecor: ReturnType<typeof createMapDecor>;
  /** the map of one's own (src/map-make.ts), and decor:install over both map records (src/map-make-install.ts) */
  mapMake: ReturnType<typeof createMapMake>;
  mapInstall: ReturnType<typeof createMapInstall>;
  /** the Optimization window's 3D map by name, and the catalog terrains' looks (src/map-terrain.ts) */
  mapTerrain: ReturnType<typeof createMapTerrain>;
  /** a hero recoloured part by part (src/hero-paint-service.ts) */
  heroPaint: ReturnType<typeof createHeroPaint>;
  /** a hero's ability icons picked from his own cosmetics' (src/ability-icons-service.ts) */
  abilityIcons: ReturnType<typeof createAbilityIcons>;
  /** sounds of the user's own on a hero's events (src/ability-sounds-service.ts) */
  abilitySounds: ReturnType<typeof createAbilitySounds>;
  buildUndo: ReturnType<typeof createBuildUndo>;
  /** the item builder's looks narrowed to the player's hero in a match (src/match-mode.ts) */
  matchMode: MatchMode;
  /** the hunt for a mod that closes Dota after Play (src/bisect-service.ts) */
  bisect: import('./bisect-service.ts').BisectService;
  /** the catalog's patch marks, and the old interface files they point at cut (src/stale-carry-service.ts) */
  staleCarry: import('./stale-carry-service.ts').StaleCarry;
  heroPreview: ReturnType<typeof createHeroPreview>;
  /** the hero drawn by the game's own shaders (src/render3d-host.ts) */
  render3d: ReturnType<typeof createRender3d>;
  icons: Icons;
  gameIcons: ReturnType<typeof createGameIcons>;
  modPreviews: ReturnType<typeof createModPreviews>;
  toolchain: ReturnType<typeof createToolchain>;
  /** Valve's resourcecompiler.exe, under Wine where it has to be (src/resource-compiler.ts) */
  compiler: ResourceCompiler;
  /** on Linux, the copy of the Workshop Tools kept for when Steam takes the game's away; null on Windows */
  toolsKeeper: ToolsKeeper | null;
  /** copy the game's Workshop Tools into the kept copy, with the bar at the bottom; whether it copied */
  keepTools: (opts?: { force?: boolean }) => Promise<boolean>;
  remoteConfig: ReturnType<typeof createRemoteConfig>;
  /** likes, follows and the session with the catalog's account service (src/cloud-social.ts) */
  social: import('./cloud-social.ts').Social;
  /** the anonymous usage statistics: the counts, the daily ping, the window's two channels (src/telemetry.ts) */
  telemetry: ReturnType<typeof import('./telemetry.ts').telemetryFor>;
  /** the profile page's numbers, counted on this machine (src/usage-stats.ts) */
  usage: ReturnType<typeof import('./usage-stats.ts').createUsage>;
  /** the account service's origin: the test variable's, else the signed config's; null while neither names one */
  cloudApi: () => string | null;
  /** the ready-made presets (config/presets.json) */
  readyPresets: ReturnType<typeof createReadyPresets>;
  presets: ReturnType<typeof presetsService>;
  /** how many times each catalog mod was downloaded, and the hits this machine adds (src/download-stats.ts) */
  downloadStats: DownloadStats;
  /** count one install of a catalog mod; never throws and never waits */
  countInstall: (categoryId: string, name: string, styleLabel?: string | null) => void;
  discordAuth: typeof discordAuthModule;
  portableUpdater: typeof portableUpdateModule;
  /** electron-updater, when the packaged build has it */
  autoUpdater: (UpdaterLike & { quitAndInstall(): void }) | null;
  /** the one switch that stops a feature the signed config turned off (src/feature-gate.ts) */
  blocked: ReturnType<typeof createGate>;
  settingsView: ReturnType<typeof settingsViewFor>;

  // ---- what the app does, as src/main.ts wires it ----
  diag: (msg: string) => void;
  sendProgress: (evt: AppProgress) => void;
  dotaIsRunning: () => Promise<boolean>;
  /** Play was pressed (src/game-launch.ts): a close seconds later is named as a crash */
  gameLaunched: () => void;
  refreshPresence: () => void;
  applyPresenceSetting: () => void;
  /** the tray and the sign-in entry as the setting says, menu in the current language (src/background.ts) */
  applyBackground: () => void;
  clampZoom: (v: unknown) => number;
  releaseNotes: (version: string, lang: string, seen?: string | null) => string | null;
  afterDeployMaster: () => void;
  deployAndApply: (pack: LibRecord) => { key: string; path: string }[];
  repairAfterPatch: (reason?: unknown) => Promise<void>;
  setPatchRepair: (next: PatchRepair) => void;
  setPresenceView: (view: string) => void;
  importVpkPaths: (paths: unknown) => Promise<ImportAnswer>;
  importVpkBuffers: (items: unknown) => Promise<ImportAnswer>;
  adoptImportedFiles: Adopt['adoptImportedFiles'];
  isCursorRecord: Cursors['isCursorRecord'];
  disableOtherCursors: Cursors['disableOtherCursors'];
  disableOtherCosmetics: Cursors['disableOtherCosmetics'];
  applyMasterToCursors: Cursors['applyMasterToCursors'];
  findDotaGamePath: typeof findDotaGamePath;
  validateGamePath: typeof validateGamePath;
  moveLangFolder: typeof moveLangFolder;

  // ---- state that changes while the app runs, read when it is needed ----
  IS_PORTABLE: boolean;
  /** the main window; every channel is called from it, so it is open whenever a handler runs */
  win: () => BrowserWindow;
  langFolder: () => string;
  /** the mods put into the folder they belong in now (src/game-upkeep.ts): after the folder kept in Settings changes */
  keepModFolder: () => Promise<void>;
  patchWatcher: () => ReturnType<typeof createPatchWatcher> | null;
  updater: () => ReturnType<typeof createUpdater> | null;
  portableUpdate: () => string | null;
  patchRepair: () => PatchRepair;
  verifyStuck: () => { id: string; name: string }[];
  logFile: () => string;
  rendererErrors: () => unknown[];
  lastUpdateError: () => string | null;
}
