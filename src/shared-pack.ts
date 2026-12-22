/* The shared pack (main's #755): when the pak slots run out, mods already in the game are folded
 * into one pack instead of the install failing. Dota reads pak01-pak99 and nothing past them, so
 * room ran out at about the sixtieth mod, and every install past it failed with "no free pakNN
 * slots"; five people asked about it on Discord in one week.
 *
 * Before an install that would leave fewer than two free slots, mods are folded into one pack,
 * "Shared pack", until ten are free. Mods that are off go first (the game does not see them), then
 * the newest. Mods in priority slots, the app's own generated paks, mods a saved preset names, and
 * anything that is not a plain pak stay as they are. Every member still switches on and off by
 * itself in My mods. The Settings switch `autoPack` (on by default) turns it off.
 */
import crypto from 'node:crypto';
import fs from 'node:fs';

import { t } from './i18n.ts';
import { NORMAL_FIRST, freeSlots } from './slot-zones.ts';
import type { Installer } from './installer.ts';
import type { Library } from './library.ts';
import type { Settings } from './settings.ts';
import type { LibRecord } from './types.ts';

/** Fewer free slots than this after an install, and mods are folded first. */
export const ROOM_LOW = 2;
/** How many slots a fold leaves free. */
export const ROOM_AFTER = 10;

/** Whether the shared pack is allowed: the setting, on unless switched off. */
export function autoPackOn(settings: Pick<Settings, 'get'>): boolean {
  return settings.get('autoPack') !== false;
}

/** Whether a record is the shared pack the app made. */
const isAutoPack = (r: LibRecord) => r.kind === 'pack' && r.auto === true;

/**
 * The pack holding a catalog mod, when it was folded into one: it counts as installed.
 * @param library the library
 * @param categoryId the mod's category
 * @param name the mod's name
 * @param style its style label, if any
 */
export function packed(library: Pick<Library, 'list'>, categoryId: string, name: string, style?: string | null): LibRecord | null {
  const want = style || null;
  return library.list().find((p) => p.kind === 'pack' && (p.members || []).some((m) => m.categoryId === categoryId && m.name === name && (m.styleLabel || null) === want)) ?? null;
}

const PAK = /^pak\d+_(dir|\d{3})\.vpk$/i;

/** What a pack can hold, as packs:combine has it (src/presets-service.ts packableRecord; that module needs Electron). */
const packable = (r: LibRecord) => r.kind !== 'pack' && r.categoryId !== 'fonts' && r.categoryId !== 'cursors'
  && (r.files || []).some((f) => f.root === 'lang' && /_dir\.vpk$/i.test(f.relPath));

/** Whether a record may be folded: a plain pak of the player's in a normal slot that no preset names. */
function foldable(installer: Pick<Installer, 'slotNumber'>, kept: Set<string>, r: LibRecord): boolean {
  const files = r.files || [];
  const n = installer.slotNumber(r);
  return packable(r) && !r.generated && !kept.has(r.id) && files.length > 0
    && files.every((f) => f.root === 'lang' && PAK.test(f.relPath))
    && typeof n === 'number' && n >= NORMAL_FIRST;
}

/** The services a fold works over. */
export type RoomDeps = {
  installer: Pick<Installer, 'usedPakNames' | 'slotNumber' | 'packFolder' | 'addPackMemberFromRecord' | 'remove' | 'langFolder'>;
  library: Pick<Library, 'list' | 'listPresets' | 'presetModIds' | 'add' | 'update' | 'removeRecord'>;
  /** builds the pack's archive and puts it in a slot (src/services.ts) */
  deployAndApply: (pack: LibRecord) => unknown;
};

/**
 * Fold mods into the shared pack when an install of `need` paks would leave fewer than ROOM_LOW
 * slots free. The names of the mods folded in; none when there is room, the switch is off, or
 * there is nothing that may be folded.
 * @param deps the installer, the library and the pack's deploy
 * @param on the autoPack setting
 * @param priority whether the install may take a priority slot too
 * @param need how many paks the install takes
 */
export function makeRoom({ installer, library, deployAndApply }: RoomDeps, on: boolean, priority: boolean, need: number): string[] {
  if (!on || !fs.existsSync(installer.langFolder())) return [];
  const used = installer.usedPakNames();
  const free = freeSlots('normal', used) + (priority ? freeSlots('priority', used) : 0);
  if (free >= need + ROOM_LOW - 1) return [];
  const kept = new Set(library.listPresets().flatMap((p) => library.presetModIds(p)));
  const off = (r: LibRecord) => (r.enabled === false ? 1 : 0);
  const pick = library.list().filter((r) => foldable(installer, kept, r))
    .sort((a, b) => off(b) - off(a) || (Number(b.installedAt) || 0) - (Number(a.installedAt) || 0));
  const existing = library.list().find(isAutoPack) ?? null;
  // a new pack takes a slot of its own, so it has to fold one more than it frees
  const want = Math.max(ROOM_AFTER, need + ROOM_LOW) - free + (existing ? 0 : 1);
  const chosen = pick.slice(0, Math.max(0, want));
  if (!chosen.length || (!existing && chosen.length < 2)) return [];
  let pack = existing;
  if (!pack) {
    const made = library.add({ name: t('Общий пак'), categoryId: 'combined', styleLabel: null, fileRef: null, preview: null, files: [], kind: 'pack', members: [] });
    pack = library.update(made.id, { auto: true }) ?? made;
  }
  fs.mkdirSync(installer.packFolder(pack.id), { recursive: true });
  pack.members ??= [];
  const names: string[] = [];
  for (const r of chosen) {
    pack.members.push(installer.addPackMemberFromRecord(pack.id, r, crypto.randomUUID()));
    try { installer.remove(r.files); } catch { /* the pack holds it now; a leftover is swept like any foreign file */ }
    library.removeRecord(r.id);
    names.push(r.name);
  }
  deployAndApply(pack);
  return names;
}
