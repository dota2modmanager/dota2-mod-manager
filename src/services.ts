/* What the app is built from: every long-lived service, created once in the order they depend on
 * each other. src/main.ts calls this when the app is ready, then puts the game folder right and
 * hands the services to the IPC modules.
 *
 * Two things start in the background here and are not waited for: the fingerprint list and the
 * remote config. Both answer from their cached copies until the network does. A third waits for
 * the start to settle: on Linux, a copy of the Workshop Tools the game has (src/workshop-tools.ts).
 */
import { uiLangFor } from './ui-lang.ts';
import path from 'node:path';
import { Settings } from './settings.ts';
import { beginNightAgain } from './pumpkin.ts';
import { Catalog } from './catalog.ts';
import { direct } from './net-direct.ts';
import { createPreviewStore } from './preview-cache.ts';
import { Installer } from './installer.ts';
import * as importer from './import.ts';
import { createCursors } from './cursors.ts';
import { createCursorMaker } from './cursor-maker-service.ts';
import { createHeroPortraits } from './hero-portrait-service.ts';
import { createModSounds } from './mod-sounds-service.ts';
import { createModLook } from './mod-look-service.ts';
import { createMapTerrain } from './map-terrain.ts';
import { createAdopt, type ImportResult } from './adopt.ts';
import { Library } from './library.ts';
import { FileTx } from './file-tx.ts';
import { recoverJournals } from './file-tx-journal.ts';
import { Fingerprints } from './fingerprints.ts';
import * as discordAuth from './discord-auth.ts';
import { DiscordPresence } from './discord-presence.ts';
import { buildBar, builderStamp, createSchemaService } from './schema-service.ts';
import { quitAfterBuild } from './quit-after-build.ts';
import { electron } from './electron.ts';
import { createUpdateImpact, impactMods } from './update-impact.ts';
import { createArcanaService, type Generated } from './arcana-service.ts';
import { createBaseStore } from './arcana-base-store.ts';
import { createMapLooks } from './map-looks-service.ts';
import { createMenuBackground } from './menu-background-service.ts';
import { createMenuPanels } from './menu-panels-service.ts';
import { createOwnMusic } from './own-music-service.ts';
import { createHudScale } from './hud-scale-service.ts';
import { createParticleCheck } from './particle-check.ts';
import { createWardRings } from './ward-rings-service.ts';
import { pedestalAsk } from './hero-pedestals.ts';
import { createEffectEdit } from './effect-edit-service.ts';
import { createEffectFinder } from './effect-finder.ts';
import { sharedVpkIndex } from './vpk.ts';
import { createMapRecords } from './map-make-install.ts';
import { createRankLook } from './rank-look-service.ts';
import { createHeroPaint } from './hero-paint-service.ts';
import { createAbilityIcons } from './ability-icons-service.ts';
import { paintTexture, type Recipe } from './paint-recipe.ts';
import { repaintPng } from './paint-art.ts';
import { encodePng } from './png-strip.ts';
import { createAbilitySounds } from './ability-sounds-service.ts';
import { createBuildUndo } from './build-undo.ts';
import { createModelGlb } from './model-glb.ts';
import { createHeroPreview } from './hero-preview.ts';
import { createRender3d } from './render3d-host.ts';
import { TERRORBLADE_BASE } from './arcana-bases.ts';
import { clientVersion } from './patch-watch.ts';
import { createStaleCarry } from './stale-carry-service.ts';
import { dotaIsRunning } from './game-upkeep.ts';
import { createRemoteConfig } from './remote-config.ts';
import { createSocial } from './cloud-social.ts';
import { createUsage } from './usage-stats.ts';
import { telemetryFor } from './telemetry.ts';
import { createReadyPresets } from './ready-presets.ts';
// the download chain, so a mirror named in that signed file joins it
import { applyMirrors, setDownloadProxy } from './net.ts';
import { createToolchain } from './toolchain.ts';
import { createResourceCompiler } from './resource-compiler.ts';
import { createToolsKeeper } from './workshop-tools.ts';
import { createGameIcons } from './game-icons.ts';
import { createModPreviews } from './mod-preview.ts';
import { createModIdentity } from './mod-id.ts';
import { Icons } from './icons.ts';
import { presetsService } from './presets-service.ts';
import { createPresenceStatus } from './presence-status.ts';
import { catalogModsReader, createDownloadStats, statKeysFor } from './download-stats.ts';
import { getLang, setLang, t } from './i18n.ts';
import { errorText } from './error-text.ts';
import type { AppContext, AppProgress } from './app-context.ts';
import type { LibRecord } from './types.ts';

