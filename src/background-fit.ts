/* A catalog menu background fitted to the game as it is now (#1046).
 *
 * Most of them are one shape: a movie, the last match's background showing it, and the menu told to
 * use that background. The telling is a line in the game's own layouts, which they ship as copies:
 * after a patch such a copy is of an older game (a crash risk), and a mod without dashboard.vxml is
 * covered by whatever the game's own now forces, the event's background. So a pak of the app's sits
 * above the mod with the game's current layouts and the mod's movie in them. The mod's own pak is
 * not touched, and after a patch this one is built again.
 *
 * A play page the mod ships is the old game's too and hides what a patch put on it, the event's
 * banner, so the game's current one goes over it as well.
 */
import path from 'node:path';
import { readKv3, type Kv3Node } from './kv3.ts';
import { resourceBlock } from './resource.ts';
import { MOVIE, backgroundLayouts, panels, rewrite, setAttribute } from './menu-background.ts';
import { swapPak, writePak, type PakInstaller } from './generated-pak.ts';
import { sharedVpkIndex } from './vpk-shared.ts';
import { buildVpk, entryAt, openVpkIndex, type VpkEntry } from './vpk.ts';
import { t } from './i18n.ts';
import type { Installer } from './installer.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

const HOME = 'panorama/layout/dashboard_page_home.vxml_c';
const MANAGER = 'panorama/layout/dashboard_background_manager.vxml_c';
const PLAY = 'panorama/layout/play.vxml_c';
/** The name the app's pak has in My mods. */
export const FIT_NAME = 'Фон меню под текущий патч';

type Read = (file: string) => Buffer | null;

/** A mod this can fit: its movie, whether it takes the right column off the home page, and
 *  whether it ships a play page of its own. */
export interface FitMod { movie: string; bareHome: boolean; oldPlay: boolean }

function holds(n: Kv3Node, what: string): boolean {
  if (n.kind === 'string') return n.value === what;
  if (n.kind === 'object') return [...n.members.values()].some((v) => holds(v, what));
  if (n.kind === 'array') return n.items.some((v) => holds(v, what));
  return false;
}

/** Whether a compiled layout's panel tree has this string anywhere in it. */
export function layoutHolds(file: Buffer, what: string): boolean {
  try { return holds(readKv3(resourceBlock(file, 'LaCo').data).root, what); } catch { return false; }
}

/** What a pak says of itself: a movie background that points the menu at the last match's, or null. */
export function lookAt(paths: string[], read: Read): FitMod | null {
  const manager = read(MANAGER);
  if (!manager || !layoutHolds(manager, 'DOTADashboardBackgroundLastMatch')) return null;
  const movies = paths.filter((p) => p.endsWith('.webm'));
  if (movies.length !== 1) return null;
  const home = read(HOME);
  return { movie: movies[0], bareHome: !!home && !layoutHolds(home, 'DOTAFrontpageContents'), oldPlay: !!read(PLAY) };
}

/** The pak's files: the game's layouts with the mod's movie, its home page without the right
 *  column when the mod has none, and the game's current play page over the mod's old one. */
export function fitEntries(game: Read, m: FitMod): VpkEntry[] {
  const out = backgroundLayouts(game, { dim: 0, blur: 0 }, m.movie).map((e) => entryAt(e.path, e.data));
  const home = m.bareHome ? game(HOME) : null;
  if (home) {
    out.push(entryAt(HOME, rewrite(home, (kv) => {
      const column = panels(kv.root, 'Panel').reverse().find((p) => holds(p, 'TodayPages') && !holds(p, 'StatLine'));
      if (column) setAttribute(column, 'style', 'visibility: collapse;');
    })));
  }
  const play = m.oldPlay ? game(PLAY) : null;
  if (play) out.push(entryAt(PLAY, play));
  return out;
}

const fitOf = (r: LibRecord) => (r.generated as { backgroundFit?: unknown } | undefined)?.backgroundFit;
/** The app's own paks over the menu, this one and the panels' (src/menu-panels-service.ts): both hold
 *  the background's layouts and sit above the mod, and neither is the background the player chose. */
