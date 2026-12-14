/* Putting the game back after something else changed it (src/game-upkeep.ts runs this at start
 * and hands it to the patch watcher). A Dota patch overwrites the patched gameinfo and moves the
 * item table; Steam's file check puts back files a font or cursor mod replaced. Repaired once at
 * start for a game that changed while the app was closed, and again the moment
 * src/patch-watch.ts sees a patch land. Never while Dota is running: it holds those files open,
 * so a write would half-succeed. The app says it is waiting and tries again after the game exits.
 */
import { gameStamp } from './patch-watch.ts';
import { errorText } from './error-text.ts';
import type { CarryOver } from './hud-repatch.ts';
import { FileTx } from './file-tx.ts';
import type { Settings } from './settings.ts';
import type { Installer } from './installer.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';
import type { createSchemaService } from './schema-service.ts';
import type { createUpdateImpact } from './update-impact.ts';

/** What the app did about the last Dota patch, shown as a banner in My mods. */
export type PatchRepair = {
  state: 'idle' | 'waiting' | 'done' | 'failed';
  healed?: string[];
  error?: string | null;
  reason?: unknown;
  at?: number;
  /** the mods whose files this patch changed (src/update-impact.ts), by name; `off`, those switched
   *  off because their old interface files would stop Dota from starting */
  touched?: { build: string | null; mods: string[]; off?: string[]; carried?: string[] };
  /** the patch landed while the app was closed and the app had to put the game back at start: a
   * launch from Steam in between ran on the old item table or a search path the patch undid */
  whileClosed?: true;
  /** waiting on Steam rather than on Dota: its file check or an update is writing the game's files */
  steam?: 'validating' | 'updating';
};

/** Whether the files a patch changed under a mod include the game's interface code: Panorama's
 *  layouts (.vxml_c) and scripts (.vjs_c), which the game will not start without in a shape it
 *  expects. Its styles and images are left: an old one looks wrong, it does not stop the game. */
export function breaksStart(changed: readonly string[]): boolean {
  return changed.some((p) => { const l = p.toLowerCase(); return l.startsWith('panorama/') && (l.endsWith('.vxml_c') || l.endsWith('.vjs_c')); });
}

/** The settings key that keeps what the last start found missing among the app's own paks
 *  (`{ at, names }`), for the support report. */
export const OWN_PAKS_MISSING = 'ownPaksMissing' as const;

/** A mod Steam's file check took away that the app could not put back from what it holds. */
export type Stuck = { id: string; name: string };

/** How long a repair waits for Dota to close before it looks again. */
export const REPAIR_RETRY_MS = 20000;

