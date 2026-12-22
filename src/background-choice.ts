/* One menu background at a time (issue #1054).
 *
 * The game reads the first copy of the menu's background layouts in the load order, so only one
 * background can show. Installing a new one changed everything but the background: an older
 * catalog mod in an earlier slot, or the player's own background, kept covering it, even after
 * the old mod was deleted. Cursors already step aside for a new set (src/cursors.ts); a
 * background now does the same, when one is installed or switched on.
 *
 * A background is the player's own (src/menu-background-service.ts, generated.background), or a
 * catalog or imported mod whose pak carries the background manager's layout. Only those two
 * categories are opened: reading every mod's pak on each switch would cost more than it finds.
 */
import fs from 'node:fs';
import path from 'node:path';
import { openVpkIndex } from './vpk-read.ts';
import { LAYOUTS } from './menu-background.ts';
import type { LibFile, LibRecord } from './types.ts';

/** What of the installer this needs: where the paks are, and switching files. */
interface BackgroundInstaller {
  langFolder(): string;
  setEnabled(files: LibFile[], enabled: boolean, recId?: string | null): unknown;
}

/** What of the library this needs: the records, and switching one. */
interface BackgroundLibrary {
  list(): LibRecord[];
  setEnabled(id: string, enabled: boolean): unknown;
}

/** The pak a record's files are in, as it is on disk now: switched on or off. */
function pakOnDisk(lang: string, rel: string): string | null {
  for (const p of [rel, `${rel}.off`, `${rel}.moff`]) {
    if (fs.existsSync(path.join(lang, p))) return path.join(lang, p);
  }
  return null;
}

/** Whether the record puts a menu background in force. */
export function isMenuBackground(installer: Pick<BackgroundInstaller, 'langFolder'>, rec: Pick<LibRecord, 'categoryId' | 'files'> & { generated?: unknown }): boolean {
  if (rec.generated) return !!(rec.generated as { background?: unknown }).background;
  if (rec.categoryId !== 'backgrounds' && rec.categoryId !== 'imported') return false;
  const pak = (rec.files || []).find((f) => f.root === 'lang' && /_dir\.vpk$/i.test(f.relPath));
  if (!pak) return false;
  try {
    const file = pakOnDisk(installer.langFolder(), pak.relPath);
    return !!file && openVpkIndex(file).has(LAYOUTS.manager);
  } catch {
    return false; // a pak that will not open shows no background
  }
}

/** Switch off every menu background but one; the names of those that gave way. */
export function disableOtherBackgrounds({ installer, library }: { installer: BackgroundInstaller; library: BackgroundLibrary }, exceptId: string | null): string[] {
  const off: string[] = [];
  for (const rec of library.list()) {
    if (rec.id === exceptId || rec.enabled === false || !isMenuBackground(installer, rec)) continue;
    try {
      installer.setEnabled(rec.files, false, rec.id);
      library.setEnabled(rec.id, false);
      off.push(rec.name);
    } catch { /* left on: the toast names only what went */ }
  }
  return off;
}
