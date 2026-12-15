/* What My mods shows, worked out by views/library/ and drawn by the components beside this file. */
import type { BulkOffer } from './selection.ts';
import type { RepairState } from './types.ts';

/** A pill after a row's name: what the file was recognised as, that it needs the schema, that it is covered. */
export interface Tag {
  /** the lib-tag variant: match, schema, schema off, covered, stale, dup, or '' */
  cls: string;
  text: string;
  icon?: string;
  title?: string;
  /** the pill opens a window: 'covers' is the list of who covers the row (views/library/covers.ts),
   * 'prePatch' what a Dota update changed under the mod (views/library/pre-patch.ts),
   * 'staleMap' the fix for a terrain the game's new map left behind (views/library/stale-map.ts) */
  opens?: 'covers' | 'prePatch' | 'staleMap';
}

/** A row's picture: a preview, a picture fetched by name when it scrolls near, or only a glyph. */
export type Thumb =
  | { url: string; video: boolean }
  | { key: string; icon: string | null }
  /** the arcana the app built, its picture out of the game in the colour it was built in */
  | { arcana: [number, number, number]; set: string }
  | { icon: string | null };

export interface RowModel {
  kind: 'mod';
  id: string;
  name: string;
  styleLabel: string | null;
  enabled: boolean;
  selected: boolean;
  /** a font has no switch, and nothing to tick */
  selectable: boolean;
  /** its place in the load order; null for a mod with no pak (no grip) */
  order: number | null;
  /** the entrance's stagger */
  index: number;
  /** moved in the order from its menu just now: it travels over its neighbour (row-motion.ts) */
  lift: boolean;
  thumb: Thumb;
  /** a cosmetic pick's picture, by its name, with its slot's glyph until then */
  cosmetic: { name: string; icon: string } | null;
  tags: Tag[];
  meta: string;
  pakFile: string | null;
  /** null: a font, "always on" instead of a switch */
  toggle: { title: string | null } | null;
  adoptable: boolean;
}

export interface MemberModel {
  key: string;
  id: string;
  name: string;
  styleLabel: string | null;
  enabled: boolean;
  selected: boolean;
  meta: string;
  thumb: Thumb;
}

export interface PackRowModel {
  kind: 'pack';
  id: string;
  name: string;
  enabled: boolean;
  selected: boolean;
  open: boolean;
  order: number | null;
  index: number;
  lift: boolean;
  /** the first members' pictures in a 2x2 grid, or one stand-in when not one of them has a picture */
  cells: ({ url: string; video: boolean } | { icon: string } | null)[] | null;
  standIn: Thumb;
  onCount: number;
  pakFile: string | null;
  members: MemberModel[];
}

export interface ExternalRowModel {
  key: string;
  name: string;
  enabled: boolean;
  dup: boolean;
  thumb: Thumb;
  tags: Tag[];
  fileName: string | null;
  size: string | null;
  sub: string;
  /** a cursor or font set is adopted whole, never switched or deleted here */
  simple: boolean;
  adopt: { title: string } | null;
  /** the app's own file: no switch, no label, no delete, nothing to adopt */
  own: boolean;
  splittable: boolean;
  /** the user gave the file a name of their own (library/labels.ts) */
  labelled: boolean;
}

/** What the banners over the list say, as data; Banners.tsx words it. */
export interface BannersModel {
  masterOff: boolean;
  /** looks picked and mods whose effects live in the item table, while the game is not allowed to read it (ui/game-files.ts) */
  tableOff: number;
  /** installed and foreign files recognised as catalog mods, waiting to be linked */
  matched: number;
  nearLimit: { slots: number; ceil: number } | null;
  /** mods that change the same item in the schema */
  conflicts: { lists: string[][]; more: number } | null;
  /** another patcher's line in gameinfo */
  foreign: string | null;
  vanillaBad: boolean;
  /** the game mounts another language folder than ours */
  mounted: { mounted: string; folder: string } | null;
  /** mods left in a folder the game does not read */
  stranded: { suffix: string; modFiles: number }[];
  /** -language in Steam's launch options; followed when it names our folder */
  launchLang: { lang: string; followed: boolean } | null;
  /** launch options Dota will not search for a match with */
  noMatchmaking: string[];
  /** English text with the Russian voice downloaded: the voices are Russian too */
  russianVoice: boolean;
  /** Minify beside us (core/minify-notice.ts), with the folders it and we build into */
  minify: { case: string; kind: string; folder: string; mounted: string | null; ourFolder: string; reservedLabel: string | null; ourMods: number } | null;
  prelaunch: boolean;
  /** fonts and cursors Steam put back, with no archive left to reinstall from */
  stuck: string[];
  /** catalog mods whose author published a new version, by name (crates/mm-core/src/install/mod_update.rs) */
  updates: string[];
  /** catalog mods the catalog no longer lists, by name (catalog/mods.ts delistedFrom) */
  delisted: string[];
  /** installed mods the signed config revokes, with its words (crates/mm-core/src/catalog/remote_config.rs) */
  revoked: Array<{ id: string; name: string; text: string }>;
  repair: RepairState;
}