/** The repair, over the services src/game-upkeep.ts already holds. */
export function createGameRepair({ settings, installer, library, schemaService, updateImpact = null, rebuildGenerated, carryOver = () => false, diag, send, isRunning, steamBusy = () => null, retryMs = REPAIR_RETRY_MS, now = Date.now }: {
  settings: Pick<Settings, 'get' | 'set'>;
  installer: Pick<Installer, 'lostToVerify' | 'restoreDeployed'> & Partial<Pick<Installer, 'setEnabled' | 'log' | 'langPrimaryPresent'>>;
  library: Pick<Library, 'list'> & Partial<Pick<Library, 'setEnabled' | 'removeRecord'>>;
  schemaService: Pick<ReturnType<typeof createSchemaService>, 'heal'>;
  /** which mods the patch reached; left out, nobody is told */
  updateImpact?: Pick<ReturnType<typeof createUpdateImpact>, 'check' | 'clear'> & Partial<Pick<ReturnType<typeof createUpdateImpact>, 'marked' | 'mapMoved'>> | null;
  /** builds again the mods the app built out of the game's files; returns the ids it built */
  rebuildGenerated?: (ids: string[]) => string[];
  /** builds a HUD's pak again on the patched game (src/hud-repatch.ts); left out, it is switched off */
  carryOver?: CarryOver;
  diag: (msg: string) => void;
  /** tells the window what the repair did */
  send: (repair: PatchRepair) => void;
  isRunning: () => Promise<boolean>;
  /** what Steam is doing to the game's files (src/steam-appstate.ts steamWork); left out, nothing */
  steamBusy?: () => 'validating' | 'updating' | null;
  retryMs?: number;
  now?: () => number;
}) {
  let verifyStuck: Stuck[] = [];
  let patchRepair: PatchRepair = { state: 'idle' };
  let timer: ReturnType<typeof setTimeout> | null = null;

  /* Put back what Steam's file check took away.
   *
   * Only fonts and cursors can be taken: they overwrite files Valve ships. What can be restored
   * from what the app already holds is restored without a word: it is the state the user asked
   * for, and they did not ask Steam to undo it. What would need downloading is left alone and
   * reported instead. Starting a download at launch because a file changed is not something to do
   * behind somebody's back. */
  /** Restore what can be restored; answers how many mods came back. */
  function restoreAfterVerify(): number {
    const lost = installer.lostToVerify(library.list());
    if (!lost.length) return 0;
    const stuck: Stuck[] = [];
    let restored = 0;
    for (const rec of lost) {
      try {
        const from = installer.restoreDeployed(rec);
        if (from) { restored++; diag(`restored after verify: ${rec.name} (from ${from})`); }
        else stuck.push({ id: rec.id, name: rec.name });
      } catch (err) {
        diag(`restore failed for ${rec.name}: ${errorText(err)}`);
        stuck.push({ id: rec.id, name: rec.name });
      }
    }
    verifyStuck = stuck;
    return restored;
  }

  /** The item table and the search-path patch put back, and the files Steam took; what came of it. */
  function heal(): { healed: string[]; error: string | null } {
    const healed: string[] = [];
    let error: string | null = null;
    try {
      // in the background: this runs at start and when a patch lands, with the window up (issue #286)
      const res = schemaService.heal({ background: true });
      if (res.healed) healed.push(...res.healed);
      if (res.error) error = res.error;
    } catch (err) {
      error = errorText(err);
    }
    try {
      if (restoreAfterVerify()) healed.push('files');
    } catch (err) {
      diag(`restore after verify skipped: ${errorText(err)}`);
    }
    return { healed, error };
  }

  /** What the patch reached (src/update-impact.ts), with the own map's records when the game's map
   *  moved; null when it reached nothing. */
  function reachedByPatch(): { to: string | null; ids: string[] } | null {
    if (!updateImpact) return null;
    // the map is an archive of its own beside pak01, so a patch that moves it shows in no CRC
    // of the note: the towers and trees built from it stayed the map from before 7.42
    let mapOwners: string[] = [];
    try {
      if (updateImpact.mapMoved?.()) mapOwners = library.list().filter((r) => (r.generated as { map?: unknown } | undefined)?.map).map((r) => r.id);
    } catch (err) { diag(`update impact: map check skipped: ${errorText(err)}`); }
    const reached = updateImpact.check() ?? (mapOwners.length ? { from: null, to: null, ids: [] } : null);
    if (!reached) return null;
    for (const id of mapOwners) {
      if (reached.ids.includes(id)) continue;
      diag(`update impact: the game's map changed, ${id} is built again on it`);
      reached.ids.push(id);
    }
    return { to: reached.to, ids: reached.ids };
  }

  /** The app's own records whose pak is gone from the mods folder (deleted by hand, or by a cleanup
   *  that took it for an unknown file): built again from what the record says (main's #1069). */
  function missingGenerated(): LibRecord[] {
    if (!installer.langPrimaryPresent) return [];
    return library.list().filter((r) => r.generated && typeof r.generated === 'object' && r.kind !== 'pack' && !installer.langPrimaryPresent!(r));
  }

  /* Which of the installed mods the patch reached, by name, for the banner that reports the patch.
   * Read after the repair: it reads the game's new index, and nothing about it is worth failing the
   * repair over. The app's own paks found missing are built again on the same pass, and are not
   * the patch's. */
  function touched(): PatchRepair['touched'] | undefined {
    let reached: ReturnType<typeof reachedByPatch> = null;
    try { reached = reachedByPatch(); } catch (err) { diag(`update impact skipped: ${errorText(err)}`); }
    try {
      const patchIds = reached ? [...reached.ids] : [];
      const ids = [...patchIds];
      const missing = missingGenerated();
      if (missing.length) {
        const names = missing.map((r) => r.name);
        diag(`own pak missing from the mods folder: ${names.join(', ')}; built again`);
        try { settings.set(OWN_PAKS_MISSING, { at: new Date(now()).toISOString(), names }); } catch (err) { diag(`own pak note not saved: ${errorText(err)}`); }
        for (const r of missing) if (!ids.includes(r.id)) ids.push(r.id);
      }
      if (!reached && !ids.length) return undefined;
      // a mod the app built out of the game's files is built again out of the new ones: it is
      // not behind the patch any more, so it gets no mark and no line in the banner
      const rebuilt = new Set(rebuildGenerated ? rebuildGenerated(ids) : []);
      for (const id of rebuilt) if (patchIds.includes(id)) updateImpact?.clear(id);
      // what no generator builds again goes the way a mod deleted by hand always went
      for (const r of missing) {
        if (rebuilt.has(r.id) || !library.removeRecord) continue;
        const now = library.list().find((x) => x.id === r.id);
        if (now && !installer.langPrimaryPresent!(now)) {
          diag(`own pak ${r.name} could not be built again, its record is dropped`);
          library.removeRecord(r.id);
        }
      }
      const left = patchIds.filter((id) => !rebuilt.has(id));
      if (!reached || !left.length) return undefined;
      const names = new Map(library.list().map((r) => [r.id, r.name]));
      const nameOf = (id: string) => names.get(id) || id;
      const done = switchOffCrashing(left);
      const [off, carried] = [done.off.map(nameOf), done.carried.map(nameOf)];
      return { build: reached.to, mods: left.map(nameOf), ...(off.length ? { off } : {}), ...(carried.length ? { carried } : {}) };
    } catch (err) {
      diag(`update impact skipped: ${errorText(err)}`);
      return undefined;
    }
  }

  /**
   * Carry the mods whose old Panorama layouts or scripts would stop Dota at start (a HUD on 7.42:
   * "Unable to load layout file hud/hud_reborn.xml") over to the patched game (src/hud-repatch.ts,
   * #808), and switch off those with nothing left; say which went which way. Old pictures, sounds
   * and styles only look old: those mods stay on, marked.
   */
  function switchOffCrashing(ids: string[]): { off: string[]; carried: string[] } {
    const off: string[] = [];
    const carried: string[] = [];
    if (!updateImpact?.marked || !installer.setEnabled || !library.setEnabled) return { off, carried };
    const marks = updateImpact.marked();
    for (const id of ids) {
      const mark = marks.get(id);
      const rec = library.list().find((r) => r.id === id);
      if (!mark || !breaksStart(mark.changed) || !rec || rec.enabled === false) continue;
      try {
        if (carryOver(rec, mark.changed)) { carried.push(id); continue; }
      } catch (err) { diag(`update impact: could not carry ${id} over to the patched game: ${errorText(err)}`); }
      try {
        FileTx.run(() => { installer.setEnabled!(rec.files, false, rec.id); library.setEnabled!(rec.id, false); }, installer.log);
        off.push(id);
      } catch (err) { diag(`update impact: could not switch off ${id}: ${errorText(err)}`); }
    }
    if (carried.length) diag(`update impact: carried ${carried.length} mod(s) over to the patched game's interface`);
    if (off.length) diag(`update impact: switched off ${off.length} mod(s) with pre-patch interface files`);
    return { off, carried };
  }

  function setPatchRepair(next: PatchRepair): void {
    patchRepair = next;
    send(patchRepair);
  }

  /* Everything the app puts back after the game changed underneath it: the patch and the item
   * table (schemaService.heal), and fonts and cursors (restoreAfterVerify). The watcher calls this
   * when a patch lands, which is the moment that matters: Steam patches the game in the
   * background, and most people press Play in Steam rather than here. */
  /** Repair after a patch, or wait for Dota to close first. */
  async function repairAfterPatch(reason?: unknown): Promise<void> {
    const game = settings.get('dotaGamePath');
    if (!game) return;
    if (timer) clearTimeout(timer);
    timer = null;

    if (await isRunning()) {
      diag('Dota patched while the game is running - repair deferred');
      setPatchRepair({ state: 'waiting', reason, at: now() });
      timer = setTimeout(() => { void repairAfterPatch(reason); }, retryMs);
      return;
    }

    /* Steam's file check after a crash, or an update still landing: what it has not written yet
     * would land over the repair. Wait it out, then put the mods back. */
    const steam = steamBusy();
    if (steam) {
      diag(`Steam is ${steam} the game - repair deferred`);
      setPatchRepair({ state: 'waiting', reason, steam, at: now() });
      timer = setTimeout(() => { void repairAfterPatch(reason); }, retryMs);
      return;
    }

    const { healed, error } = heal();
    // remembered only now: a stamp stored before a failed repair would make the next start think
    // there is nothing to fix
    settings.set('gameStamp', gameStamp(game));
    diag(`repair after patch: ${healed.join(',') || 'nothing to do'}${error ? ` error=${error}` : ''}`);
    const hit = touched();
    setPatchRepair({ state: error ? 'failed' : 'done', healed, error, at: now(), ...(hit ? { touched: hit } : {}) });
  }

  /* The same repair at start, before the window exists, for a game patched while the app was
   * closed. It runs either way; the build stamp only decides whether the user is told about it,
   * and is handed to the watcher to compare against. */
  function repairAtStart(): void {
    const { healed, error } = heal();
    if (healed.some((h) => h !== 'files')) diag(`schema healed: ${healed.filter((h) => h !== 'files').join(',')}`);
    if (error) diag(`schema heal failed: ${error}`);
    const hit = touched();
    try {
      const stamp = gameStamp(settings.get('dotaGamePath'));
      const known = settings.get('gameStamp');
      // a patch that reached a mod is told about even when the build stamp missed it
      const changed = Boolean(stamp && known && stamp !== known);
      if (changed || hit) {
        if (changed) diag(`Dota changed while the app was closed: ${known} -> ${stamp}`);
        const mended = changed && healed.some((h) => h !== 'files');
        patchRepair = { state: error ? 'failed' : 'done', healed, error, at: now(), ...(hit ? { touched: hit } : {}), ...(mended ? { whileClosed: true as const } : {}) };
      }
      if (stamp) settings.set('gameStamp', stamp);
    } catch (e) {
      diag(`build check skipped: ${errorText(e)}`);
    }
  }

  return {
    restoreAfterVerify,
    repairAfterPatch,
    repairAtStart,
    setPatchRepair,
    /** stop waiting for Dota to close, when the app is quitting */
    stop: () => { if (timer) clearTimeout(timer); timer = null; },
    verifyStuck: () => verifyStuck,
    patchRepair: () => patchRepair,
  };
}
