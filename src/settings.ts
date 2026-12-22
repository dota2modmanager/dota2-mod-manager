// Simple JSON settings store in userData
import fs from 'node:fs';
import path from 'node:path';

import { writeFileAtomic } from './atomic-file.ts';

/** What settings.json holds. The window has the same shape (renderer/api/app.ts StoredSettings). */
export interface StoredSettings {
  dotaGamePath: string | null;
  langSuffix: string;
  /** the mods folder the user keeps whatever the game is set to (koreana, russian, schinese), or null to follow the game */
  langFolderLock: string | null;
  uiLang: 'en' | 'ru' | 'zh-CN' | string;
  langPromptSeen: boolean;
  uiScale: number;
  theme: string;
  favorites: string[];
  /** the user's own names for rows in My mods, by "rec:<id>" or "file:<name>" (renderer/library/labels.ts) */
  modLabels: Record<string, string>;
  panels: Record<string, unknown> | null;
  /** who signed in; the account service's sign-in adds its fields (src/cloud-social.ts) */
  account: { id: string; username: string; avatar?: string | null; frame?: string | null; label?: string | null;
    cloud?: boolean; authors?: string[]; handle?: string | null } | null;
  discordPresence: boolean;
  /** whether installs of catalog mods are counted by the catalog's download counter (src/download-stats.ts) */
  countDownloads: boolean;
  schemaPatch: boolean;
  cosmetics: Record<string, unknown>;
  /** the item builder's saved looks per hero (issue #527), apart from presets */
  itemLooks: { id: string; hero: string; name: string; picks: { slot: string; itemId: string; name: string; effectId?: string }[]; at: number }[];
  shuffle: Record<string, { ids: string[]; on: boolean; last?: string }>; // the looks flagged for shuffling, by category (src/shuffle-state.ts)
  schemaStamp: string | null;
  /** a build of the item table was asked for and has not written yet: the next start builds it */
  schemaPending: boolean;
  /** the preset applied last, which the Presets screen marks as changed once the state leaves it */
  lastPreset: string | null;
  /** everybody playing a hero the item builder dressed wears the same look (src/item-builder-everyone.ts) */
  everyoneWearsMine: boolean;
  toolsPromptSeen: boolean;
  /* Kept for the window, which has controls for them; this build does not act on them yet
     (the Tauri build's features behind them are not ported). */
  /** the Russian voice notice has been shown */
  russianVoiceSeen: boolean;
  /** the telemetry notice has been shown (src/telemetry.ts) */
  telemetryNoticeSeen: boolean;
  /** a crash report goes out without asking */
  crashAutoSend: boolean;
  /** mods packed together into one archive after an install */
  autoPack: boolean;
  /** the 3D preview in a catalog mod's window */
  modPreview3d: boolean;
  /** the map's line colours, opacity and width (renderer/catalog/decor/) */
  mapLineStyle: { opacity?: number; width?: number; colors?: Record<string, string> };
  /** who sees what of the profile (renderer/profile/privacy.ts) */
  profilePrivacy: Record<string, unknown> | null;
  /** the profile's links (renderer/profile/links.ts) */
  profileLinks: { type: string; url: string }[];
  /** the works pinned to the top of the profile (renderer/profile/pins.ts) */
  profilePinned: string[];
  /** the winter event's look in the window */
  winter: unknown;
  /** Match options (renderer/views/studio-options.ts) */
  heroPortraitsStock: boolean;
  everyoneExcluded: string[];
  /** the heroes the last build left out of everybody's look and the stock look, to stay under the game's limit */
  everyoneLeftOut: string[];
  stockLookLeftOut: string[];
  stockLookOn: boolean;
  stockLookExcluded: string[];
  stockWards: boolean;
  stockCouriers: boolean;
  wardRings: boolean;
  forceDotaPlus: boolean;
  allEmoticons: boolean;
  /** a hero's pedestal model and its height in the item builder, by hero id */
  heroPedestals: Record<string, string>;
  heroPedestalHeights: Record<string, number>;
  pedestalHideBase: boolean;
  /** the usage statistics' switch (src/telemetry.ts); a build CI did not make sends none whatever it says */
  telemetry: boolean;
  /** match mode (src/match-mode.ts): the switch, and whether its dialog has done its work once */
  matchMode: boolean;
  matchNoticeSeen: boolean;
  /** the hero Restart & play built the game for, or null */
  matchHero: string | null;
  /** the heroes "Plan to play as" built the game for (src/match-hold.ts MAX_PLAN_HEROES) */
  matchPlanHeroes: string[];
  /** the narrowing is a plan, not Restart & play's */
  matchPlanned: boolean;
  /** a build for the hero is under way: an app that quit in it must not take the hero for one in the game */
  matchBuilding: boolean;
  /** the heroes whose looks came off when Dota closed, until the player chooses again or presses Play */
  matchPlanEnded: string | string[] | null;
  /** while a plan is on, everyone else in stock looks (kept; the stock look is not in this build yet) */
  matchPlanStockOthers: boolean;
  /** the heads-up notification in the draft */
  matchNotify: boolean;
  /** the token the file gives Dota, made once and kept, and the port the listener last got */
  matchModeToken: string | null;
  matchPort: number | null;
  showAdult: boolean | null;
  lastSeenVersion: string | null;
  /** HTTP/HTTPS proxy for app downloads; empty means direct connection */
  downloadProxy: string;
  /** the beta switch; it only counts for an account on the signed list (src/beta.ts) */
  betaChannel?: boolean;
  /** remote notices put away (src/remote-config.ts) */
  seenNotices?: string[];
  /** which layout of the load order this install was moved to, once (src/slot-zones.ts) */
  slotZones?: number;
  /** the build of the game last seen on disk (src/patch-watch.ts gameStamp) */
  gameStamp?: string | null;
  /** the app's own paks the last start found missing and built again (src/game-repair.ts), for the support report */
  ownPaksMissing?: { at: string; names: string[] } | null;
  /** when Dota last ran a minute or more (src/crash-watch.ts) */
  lastGoodGameAt?: number | null;
  /** the hunt for a mod that closes Dota after Play, while one is in flight (src/bisect.ts) */
  bisect?: import('./bisect.ts').Bisect | null;
  /** start with Windows and hide in the tray on close (src/tray.ts) */
  runInBackground: boolean;
  /** the tray's one-time note that the app is still running has been shown */
  trayHintSeen?: boolean;
  /** the pumpkin in the title bar has come out (renderer/ui/pumpkin.ts) */
  pumpkin: boolean;
  /** the ninth theme is open (renderer/ui/pumpkin.ts) */
  secret: boolean;
  /** the pumpkin has been fed a spider and is lit, waiting for a key (renderer/ui/pumpkin.ts) */
  pumpkinLit: boolean;
  /** a key was spent: the bloody night is open, and the key that did it (src/pumpkin.ts) */
  blood?: boolean;
  bloodKey?: string | null;
  /** this install's name for the pumpkin's worker, random, made when first needed (src/pumpkin.ts) */
  pumpkinInstall?: string | null;
  /** the round of the night this install was last set back to the start of (src/pumpkin.ts NIGHT_ROUND) */
  nightRound?: number;
  /** the resourcecompiler.exe picked in Settings, over the game's own (src/resource-compiler.ts) */
  resourceCompilerPath?: string | null;
  /** when the window asking for support last came up and what the user answered (src/support-prompt.ts) */
  supportPrompt?: unknown;
}

