/* The app's own channels (crates/mm-core/src/owner/owner_app.rs, owner_settings.rs and their
 * neighbours): the window, settings, the zoom, the game's launch, the account and the beta channel,
 * Discord presence, small errands, the diagnostics report and updates. */
import type { Dialog, Reply } from './reply.ts';
import type { MinifyState } from '../core/minify-notice.ts';
import type { Panels } from '../core/constants.ts';
import type { ItemLook } from '../catalog/types.ts';
import type { LibRecord } from '../library/types.ts';

/** A report sent from this install, and what became of it (tools/ops/report-worker statuses). */
export interface SentReport {
  id: string;
  at: string;
  note: string;
  status: 'new' | 'seen' | 'fixed' | 'wontfix' | 'dup' | string;
  fixedIn: string | null;
}

/** Custom appearance for map ground lines (`mapLineStyle` in settings.json; crates/mm-core/src/looks/map_line_style.rs). */
export interface MapLineStyle {
  /** Uniform sRGB brightness factor (0.3..1.0, default 0.7). */
  opacity: number;
  /** Scale factor on every line's half-width (0.5..2.0, default 1.0). */
  width: number;
  /** Per-mark hex colours (`#rrggbb`) keyed by `terrain:*` map names. */
  colors: Record<string, string>;
}