const overMenu = (r: LibRecord) => fitOf(r) !== undefined || (r.generated as { menuPanels?: unknown } | undefined)?.menuPanels !== undefined;
const mine = (library: Pick<Library, 'list'>) => library.list().find((r) => fitOf(r) !== undefined) ?? null;

/** The background in force: the first switched-on pak of the load order with the menu's background
 *  layout, when it is a mod this fits. The player's own ends the search like any other shape. */
function inForce(installer: Pick<Installer, 'langFolder' | 'slotNumber'>, library: Pick<Library, 'list'>): { source: LibRecord; found: FitMod } | null {
  const paks = library.list()
    .filter((r) => r.enabled !== false && !overMenu(r))
    .map((r) => ({ r, slot: installer.slotNumber(r), rel: r.files.find((f) => f.root === 'lang' && /_dir\.vpk$/i.test(f.relPath))?.relPath }))
    .filter((p): p is { r: LibRecord; slot: number; rel: string } => p.slot !== null && !!p.rel)
    .sort((a, b) => a.slot - b.slot);
  for (const { r, rel } of paks) {
    let ix;
    // a mod's pak is small; the shared index is kept for pak01, which it holds one at a time
    try { ix = openVpkIndex(path.join(installer.langFolder(), rel)); } catch { continue; }
    if (!ix.has(MANAGER)) continue;
    // the first one with the file is the one the game loads
    if (r.generated) return null;
    const found = lookAt([...ix.paths()].map((p) => p.toLowerCase()), (p) => ix.read(p));
    return found ? { source: r, found } : null;
  }
  return null;
}

/** The movie behind the menu now: a catalog mod's of the shape fitted here, or the player's own
 *  background's (src/menu-background.ts). */
export function movieInForce(installer: Pick<Installer, 'langFolder' | 'slotNumber'>, library: Pick<Library, 'list'>): string | null {
  const own = library.list().some((r) => r.enabled !== false && !!(r.generated as { background?: unknown } | undefined)?.background);
  return inForce(installer, library)?.found.movie ?? (own ? MOVIE : null);
}

type FitInstaller = PakInstaller & Pick<Installer, 'slotNumber' | 'swapSlots' | 'langFileOnDisk'>;

/**
 * Bring the app's pak in step with the mods and the game: built over the background in force, taken
 * away when there is none to fit.
 * @returns whether something changed on disk
 */
export function syncBackgroundFit({ installer, library, game, readFile }: {
  installer: FitInstaller;
  library: Pick<Library, 'list' | 'add' | 'update' | 'removeRecord'>;
  game: string;
  readFile: (file: string) => Buffer;
}): boolean {
  const old = mine(library);
  // switched off by the player: left alone, off
  if (old && old.enabled === false) return false;
  const hit = inForce(installer, library);
  if (!hit) {
    if (!old) return false;
    installer.remove(old.files, { recId: old.id });
    library.removeRecord(old.id);
    return true;
  }
  const pak01 = sharedVpkIndex(path.join(game, 'dota', 'pak01_dir.vpk'));
  const vpk = buildVpk(fitEntries((p) => pak01.read(p), hit.found));
  const generated = { backgroundFit: hit.source.id };
  let same = false;
  try { same = !!old && readFile(installer.langFileOnDisk(old.files[0].relPath)).equals(vpk); } catch { /* rebuilt */ }
  let rec: LibRecord;
  if (old && same) rec = old;
  else if (old) rec = library.update(old.id, { files: swapPak(installer, old, vpk, false), generated }) as LibRecord;
  else {
    const made = library.add({ name: t(FIT_NAME), categoryId: 'backgrounds', styleLabel: null, fileRef: null, preview: null, files: writePak(installer, vpk) });
    rec = library.update(made.id, { generated }) as LibRecord;
  }
  // the first copy of a file wins: before the mod it was built over
  const ours = installer.slotNumber(rec);
  const theirs = installer.slotNumber(hit.source);
  if (ours !== null && theirs !== null && ours < theirs) return !same;
  for (const { id, files } of installer.swapSlots(rec, hit.source)) library.update(id, { files });
  return true;
}
