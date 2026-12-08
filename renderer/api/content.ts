/* The content channels (crates/mm-core/src/owner/owner_game.rs, ipc-presets.ts, ipc-settings.ts): the catalog, the item
 * schema and the free cosmetics it enables, the pictures, the Source 2 toolchain, what the network
 * told the app, and presets. */
import type { CatalogData } from '../catalog/data.ts';
import type { CosmeticSet, CosmeticSlot, HeroAttribute, LookPick } from '../catalog/types.ts';
import type { HudPart } from '../catalog/hud/parts.ts';
import type { LibRecord, RepairState } from '../library/types.ts';
import type { Dialog, Reply } from './reply.ts';

/** One mod of a preset as sharing it would carry it (crates/mm-core/src/presets/presets_service.rs). */
/** A pedestal the hero builder offers: its model and the item that brings it (none: a plain one). */
export interface PedestalOption { model: string; itemId: string | null; name: string; image: string | null }

export interface ShareEntry {
  key: string;
  /** 'catalog' travels as a name, 'embedded' as its bytes, 'missing' cannot travel */
  kind: 'catalog' | 'embedded' | 'missing' | 'cosmetic' | 'pack' | string;
  name: string;
  size: number;
  info: string;
  reason: string;
  slot?: string;
  members?: ShareEntry[];
}

/** A Dota build that reached a catalog mod after its upload (crates/mm-core/src/catalog/patch_impact.rs). */
export interface PatchMark {
  /** what kind of the mod's files it changed, worst first: Panorama layouts or scripts, models, anything else */
  level: 'layout' | 'models' | 'minor';
  /** the worst such build (the newest of equals), and when GameTracking saw it, in ms */
  build: number;
  date: number;
  /** when the catalog got the mod's file, in ms */
  uploaded: number;
  /** of the files the mod replaces, how many that build changed and removed (the most of any look) */
  changed: number;
  removed: number;
  /** of the changed, how many were layouts or scripts, and how many models */
  layout: number;
  models: number;
  /** the looks it reached, when the mod has several */
  looks: string[];
  /** how many builds since the upload reached it */
  builds: number;
}

export interface CatalogApi {
  load: (force?: boolean) => Promise<CatalogData & { stale?: boolean; fetchedAt?: number }>;
  /** whether GitHub's catalog moved on since the cache was fetched, by a conditional request; `error` when it could not be asked */
  changed: () => Promise<{ changed?: boolean; error?: string }>;
  /** which whole-map terrains were built for an older map than the game's */
  terrainAges: () => Promise<{ mapAt: number | null; ages: Record<string, number>; stale: Record<string, boolean>; error?: string }>;
  /** catalog mods a Dota update reached after their upload, by keyOf(category, name); {} offline with nothing kept */
  patchImpact: () => Promise<{ marks: Record<string, PatchMark>; last?: number | null; error?: string | null }>;
  /** downloads per catalog mod, keyed "category/group/mod" or "category/group/mod/look"; {} when the counter cannot be reached */
  downloadCounts: () => Promise<Record<string, number>>;
  /** the sounds inside a sound mod, its archive downloaded the first time: those it brings, or else
   * the game's its events name (`game`), up to 400 (crates/mm-core/src/catalog/mod_sounds.rs) */
  modSounds: (category: string, file: string) => Promise<{ sounds: ModSoundListed[] } | { error: string }>;
  /** a menu background's movie out of its archive; no `bytes` when it has none */
  modMovie: (file: string) => Promise<{ bytes?: Uint8Array; error?: string }>;
  /** one of those sounds as the page plays it (formats/vsnd.rs); `{error: 'ADPCM'}` for a format no webview plays */
  modSound: (category: string, file: string, path: string) => Promise<
    | { mime: string; seconds: number; silent: boolean; bytes: Uint8Array }
    | { error: string }
  >;
  /** a d2mm://mod/ link clicked outside the app: the mod it names, or null when it names none */
  onModLink: (cb: (link: ModLink | null) => void) => void;
}

/** One sound of a sound mod's list: its compiled path, and whether it is read out of the game's pak01. */
export interface ModSoundListed {
  path: string;
  game: boolean;
}

/** What a d2mm://mod/ link names (crates/mm-core/src/catalog/deep_links.rs parses it). */
export interface ModLink {
  cat: string;
  name: string;
  /** the look's label, when the link picks one */
  style: string | null;
}

/** The schema patch's state: whether our line is in gameinfo, and what else is (crates/mm-core/src/schema/schema_service.rs). */
export interface PatchState {
  conflicts?: { mods: string[] }[];
  foreign?: string | null;
  vanillaOk?: boolean;
  [key: string]: unknown;
}