/** What settings.json holds (crates/mm-core/src/app/settings.rs DEFAULTS, and the few keys main adds later). */
export interface StoredSettings {
  dotaGamePath: string | null;
  langSuffix: string;
  /** the mods folder kept whatever the game is set to, or null to follow the game (crates/mm-core/src/app/settings.rs) */
  langFolderLock?: string | null;
  uiLang: UiLang;
  /** the daily usage statistics (crates/mm-core/src/app/telemetry.rs); missing means on */
  telemetry?: boolean;
  /** the one-time word about them after the update was answered (renderer/ui/telemetry.ts) */
  telemetryNoticeSeen?: boolean;
  crashAutoSend?: boolean;
  langPromptSeen: boolean;
  /** the hint about Russian voices under English text was waved away */
  russianVoiceSeen?: boolean;
  uiScale: number;
  theme: string;
  /** starred catalog mods, as "<categoryId>|<name>" */
  favorites: string[];
  /** the user's own names for rows in My mods (library/labels.ts) */
  modLabels?: Record<string, string>;
  /** read through ui/chrome.ts readPanels, which fills in and clamps whatever is missing */
  panels: Partial<Panels> | null;
  /** who sees what of the profile (renderer/profile/privacy.ts), kept for the catalog's service */
  profilePrivacy?: import('../profile/privacy.ts').Privacy;
  /** links to the person elsewhere (renderer/profile/links.ts) */
  profileLinks?: import('../profile/links.ts').ProfileLink[];
  /** the works pinned to the top of the profile, by catalog key (renderer/profile/pins.ts) */
  profilePinned?: string[];
  account: {
    id: string; username: string; avatar?: string | null;
    /** signed in through the catalog's account service: its frame for the server role, and the role's name */
    cloud?: boolean; frame?: string | null; label?: string | null;
    /** the author names the person confirmed on the service, and their profile page's handle (null: none yet) */
    authors?: string[]; handle?: string | null;
  } | null;
  discordPresence: boolean;
  /** start with Windows and hide in the tray on close (crates/mm-core/src/app/tray.rs); on unless false */
  runInBackground?: boolean;
  /** installs of catalog mods are counted by the catalog's download counter (crates/mm-core/src/catalog/download_stats.rs) */
  countDownloads: boolean;
  /** fold mods into the shared pack when the pak slots run out; on unless turned off */
  autoPack?: boolean;
  /** a hero's mod in 3D in its window; off, the window shows the mod's picture as before 4.5 */
  modPreview3d?: boolean;
  /** everybody playing a hero the item builder dressed wears the same look (crates/mm-core/src/item_builder/item_builder_everyone.rs) */
  everyoneWearsMine: boolean;
  /** the hero pictures in the pick grid as Valve drew them, whatever arcana or persona is worn (crates/mm-core/src/schema/stock_portraits.rs) */
  heroPortraitsStock?: boolean;
  /** the heroes it leaves alone, by id: every other hero built is dressed, as the game's limit allows (crates/mm-core/src/item_builder/item_builder_everyone_budget.rs) */
  everyoneExcluded: string[];
  /** the heroes the last build left out to stay under that limit */
  everyoneLeftOut: string[];
  /** every hero wears the game's default items instead of paid cosmetics (crates/mm-core/src/item_builder/item_builder_everyone.rs) */
  stockLookOn: boolean;
  /** the heroes left with their paid cosmetics when stockLookOn is on */
  stockLookExcluded: string[];
  /** the heroes the last stock-look build left out to stay under the pak budget */
  stockLookLeftOut: string[];
  /** every paid ward looks and works like the game's Default Ward (crates/mm-core/src/item_builder/stock_props.rs) */
  stockWards: boolean;
  /** every paid courier looks like the game's Default Courier (crates/mm-core/src/item_builder/stock_props.rs) */
  stockCouriers: boolean;
  /** ground vision / true-sight rings around placed Observer and Sentry wards (crates/mm-core/src/looks/ward_rings.rs) */
  wardRings: boolean;
  /** custom colour, brightness and width scale for map ground marks (crates/mm-core/src/looks/map_line_style.rs) */
  mapLineStyle?: MapLineStyle;
  /** Dota Plus ConVars written into the game's gameinfo.gi at every start (crates/mm-core/src/game/gameinfo_convars.rs) */
  forceDotaPlus: boolean;
  /** dota_hud_chat_enable_all_emoticons written into gameinfo.gi the same way */
  allEmoticons: boolean;
  /** each hero's own pedestal on the loadout screen, hero id to model (crates/mm-core/src/item_builder/hero_pedestals.rs) */
  heroPedestals?: Record<string, string>;
  /** each hero's pedestal moved up or down from its feet, in the game's units (-64 to 64) */
  heroPedestalHeights?: Record<string, number>;
  /** without the item table: the game's pedestal hidden for every hero, so the chosen ones stand alone */
  pedestalHideBase?: boolean;
  schemaPatch: boolean;
  cosmetics: Record<string, unknown>;
  /** the item builder's saved looks (views/item-looks.ts) */
  itemLooks: ItemLook[];
  schemaStamp: string | null;
  toolsPromptSeen: boolean;
  /** null until the one question about adult mods is answered (core/adult.ts) */
  showAdult: boolean | null;
  lastSeenVersion: string | null;
  downloadProxy: string;
  betaChannel?: boolean;
  seenNotices?: string[];
  slotZones?: unknown;
  gameStamp?: unknown;
  /** the pumpkin in the title bar has come out (ui/pumpkin.ts) */
  pumpkin?: boolean;
  /** the ninth theme is open (ui/pumpkin.ts) */
  secret?: boolean;
  /** the pumpkin has been fed a spider and is lit, waiting for a key (ui/pumpkin.ts) */
  pumpkinLit?: boolean;
  /** a key was spent: the bloody night is open (crates/mm-core/src/looks/pumpkin.rs) */
  blood?: boolean;
  /** the winter event: how much snow falls (0-3) and the best score of each game (ui/winter.ts) */
  winter?: { snow?: number; bests?: Record<string, number> } | null;
}

/** What main reports while it works, for the bar over the status bar (shell/progress.ts): bytes
 *  of a download, a batch counted in items, a named step, and the end either way. */
type ProgressEvent =
  | { type: 'download'; label: string; loaded: number; total: number }
  | { type: 'count'; label: string; done: number; total: number; cancel?: 'schema' }
  | { type: 'stage'; label: string; stage: string }
  | { type: 'done'; label?: string }
  | { type: 'error'; label: string; message: string };

/** A new version of the app (crates/mm-core/src/app/updater.rs): found, to fetch beside a portable copy, or ready. */
type UpdateEvent = { type: 'available' | 'portable' | 'download' | 'downloaded'; version: string };

/** One reward of the event's manifest (crates/mm-core/src/catalog/event_rewards.rs): the window
 *  gets no file address and no hash, those stay in the core. `preview` is the CDN's own webp. */
/** one download on the event's road: who, which mod, its category, when (ms) */
export interface EventRoadDownload { who: string; title: string; cat: string; at: number }

