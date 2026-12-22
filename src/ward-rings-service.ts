/* The wardRings setting as a record in My mods: a pak of its own in the language folder
 * (src/ward-rings.ts makes what is in it), written when the setting goes on and taken away when it
 * goes off. Switching the record on or off, or removing it, in My mods turns the setting with it
 * (src/ipc-library.ts). A Dota update builds it again from the new particles.
 *
 * The Tauri build's sync, reconcile and rebuild in crates/mm-core/src/looks/ward_rings.rs, ported.
 */
import path from 'node:path';
import { swapPak, writePak, type PakInstaller } from './generated-pak.ts';
import { buildWardRingsVpk } from './ward-rings.ts';
import { sharedVpkIndex } from './vpk.ts';
import { t } from './i18n.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

/** Whether a record is the ward rings' pak. */
export const isWardRings = (rec: LibRecord | null | undefined): boolean => (rec?.generated as { wardRings?: unknown } | undefined)?.wardRings === true;

/** The ward rings kept in My mods as the setting says. */
export function createWardRings({ gamePath, installer, library, log = () => {} }: {
  gamePath: () => string | null | undefined;
  installer: PakInstaller;
  library: Pick<Library, 'list' | 'add' | 'update' | 'removeRecord'>;
  log?: (msg: string) => void;
}) {
  const mine = (): LibRecord | null => library.list().find(isWardRings) ?? null;

  function put(game: string, keepOff: boolean): LibRecord {
    const pak01 = sharedVpkIndex(path.join(game, 'dota', 'pak01_dir.vpk'));
    const vpk = buildWardRingsVpk((p) => pak01.read(p) ?? null);
    const name = t('Кольца обзора у вардов');
    const old = mine();
    if (old) {
      const off = keepOff && old.enabled === false;
      const files = swapPak(installer, old, vpk, off);
      return library.update(old.id, { name, files, generated: { wardRings: true }, enabled: !off, updatedAt: Date.now() }) as LibRecord;
    }
    const rec = library.add({ name, categoryId: 'imported', styleLabel: null, fileRef: null, preview: null, files: writePak(installer, vpk) });
    return library.update(rec.id, { generated: { wardRings: true } }) as LibRecord;
  }

  function clear(): void {
    const rec = mine();
    if (!rec) return;
    installer.remove(rec.files, { recId: rec.id });
    library.removeRecord(rec.id);
  }

  /** The pak written and on when `on`, gone when not. */
  function sync(on: boolean): void {
    if (!on) { clear(); log('ward rings: off'); return; }
    const game = gamePath();
    if (!game) throw new Error(t('Не указана папка игры'));
    put(game, false);
    log('ward rings: on');
  }

  return {
    sync,

    /** A change made while Dota ran, or before the game folder was set, applied now. A record
     *  switched off in My mods stays when the setting is off. */
    reconcile(on: boolean): void {
      const rec = mine();
      const active = !!rec && rec.enabled !== false;
      if (on && !active && gamePath()) sync(true);
      else if (!on && active) sync(false);
    },

    /** After a Dota update: the record among `ids` built again from the new particles. */
    rebuild(ids: string[]): string[] {
      const rec = mine(), game = gamePath();
      if (!rec || !ids.includes(rec.id) || !game) return [];
      try {
        put(game, true);
        log('ward rings: rebuilt from game files');
        return [rec.id];
      } catch (err) {
        log(`ward rings: could not rebuild: ${(err as Error).message}`);
        return [];
      }
    },
  };
}