/** One line of Settings' "Repair the app" (crates/mm-core/src/owner/owner_game.rs). */
export interface RepairStep { id: 'game' | 'files' | 'caches'; ok: boolean; text: string; mods?: string[] }

export interface PatchApi {
  state: () => Promise<PatchState>;
  setEnabled: (on: boolean) => Promise<Reply>;
  refreshSchema: () => Promise<Reply>;
  /** Stop the item table's build and put back the change that started it (issue #425). */
  cancelBuild: () => Promise<{ ok: true; undone: number; left: string[] } | { ok: false; reason: 'nothing' | 'unknown' }>;
  /** what was done about the last Dota patch, and the two things the banner can ask for */
  repairState: () => Promise<RepairState>;
  repairNow: () => Promise<RepairState>;
  repairSeen: () => Promise<RepairState>;
  /** the patch, the mod files and the pictures, one line each */
  repairApp: () => Promise<RepairStep[]>;
  onRepair: (cb: (st: RepairState) => void) => void;
}

/** A tool as crates/mm-core/src/tools/toolchain.rs state() describes it; `available` is false where this machine has no build of it. */
interface ToolState { name: string; ready: boolean; available: boolean; installedBytes: number; downloadBytes: number; [key: string]: unknown }

export interface ToolsApi {
  state: () => Promise<{ tools: ToolState[]; iconCacheBytes: number }>;
  install: (name: string) => Promise<Reply<{ tools: ToolState[] }>>;
  remove: (name: string) => Promise<Reply<{ tools: ToolState[] }>>;
}

/** resourcecompiler.exe as crates/mm-core/src/tools/resource_compiler.rs state() describes it. */
export interface CompilerState {
  exe: string | null; chosen: boolean; needsWine: boolean; wine: string | null; prefixReady: boolean; ready: boolean;
  /** the last check of this compiler: an empty model compiled, and how long it took */
  check: { ok: boolean; message?: string; seconds: number; at: number } | null;
  /** which compiler runs: picked in Settings, the game's own, or the copy the app kept */
  source: 'chosen' | 'game' | 'kept' | null;
  /** on Linux, the copy of the Workshop Tools the app keeps for when Steam takes the game's away */
  kept: { from: string; bytes: number; at: number } | null;
  /** whether the game has tools the copy is not of */
  keepable: boolean;
  /** whether a copy is here that is not run, made before it took Dota's own Windows files */
  keptOutdated: boolean;
}

export interface CompilerApi {
  state: () => Promise<CompilerState>;
  /** null when the dialog was closed */
  browse: () => Promise<Reply<{ state: CompilerState }> | null>;
  forget: () => Promise<Reply<{ state: CompilerState }>>;
  /** the state comes back with an error too: what is missing is what Settings shows */
  prepare: () => Promise<Reply<{ state: CompilerState }>>;
  /** compile an empty model; the bar at the bottom counts its steps */
  check: () => Promise<Reply<{ state: CompilerState }>>;
  /** copy the game's Workshop Tools into the app's folder; the bar at the bottom counts the files */
  keep: () => Promise<Reply<{ state: CompilerState }>>;
  removeKept: () => Promise<Reply<{ state: CompilerState }>>;
}

export interface Notice { id: string; date?: string; level?: string; text: string; url?: string }

/** A catalog mod the signed config marks as misbehaving, by category and catalog name. */
export interface ModIssue {
  cat: string; mod: string; text: string;
  /** the mod does harm: My mods offers to remove the installed copy */
  revoked?: boolean;
}

export interface ConfigApi {
  state: () => Promise<{ features: Record<string, unknown>; notices: Notice[]; issues?: ModIssue[]; seen: string[] }>;
  noticeSeen: (id: string) => Promise<string[]>;
}

