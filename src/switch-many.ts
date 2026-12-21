/* A selection of mods switched on or off: one rebuild of the item table for the batch, not one per
 * mod. My mods' bulk switch (src/ipc-library.ts) and the hunt for a mod that closes Dota
 * (src/bisect-service.ts) both switch this way. A whole-map terrain older than the game's map does
 * not go back on (src/terrain-age.ts), and the ward rings' setting follows their record. */
import { errorText } from './error-text.ts';
import { FileTx } from './file-tx.ts';
import * as convars from './gameinfo-convars.ts';
import { t } from './i18n.ts';
import { touchesSchema } from './preset-install.ts';
import { terrainAgesFor } from './terrain-age.ts';
import { isWardRings } from './ward-rings-service.ts';
import type { AppContext } from './app-context.ts';
import type { LibRecord } from './types.ts';

/** Why a terrain built for an older map stays off. */
export const staleRefusal = () => t('Ландшафт собран под карту старше той, что сейчас в игре. С ним могут пропасть деревья, упасть FPS и заблокироваться поиск матча, пока автор его не обновит.');

/** The ward rings' record and their setting say the same: switched or removed, the setting follows. */
export function followWardRings(settings: Pick<AppContext['settings'], 'set'>, rec: LibRecord, on: boolean): void {
  if (isWardRings(rec)) settings.set('wardRings', on);
}

/** Dota Plus and the emoticons after the master switch: gameinfo.gi is one of the files Dota checks, so
 *  with the mods off it is Valve's own, and the settings' lines come back with the mods. */
export function followMaster(settings: Pick<AppContext['settings'], 'get'>, installer: Pick<AppContext['installer'], 'masterIsOff'>, log: (msg: string) => void): void {
  try { convars.reconcile(settings.get('dotaGamePath'), settings, log, () => installer.masterIsOff()); } catch (err) { log(`gameinfo convars: ${errorText(err)}`); }
}

/** The switch over these services. */
export function switchManyFor({ installer, library, settings, schemaService }: Pick<AppContext, 'installer' | 'library' | 'settings' | 'schemaService'>) {
  const terrainAges = terrainAgesFor(installer);
  /** Switch these mods; what is already so, a cheat on, or an id nobody has is skipped. */
  return async (ids: unknown, enabled: boolean): Promise<{ changed: number; errors: string[] }> => {
    const errors: string[] = [];
    let changed = 0;
    let schemaTouched = false;
    for (const id of Array.isArray(ids) ? ids : []) {
      const rec = library.find(id);
      if (!rec || rec.enabled === enabled || (enabled && rec.cheat)) continue;
      if (enabled && terrainAges.isStaleRecord(rec)) { errors.push(`${rec.name}: ${staleRefusal()}`); continue; }
      try {
        FileTx.run(() => {
          installer.setEnabled(rec.files, enabled, rec.id);
          library.setEnabled(rec.id, enabled);
        }, installer.log);
        followWardRings(settings, rec, enabled);
        if (touchesSchema(rec)) schemaTouched = true;
        changed++;
      } catch (err) {
        errors.push(`${rec.name}: ${errorText(err)}`);
      }
    }
    if (schemaTouched) await schemaService.refreshInBackground();
    return { changed, errors };
  };
}
