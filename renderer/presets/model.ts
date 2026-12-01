/* What the Presets screen shows, worked out by views/presets.ts and drawn beside this file. */
import type { Thumb } from '../library/model.ts';
import type { ClarityView } from './clarity.ts';

/** A category of mods in a preset: its glyph, its name, how many. */
interface PresetCategory {
  id: string;
  icon: string;
  name: string;
  n: number;
}

/** One thing a preset holds, as "Что внутри" draws it: its picture, its name, where it goes. */
export interface InsideItem {
  name: string;
  thumb: Thumb;
  /** the slot it goes in, for a hero's item */
  hint?: string;
  /** named by the build, not installed right now */
  absent?: boolean;
}

/** "Что внутри": catalog mods and looks by category, a hero's items under that hero (presets/inside.ts). */
export interface InsideModel {
  groups: (PresetCategory & { items: InsideItem[] })[];
  /** hero by token; the window looks up the name and the portrait */
  heroes: { hero: string; items: InsideItem[] }[];
}

/**
 * A preset the user saved. It describes the build, not the part of it installed today: a member
 * that is not installed is still drawn, as what it is (absent), rather than dropped.
 */
export interface OwnPreset {
  kind: 'own';
  id: string;
  name: string;
  count: string;
  /** what is on is exactly this preset; or it was applied last and something changed since */
  on: 'active' | 'changed' | null;
  absent: { text: string; title: string } | null;
  /** what the share button says it can carry */
  linkTitle: string;
  /** null for an empty preset: "everything will be switched off" */
  body: {
    strip: ({ thumb: Thumb } | { icon: string; title: string })[];
    /** how many did not fit in the strip */
    rest: number;
    cats: PresetCategory[];
    inside: InsideModel;
  } | null;
}

/** A preset received from somebody else and not installed yet: a decision, "install" or "no thanks". */
export interface SharedPreset {
  kind: 'shared';
  id: string;
  name: string;
  tag: string;
  total: string;
  note: string | null;
  mods: string;
  warn: string | null;
}

/** A ready-made preset out of config/presets.json: a build to take in one press. */
export interface ReadyPreset {
  id: string;
  name: string;
  about: string;
  count: string;
  strip: Thumb[];
  rest: number;
  cats: PresetCategory[];
  /** the preset it became when taken, and whether that one is on right now */
  taken: { on: boolean } | null;
}

/** A preset somebody published: what it holds, who made it and what people thought of it. */
export interface CommunityPreset {
  id: string;
  name: string;
  about: string;
  author: string;
  /** when it was published, as the window's language writes a date */
  date: string;
  /** for the "newest" order: unix seconds as a sortable string */
  created: string;
  up: number;
  down: number;
  /** your vote: 1, -1, or 0 */
  vote: number;
  mine: boolean;
  count: string;
  strip: Thumb[];
  rest: number;
  cats: PresetCategory[];
  inside: InsideModel;
  /** taken already: installed and on, installed, or still waiting to be installed */
  taken: 'on' | 'own' | 'wanted' | null;
  /** what a search may match, folded (presets/community.ts) */
  haystack: string;
  /** needs the game's item table (items_game) for some of its looks */
  table: boolean;
}

export interface CommunityModel {
  /** signed in to the catalog's account service, and as whom */
  user: { name: string } | null;
  /** an account younger than two weeks may look but not vote or publish */
  canVote: boolean;
  /** may hide somebody else's preset */
  moderator: boolean;
  presets: CommunityPreset[];
  /** the list could not be refreshed, and this is the last one kept */
  error: string | null;
  /** the refresh is still on its way */
  loading: boolean;
}

export interface PresetsModel {
  key: number;
  presets: (OwnPreset | SharedPreset)[];
  ready: ReadyPreset[];
  /** the Clarity profile (presets/clarity.ts) with a ready preset's count and covers; null when the
   * core could not say where it stands */
  clarity: (ClarityView & { count: string; strip: Thumb[] }) | null;
  /** null while the catalog's account service is off */
  community: CommunityModel | null;
}

export interface PresetsActions {
  save: (name: string) => Promise<boolean>;
  importFile: () => void;
  apply: (id: string) => Promise<void>;
  share: (id: string) => void;
  resolve: (id: string) => Promise<void>;
  takeReady: (id: string) => Promise<void>;
  clarity: { apply: () => Promise<void>; revert: () => Promise<void> };
  remove: (id: string) => void;
  community: {
    signIn: () => Promise<void>;
    vote: (id: string, pressed: 1 | -1) => void;
    take: (id: string) => Promise<void>;
    unpublish: (id: string) => void;
    refresh: () => void;
  };
  menu: (id: string) => { label?: string; icon?: string; separator?: boolean; danger?: boolean; onPick?: () => void }[] | null;
}