export interface CosmeticsApi {
  slots: () => Promise<{ slots: CosmeticSlot[]; sets: CosmeticSet[]; heroAttrs?: Record<string, HeroAttribute>; names?: Record<string, string> } & Record<string, unknown>>;
  /** every pedestal of the game, for a hero's own (crates/mm-core/src/item_builder/hero_pedestals.rs) */
  pedestals: () => Promise<{ options: PedestalOption[] } | { error: string }>;
  /** the effects each of these slots offers, by slot: `slots` leaves them out (views/catalog/lists.ts loadSlotEffects) */
  effects: (slots: string[]) => Promise<Record<string, { id: string; name: string }[]>>;
  /** pictures by name; the clips among them come back to be decoded here (ui/cosmetic-icons.ts).
   * quick: names only the wiki's network can answer come back in `later`, to be asked again */
  icons: (names: string[], quick?: boolean) => Promise<{ pictures: Record<string, string | null>; decode: string[]; later?: string[] }>;
  heroPortraits: (ids: string[], tall?: boolean) => Promise<Record<string, string>>;
  heroPortraitsByName: (names: string[]) => Promise<Record<string, string>>;
  pick: (slot: string, itemId: string, itemName: string, effectId: string, targetItemId?: string) => Promise<Reply<{ record: LibRecord }>>;
  /** style: the look each piece that has it goes on in, 0 for the first */
  pickSet: (setId: string, style?: number) => Promise<Reply<{ applied: number; pieces: number }>>;
  wearLook: (hero: string, picks: LookPick[]) => Promise<Reply<{ applied: number; picks: number }>>;
  /** every hero in their best look: the most prized set, its arcana and immortals over it; keepWorn (the default) leaves a hero already wearing a pick as it is */
  dressAll: (keepWorn?: boolean) => Promise<Reply<{ heroes: number; kept: number; arcanas: number; immortals: number }>>;
  /** what dressAll put on and the player has not changed since, taken off again */
  undressAll: () => Promise<Reply<{ heroes: number }>>;
}

/** The whole arcana, or only its colour over one the player has (crates/mm-core/src/arcana/arcana_service.rs). */
export type ArcanaMode = 'mod' | 'recolor';

/** One arcana the window builds: whether the game has its files, its picture, the one built before. */
export interface ArcanaWindow {
  set: string;
  name: string;
  available: boolean;
  picture: string | null;
  installed: { id: string; color: [number, number, number]; mode: ArcanaMode; enabled: boolean } | null;
  /** only the colour is built, for an item the hero wears (an immortal with no gem of its own) */
  colorOnly: boolean;
  preview: { own: string[]; shared: string[]; materials: string[]; bake: boolean };
}

export interface GemArt { image: string; mask: string | null }
export interface GemColor { key: string; name: string; rgb: [number, number, number]; picture?: string }

/** The arcanas built out of the game's own files, in a colour of the user's (crates/mm-core/src/arcana/arcana_service.rs). */
export interface ArcanaApi {
  /** every arcana the window builds, and the game's prismatic gems to offer as colours */
  state: () => Promise<Reply<{ arcanas: ArcanaWindow[]; gems: GemColor[]; gemArt: GemArt | null }>>;
  /** build one and put it in My mods, in place of the one built before */
  install: (set: string, color: [number, number, number], mode: ArcanaMode) => Promise<Reply<{ record: LibRecord }>>;
}

/** A look a side of the map can take: a tower item or a tree set (crates/mm-core/src/looks/map_looks_service.rs). */
/** One look a side can take, and the model it puts on each side, which the window draws where the game has no picture of it. */
/** `swaps` (tree sets): per side, which default model of the side becomes which of the set's (from, to) */
export interface MapOption { id: string; name: string; sides: ('radiant' | 'dire')[]; models: Partial<Record<'radiant' | 'dire', string>>; swaps?: Partial<Record<'radiant' | 'dire', [string, string][]>> }

/** Towers or trees. */
export type MapKind = 'towers' | 'trees';

/** Towers and trees from the game's own looks, per side (crates/mm-core/src/looks/map_looks_service.rs). */
export interface MapLooksApi {
  /** the looks of each kind, and the record built before for each */
  state: () => Promise<Reply<{
    towers: MapOption[];
    trees: MapOption[];
    installed: Record<MapKind, { id: string; radiant: string | null; dire: string | null; enabled: boolean } | null>;
    /** the model each side stands in as the game ships, for the picture of "As in the game" */
    own: Record<MapKind, Record<'radiant' | 'dire', string>>;
  }>>;
  /** build a kind with a look per side (null: as in the game) and put it in My mods */
  install: (kind: MapKind, radiant: string | null, dire: string | null) => Promise<Reply<{ record: LibRecord }>>;
}

/** The in-game HUD laid out by hand (crates/mm-core/src/looks/hud_scale_service.rs). */
export interface HudApi {
  /** the layout on now, and the HUD mod it would go on (null: the game's own) */
  state: () => Promise<Reply<{ installed: { id: string; parts: HudPart[]; base: string; enabled: boolean } | null; hudMod: string | null }>>;
  /** the HUD with this layout, put in My mods */
  install: (parts: HudPart[]) => Promise<Reply<{ record: LibRecord }>>;
}