/** the event's game from the Worker (d2pfx-event /api/event/state) */
export interface EventGameState {
  active: boolean;
  startsAt: string;
  endsAt: string;
  day: number;
  dayEndsAt: string;
  roundEndsAt: string;
  days: { keepers: number; pranksters: number };
  today: { keepers: number; pranksters: number };
  members: { keepers: number; pranksters: number };
  reinforce: 'keepers' | 'pranksters' | null;
  watchable: string[];
  stashes: { id: string; itemId?: string; from?: string; name: string; fromEquip: string; fromHero: string; found: string | null; toKey: string }[];
  feed: ({ id: number; kind: string; who: string; side: 'keepers' | 'pranksters' | null; at: number } & Record<string, unknown>)[];
  me: null | {
    side: 'keepers' | 'pranksters' | null;
    mine: number;
    todayGames: number;
    join: { ok: true } | { ok: false; why: 'chosen' | 'young'; days?: number };
    myVotes?: string[];
    candidates?: { itemId: string; name: string; fromEquip: string; votes: number; mine: boolean }[];
    myWatch?: string[];
    watch?: { equip: string; votes: number; mine: boolean }[];
    hints?: Record<string, string>;
  };
}

export interface EventRewardMod {
  id: string;
  name: { en: string; ru?: string };
  kind: string;
  hero?: string;
  /** which mark or prize this entry pays (event/rewards.ts); absent = not shown by the shelf */
  slot?: string;
  preview: string | null;
  size: number;
}

/** What the window calls settings: the stored values plus a few facts only main can answer (crates/mm-core/src/app/settings_view.rs). */
export interface AppSettings extends StoredSettings {
  dotaPathValid: boolean;
  /** the dota_<suffix> folders the mods may be kept in: Valve's three, then the user's own on disk */
  modFolders?: string[];
  /** the heroes the user built with the item builder, picked last first */
  everyoneBuilt: { id: string; name: string }[];
  /** every hero in the game's item table, for "default cosmetics on everyone" */
  stockLookHeroes: { id: string; name: string }[];
  minify: MinifyState | null;
  discordConfigured: boolean;
  gameLang: {
    /** the language folder the game mounts, when it could be read */
    mounted: string | null;
    /** from Steam's launch options: a -language, which overrules everything, and those Dota finds no match with */
    launchLang: string | null; noMatchmaking: string[];
    folder: string;
    /** our mods left in a folder the game does not mount */
    stranded: { suffix: string; modFiles: number }[];
    /** the text language in the game's own settings */
    uiLanguage: string | null;
    /** Valve's voice paks are downloaded into our folder */
    voice: boolean;
  };
  /** news, once: the mods moved to another language folder on this start */
  langMigration: { from?: string; to: string } | null;
  /** news, once: the load order was laid out in its two parts on this start */
  slotMigration: unknown;
}

/** The service off (`enabled` false) until the signed remote config names it. Likes are by the
 *  download counter's key (category/group/name), follows by the author's name. */
export interface SocialState {
  enabled: boolean;
  signedIn: boolean;
  likes: string[];
  follows: string[];
  counts: { likes: Record<string, number>; followers: Record<string, number> };
}

/** One mod as the profile counts it: by its catalog identity, so a reinstall keeps its numbers. */
export interface UsageMod {
  categoryId: string;
  name: string;
  installs: number;
  enables: number;
  /** times Dota was started from Play with it on */
  launches: number;
  firstAt: number;
  lastAt: number;
  score: number;
}

/** One submission to the catalog: a pull request in its data repository that credits the author. */
export interface Submission {
  number: number;
  name: string;
  kind: 'new' | 'update';
  state: 'accepted' | 'moderation' | 'rejected';
  role: string;
  createdAt: string | null;
  closedAt: string | null;
  category: string | null;
  /** the picture sent with it, only from the catalog's repository */
  preview: string | null;
  url: string;
}

/** What crates/mm-core/src/app/usage_stats.rs counted on this machine. */
export interface UsageStats {
  since: number | null;
  installs: number;
  launches: number;
  lastLaunchAt: number | null;
  presetsApplied: number;
  /** hours in Dota with mods on, measured by the game watch */
  playedHours: number;
  /** most used first */
  mods: UsageMod[];
}

