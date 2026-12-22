// Orchestration around the item schema: what goes into it, when it is rebuilt, how a game update
// is repaired. Kept out of src/main.ts so the whole flow can be exercised without Electron.
//
// The rules it enforces:
//   - the schema is ALWAYS rebuilt from the installed game's own items_game.txt, so it can
//     never be the stale copy a mod happened to ship;
//   - a mod's changes live in the library record (record.schema), never in its VPK;
//   - nothing is written to the game unless the user turned the patch on.
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import * as patcher from './patcher.ts';
import * as schema from './schema.ts';
import { createHarvest, type SchemaInstaller } from './schema-harvest.ts';
import { createCosmetics } from './schema-cosmetics.ts';
import { heroesOfTable, pedestalsInTable, portraitsAsAsked, safeModePedestals, safeModeStock, tableExtras } from './schema-extras.ts';
import { createBackgroundBuilds, createTableBuild, isItemPick, type BuildStep, type BuildYield, type Refreshed } from './schema-build.ts';
import { createItemFilesPak } from './item-files-service.ts';
import type { PakInstaller } from './generated-pak.ts';
import { drain } from './steps.ts';
import { chooseBases } from './arcana-bases.ts';
import type { BaseStore } from './arcana-base-store.ts';
import { entryPath, sharedVpkIndex } from './vpk.ts';
import type { Settings } from './settings.ts';
import type { Library } from './library.ts';
import { buildingView } from './match-hold.ts';

export type { SchemaInstaller } from './schema-harvest.ts';
export type { CosmeticSlot } from './schema-cosmetics.ts';
export { buildBar, type BuildStep, type Refreshed } from './schema-build.ts';

let builderCode: string | null | undefined;
/**
 * The app's own code, as a fingerprint of src/: a build the item builder made is only as right as the
 * code that made it. A fix to how a pick is built never reached the picks already built, which kept
 * the old files until each was taken off and picked again. Read once per run (~150 small files,
 * inside app.asar when packaged); null where it cannot be read, which rebuilds nothing.
 */
export function builderStamp(dir = import.meta.dirname): string | null {
  if (builderCode !== undefined && dir === import.meta.dirname) return builderCode;
  let out: string | null = null;
  try {
    const hash = crypto.createHash('sha1');
    for (const f of fs.readdirSync(dir).filter((x) => x.endsWith('.ts')).sort()) hash.update(f).update(fs.readFileSync(path.join(dir, f)));
    out = hash.digest('hex').slice(0, 12);
  } catch { /* not readable: the game's stamp alone decides */ }
  if (dir === import.meta.dirname) builderCode = out;
  return out;
}

/** The patch and the built table as Settings shows them; the patcher's own state is merged in. */
export interface SchemaState extends Partial<patcher.PatchState> {
  enabled: boolean; modsOff: boolean; folder: string | null; patched: boolean; signed: boolean; foreign: string | null;
  deployed: boolean; stale: boolean; mods: number; cosmeticsPicked: number;
  conflicts: { id: string; name: string; mods: string[] }[];
  error?: string;
}

/**
 * @param {object} deps
 * @param {import('./settings').Settings} deps.settings
 * @param {import('./library').Library} deps.library
 * @param {import('./installer').Installer} deps.installer
 * @param {string} deps.userDataDir
 * @param {(msg: string) => void} [deps.log]  the app's diagnostics log
 * @param deps.bases  the arcana bases kept on disk (src/arcana-base-store.ts); none: the game's files
 * @param deps.onBuild how far a build in the background is (refreshInBackground), null when it ended
 * @param deps.onDeployed the paths, lowercased, the written table's picks fill (none once it is
 *   taken off): the arcana window's Terrorblade gives them up (src/arcana-service.ts giveWay)
 * @param deps.modsOff whether the master switch has every mod off (installer.masterIsOff)
 * @param deps.pak the installer as src/generated-pak.ts needs it: without it, picks wait for the table
 */