/** A rank medal: tier 0 (not calibrated) to 8 (Immortal), stars 1 to 5, an Immortal's leaderboard place. */
export interface RankMedal { tier: number; stars: number; top: 0 | 5000 | 100 | 10 }
/** The medal (null: the player's own), a level per hero, and one for every hero not named. */
export interface RankLook { medal: RankMedal | null; levels: Record<string, number>; every: number | null }

/** The Optimization window: its own file, renderer/api/decor.ts. */
export type { DecorApi, DecorGroup, DecorSample, GroundLayer } from './decor.ts';

/** The rank medal and hero levels of the player's own screen (crates/mm-core/src/arcana/rank_look_service.rs). */
export interface RankApi {
  /** the look on now, the heroes of this patch, and whether ValveResourceFormat is downloaded */
  state: () => Promise<Reply<{ installed: { id: string; look: RankLook; enabled: boolean } | null; heroes: { id: string; name: string }[]; vrf: boolean }>>;
  /** the medals by picture name (rank0..rank8, rank8a..c) and the six badge tiers, as data URIs */
  pictures: () => Promise<Reply<{ medals: Record<string, string>; badges: string[] }>>;
  /** the look built and put in My mods */
  install: (look: RankLook) => Promise<Reply<{ record: LibRecord }>>;
}

/** The main menu's background of the user's own (crates/mm-core/src/looks/menu_background_service.rs). */
export interface BackgroundApi {
  /** the background on now, if any */
  state: () => Promise<Reply<{ installed: { id: string; source: string; dim: number; blur: number; enabled: boolean } | null }>>;
  /** a WebM behind the menu (null: the one on now, with a new dimming and blur), put in My mods */
  install: (webm: Uint8Array | null, source: string | null, dim: number, blur: number) => Promise<Reply<{ record: LibRecord }>>;
}

/** One thing of the main menu that can be hidden: the event's art, its block of buttons, or a tile
 * of the right column. The game's layout names them all; `title` is already in the app's language. */
export interface MenuPanelItem { key: string; kind: 'art' | 'block' | 'tile'; title: string; shown: boolean }

/** The main menu's event panels over a background (crates/mm-core/src/looks/menu_panels.rs). */
export interface MenuPanelsApi {
  /** what the game's menu has, each thing shown or hidden; the list is the game's, never a fixed one */
  state: () => Promise<Reply<{ installed: boolean; items: MenuPanelItem[] }>>;
  /** the menu with these keys hidden, put in My mods; the record goes when nothing is hidden */
  apply: (hidden: string[]) => Promise<Reply<{ record: LibRecord | null }>>;
}

/** A hero recoloured part by part: its own file, renderer/api/paint.ts. */
export type { PaintApi, PaintLayer, PaintPart, PaintPartPicture } from './paint.ts';

/** How a sound of the user's goes on an event: instead of Valve's, or with it. */
export type SoundMode = 'replace' | 'layer';
/** A sound of the user's on one event, as the hero's record keeps it. */
export interface SoundEdit { event: string; mode: SoundMode; volume: number; sound: string; name: string }
/** An event of a hero's that plays a sound. */
export interface HeroEvent { name: string; type: string; files: number; /** other events that play one of its files */ shares?: number }

export interface SoundsApi {
  /** every hero with an events file: the file's name, the hero's own id (for his portrait) and his name */
  heroes: () => Promise<Reply<{ heroes: { id: string; hero: string; name: string; game?: boolean }[] }>>;
  /** a hero's events, and the sounds of the user's on them */
  hero: (hero: string) => Promise<Reply<{ hero: string; events: HeroEvent[]; edits: SoundEdit[]; recId: string | null }>>;
  /** a 16-bit PCM WAV on an event, the hero compiled again and put in My mods */
  add: (hero: string, event: string, mode: SoundMode, volume: number, wav: Uint8Array, label: string) => Promise<Reply<{ record: LibRecord | null }>>;
  /** the sound of the user's off an event; the last one off removes the record */
  remove: (hero: string, event: string) => Promise<Reply<{ record: LibRecord | null }>>;
}

/** A mod's own video, and the still the window decodes out of it. */
export interface PreviewApi {
  video: (key: string) => Promise<Uint8Array | null>;
  /** the frame kept as the mod's picture, as a data URI, or null when it was not worth showing */
  frame: (key: string, png: Uint8Array) => Promise<string | null>;
}