/** Build every service over this userData folder. */
export function createServices({ userData, appVersion, sendProgress, diag, fetchIcons, systemLanguages = null }: {
  userData: string;
  appVersion: () => string;
  /** the bar at the bottom of the window */
  sendProgress: (evt: AppProgress) => void;
  diag: (msg: string) => void;
  /** Electron's network stack, which the wiki's pictures come through (see src/icons.ts) */
  fetchIcons: ConstructorParameters<typeof Icons>[1];
  /** on the first start only, the system's languages: the window takes its language from them (src/ui-lang.ts) */
  systemLanguages?: readonly string[] | null;
}) {
  // Before anything reads the library or touches the game folder: a change the last process
  // died in the middle of is finished or undone first, so what loads next is one whole state.
  FileTx.journalDir = path.join(userData, 'tx');
  const recovered = recoverJournals(FileTx.journalDir, diag);
  if (recovered.undone || recovered.finished) diag(`tx recovery: undid ${recovered.undone}, finished ${recovered.finished}`);
  const settings = new Settings(userData);
  // a new round of the bloody night starts everybody from the beginning, once (src/pumpkin.ts)
  if (beginNightAgain({ get: (k) => settings.get(k as never), set: (k, v) => settings.set(k as never, v as never) })) diag('the night starts again');
  setDownloadProxy(settings.get('downloadProxy'));
  if (systemLanguages) settings.set('uiLang', uiLangFor(systemLanguages));
  setLang(settings.get('uiLang'));
  const catalog = new Catalog(userData, { probe: (url, headers) => direct(url, { headers, timeoutMs: 10_000 }) });
  const previewStore = createPreviewStore({ dir: path.join(userData, 'preview-cache'), log: diag });
  const library = new Library(userData);
  const downloadStats = createDownloadStats({
    cacheFile: path.join(userData, 'download-counts.json'),
    enabled: () => settings.get('countDownloads') !== false,
    log: diag,
  });
  const catalogMods = catalogModsReader(catalog.cachePath('mods.json'));
  const usage = createUsage({ userData, log: diag }); // the profile page's numbers, kept on this machine
  /** one install of a catalog mod, for the counter and the profile page; never throws */
  const countInstall = (categoryId: string, name: string, styleLabel?: string | null) => {
    try { downloadStats.track(statKeysFor(catalogMods(), categoryId, name, styleLabel)); } catch { /* counting is never worth an install */ }
    usage.count({ kind: 'installed', category: categoryId, name });
  };
  const fingerprints = new Fingerprints(userData);
  void fingerprints.refresh(); // fire-and-forget: pull the latest fp -> mod map
  const modId = createModIdentity({ getGamePath: () => settings.get('dotaGamePath'), log: diag });
  const installer = new Installer({
    userDataDir: userData,
    getGamePath: () => settings.get('dotaGamePath'),
    getLangSuffix: () => settings.get('langSuffix'),
    onProgress: sendProgress,
    identify: (paths) => modId.identify(paths),
    publishedHash: (categoryId, file) => catalog.publishedHash(categoryId, file),
    log: diag,
  });
  const presence = new DiscordPresence({ clientId: discordAuth.CLIENT_ID, onDiag: diag });
  const presenceStatus = createPresenceStatus({ presence, settings, library, installer });
  /* The arcana bases (src/arcana-bases.ts): asked for by the build that needs one, which goes on
     from the game's files meanwhile, and built again with it once it is here: the builder's table,
     and the arcana window's Terrorblade if it was built whole from Valve's files. */
  const bases = createBaseStore({
    dir: path.join(userData, 'arcana-bases'),
    log: diag,
    onReady: (id) => {
      void schemaService.refreshInBackground();
      if (id !== TERRORBLADE_BASE) return;
      // after the table, not on top of it: each is a stretch of the thread the window draws on
      void schemaService.settled().then(() => arcana.rebuild(library.list().filter((r) => (r.generated as Generated | undefined)?.mode === 'mod').map((r) => r.id)));
    },
  });
  // the item table built in the background says how far it is on the bar at the bottom
  const onBuild = buildBar(sendProgress, () => t('Сборка предметов'));
  // the arcana window's Terrorblade leaves the paths the builder's picks fill to them
  const schemaService = createSchemaService({ settings, library, installer, pak: installer, userDataDir: userData, log: diag, bases, onBuild,
    onDeployed: (filled) => { arcana.giveWay(filled); buildUndo.mark(); }, modsOff: () => installer.masterIsOff() });
  // Cancel on the bar puts the library back to the table the game has (issue #425)
  const buildUndo = createBuildUndo({ library, installer, settings, schema: schemaService, log: diag });
  if (!settings.get('schemaPending')) buildUndo.mark();
  // the window closed while the table was written left the game a change behind (src/quit-after-build.ts)
  quitAfterBuild(electron().app, { busy: schemaService.busy, settled: schemaService.settled, log: diag });
  // which installed mods a Dota update reached (src/update-impact.ts)
  const updateImpact = createUpdateImpact({
    file: path.join(userData, 'update-impact.json'),
    gamePath: () => settings.get('dotaGamePath'),
    mods: () => impactMods(library.list(), (rel) => installer.langFileOnDisk(rel)),
    build: clientVersion,
    log: diag,
  });
  // the arcana built out of the game's own files, in a colour of the user's (src/arcana.ts)
  const arcana = createArcanaService({ gamePath: () => settings.get('dotaGamePath'), installer, library, log: diag, bases, code: builderStamp });
  // towers and trees from the game's own looks, per side (src/map-looks-service.ts)
  const mapLooks = createMapLooks({ gamePath: () => settings.get('dotaGamePath'), installer, library, log: diag });
  // a movie of the user's own behind the main menu (src/menu-background-service.ts)
  const menuBackground = createMenuBackground({ gamePath: () => settings.get('dotaGamePath'), userDataDir: userData, installer, library, log: diag });
  // the main menu's tiles and event parts, each shown or hidden (src/menu-panels-service.ts)
  const menuPanels = createMenuPanels({ gamePath: () => settings.get('dotaGamePath'), installer, library, lang: () => settings.get('uiLang'), log: diag });
  const cursors = createCursors({ installer, library, settings });
  // a cursor set drawn by the window (src/cursor-maker-service.ts)
  const cursorMaker = createCursorMaker({ userDataDir: userData, installer, library, cursors, log: diag });
  // a catalog sound mod heard, and a menu background seen, before either goes in (src/mod-sounds-service.ts)
  const modSounds = createModSounds({ userData, gamePath: () => settings.get('dotaGamePath'), download: (c, f) => installer.download(c, f, f), progress: sendProgress, log: diag });
  // a hero's picture and movie of the user's own in the hero picker (src/hero-portrait-service.ts)
  const heroPortraits = createHeroPortraits({ gamePath: () => settings.get('dotaGamePath'), userDataDir: userData, installer, library, log: diag });
  const adopt = createAdopt({ installer, library, schemaService });
  // what the app can be told after it shipped: a feature switched off with a reason, and dated
  // notices. Fire-and-forget, and everything it governs stays on until it says otherwise
  const remoteConfig = createRemoteConfig({ userDataDir: userData, appVersion, log: diag });
  /* The cached file is read before the fetch answers, so a second copy of the catalog arranged
     after this build shipped is in the chain from the first download rather than the second run. */
  applyMirrors(remoteConfig.mirrors());
  void remoteConfig.refresh().then(() => applyMirrors(remoteConfig.mirrors()));
  // the ready-made presets the Presets screen offers (config/presets.json, src/ready-presets.ts)
  const telemetry = telemetryFor({ userData, settings, library, catalogMods, featureOff: (f) => remoteConfig.feature(f).off, appVersion, log: diag });
  const social = createSocial({ userData, log: diag, configApi: () => remoteConfig.cloudApi() });
  const readyPresets = createReadyPresets({ userDataDir: userData, log: diag });
  void readyPresets.refresh();
  // pictures for the cosmetics picker come through Electron's network stack (see src/icons.ts)
  const icons = new Icons(userData, fetchIcons);
  // ...unless the Source 2 toolchain is here, in which case they come out of the game itself
  const toolchain = createToolchain({ userDataDir: userData, onProgress: sendProgress, log: diag });
  setTimeout(() => { toolchain.catchUp().catch((e) => diag(`toolchain: could not update: ${(e as Error)?.message || e}`)); }, 15000).unref();
  const gameIcons = createGameIcons({ userDataDir: userData, toolchain, getGamePath: () => settings.get('dotaGamePath'), log: diag });
  // ...and the same toolchain gives a mod that came with no picture one out of itself
  const modPreviews = createModPreviews({ userDataDir: userData, toolchain, langFileOf: (relPath) => installer.langFileOnDisk(relPath), log: diag });
  /* Valve's compiler from the Workshop Tools, found in the game or picked in Settings, under Wine
     on Linux (src/resource-compiler.ts). On Linux the tools leave with the Proton build, so a copy
     is kept once they have been seen (src/workshop-tools.ts); Windows keeps its tools. */
  const keepLabel = () => t('Копия Workshop Tools');
  const toolsKeeper = process.platform === 'win32' ? null : createToolsKeeper({
    dir: path.join(userData, 'workshop-tools'), gamePath: () => settings.get('dotaGamePath'), log: diag,
    onStep: (done, total) => sendProgress({ type: 'count', label: keepLabel(), done, total }),
  });
  const compiler = createResourceCompiler({ userDataDir: userData, gamePath: () => settings.get('dotaGamePath'),
    chosen: () => settings.get('resourceCompilerPath'), keeper: toolsKeeper || undefined, log: diag });
  // sounds of the user's own on a hero's events, compiled by the compiler above (src/ability-sounds-service.ts)
  const abilitySounds = createAbilitySounds({ gamePath: () => settings.get('dotaGamePath'), userDataDir: userData, installer, library,
    compile: (job) => compiler.compile(job), log: diag, onRebuilt: () => afterDeployMaster() }); // runs after an update, by when afterDeployMaster is there
  // songs of the user's own as the game's music, compiled the same way (src/own-music-service.ts)
  const ownMusic = createOwnMusic({ gamePath: () => settings.get('dotaGamePath'), userDataDir: userData, installer, library, compile: (job) => compiler.compile(job), log: diag });
  // the item builder's 3D preview: the game's models as GLB, out of the same toolchain (src/hero-preview.ts)
  const modelGlb = createModelGlb({ userDataDir: userData, toolchain, getGamePath: () => settings.get('dotaGamePath'), log: diag });
  const heroPreview = createHeroPreview({ library, gamePath: () => settings.get('dotaGamePath'), vanilla: () => schemaService.vanilla(), pedestals: () => pedestalAsk(settings), log: diag, glb: modelGlb });
  // the same hero drawn by the game's own shaders, when the Vulkan add-on is installed (src/render3d-host.ts)
  const render3d = createRender3d({ gamePath: () => settings.get('dotaGamePath'), plan: (hero, slots) => heroPreview.plan(hero, slots), diag });
  // a catalog mod on the mod window's 3D stage, its files over the game's (src/mod-look-service.ts)
  // ...and the game's whole map made light, with the catalog's terrains on it, for the Optimization window (src/map-terrain.ts)
  const mapTerrain = createMapTerrain({ userData, glb: modelGlb, toolchain, getGamePath: () => settings.get('dotaGamePath'), langFolder: () => installer.langFolder(), vanilla: () => schemaService.vanilla(), download: (c, f) => installer.download(c, f, f), progress: sendProgress, log: diag });
  const modLook = createModLook({ glb: modelGlb, gamePath: () => settings.get('dotaGamePath'), vanilla: () => schemaService.vanilla(), hasTool: () => !!toolchain.pathOf('vrf'), download: (c, f) => installer.download(c, f, f), progress: sendProgress, log: diag });
  // the in-game HUD smaller or larger, its style written again by the app (src/hud-scale-service.ts)
  const hudScale = createHudScale({ gamePath: () => settings.get('dotaGamePath'), installer, library,
    onRebuilt: (id) => { updateImpact.clear(id); }, log: diag });
  // rings around placed wards, a pak the wardRings setting keeps (src/ward-rings-service.ts)
  const wardRings = createWardRings({ gamePath: () => settings.get('dotaGamePath'), installer, library, log: diag });
  // the mods whose particles name a function the patched game no longer has (src/particle-check.ts)
  const particleCheck = createParticleCheck({ gamePath: () => settings.get('dotaGamePath'), langFolder: () => installer.langFolder(), library,
    storeFile: path.join(userData, 'particle-classes.json'), masterIsOff: () => installer.masterIsOff(), log: diag });
  // the catalog's patch marks, and the old interface files they point at cut (src/stale-carry-service.ts)
  const staleCarry = createStaleCarry({ userData, catalog, installer, library, settings, diag, isRunning: () => dotaIsRunning() });
  // an effect of the game changed by hand (src/effect-edit-service.ts)
  const effectFinder = createEffectFinder({ index: () => sharedVpkIndex(path.join(settings.get('dotaGamePath') as string, 'dota', 'pak01_dir.vpk')), lang: getLang, heroes: () => abilitySounds.heroes(), table: () => schemaService.vanilla() });
  const effectEdit = createEffectEdit({ gamePath: () => settings.get('dotaGamePath'), installer, library, sprites: (defs) => heroPreview.sprites(defs), resources: (defs) => heroPreview.resources(defs), finder: effectFinder, onRebuilt: (id) => { updateImpact.clear(id); }, log: diag });
  // a look built by an older app carries its script: built again once the item table is done
  void schemaService.settled().then(() => rankLook.refreshScript());
  // the rank medal and hero levels of the player's own screen (src/rank-look-service.ts)
  const rankLook = createRankLook({ gamePath: () => settings.get('dotaGamePath'), installer, library, vrf: () => toolchain.pathOf('vrf'),
    onRebuilt: (id) => { updateImpact.clear(id); }, log: diag });
  // Optimization (src/map-decor.ts), the map of one's own (src/map-make.ts), and decor:install over both (src/map-make-install.ts)
  const { mapDecor, mapMake, mapInstall } = createMapRecords({ settings, userData, installer, library, catalog, glb: modelGlb, compiler, onRebuilt: (id) => { updateImpact.clear(id); }, log: diag });
  // a hero recoloured part by part, out of the game's own files (src/hero-paint-service.ts)
  const heroPaint = createHeroPaint({ gamePath: () => settings.get('dotaGamePath'), installer, library, vanilla: () => schemaService.vanilla(), repaint: electronRepaint, artDir: userData,
    vrf: () => toolchain.pathOf('vrf'), compile: (job) => compiler.compile(job),
    lang: getLang, onRebuilt: (id) => { updateImpact.clear(id); }, log: diag });
  // a hero's ability icons picked from his own cosmetics' (src/ability-icons-service.ts)
  const abilityIcons = createAbilityIcons({ gamePath: () => settings.get('dotaGamePath'), installer, library, vanilla: () => schemaService.vanilla(),
    vrf: () => toolchain.pathOf('vrf'), lang: getLang, log: diag });
  const keepTools: AppContext['keepTools'] = async ({ force = false } = {}) => {
    if (!toolsKeeper) return false;
    try {
      const copied = await toolsKeeper.keep({ force });
      if (copied) sendProgress({ type: 'done', label: keepLabel() });
      return copied;
    } catch (err) {
      diag(`workshop tools: no copy kept: ${errorText(err)}`);
      sendProgress({ type: 'error', label: keepLabel(), message: errorText(err) });
      throw err;
    }
  };
  // after the start has settled: 700 MB read while the window draws its first screens is felt
  setTimeout(() => { keepTools().catch(() => {}); }, 15000).unref();

  // after any deploy, if the master switch is off, sweep freshly written files off too
  const afterDeployMaster = () => {
    try { if (installer.masterIsOff()) installer.setMasterEnabled(false); } catch { /* noop */ }
  };
  // rebuild a pack's deployed VPK, persist its files, and re-apply pack + master off-state
  const deployAndApply = (pack: LibRecord) => {
    const { files, conflicts } = installer.deployPack(pack);
    library.update(pack.id, { files, members: pack.members });
    if (pack.enabled === false && files.length) { try { installer.setEnabled(files, false); } catch { /* noop */ } }
    afterDeployMaster();
    return conflicts;
  };
  const presets = presetsService({ catalog, installer, library, schemaService, deployAndApply, settings });

  // Two counted passes over the same batch: the files land, then each one is read. Both are shown
  // on the one bar, so a long import says which mod it is on instead of nothing at all. The two
  // ways in differ only in which importer reads them, so they share the bar, the error and the
  // "done" that has to arrive whichever way it ends.
  const step = (label: string) => (done: number, total: number) => sendProgress({ type: 'count', label, done, total });
  const runImport = async (take: (onStep: (done: number, total: number) => void) => Promise<ImportResult[]>) => {
    try {
      return await adopt.registerImportResults(await take(step(t('Копирование модов'))), step(t('Разбор модов')));
    } catch (err) {
      return { error: errorText(err) };
    } finally {
      sendProgress({ type: 'done' });
    }
  };
  const importVpkPaths: AppContext['importVpkPaths'] = (paths) => runImport((onStep) => importer.importVpks(installer, Array.isArray(paths) ? paths : [], onStep));
  // from raw bytes: the drag-and-drop fallback for when a real path cannot be resolved
  const importVpkBuffers: AppContext['importVpkBuffers'] = (items) => runImport((onStep) => importer.importVpkBuffers(installer, Array.isArray(items) ? items : [], onStep));

  return {
    previewStore, settings, catalog, library, fingerprints, installer, presenceStatus, schemaService, updateImpact, cursors, adopt,
    remoteConfig, social, cloudApi: social.api, usage, telemetry, readyPresets, icons, toolchain, compiler, toolsKeeper, keepTools, gameIcons, modPreviews, arcana, mapLooks, menuBackground, menuPanels, ownMusic, cursorMaker, heroPortraits, modSounds, modLook, mapTerrain, hudScale, effectEdit, effectFinder, rankLook, mapDecor, mapMake, mapInstall, heroPaint, abilityIcons, abilitySounds, buildUndo, heroPreview, render3d, wardRings, particleCheck, staleCarry,
    afterDeployMaster, deployAndApply, presets, importVpkPaths, importVpkBuffers, downloadStats, countInstall,
  };
}

/** A PNG painted by a recipe: this app's own codec reads what the tools write; a PNG of another
 *  kind (16-bit, a palette) goes through Electron's, which hands its pixels over as BGRA. */
export function electronRepaint(png: Buffer, recipe: Recipe): Buffer {
  try { return repaintPng(png, recipe); } catch { /* not one this app's codec reads */ }
  const { nativeImage } = electron();
  const img = nativeImage.createFromBuffer(png); const { width, height } = img.getSize(); const px = Buffer.from(img.toBitmap());
  for (let i = 0; i + 3 < px.length; i += 4) [px[i], px[i + 2]] = [px[i + 2], px[i]];
  paintTexture(px, width, recipe);
  return encodePng(width, height, px);
}
