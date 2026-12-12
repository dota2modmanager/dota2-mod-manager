/* The mods channels (crates/mm-core/src/owner/owner_mods.rs, ipc-library.ts, ipc-foreign.ts, ipc-packs.ts): what is
 * installed, putting mods in and out of the game, the load order, the files found in the mods
 * folder, and packs. */
import type { ExternalFile, LibRecord } from '../library/types.ts';
import type { Dialog, ImportReply, Reply } from './reply.ts';

interface InstallRequest {
  categoryId: string;
  name: string;
  styleLabel: string | null | undefined;
  fileRef: string | undefined;
  preview: string | undefined;
}

interface ModsList {
  installed: LibRecord[];
  external: ExternalFile[];
  /** paks taken, out of the ceiling the game loads */
  slots: number;
  slotCeil: number;
  /** fonts and cursors Steam put back, with no archive left to reinstall from */
  verifyStuck: { id: string; name: string }[];
}

/** A mod split by hero, a pack taken apart: what it became. */
type Parts = Reply<{ count: number; names: string[] }>;
type Adopted = Reply<{ name: string; matched?: boolean }>;

/** An item inside an installed pack (crates/mm-core/src/install/mod_parts.rs Part). */
export interface ModPart {
  /** `item:<id>`, `mat:<folder>` for a piece of the author's own, `empty:<slot>` for a slot only emptied */
  key: string;
  itemId: string | null;
  name: string;
  slot: string;
  slotLabel: string;
  image: string;
  hero: string;
  /** sewn into the hero's body */
  inBody: boolean;
  /** a model of its own: at its slot's path, its item's, or one the pack adds */
  inSlot: boolean;
  /** the game's ability effects and icons it puts its own in place of */
  fx: number;
  on: boolean;
}

export interface ModsApi {
  /** `folded`: the mods the shared pack took in to make room (crates/mm-core/src/owner/owner_packs.rs make_room) */
  install: (payload: InstallRequest) => Promise<Reply<{ record: LibRecord; replaced?: string[]; replacedBackgrounds?: string[]; already?: boolean; folded?: string[]; staleOff?: string[] }>>;
  list: () => Promise<ModsList>;
  switchOffStaleTerrains: () => Promise<Reply<{ names: string[] }>>;
  setEnabled: (id: string, enabled: boolean) => Promise<Reply<{ replaced?: string[]; replacedBackgrounds?: string[] }>>;
  remove: (id: string) => Promise<Reply>;
  /** a selection at once: one rebuild of the item schema for the batch, not one per mod */
  removeMany: (ids: string[]) => Promise<Reply<{ removed: number; errors: string[] }>>;
  /** Settings: every mod out of the game and the patch reverted; the app itself stays */
  removeEverything: () => Promise<Reply<{ removed: number; errors: string[] }>>;
  /** who owns the map archive a terrain is about to replace (maps/dota.vpk is one file) */
  mapsOwner: () => Promise<{ present: boolean; owner?: string; file?: string }>;
  setEnabledMany: (ids: string[], enabled: boolean) => Promise<Reply<{ changed: number; errors: string[] }>>;
  move: (id: string, dir: number) => Promise<Reply<{ moved: number; with?: string }>>;
  reorder: (id: string, toIndex: number) => Promise<Reply<{ moved: number }>>;
  externalSetEnabled: (fileName: string, enabled: boolean) => Promise<Reply>;
  externalRemove: (fileName: string) => Promise<Reply>;
  exportSingle: (id: string) => Promise<Dialog<{ path: string; size: number }>>;
  unpackToFolder: (id: string) => Promise<Dialog<{ path: string; files: number; bytes: number }>>;
  /** the pre-patch mark off one mod, once its owner checked it in the game */
  clearPrePatch: (id: string) => Promise<Reply>;
  /** a catalog mod brought to the catalog's current version, in its own slot; `staleOff` names
   * the whole-map terrains whose new file is still built for an older map (terrain_age.rs) */
  update: (id: string) => Promise<Reply<{ record: LibRecord; staleOff?: string[] }>>;
  importDialog: () => Promise<ImportReply>;
  importFolderDialog: () => Promise<ImportReply>;
  importPaths: (paths: string[]) => Promise<ImportReply>;
  importBuffers: (items: { name: string; data: ArrayBuffer | Uint8Array }[]) => Promise<ImportReply>;
  masterState: () => Promise<{ off: boolean }>;
  setMaster: (enabled: boolean) => Promise<Reply>;
  splitMod: (id: string) => Promise<Parts>;
  /** the mod's item pictures taken out of it, how many went */
  dropItemIcons: (id: string) => Promise<Reply<{ dropped: number }>>;
  /** the items inside the mod's pack and which are on */
  parts: (id: string) => Promise<Reply<{ parts: ModPart[] }>>;
  /** the pack written again without the parts in `off`; none puts it back as installed */
  setParts: (id: string, off: string[]) => Promise<Reply<{ parts: ModPart[] }>>;
  splitExternal: (fileName: string) => Promise<Parts>;
  adoptMod: (id: string, preview: string | null) => Promise<Adopted>;
  adoptExternal: (fileName: string, preview: string | null) => Promise<Adopted>;
  adoptCursor: (preview: string | null) => Promise<Adopted>;
  adoptFont: (name: string, preview: string | null) => Promise<Adopted>;
  pathForFile: (file: File) => string;
}

export interface PacksApi {
  combine: (name: string, modIds: string[]) => Promise<Reply<{ pack: LibRecord; conflicts?: unknown[] }>>;
  addMembers: (packId: string, modIds: string[]) => Promise<Reply<{ pack: LibRecord; added: number; conflicts?: unknown[] }>>;
  setMemberEnabled: (packId: string, memberId: string, enabled: boolean) => Promise<Reply<{ conflicts?: unknown[] }>>;
  removeMember: (packId: string, memberId: string) => Promise<Reply<{ removedPack?: boolean }>>;
  extractMembers: (packId: string, memberIds: string[]) => Promise<Reply<{ count: number; names: string[]; removedPack?: boolean }>>;
  disband: (packId: string) => Promise<Parts>;
}
