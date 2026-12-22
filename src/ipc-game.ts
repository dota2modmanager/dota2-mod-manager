/* The state of the game and the things that shape it: what the app was told from the network,
 * the search-path patch and its repair after a Dota update, the item schema, free cosmetics,
 * mod previews, the Source 2 toolchain, and the arcana built out of the game's own files.
 *
 * These are the channels that answer "what is the game like right now" rather than "do this to
 * a mod".
 */

import { t } from './i18n.ts';
import { heroIdFromName } from './hero-names.ts';
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import { runSteps } from './steps.ts';
import { repairApp } from './app-repair.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services and callbacks src/main.ts hands it. */
export function registerGameIpc({
  // patchRepair() is read late and written through setPatchRepair: it changes while the app
  // runs, and a value captured at registration would answer for the wrong moment forever.
  afterDeployMaster, arcana, blocked, buildUndo, mapLooks, matchMode, diag, dotaIsRunning, gameIcons, icons, installer, library, modPreviews, remoteConfig,
  repairAfterPatch, schemaService, settings, toolchain, patchRepair, setPatchRepair,
}: Pick<AppContext, 'afterDeployMaster' | 'arcana' | 'blocked' | 'buildUndo' | 'mapLooks' | 'matchMode' | 'diag' | 'dotaIsRunning' | 'gameIcons' | 'icons' | 'installer' | 'library' | 'modPreviews' | 'remoteConfig' | 'repairAfterPatch' | 'schemaService' | 'settings' | 'toolchain' | 'patchRepair' | 'setPatchRepair'>): void {
  const { ipcMain, shell } = electron();

  // the action on Play's "Steam is still updating Dota" (src/steam-appstate.ts): Steam's own downloads
  // page, the one address outside http(s) the window can ask for, and it takes nothing from the window
  ipcMain.handle('game:steamDownloads', () => { void shell.openExternal('steam://open/downloads'); return { ok: true }; });
  // Dota's properties, where the DLC tab installs the Workshop Tools
  ipcMain.handle('game:steamProperties', () => { void shell.openExternal('steam://gameproperties/570'); return { ok: true }; });

  // A switch is honoured here rather than in the renderer: this is the boundary an old
  // window, a stale screen or a replayed click all have to come through. `blocked` arrives
  // from src/feature-gate.ts, because the copy that used to live here got left behind when
  // its only other caller moved to another file.
  const uiLang = () => (settings.get('uiLang') === 'ru' ? 'ru' : 'en');

  ipcMain.handle('config:state', () => ({
    features: Object.fromEntries(remoteConfig.SWITCHABLE.map((n) => [n, remoteConfig.feature(n, uiLang())])),
    notices: remoteConfig.notices(uiLang()),
    issues: remoteConfig.issues(uiLang()),
    seen: settings.get('seenNotices') || [],
  }));

  ipcMain.handle('config:noticeSeen', (e, id) => {
    const seen = new Set(settings.get('seenNotices') || []);
    seen.add(String(id));
    // an id list that only grows is a settings file that only grows
    settings.set('seenNotices', [...seen].slice(-50));
    return [...seen];
  });

  ipcMain.handle('patch:state', () => schemaService.state());

  // what the app did about the last Dota patch (the banner in My mods asks on every visit;
  // while the app is open it is pushed instead, see setPatchRepair)
  ipcMain.handle('patch:repairState', () => patchRepair());
  // "I closed the game, do it now" — the same path the retry timer takes
  ipcMain.handle('patch:repairNow', async () => {
    await repairAfterPatch('manual');
    return patchRepair();
  });
  // Settings' "Repair the app": the patch, the mod files, the pictures, a line each (src/app-repair.ts)
  ipcMain.handle('patch:repairApp', async () => {
    const steps = await repairApp({
      repairAfterPatch, patchRepair,
      records: () => library.list(),
      onDisk: (rel) => installer.langFileOnDisk(rel),
      clearCaches: () => { icons.clear(); gameIcons.clear(); modPreviews.clear(); },
    });
    // its lines are the news: a banner in My mods saying it again would be about a patch that did not happen
    if (patchRepair().state === 'done') setPatchRepair({ state: 'idle' });
    return steps;
  });
  // the banner is news, not a state of the game: once it has been read it goes away
  ipcMain.handle('patch:repairSeen', () => {
    if (patchRepair().state === 'done' || patchRepair().state === 'failed') setPatchRepair({ state: 'idle' });
    return patchRepair();
  });

  // The one moment the app touches files of the game install: gated on an explicit yes,
  // reversible from the same switch, and every original is backed up in userData first.
  ipcMain.handle('patch:setEnabled', async (e, enabled) => {
    // turning it OFF is always allowed: a switch that traps people in the state it broke is
    // worse than the problem it was flipped for
    if (enabled) { const stop = blocked('cosmetics'); if (stop) return stop; }
    if (!settings.get('dotaGamePath')) return { error: t('Путь к Dota 2 не задан') };
    // the game holds gameinfo open while it runs, so writing it would fail half-way
    if (await dotaIsRunning()) return { error: t('Закрой Dota 2 перед изменением файлов игры') };
    try {
      return schemaService.setEnabled(!!enabled);
    } catch (err) {
      return { error: errorText(err) };
    }
  });

  ipcMain.handle('schema:refresh', () => schemaService.refresh());
  // Cancel on the bar: the build stops, and the change that started it goes back with its shuffle lists (src/shuffle-undo.ts)
  ipcMain.handle('schema:cancel', () => matchMode.shuffle.cancelling(() => buildUndo.cancel()));

  // Free cosmetics are generated from the installed game's own schema, so a weather or
  // courier Valve ships later appears in the list without an app update.
  // a step at a time: on the first start it is most of a second, and the catalog is asked for meanwhile
  ipcMain.handle('cosmetics:slots', () => runSteps(schemaService.cosmeticSlotsSteps()));

  // One picture per tile, so opening a slot with 2000 items costs only what is on screen.
  //
  // A tile asks with a chain of sources, best first ("modart:pak54_dir.vpk|hero:Brewmaster"),
  // and gets back the first one that has a picture. That is how "the mod's own art beats the
  // wiki's portrait of the vanilla hero, but a raw model texture does not" stays written down
  // in one place - renderer/ui/thumb.ts, which composes the chain - instead of being spread
  // across three. A plain name is simply a chain of one, which is what the picker sends.
  //
  // Sources: the mod's own files and the game's own pictures when the toolchain is here
  // (exact, offline, no rate limit), the wiki for whatever is left.
  // the item builder's hub: every hero's portrait, out of the installed game
  ipcMain.handle('cosmetics:heroPortraits', async (e, ids, tall) => {
    try {
      return await gameIcons.heroPortraits((Array.isArray(ids) ? ids : []).slice(0, 300), tall === true);
    } catch (err) {
      diag('hero portraits failed: ' + errorText(err));
      return {};
    }
  });

  // the catalog's hero grid: the same portraits, asked for by the name the catalog prints
  ipcMain.handle('cosmetics:heroPortraitsByName', async (e, names) => {
    try {
      const list = (Array.isArray(names) ? names : []).slice(0, 300).map(String);
      const idOf = new Map(list.map((n) => [n, heroIdFromName(n)]));
      const got = await gameIcons.heroPortraits([...new Set(idOf.values())].filter((id) => id));
      const out: Record<string, string> = {};
      for (const [n, id] of idOf) if (id && got[id]) out[n] = got[id];
      return out;
    } catch (err) {
      diag('hero portraits by name failed: ' + errorText(err));
      return {};
    }
  });

  ipcMain.handle('cosmetics:icons', async (e, names) => {
    const wanted = (Array.isArray(names) ? names : []).slice(0, 60);
    const chains = new Map(wanted.map((n) => [n, String(n).split('|').filter(Boolean)]));
    const sources = [...new Set([...chains.values()].flat())];

    const isMod = (s: string) => s.startsWith(modPreviews.VID) || s.startsWith(modPreviews.ART) || s.startsWith(modPreviews.TEX);
    const found: Record<string, string | null> = {};
    try {
      Object.assign(found, await modPreviews.getMany(sources.filter(isMod)));
    } catch (err) {
      diag('mod previews failed, falling back to the usual pictures: ' + errorText(err));
    }
    const forIcons = sources.filter((s) => !isMod(s) && !found[s]);
    if (forIcons.length) {
      let fromGame: Record<string, string> = {};
      try {
        fromGame = await gameIcons.getMany(forIcons);
      } catch (err) {
        diag('game icons failed, falling back to the wiki: ' + errorText(err));
      }
      const left = forIcons.filter((n) => !fromGame[n]);
      Object.assign(found, left.length ? await icons.getMany(left) : {}, fromGame);
    }

    const pictures: Record<string, string | null> = {};
    for (const [key, chain] of chains) {
      const hit = chain.find((s) => found[s]);
      if (hit) pictures[key] = found[hit];
    }
    // A clip beats everything else a mod can be pictured by, but only the window can open
    // one. So the answer also says where a frame is still worth taking: the tile shows
    // whatever was found meanwhile, and swaps it for the frame when that arrives.
    const decode = new Set<string>();
    for (const [, chain] of chains) {
      const clip = chain.find((s) => s.startsWith(modPreviews.VID));
      if (clip && !found[clip] && modPreviews.hasVideo(clip)) decode.add(clip);
    }
    return { pictures, decode: [...decode] };
  });

  // A mod that replaces a hero's animated portrait carries its own showcase, and a still out
  // of it is the best picture of that mod there is. Decoding video is the window's job - the
  // app is a browser and already has the decoder - so the bytes go there and the frame comes
  // back to be judged and kept. That is why no ffmpeg is downloaded for this.
  ipcMain.handle('preview:video', (e, key) => {
    try {
      const got = modPreviews.videoBytes(String(key || ''));
      return got ? got.bytes : null;
    } catch (err) {
      diag('mod preview video failed: ' + errorText(err));
      return null;
    }
  });

  ipcMain.handle('preview:frame', (e, key, png) => {
    try {
      return modPreviews.saveFrame(String(key || ''), Buffer.from(png || []));
    } catch (err) {
      diag('mod preview frame failed: ' + errorText(err));
      return null;
    }
  });

  // ----- the Source 2 toolchain (Settings shows this) -----
  ipcMain.handle('tools:state', () => ({ tools: toolchain.state(), iconCacheBytes: gameIcons.size() + modPreviews.size() }));

  ipcMain.handle('tools:install', async (e, name) => {
    try {
      await toolchain.ensure(String(name || 'vrf'));
      return { ok: true, tools: toolchain.state() };
    } catch (err) {
      return { error: errorText(err) };
    }
  });

  ipcMain.handle('tools:remove', (e, name) => {
    toolchain.remove(String(name || 'vrf'));
    // the pictures it produced are only reachable through it
    gameIcons.clear();
    modPreviews.clear();
    return { ok: true, tools: toolchain.state() };
  });

  // A pick is a library record like any other mod: mods:setEnabled/mods:remove already
  // handle it (see touchesSchema above), this is only for the initial choice. The table is built
  // in the background and answered once it is written: the app goes on meanwhile, and the bar at
  // the bottom counts a long build.
  ipcMain.handle('cosmetics:pick', async (e, slot, itemId, itemName, effectId, targetItemId) => {
    const stop = blocked('cosmetics');
    if (stop) return stop;
    try {
      const rec = schemaService.pickCosmetic(slot, itemId, itemName, effectId, { write: false, targetItemId });
      await schemaService.refreshInBackground();
      return { ok: true, record: rec };
    } catch (err) {
      return { error: errorText(err) };
    }
  });

  // A whole set, one write to the game for all its pieces (schema-service pickSet).
  ipcMain.handle('cosmetics:pickSet', async (e, setId, style) => {
    const stop = blocked('cosmetics');
    if (stop) return stop;
    try {
      const picked = schemaService.pickSet(setId, { write: false, style: Number(style) || 0 });
      await schemaService.refreshInBackground();
      return { ok: true, ...picked };
    } catch (err) {
      return { error: errorText(err) };
    }
  });

  // The arcana window (src/arcana-service.ts): each arcana's picture and what is installed, the
  // game's gems, and building one.
  // The built mod is a library record like any other; switching it off or removing it goes
  // through mods:setEnabled and mods:remove.
  ipcMain.handle('arcana:state', () => {
    try {
      return { ok: true, ...arcana.state() };
    } catch (err) {
      return { error: errorText(err) };
    }
  });

  ipcMain.handle('arcana:install', (e, set, color, mode) => {
    const stop = blocked('install');
    if (stop) return stop;
    try {
      const record = arcana.install(set, color, mode);
      afterDeployMaster();
      // the builder's copy of Terrorblade's base takes the new colour (src/arcana-base-color.ts);
      // the window does not wait on the table, the bar at the bottom counts it
      void schemaService.refreshInBackground();
      return { ok: true, record };
    } catch (err) {
      return { error: errorText(err) };
    }
  });

  // towers and trees from the game's own looks, per side (src/map-looks-service.ts)
  ipcMain.handle('map:state', () => {
    try { return { ok: true, ...mapLooks.state() }; } catch (err) { return { error: errorText(err) }; }
  });
  ipcMain.handle('map:install', (e, kind, radiant, dire) => {
    const stop = blocked('install');
    if (stop) return stop;
    try {
      const record = mapLooks.install(kind, radiant, dire);
      afterDeployMaster();
      return { ok: true, record };
    } catch (err) {
      return { error: errorText(err) };
    }
  });
}