/** An answer of the account service's channels: its own error code beside the words. */
export type AccountReply<T extends object = object> = Reply<T> & { code?: string | null };

export interface AuthorClaim { author: string; status: 'pending' | 'approved' | 'rejected'; reason: string | null; created: number; decided: number | null }
export interface PendingClaim extends AuthorClaim { discordId: string; discordName: string }

export type PeopleLinkType = 'github' | 'telegram' | 'steam' | 'discord' | 'youtube' | 'twitch' | 'vk' | 'site';
export type PeopleSection = 'works' | 'badges' | 'links' | 'presets' | 'likes' | 'follows' | 'stats';
/** What a person chose to show on their profile page; every part may be left out when saving. */
export interface PeopleChoice {
  visibility: 'public' | 'private';
  show: Record<PeopleSection, boolean>;
  links: { type: PeopleLinkType; url: string }[];
  pinned: { works: string[]; badges: string[] };
}
/** An event or an award; an award may have named levels (1 to 4), `tiers` is null for a single one. */
export interface BadgeEvent { id: string; kind: 'event' | 'award'; name: string; about: string; icon: string; created: number; holders: number; tiers: string[] | null }
/** A badge the service holds for a person; `tier` and `tierName` come with a multi-level award. */
export interface EventBadge { id: string; kind?: 'event' | 'award'; name: string; about: string; icon: string; at: number; tier?: number; tierName?: string | null }
/** The people a moderator names: Discord ids, author names, profile handles (fifty of each at most). */
export interface BadgeTargets { ids?: string[]; authors?: string[]; handles?: string[] }
/** One person, by exactly one of the three. */
export type BadgeTarget = { id: string } | { handle: string } | { author: string };
/** The badges the service works out, which a moderator may raise; `liked` is the likes badge. */
export type LevelBadge = 'tenure' | 'liked' | 'author' | 'reach' | 'presets' | 'collector' | 'hours';
/** The profile page's badges: tenure in days, published presets and their likes, event badges. */
export interface ProfileBadges { tenureDays: number; presets: number; presetLikes: number; events: EventBadge[] }
/** A profile as the service gives it; the parts a person hides are missing. `avatar` is a data URI, or null. */
export interface PersonProfile {
  handle: string; name: string; avatar: string | null; frame: string | null; label: string | null;
  authors: string[]; private: boolean; pinnedBadges: string[]; events: EventBadge[];
  /** the levels a moderator set on the computed badges, by the service's badge name */
  levels?: Record<string, number>;
  badges?: ProfileBadges; pinnedWorks?: string[]; links?: { type: PeopleLinkType; url: string }[]; statsId?: string | null;
  presets?: unknown; likes?: unknown; follows?: unknown;
}
export interface ProfileNumbers { hours: number; installed: number; at: number | null }

/** Which hero grids the app made: the kinds it can make, and what the account's file holds now. */
export type GridKind = 'winrate' | 'attribute' | 'popular';
/** `all`: the grids go into every account that has played Dota; `accounts`: how many there are. */
export interface GridState { account: boolean; kinds: GridKind[]; statsAt: number | null; all: boolean; accounts: number }

interface WinApi {
  minimize: () => Promise<void>;
  maximize: () => Promise<void>;
  close: () => Promise<void>;
  isMaximized: () => Promise<boolean>;
  onMaximized: (cb: (maximized: boolean) => void) => void;
  /** Files dragged onto the window from outside: their full paths, and where the cursor is in CSS
   *  pixels. The DOM hears no drop of these (src-tauri/src/page/bridge.js says why). */
  onFileDrag: (cb: (drag: FileDrag) => void) => void;
}

export interface FileDrag { type: 'enter' | 'leave' | 'drop'; paths: string[]; x: number; y: number }

interface SettingsApi {
  get: () => Promise<AppSettings>;
  set: <K extends keyof StoredSettings>(key: K, value: StoredSettings[K]) => Promise<AppSettings>;
  /** the folder found, or a falsy answer when there is none */
  detectDota: () => Promise<string | null | false>;
  browseDota: () => Promise<{ path?: string; error?: string; cancelled?: boolean } | null>;
  moveLangFiles: (fromSuffix: string | undefined) => Promise<Reply<{ moved: number; to: string }>>;
  testProxy: (proxy: string) => Promise<Reply>;
}

