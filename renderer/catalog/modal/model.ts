/* What the mod window shows, worked out by views/catalog/mod-window.ts and drawn by ModModal.tsx. */
import type { Mod, ModStyle } from '../types.ts';
import type { ModState } from './status.ts';
import type { ModStage } from './stage.ts';

export interface PackMember {
  name: string;
  thumb: string | null;
  /** the member's category, or null when the catalog no longer has it */
  catName: string | null;
  installed: boolean;
  excluded: boolean;
}

export interface ModModalModel {
  categoryId: string;
  catName: string;
  mod: Mod;
  styles: ModStyle[] | null;
  styleIdx: number;
  /** each look's own picture for the look list, null where the look has none */
  styleThumbs: (string | null)[] | null;
  mediaUrl: string | null;
  fallbackIcon: string;
  /** a clip or sound the built-in player can show */
  playable: string | null;
  fav: boolean;
  date: string | null;
  /** everybody the catalog credits, as core/credits.ts draws them */
  creditsHtml: string;
  kind: 'tool' | 'pack' | 'mod';
  /** the archive an install downloads, or null for a link */
  target: string | null;
  /** the library record, when this look is installed */
  installedId: string | null;
  toolRelPath: string;
  busy: boolean;
  pack: { members: PackMember[]; activeCount: number; custom: boolean } | null;
  /** what the catalog wrote about the mod (ui/guide.ts) */
  guidesHtml: string;
  links: { index: number; label: string }[];
  note: string | null;
  /** what the signed config says is wrong with the mod */
  issue: string | null;
  /** what keeps an installed mod out of the game, or changes it there (status.ts) */
  states: ModState[];
  /** a Dota update that changed the interface files the mod replaces after its upload (catalog/patch-mark.ts) */
  patch: string | null;
  /** the hero in 3D beside the window, for a hero's or a hero item's mod (stage.ts) */
  stage: ModStage | null;
  /** the archive a sound mod's sounds are heard from before it goes in (sounds.ts) */
  sounds: { category: string; file: string } | null;
  /** who made it: the first author, with how many mods of theirs the catalog has, and in this category */
  creator: { name: string; mods: number; here: number } | null;
}

export interface ModModalActions {
  close: () => void;
  toggleFav: () => void;
  playPreview: () => void;
  pickStyle: (index: number) => void;
  togglePackMember: (name: string) => void;
  savePack: (name: string) => void;
  deletePack: () => void;
  install: () => void;
  uninstall: () => void;
  /** switch the installed mod on */
  enable: () => void;
  /** to My mods, where the load order is */
  showInLibrary: () => void;
  /** the patch note's text for the author on the clipboard, and the catalog's Discord open */
  reportPatch: () => void;
  runTool: () => void;
  openToolFolder: () => void;
  openLink: () => void;
  openExtraLink: (index: number) => void;
  bindCredits: (el: HTMLElement) => void;
  bindGuides: (el: HTMLElement) => void;
  /** this category narrowed to the author's mods */
  showAuthor: (name: string) => void;
  /** the author's page: their mods from every category */
  authorPage: (name: string) => void;
  /** the author's profile in the app: a window for anybody, the profile page for the signed-in author's own name */
  openPerson: (name: string, from: HTMLElement) => void;
}