/** The item table and the search-path patch, kept in step with the library and the installed game. */
export function createSchemaService({ settings, library, installer, userDataDir, log = () => {}, bases, onBuild = () => {}, onDeployed = () => {}, modsOff = () => false, pak }: {
  settings: Pick<Settings, 'get' | 'set'>; library: Library; installer: SchemaInstaller; userDataDir: string; log?: (msg: string) => void;
  bases?: Pick<BaseStore, 'entries' | 'want'>;
  onBuild?: (step: BuildStep | null) => void;
  onDeployed?: (filled: Set<string>) => void;
  modsOff?: () => boolean;
  pak?: PakInstaller;
}) {
  const backupDir = path.join(userDataDir, 'backups', 'patch');
  const gamePath = () => settings.get('dotaGamePath');
  // what the deployed table was built from: the game's item table, and the code that built it
  const stampOf = (table: string | null) => (table ? [table, builderStamp()].filter(Boolean).join('|') : null);
  const building = buildingView(library, settings); // in a match, every other hero's picks off
  // every pick built once, and the patches of everything else (src/schema-build.ts)
  const table = createTableBuild({ library: building, bases, log });
  // the picks without the table: a pak in the language folder
  const files = pak && createItemFilesPak({ installer: pak, library: building, log });
  const picksOn = () => library.list().filter((r) => r.enabled !== false && isItemPick(r));

  // The game's table is 50 MB, its 25k items ~300 ms to walk, and the picker asks about a dozen
  // slots in a row: kept until the game changes, which a stat() of the paks notices cheaply.
  let cache: { stamp: string | null; base: schema.GameSchema | null } = { stamp: null, base: null };
  /** The game's own table, read once per build of the game. */
  function vanillaBase(): schema.GameSchema {
    const game = gamePath() as string;
    let stamp: string | null = null;
    try { stamp = schema.gameSchemaStamp(game); } catch { /* fall through to a fresh read */ }
    if (stamp && cache.stamp === stamp && cache.base) return cache.base;
    const base = schema.readGameSchema(game);
    cache = { stamp, base };
    table.forget();
    return base;
  }
  const vanilla = () => vanillaBase().text;

  // the patches a build would merge, all at once
  const patches = (vanillaText: string, game: string) => drain(table.buildSteps(vanillaText, game)).list;

  // builds in the background (refreshInBackground), and the Play button waiting on them (settled)
  const builds = createBackgroundBuilds(() => refreshSteps(), onBuild, { slow: (ms, after) => log(`schema: a build step after ${after} held the window ${ms} ms`) });

  // Rebuild and write the schema pak, or remove it when nothing needs one.
  function refresh() {
    return builds.ran(drain(refreshSteps()));
  }

  /** refresh, a step at a time: each pick built anew, then the merge, the check and the pak. */
  function* refreshSteps(): Generator<BuildYield, Refreshed, boolean | undefined> {
    const game = gamePath();
    if (!game) return { ok: false, reason: 'no-game-path' };
    // said before the build and unsaid when one writes: the app closed in between (a switch
    // pressed, the window shut while the table was written) left the game a change behind the
    // library, the look off on screen and on in the game, and the next start did not notice
    settings.set('schemaPending', true);
    try {
      const drop = () => {
        schema.undeploy({ gamePath: game, folder: patcher.FOLDER });
        settings.set('schemaStamp', null);
        settings.set('schemaPending', false);
        onDeployed(new Set());
        if (modsOff()) patcher.unpatch({ gamePath: game, folder: patcher.FOLDER, backupDir }); // the files Dota checks, as Valve shipped them
        return { ok: true, deployed: false, patches: 0 };
      };
      // the master switch renames the language folder's paks; the table, in a folder of its own, stayed
      // while "mods off" said vanilla. It goes, and the switch builds it again (src/ipc-library.ts)
      if (modsOff()) return drop();
      const pak = () => sharedVpkIndex(path.join(game, 'dota', 'pak01_dir.vpk')), read = (p: string) => pak().read(p);
      if (!settings.get('schemaPatch')) {
        const picks = picksOn().length, base = () => vanillaBase();
        const stock = files && safeModeStock(settings, () => base().text, read, log); // the default cosmetics go in the picks' pak too

        const pedestals = safeModePedestals(settings, read, log); // a pedestal chosen builds the pak by itself
        if (!files || (!picks && !stock && !pedestals.chosen)) { files?.clear(); return drop(); }
        const filled = yield* files.buildSteps(portraitsAsAsked(settings, yield* table.buildSteps(base().text, game)), game, picks, stock, pedestals.sew);
        const out = drop(); // the table's, if one was up: the pak takes over after it
        files.commit();
        settings.set('schemaStamp', stampOf(base().stamp)); settings.set('stockLookLeftOut', []); // files have no budget
        onDeployed(filled);
        return { ...out, deployed: true, patches: picks };
      }
      files?.clear();
      // through the cache, not around it: this runs on every mod removed, enabled or
      // switched off, and re-extracting 50 MB from the game's pak each time was the wait
      const base = vanillaBase();
      const { list: own, beneath } = pedestalsInTable(settings, portraitsAsAsked(settings, yield* table.buildSteps(base.text, game)), base.text, read, log);
      // everybody's look, the stock look and the stock wards and couriers, as Settings asks (src/schema-extras.ts)
      const { list, everyoneLeft, stockLeft } = tableExtras({ settings, records: building.list(), text: base.text, own, beneath, read, log });
      if (everyoneLeft) settings.set('everyoneLeftOut', everyoneLeft);
      if (stockLeft) settings.set('stockLookLeftOut', stockLeft);
      if (!patcher.state(game, patcher.FOLDER).patched) patcher.apply({ gamePath: game, folder: patcher.FOLDER, backupDir }); // the mods are back on
      if (!list.length) return drop();
      const res = yield* schema.deploySteps({ gamePath: game, folder: patcher.FOLDER, patches: list, base, beneath });
      settings.set('schemaStamp', stampOf(res.stamp)); settings.set('schemaPending', false);
      // with the bases' files, which the arcana window covered with Valve's: a plain body
      onDeployed(new Set([...list.flatMap((p) => p.assets || []), ...beneath].map((e) => entryPath(e).toLowerCase())));
      return { ok: true, deployed: true, patches: res.applied.length, missing: res.missing, conflicts: res.conflicts, bytes: res.bytes };
    } catch (err) {
      return { ok: false, error: String((err as Error)?.message || err) };
    }
  }

  /** The table built without holding up the app: what the window asks for when the user picks,
   *  switches or takes off an item, and what a downloaded arcana base asks for. */
  const refreshInBackground = () => builds.inBackground();
  const settled = () => builds.settled();
  const busy = () => builds.busy(), onBusy = (fn: () => void) => builds.onBusy(fn);
  /** The build in the background stopped before it writes (src/build-undo.ts puts the library back). */
  const cancel = () => builds.cancel();

  // A Dota update overwrites the patched gameinfo and moves the item table underneath our
  // build. Runs on startup and before launching the game.
  function heal({ background = false } = {}) {
    const game = gamePath();
    if (!game) return { ok: true, healed: [] };
    // Safe mode needs the game's own file, the one Valve signed: any patch left on from before
    // goes, signed and current or not (main's #991). Putting the verified original back is the
    // whole repair (see patcher.restoreBranch). Every mod switched off asks for the same file.
    if (!settings.get('schemaPatch') || modsOff()) {
      try {
        // a Dota update reaches the picks' pak as it reaches the table
        if (files && picksOn().length && !modsOff() && stampOf(vanillaBase().stamp) !== settings.get('schemaStamp')) void refreshInBackground();
        const back = patcher.unpatch({ gamePath: game, folder: patcher.FOLDER, backupDir });
        return { ok: true, healed: back ? ['vanilla'] : [] };
      } catch (err) {
        return { ok: false, error: String((err as Error)?.message || err), healed: [] };
      }
    }
    const healed: string[] = [];
    try {
      const st = patcher.state(game, patcher.FOLDER);
      // an install with no signature list has nothing to sign the patch into, so an unsigned
      // patch there is finished rather than half-done (Linux; see patcher.state). A patch built
      // from an older gameinfo.gi is rebuilt even when signed: Steam leaves the branch file alone
      // when a build does not change it, and the stale copy can unmount the language folder.
      if (!st.patched || st.outdated) {
        patcher.apply({ gamePath: game, folder: patcher.FOLDER, backupDir });
        healed.push('patch');
      } else if (st.signable && !st.signed) {
        // a Dota update or Steam's check replaced dota.signatures: the line only, not gameinfo
        patcher.resign({ gamePath: game, folder: patcher.FOLDER, backupDir });
        healed.push('patch');
      }
      if (schema.sweepUnfinished(game, patcher.FOLDER)) log('schema: a write another run left unfinished was taken away');
      // a new build of the game or of the app: either can change what a pick builds into; or a
      // build the last run was asked for and never wrote
      const stamp = stampOf(schema.readGameSchema(game).stamp);
      if (stamp !== settings.get('schemaStamp') || !schema.isDeployed(game, patcher.FOLDER) || settings.get('schemaPending')) {
        // at start and after a patch the window is open, or about to be: the table builds behind
        // it, not in the way of its first frame (issue #286), and Play waits for it (settled)
        if (background) void refreshInBackground().then((r) => { if (r.error) log(`schema: the build after the repair failed: ${r.error}`); });
        else refresh();
        healed.push('schema');
      }
    } catch (err) {
      return { ok: false, error: String((err as Error)?.message || err), healed };
    }
    return { ok: true, healed };
  }

  // Turn the patch on or off. This is the only place that edits files of the game install
  // itself, and it is reached only from an explicit user action.
  function setEnabled(on: boolean) {
    const game = gamePath();
    if (!game) return { error: 'no-game-path' };
    if (on) {
      if (!modsOff()) patcher.apply({ gamePath: game, folder: patcher.FOLDER, backupDir }); // or it waits for them (refreshSteps)
      settings.set('schemaPatch', true);
      // refresh answers with its own ok, which is the one that counts
      return refresh();
    }
    settings.set('schemaPatch', false);
    // the patch goes even when the table's pak cannot be taken away; that error is still told
    let undone: unknown = null;
    try { schema.undeploy({ gamePath: game, folder: patcher.FOLDER }); } catch (err) { undone = err; }
    patcher.revert({ gamePath: game, folder: patcher.FOLDER, backupDir });
    if (undone) throw undone;
    settings.set('schemaStamp', null);
    return { ok: true, deployed: false };
  }

  // Two mods changing the same item block DIFFERENTLY: only one of them can be in the built
  // table (the one installed later), so the library has to say so instead of quietly
  // dropping the other. Identical blocks are not a conflict at all - Skinchanger bundles
  // the whole cart into every export, so two of its packs routinely carry the same block.
  function conflicts(): SchemaState['conflicts'] {
    const flat = (s: string) => s.replace(/\s+/g, ' ').trim();
    const byId = new Map<string, { id: string; name: string; mods: string[]; texts: Set<string> }>();
    for (const rec of library.list()) {
      if (rec.enabled === false || !Array.isArray(rec.schema)) continue;
      for (const d of rec.schema) {
        let entry = byId.get(d.id);
        if (!entry) { entry = { id: d.id, name: d.name, mods: [], texts: new Set() }; byId.set(d.id, entry); }
        entry.mods.push(rec.name);
        entry.texts.add(flat(d.block));
      }
    }
    return [...byId.values()]
      .filter((c) => c.texts.size > 1)
      .map(({ id, name, mods }) => ({ id, name, mods }));
  }

  function state(): SchemaState {
    const game = gamePath();
    const out: SchemaState = {
      enabled: !!settings.get('schemaPatch'), modsOff: false,
      folder: patcher.FOLDER,
      patched: false,
      signed: false,
      foreign: null,
      deployed: false,
      stale: false,
      mods: library.list().filter((r) => r.enabled !== false && Array.isArray(r.schema) && r.schema.length).length,
      // a pick that goes as files asks nothing of the table, unless a part of it stays behind
      cosmeticsPicked: library.list().filter((r) => r.categoryId === 'cosmetic' && r.enabled !== false && !(files && isItemPick(r))).length + (files?.left().length ?? 0),
      conflicts: conflicts(),
    };
    if (!game) return out;
    try {
      Object.assign(out, patcher.state(game, patcher.FOLDER), { modsOff: modsOff() });
      out.deployed = schema.isDeployed(game, patcher.FOLDER);
      if (out.deployed) out.stale = stampOf(schema.readGameSchema(game).stamp) !== settings.get('schemaStamp');
    } catch (err) {
      out.error = String((err as Error)?.message || err);
    }
    return out;
  }

  const { harvest, split, migrate } = createHarvest({ library, installer, gamePath, vanilla });
  const { cosmeticSlots, cosmeticSlotsSteps, pickCosmetic, pickSet, wearLook, pickMany, migrateCosmeticSettings } = createCosmetics({
    library, settings, gamePath, vanilla, refresh,
  });

  // At start: the bases the picks need, in case the last run closed before one came or a newer one was published, and whatever
  // comes builds again (src/services.ts). For Settings, every hero of the table a build read; with `read` it is read if none was
  const askForBases = () => { if (bases && settings.get('schemaPatch')) for (const b of chooseBases(table.picks())) void bases.want(b.id); };
  const tableHeroes = (read: boolean): string[] => heroesOfTable(cache.base ?? (read && gamePath() ? (() => { try { return vanillaBase(); } catch { return null; } })() : null));

  return {
    backupDir, patches, refresh, refreshInBackground, settled, busy, onBusy, cancel, heal, setEnabled, harvest, split, migrate, state,
    cosmeticSlots, cosmeticSlotsSteps, pickCosmetic, pickSet, wearLook, pickMany, migrateCosmeticSettings, askForBases, vanilla, tableHeroes,
  };
}