interface UiApi {
  setZoom: (factor: number) => Promise<Reply<{ uiScale: number }>>;
  onZoom: (cb: (factor: number) => void) => void;
}

interface MiscApi {
  openLangFolder: () => Promise<Reply>;
  openCacheFolder: () => Promise<Reply>;
  openToolsFolder: (sub?: string) => Promise<Reply>;
  openExternal: (url: string | undefined) => Promise<Reply>;
  cacheSize: () => Promise<number>;
  clearCache: () => Promise<Reply>;
  /** Every archive in the download cache, largest first (crates/mm-core/src/install/installer_downloads.rs listDownloadCache). */
  cacheList: () => Promise<Array<{ key: string; categoryId: string; name: string; bytes: number; at: number }>>;
  cacheRemove: (key: string) => Promise<{ ok: boolean }>;
  runTool: (dirName: string) => Promise<Reply>;
}

/** What spending a key came to (crates/mm-core/src/looks/pumpkin.rs). */
export type RedeemAnswer =
  | { ok: true }
  | { error: 'empty' | 'wrong' | 'used' | 'offline' | 'broken'; detail?: string };

interface PumpkinApi {
  redeem: (key: string) => Promise<RedeemAnswer>;
}

interface UpdateApi {
  install: () => Promise<void>;
  fetchPortable: () => Promise<Reply<{ name: string; path: string; already: boolean }>>;
  revealPortable: (p: string) => Promise<Reply>;
  version: () => Promise<string>;
  notes: (lang: string) => Promise<{ version: string; notes: string; unseen: boolean }>;
  notesSeen: () => Promise<Reply>;
  /** the project's GitHub stars, null when it could not be had (crates/mm-core/src/app/app_info.rs) */
  stars: () => Promise<number | null>;
  onUpdate: (cb: (evt: UpdateEvent) => void) => void;
}

/** Match mode (crates/mm-core/src/owner/owner_match.rs): the item builder's looks left out of the
 * game while it is on, so every other player keeps the cosmetics they chose; and what Dota reports of
 * the player's own match through Game State Integration (crates/mm-core/src/game/gsi.rs), as Dota
 * wrote it. */
export interface MatchState {
  on: boolean;
  /** Dota is running: the build waits for it to close */
  pending: boolean;
  /** the player has turned it on before: the dialog that explains it opens only until then */
  seen: boolean;
  /** the listener is open and the file for Dota is in place */
  listening: boolean;
  /** why detection is not set up: the ports are taken, no game folder, the file could not be written */
  error: string | null;
  /** Steam starts Dota with -gamestateintegration; null when Steam's settings could not be read */
  flag: boolean | null;
  /** the file went in while Dota was open: Dota reads it at its next start */
  restart: boolean;
  /** Dota has posted since it started */
  heard: boolean;
  /** `map.game_state`, DOTA_GAMERULES_STATE_HERO_SELECTION; null outside a match */
  phase: string | null;
  /** luna: what the builder's slots and the portraits go by; null before a pick */
  heroId: string | null;
  heroName: string | null;
  /** the first hero whose looks the game is built with; null: every hero's */
  applied: string | null;
  appliedName: string | null;
  /** every hero whose looks the game is built with (up to 5 for a plan, 1 for Restart & play) */
  appliedHeroes?: string[];
  appliedNames?: string[];
  /** whether the active narrowing came from "Plan to play as" rather than Restart & play */
  planned?: boolean;
  /** luna: the first hero whose looks came off when Dota closed, until the player chooses again or presses
   * Play (settings matchPlanEnded); null: nothing ended */
  planEnded: string | null;
  planEndedName: string | null;
  /** every hero of the plan that ended when Dota closed */
  planEndedHeroes?: string[];
  planEndedNames?: string[];
  /** while a plan is active, everyone else wears stock looks, including heroes the player dresses */
  planStockOthers?: boolean;
  /** whether the item table patch is enabled in Settings (needed for planStockOthers) */
  schemaPatch?: boolean;
  /** the reported hero's Hero builder picks that are on */
  looks: number;
  /** the picks of every other hero that are on: what a restart for the reported hero would pause */
  others: number;
  /** where Restart & play is; force: Dota did not close when asked; planning: a chosen hero is being
   * built, with Dota closed */
  step: 'closing' | 'force' | 'building' | 'starting' | 'planning' | null;
  /** Dota is running */
  dotaRunning: boolean;
  /** the heads-up notification is on: a system notification when Dota names the player's hero in the draft */
  notify: boolean;
  /** Dota has run three minutes without a report: the launch option is missing, or Dota was started
   * before the file was there */
  silent: boolean;
  /** the app's clock (ms since 1970) and the moments it is counting to, for the dialog's countdowns;
   * null when nothing is being waited for */
  now: number;
  /** Force close is offered at this moment, while Dota is asked to close */
  closeAt: number | null;
  /** the hero's looks are let go at this moment if Dota has not started */
  revertAt: number | null;
}