/** One card of the event rewards shelf over the list (views/library/rewards.ts, event/rewards.ts). */
export interface RewardCardModel {
  at: number;
  icon: string;
  label: string;
  /** the manifest's webp, shown instead of the icon when it loads; null while locked, so a
   *  reward not yet won never asks for its picture */
  preview: string | null;
  /** the archive's size in bytes, small print under the name */
  size: number | null;
  /** locked: the road has not reached the mark; soon: reached, its reward not picked yet or the
   *  manifest does not name it; ready: downloadable; installing: a download is in flight;
   *  installed: in the list below */
  state: 'locked' | 'soon' | 'ready' | 'installing' | 'installed';
  /** how much of the archive arrived, while installing; null once it is being put in */
  percent: number | null;
  /** the installed record's id, for the delete that leaves the card downloadable again */
  recordId: string | null;
  /** a prize whose origin the shelf does not tell (the site's gift, the login prize): locked it
   *  is only a question mark and "???", with no hint of how it is won */
  secret?: boolean;
}

/** The shelf over the list: its cards, and whether the manifest could not be read at all. */
export interface RewardsShelfModel {
  cards: RewardCardModel[];
  /** no network and no cached manifest: the rewards cannot be named or downloaded */
  offline: boolean;
  /** the gift code field: shown while the site's gift is still locked */
  showGiftCode: boolean;
}

export interface LibraryModel {
  /** a new key draws the screen fresh, the rows' entrance and all */
  key: number;
  /** a new number lets the rows move to where this draw puts them (row-motion.ts) */
  motion: number;
  noticeHtml: string;
  banners: BannersModel;
  /** the event's rewards over the list: null when the event is over and nothing was reached */
  rewards: RewardsShelfModel | null;
  search: string;
  stats: string;
  /** the "select all" line over the mods, when there are mods to select */
  listHead: boolean;
  masterOff: boolean;
  empty: string | null;
  rows: (RowModel | PackRowModel)[];
  cosmetics: { rows: RowModel[]; count: number; on: number } | null;
  selectAll: { checked: boolean; indeterminate: boolean };
  selectAllCosmetics: { checked: boolean; indeterminate: boolean };
  external: { rows: ExternalRowModel[]; dupes: number } | null;
  bulk: BulkOffer;
}

export interface LibraryActions {
  search: (q: string) => void;
  select: (key: string, on: boolean) => void;
  selectAll: (on: boolean) => void;
  selectAllCosmetics: (on: boolean) => void;
  clearSelection: () => void;
  expand: (packId: string) => void;
  toggle: (id: string) => void;
  toggleMember: (packId: string, memberId: string) => Promise<void>;
  removeMember: (packId: string, memberId: string) => void;
  remove: (id: string) => void;
  /** the rewards shelf: install the mark's reward from the event manifest (views/library/rewards.ts) */
  rewardInstall: (at: number) => void;
  /** the rewards shelf: spend a gift code typed in the field; answers whether it opened */
  giftRedeem: (code: string) => Promise<boolean>;
  adopt: (id: string) => Promise<void>;
  menu: (id: string) => { label?: string; icon?: string; separator?: boolean; disabled?: boolean; danger?: boolean; onPick?: () => void }[] | null;
  reorder: (id: string, to: number) => Promise<void>;
  /** the window that lists who covers a row, by record id or foreign-file key */
  covers: (key: string) => void;
  /** the window that lists what a Dota update changed under a mod, and what to do about it */
  prePatch: (id: string) => void;
  /** the window that fixes a terrain the game's new map left behind (views/library/stale-map.ts) */
  staleMap: (id: string) => void;
  banner: (id: string, data?: string) => Promise<void>;
  enableAll: (on: boolean) => void;
  disableCosmetics: () => void;
  importFiles: () => void;
  importFolder: () => void;
  /** the window that says what was checked and whether it is fine (views/library/check.ts) */
  check: () => void;
  bulk: (what: 'enable' | 'disable' | 'combine' | 'extract' | 'adopt' | 'remove') => void;
  external: (what: 'toggle' | 'adopt' | 'split' | 'remove' | 'label', key: string) => Promise<void>;
  noticeRead: () => void;
}