/** A preset as presets:list gives it: the build, with what is and is not installed worked out. */
export interface PresetRecord {
  id: string;
  name: string;
  modIds: string[];
  /** which one you are in: what is on is exactly this one, or it was applied last and changed since */
  on?: 'active' | 'changed' | null;
  /** members the build names that are not installed now */
  absent?: { name: string; categoryId?: string }[];
  /** what a link could carry of it */
  link?: { count: number; skipped: unknown[] };
  /** the looks it puts on, slot by slot (crates/mm-core/src/install/library.rs picksOn) */
  picks?: { slot: string; itemId: string; name: string; effectId: string }[];
  /** a received preset, waiting to be installed */
  wanted?: unknown;
  /** published: its id among the community presets; community: the community preset it was taken from */
  source?: { author?: string; note?: string; published?: string; community?: string };
  status?: { installed: number; download: number; embedded: number; free?: number; unavailable: string[] };
}

/** A ready-made preset as crates/mm-core/src/owner/owner_presets.rs answers it. */
export interface ReadyPresetRecord {
  id: string;
  name: string;
  about: string;
  mods: { categoryId: string; name: string; styleLabel: string | null }[];
  taken: string | null;
}

export interface PresetsApi {
  list: () => Promise<PresetRecord[]>;
  /** the stored presets, as saved (their members by identity, not yet resolved) */
  save: (name: string) => Promise<unknown[]>;
  update: (id: string) => Promise<Reply<{ count: number }>>;
  rename: (id: string, name: string) => Promise<Reply<{ name: string }>>;
  delete: (id: string) => Promise<unknown[]>;
  apply: (id: string) => Promise<Reply<{ installed: number; missing: string[]; errors: string[] }>>;
  exportPlan: (id: string) => Promise<Reply<{ name: string; entries: ShareEntry[] }>>;
  exportFile: (id: string, opts: { skip: string[]; author: string; note: string }) => Promise<Dialog<{ path: string; size: number }>>;
  shareLink: (id: string) => Promise<Reply<{ web?: string; count: number; skipped: unknown[] }>>;
  importDialog: () => Promise<Dialog<{ preset: { name: string } }>>;
  importFile: (filePath: string) => Promise<Reply<{ preset: { name: string } }>>;
  resolve: (id: string) => Promise<Reply<{ installed: number; errors: string[] }>>;
  /** the ready-made presets (config/presets.json), in the window's language; taken: the preset it became */
  ready: () => Promise<ReadyPresetRecord[]>;
  /** a ready preset added, installed and applied */
  takeReady: (id: string) => Promise<Reply<{ installed: number; errors: string[] }>>;
  onLink: (cb: (res: unknown) => void) => void;
}

/** One mod of a community preset, as its code carries it: a catalog mod, or a look from the game. */
export type CommunityMod =
  | { kind?: 'catalog'; categoryId: string; name: string; styleLabel: string | null }
  | { kind: 'cosmetic'; slot: string; itemId: string; name: string; effectId?: string };

/** A preset somebody published, as crates/mm-core/src/owner/owner_community.rs answers it. */
export interface CommunityPresetRecord {
  id: string;
  name: string;
  about: string;
  /** the Discord display name it was published under */
  author: string;
  /** unix seconds */
  created: number;
  updated: number;
  likes: number;
  dislikes: number;
  mods: CommunityMod[];
  /** published by the account signed in */
  mine: boolean;
  /** your vote: 1, -1, or 0 for none */
  vote: number;
  /** the preset of yours it became when you took it; wanted while it is not installed yet */
  taken: { id: string; wanted: boolean } | null;
}

export interface CommunityList {
  /** false until the signed config names the catalog's account service */
  enabled: boolean;
  signedIn: boolean;
  /** an account younger than two weeks may look but not publish or vote */
  canPublish?: boolean;
  moderator?: boolean;
  presets: CommunityPresetRecord[];
  /** the refresh failed and this is the last list kept */
  error?: string | null;
}

export interface CommunityApi {
  /** the published presets; refresh asks the service for the list and your part of it first */
  list: (refresh?: boolean) => Promise<CommunityList>;
  /** publish one of your presets; about: a few words for the people who will find it */
  publish: (presetId: string, about?: string) => Promise<Reply<{ id: string; count: number; skipped: unknown[] }>>;
  /** take your own preset down, or, as a moderator, hide somebody else's */
  unpublish: (id: string) => Promise<Reply<object>>;
  /** 1 like, -1 dislike, 0 take the vote back; answers the counts after it */
  vote: (id: string, value: number) => Promise<Reply<{ vote: number; likes: number; dislikes: number }>>;
  /** take a published preset in, install what is missing and put it on */
  take: (id: string) => Promise<Reply<{ installed: number; errors: string[] }>>;
}