const DEFAULTS: StoredSettings = {
  dotaGamePath: null,
  // folder mods are installed into: game/dota_<langSuffix>. Decided by Dota's own audio
  // language rather than by us, so Korean speech means dota_koreana and Chinese means
  // dota_schinese; English is the one that has no folder and borrows the Russian one
  // (see keepModFolder in src/game-upkeep.ts). The value stays a setting because everything downstream
  // reads it, and because an upgrade has to be able to see what the folder used to be.
  langSuffix: 'russian',
  // null: the mods follow the game, as above. A folder: they stay there, and a `-language` in
  // Steam's launch options no longer moves them (keepModFolder): somebody who sets English there
  // for the Workshop Tools and plays in Russian had every mod moved, renumbered, each time.
  langFolderLock: null,
  // app UI language: "en" | "ru". English is the default until the user picks otherwise.
  uiLang: 'en',
  // one-time language picker: false for fresh installs AND for users updating from a
  // version without this key, so everybody sees the picker once after this release.
  langPromptSeen: false,
  // zoom factor of the whole window (text and images alike), 0.7 - 1.6
  uiScale: 1,
  // which hero the window is coloured after: ursa | brew | fura | storm | invoker | meepo |
  // bh | axe. The catalog's own site has the same eight and switches them by clicking the
  // mascot beside its logo; h6rd let us bring both across (see renderer/styles/themes.css).
  theme: 'ursa',
  // the title bar's pumpkin, and the ninth theme it opens (renderer/ui/pumpkin.ts)
  pumpkin: false,
  secret: false,
  pumpkinLit: false,
  // catalog mods the user starred: "<categoryId>|<mod name>" keys
  favorites: [],
  // the user's own names for rows in My mods; the files keep theirs (renderer/library/labels.ts)
  modLabels: {},
  // sizes and folded state of the title bar, status bar and category rail
  panels: null,
  // Discord identity, when signed in: { id, username, avatar }. No token is ever kept —
  // it is used once to read the name and dropped (see src/discord-auth.ts).
  account: null,
  // show "Playing Dota 2 Mod Manager" in Discord while the app is open
  discordPresence: true,
  // start with Windows and hide in the tray, to be there when a Dota update lands (src/tray.ts)
  runInBackground: true,
  // tell the catalog's counter which catalog mod was installed: its name and nothing else
  countDownloads: true,
  // Item-schema support ("safe mode" off, in the status bar). The engine reads
  // scripts/items/items_game.txt through the MOD path only (game/dota), so mods that
  // change it - skinchanger-style sets with their own ambient effects, free cosmetics -
  // do nothing from a language folder. Turning this on registers game/dota_mods ahead of
  // the game's content, which means editing gameinfo_branchspecific.gi and re-signing it
  // in dota.signatures. Off (safe) until the user agrees to that once; originals are
  // backed up and the switch reverts them.
  schemaPatch: false,
  // deprecated: cosmetic picks used to live here as { slot: itemId }; migrated once into
  // library records (categoryId 'cosmetic') by schemaService.migrateCosmeticSettings so
  // they can be toggled/deleted/shared like any other mod. Kept only so an old settings
  // file has something to migrate from.
  cosmetics: {},
  // the item builder's saved looks: a hero's picks under a name, put back on in one click
  itemLooks: [], shuffle: {},
  // items_game.txt build the deployed schema was made from, to spot a game update
  schemaStamp: null,
  lastPreset: null,
  // tried on one hero first, so off until the user asks for it
  everyoneWearsMine: false,
  schemaPending: false,
  // One-time offer of the Source 2 toolchain, asked once on first run. False for fresh
  // installs and for anybody updating from before it was offered, so everyone gets the
  // question once; the Settings row is the way in afterwards either way.
  toolsPromptSeen: false,
  russianVoiceSeen: false,
  telemetryNoticeSeen: false,
  crashAutoSend: true,
  autoPack: true,
  modPreview3d: true,
  mapLineStyle: { opacity: 0.7, width: 1, colors: {} },
  profilePrivacy: null,
  profileLinks: [],
  profilePinned: [],
  winter: null,
  heroPortraitsStock: false,
  everyoneExcluded: [],
  everyoneLeftOut: [],
  stockLookLeftOut: [],
  stockLookOn: false,
  stockLookExcluded: [],
  stockWards: false,
  stockCouriers: false,
  wardRings: false,
  forceDotaPlus: false,
  allEmoticons: false,
  telemetry: true,
  matchMode: false,
  matchNoticeSeen: false,
  matchHero: null,
  matchPlanHeroes: [],
  matchPlanned: false,
  matchBuilding: false,
  matchPlanEnded: null,
  matchPlanStockOthers: false,
  matchNotify: false,
  matchModeToken: null,
  matchPort: null,
  heroPedestals: {},
  heroPedestalHeights: {},
  pedestalHideBase: false,
  // Mods the catalog tags adult (18+): true once the user said they are 18 and want them,
  // false once they said no, null until they answer the one-time question
  // (renderer/core/adult.ts). Hidden until then.
  showAdult: null,
  // last version whose release notes the user was shown. Null on a fresh install, which is
  // why nobody gets a "what's new" popup for a version they just installed by hand.
  lastSeenVersion: null,
  downloadProxy: '',
  // resourcecompiler.exe from the Workshop Tools, when the game's own is not the one to run: on
  // Linux there is none, and the one picked is a Windows copy's (src/resource-compiler.ts). Only
  // its own channel sets it, from a dialog in the main process; settings:set refuses the key
  resourceCompilerPath: null,
};

export class Settings {
  file: string;
  data: StoredSettings;

  constructor(userDataDir: string) {
    this.file = path.join(userDataDir, 'settings.json');
    this.data = { ...DEFAULTS };
    this.load();
  }

  load(): void {
    try {
      if (fs.existsSync(this.file)) {
        // A byte order mark in front is what Notepad and Windows PowerShell 5 write. JSON.parse
        // refuses it, and every setting fell back to its default: the game path included, so the
        // app went looking for Dota again and could settle on another install than the user's.
        const text = fs.readFileSync(this.file, 'utf-8').replace(/^﻿/, '');
        this.data = { ...DEFAULTS, ...JSON.parse(text) };
      }
    } catch {
      this.data = { ...DEFAULTS };
    }
  }

  save(): void {
    writeFileAtomic(this.file, JSON.stringify(this.data, null, 2));
  }

  get<K extends keyof StoredSettings>(key: K): StoredSettings[K] {
    return this.data[key];
  }

  set<K extends keyof StoredSettings>(key: K, value: StoredSettings[K]): void {
    this.data[key] = value;
    this.save();
  }

  all(): StoredSettings {
    return { ...this.data };
  }
}