/** A Restart & play or plan build done: how long it took, and why it failed if it did. heroId is null
 * when no hero was narrowed: every hero's looks were restored. */
export interface MatchBuilt {
  heroId: string | null;
  heroName: string | null;
  heroIds?: string[];
  heroNames?: string[];
  ms: number;
  error: string | null;
}

export interface MatchApi {
  /** with `check`, Steam's launch options are read again */
  state: (check?: boolean) => Promise<MatchState>;
  /** on writes the file Dota reads at its start and opens the listener; off takes both away */
  setEnabled: (on: boolean) => Promise<Reply<Partial<MatchState>>>;
  /** the heads-up notification on or off; it only shows while match mode is on */
  setNotify: (on: boolean) => Promise<Reply<Partial<MatchState>>>;
  /** close Dota (end it with force), build the reported hero's looks, start Dota again */
  restart: (force?: boolean) => Promise<Reply<Partial<MatchState>>>;
  /** with Dota closed, build only these heroes' looks (up to 5, or one); with none or [], every hero's again */
  plan: (heroes?: string | string[] | null) => Promise<Reply<Partial<MatchState>>>;
  /** while a plan is active, everyone else wears stock looks, including heroes the player dresses */
  setPlanStock: (on: boolean) => Promise<Reply<Partial<MatchState>>>;
  onChanged: (cb: (s: MatchState) => void) => void;
  onBuilt: (cb: (b: MatchBuilt) => void) => void;
  /** match mode's notification was used: Restart & play takes the focus, and with `press` (its button,
   * not a click elsewhere on it) is pressed */
  onFocusRestart: (cb: (press: boolean) => void) => void;
}

/** One step of the hunt for the mod that closes Dota (crates/mm-core/src/game/game_watch.rs Bisect). */
export interface BisectState {
  step: number;
  /** mods left on for the run being tried */
  on: number;
  /** mods the culprit can still be */
  pool: number;
  /** mods that were on when the hunt started */
  total: number;
  /** the culprit, once a run left one mod: it is off and every other mod is back on */
  found: { id: string; name: string } | null;
}

export interface AppApi {
  win: WinApi;
  settings: SettingsApi;
  ui: UiApi;
  /** warning: Steam is still updating the game (crates/mm-core/src/game/steam_appstate.rs), said before it starts */
  game: {
    launch: () => Promise<Reply<{ warning?: string | null }>>; steamDownloads: () => Promise<Reply>; steamProperties: () => Promise<Reply>;
    /** start the hunt: half of the mods that are on go off (crates/mm-core/src/owner/owner_bisect.rs) */
    bisectStart: () => Promise<Reply<{ state: BisectState | null; errors?: string[] }>>;
    /** the hunt over: the mods it started with back on; a found culprit stays off */
    bisectRestore: () => Promise<Reply<{ state: BisectState | null; errors?: string[] }>>;
    /** the hunt in flight, for a window that loaded after it started */
    bisectState: () => Promise<Reply<{ state: BisectState | null }>>;
    /** Dota opened or closed; while it is open the channels that write the game answer with `gameOpen` */
    onRunning: (cb: (running: boolean) => void) => void;
    /** Dota closed seconds after Play, with the enabled mods installed since it last ran normally,
     * and the files other programs put into the mod folder (crates/mm-core/src/game/game_watch.rs) */
    onQuickExit: (cb: (exit: { seconds: number; suspects: { id: string; name: string }[]; foreignPaks?: string[] }) => void) => void;
    /** the hunt's step now; null once it is over (owner_bisect.rs) */
    onBisect: (cb: (state: BisectState | null) => void) => void;
  };
  match: MatchApi; shuffle: import('./shuffle.ts').ShuffleApi;
  account: { signIn: () => Promise<Reply<{ account: NonNullable<StoredSettings['account']> }>>; signOut: () => Promise<Reply> };
  /** likes on mods and follows of authors, kept by the catalog's account service (crates/mm-core/src/catalog/social.rs) */
  social: {
    state: () => Promise<SocialState>;
    mark: (kind: 'like' | 'follow', name: string, on: boolean) => Promise<Reply<{ on: boolean; count: number }>>;
  };
  /** the winter event's gift: a key won on the catalog site, spent on the account (crates/mm-core/src/catalog/event_gift.rs) */
  event: {
    giftRedeem: (key: string) => Promise<Reply<{ reward: 'gift' }>>;
    /** the road: everybody's downloads from the app while the event runs, and the last of them (crates/mm-core/src/catalog/event_road.rs) */
    road: () => Promise<Reply<{ downloads: number; feed: EventRoadDownload[]; startsAt: string | null; endsAt: string | null }>>;
    /** one catalog mod downloaded by the signed-in account; a mod counts once per account */
    download: (key: string) => Promise<Reply<{ counted: boolean; downloads: number | null }>>;
    /** the event's game as the Worker keeps it: sides, rounds, hidden items, the sides' feed; `me` with a session (crates/mm-core/src/catalog/event_game.rs) */
    state: () => Promise<Reply<EventGameState>>;
    /** one move of the game: side, vote, watch, seize, score; the Worker's answer, or its error code */
    act: (action: 'side' | 'vote' | 'watch' | 'seize' | 'score', body: Record<string, unknown>) => Promise<Reply<Record<string, unknown>>>;
    /** the rewards manifest from the project's CDN; offline with no cached copy it answers an error */
    rewardsManifest: () => Promise<Reply<{ mods: EventRewardMod[] }>>;
    /** one reward installed as a catalog mod, its record marked `event:<id>` for the shelf */
    rewardInstall: (id: string) => Promise<Reply<{ record: LibRecord; already?: boolean; replaced?: string[]; folded?: string[] }>>;
  };
  /** the profile page's numbers, counted on this machine only (crates/mm-core/src/app/usage_stats.rs) */
  profile: {
    stats: () => Promise<UsageStats>;
    /** the author's submissions to the catalog, from its data repository on GitHub (crates/mm-core/src/catalog/submissions.rs) */
    submissions: (author: string) => Promise<Reply<{ items: Submission[] }>>;
    /** push (or, when hidden, take down) the hours and installed count on the numbers store, at most every 30 minutes unless forced (crates/mm-core/src/owner/owner_account.rs) */
    syncStats: (force?: boolean) => Promise<AccountReply<{ status: 'pushed' | 'removed' | 'skipped'; pushed: boolean; removed: boolean; skipped: boolean; statsId: string | null }>>;
    /** somebody's numbers by their stats id, null when there are none */
    readStats: (statsId: string) => Promise<ProfileNumbers | null>;
  };
  /** the author names a person claims on the catalog's account service; a moderator decides (crates/mm-core/src/owner/owner_account.rs) */
  authors: {
    list: () => Promise<AccountReply<{ authors: string[] }>>;
    mine: () => Promise<AccountReply<{ claims: AuthorClaim[]; canClaim: boolean; moderator: boolean }>>;
    claim: (name: string) => Promise<AccountReply>;
    unclaim: (name: string) => Promise<AccountReply>;
    pending: () => Promise<AccountReply<{ claims: PendingClaim[] }>>;
    decide: (name: string, approve: boolean, reason?: string) => Promise<AccountReply>;
  };
  /** profile pages: your own choices, and anybody's public page by handle or author name */
  people: {
    mine: () => Promise<AccountReply<{ choice: PeopleChoice; profile: PersonProfile; statsKey: string | null; statsId: string | null }>>;
    save: (choice: Partial<PeopleChoice>) => Promise<AccountReply>;
    get: (who: string) => Promise<AccountReply<{ profile: PersonProfile }>>;
  };
  /** event badges; granting is for moderators */
  badges: {
    events: () => Promise<AccountReply<{ events: BadgeEvent[] }>>;
    saveEvent: (event: { id: string; kind: 'event' | 'award'; name: string; about?: string; icon?: string; roleId?: string; tiers?: string[] }) => Promise<AccountReply>;
    /** `tier` for an award with levels; giving again changes the level */
    grant: (event: string, targets: BadgeTargets, tier?: number) => Promise<AccountReply<{ granted: number; unknown: string[] }>>;
    revoke: (event: string, target: BadgeTarget) => Promise<AccountReply>;
    /** raises a computed badge to a level for these people; 0 takes the raise away */
    setLevel: (badge: LevelBadge, tier: number, targets: BadgeTargets) => Promise<AccountReply<{ changed: number; unknown: string[] }>>;
    /** the Halloween badge for the key this install spent; the core reads the proof itself, `skipped` when there is none */
    claimPumpkin: () => Promise<AccountReply<{ granted?: 0 | 1; skipped?: boolean }>>;
    /** a badge of the running event; the service asks the event Worker what this account earned, `tier` is the level held */
    claimEvent: (event: string) => Promise<AccountReply<{ granted?: 0 | 1; tier?: number | null }>>;
  };
  /** the beta channel: shown only to an account the signed list names (crates/mm-core/src/catalog/beta.rs) */
  beta: { state: () => Promise<{ eligible: boolean; on: boolean }>; set: (on: boolean) => Promise<{ eligible: boolean; on: boolean }> };
  presence: { view: (name: string) => Promise<void> };
  /** the window asking for support: whether it opens on its own, and the user's answer (crates/mm-core/src/app/support_prompt.rs) */
  support: { state: () => Promise<{ due: boolean }>; choose: (choice: 'later' | 'done') => Promise<Reply> };
  misc: MiscApi;
  /** the pumpkin's key: the bloody theme and the mod it opens (crates/mm-core/src/owner/owner_studios.rs) */
  pumpkin: PumpkinApi;
  /** hero grids for the pick screen, written into the Steam account's grid file (crates/mm-core/src/game/hero_grid.rs) */
  grids: {
    state: () => Promise<GridState>;
    apply: (kinds: GridKind[]) => Promise<Reply<{ kinds: GridKind[]; statsAt: number }>>;
    remove: () => Promise<Reply<{ kinds: GridKind[] }>>;
    setAll: (on: boolean) => Promise<Reply<{ all: boolean }>>;
  };
  diag: {
    export: () => Promise<Dialog<{ path: string }>>;
    reportError: (msg: string) => void;
    /** "Report a problem" (crates/mm-core/src/owner/owner_report.rs): the number the service gave it */
    send: (report: { note: string; shots: string[]; discord: boolean }) => Promise<Reply<{ id: string }>>;
    /** the reports sent from this install, newest first */
    sent: () => Promise<SentReport[]>;
    forget: (id: string) => Promise<Reply<object>>;
  };
  /** the usage statistics (crates/mm-core/src/owner/owner_telemetry.rs) */
  telemetry: {
    /** the ping as it would go now; `official`: this build sends at all; `on`: switched on and not off remotely */
    preview: () => Promise<{ ping: Record<string, unknown>; official: boolean; on: boolean; url: string }>;
    newId: () => Promise<Reply<{ id: string }>>;
  };
  /** the app's own crashes since the window last asked (crates/mm-core/src/app/crash_log.rs) */
  crash: {
    unseen: () => Promise<{ at: string; version: string; thread: string; text: string }[]>;
    seen: () => Promise<null>;
    /** the short crash report, sent on its own unless switched off */
    send: () => Promise<{ ok?: boolean; id?: string; error?: string }>;
  };
  onProgress: (cb: (evt: ProgressEvent) => void) => void;
  update: UpdateApi;
}
