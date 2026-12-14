/* Optimization: what the window takes off the map, group by group, as a record in My mods (main's
 * looks/map_decor.rs). The groups and what goes in place of each file are src/map-optimize.ts; the
 * pak is src/map-decor-pak.ts. The map itself, and what goes on its ground, is the map record's.
 *
 * The list is the map's own, read each time it is built: every material, particle and model the map
 * names, out of the map in force (a whole-map terrain's in the language folder, else the game's), and
 * their materials in pak01. A hand-kept list goes stale with every patch (ArdysaModsTools keeps 646
 * paths, 195 of them still on the map of 2026-11-04); this one is rebuilt after an update. On an RTX
 * 4060 plants and debris off gave 1-2% more FPS at each spot of the map (dota:bench --fps, 2026-11-06). */
import fs from 'node:fs';
import path from 'node:path';
import { openVpkIndex, sharedVpkIndexSteps, type VpkIndex } from './vpk.ts';
import { runSteps, PAUSE } from './steps.ts';
import { swapPak, writePak, type PakInstaller } from './generated-pak.ts';
import { expand, mapNamesSteps, planSteps, spareSteps, type Group, type Plan } from './map-optimize.ts';
import { samples, type Sample } from './map-optimize-samples.ts';
import { modsParticles } from './fx-in-use.ts';
import { decorPak } from './map-decor-pak.ts';
import { MASTER_OFF } from './installer-files.ts';
import { t } from './i18n.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

export { BLANK, decorPak } from './map-decor-pak.ts';
const MAP_REL = 'maps/dota.vpk';

/** The names a map record keeps that are a look of the map, not one of Optimization's groups. */
export const LOOKS = ['dusk', 'dark'];
/** The groups that were the decor alone, which keeps the name it always had. */
const DECOR_ONLY = ['critters', 'grass', 'stains', 'smallRocks', 'rocks'];

/** What a decor record was built from. */
export interface DecorGenerated { decor: string[] }

/** The groups the window sent that are groups, each once, in their order; the names from before the
 * steps open into theirs. */
export function clampGroups(raw: unknown): Group[] {
  return Array.isArray(raw) ? expand(raw.filter((x): x is string => typeof x === 'string')) : [];
}

const isDecor = (r: LibRecord) => Array.isArray((r.generated as DecorGenerated | undefined)?.decor);
const mineOf = (records: LibRecord[]) => records.find(isDecor) ?? null;

/** Optimization is on and takes the grass off: the map of one's own then hides the Radiant bushes
 * itself. A built maps/dota.vpk carries every world-node model, and the game reads those from it ahead
 * of any pak, so the bush model rewritten in Optimization's pak never showed over a built map. */
export function hidesBushes(records: LibRecord[]): boolean {
  const rec = mineOf(records);
  return !!rec && rec.enabled !== false && (rec.generated as DecorGenerated).decor.includes('grass');
}

/** The VPKs of every other mod in My mods, on or off: Optimization's pak loads early and would win
 * over a file of theirs, so the particles they bring and name are not silenced (src/fx-in-use.ts). */
export function otherModsPaks(records: LibRecord[], langFolder: string): string[] {
  const own = mineOf(records)?.id;
  const out: string[] = [];
  for (const rec of records.filter((r) => r.id !== own)) {
    for (const f of rec.files ?? []) {
      if (f.root !== 'lang' || !/\.vpk$/i.test(f.relPath) || /_\d{3}\.vpk$/i.test(f.relPath)) continue;
      const at = path.join(langFolder, f.relPath);
      const found = [at, `${at}.off`, `${at}${MASTER_OFF}`].find((p) => fs.existsSync(p));
      if (found) out.push(found);
    }
  }
  return out;
}

/** What the window shows: the record on now, each group's count on this map, and what the scene stands for each. */
export interface DecorState {
  installed: { id: string; groups: string[]; enabled: boolean } | null;
  counts: Record<string, number> | null;
  samples: Record<string, Sample> | null;
  grounds: never[];
}

/** The service the decor:* channels call. */
export function createMapDecor({ gamePath, installer, library, onRebuilt = () => {}, log = () => {} }: {
  gamePath: () => string | null | undefined;
  installer: PakInstaller;
  library: Pick<Library, 'list' | 'add' | 'update'>;
  onRebuilt?: (id: string) => void;
  log?: (msg: string) => void;
}) {
  const mine = () => mineOf(library.list());
  /** the counts and samples of the last scan, and which map file they are of */
  let counted: { key: string; counts: Record<string, number>; samples: Record<string, Sample> | null } | null = null;

  /** The map in force: a whole-map terrain's, else the game's. */
  function mapFile(game: string): string {
    const own = path.join(installer.langFolder(), MAP_REL);
    return fs.existsSync(own) ? own : path.join(game, 'dota', MAP_REL);
  }
  const keyOf = (map: string) => { const st = fs.statSync(map, { throwIfNoEntry: false }); return st ? `${map}|${st.size}|${st.mtimeMs}` : null; };

  /** The plan of the map at `map` (the one in force when none), its counts and samples kept for the window. */
  function* planOf(map?: string): Generator<typeof PAUSE, { pak: VpkIndex; plan: Plan }> {
    const game = gamePath();
    if (!game) throw new Error(t('Не указана папка игры'));
    const file = map ?? mapFile(game);
    if (!fs.existsSync(file)) throw new Error(t('В игре нет файла {0}', MAP_REL));
    const pakDir = path.join(game, 'dota', 'pak01_dir.vpk');
    const pak = yield* sharedVpkIndexSteps(pakDir);
    yield PAUSE;
    const index = openVpkIndex(file);
    const names = yield* mapNamesSteps(index, pak);
    const plan = yield* planSteps(index, pak, pakDir, names);
    const key = keyOf(file);
    if (key) {
      let s: Record<string, Sample> | null = null;
      // what the window's scene stands for each group; none is no reason to fail the scan
      try { s = samples(names, pak, plan); } catch { s = null; }
      counted = { key, counts: Object.fromEntries([...plan].map(([g, l]) => [g, l.length])), samples: s };
    }
    return { pak, plan };
  }

  /** Optimization's groups taken off the map in force, put in My mods in place of the record before. */
  async function put(raw: Iterable<string>, keepOff: boolean): Promise<LibRecord> {
    // a record from before the steps names plants or debris: it is built and kept as the steps; the dark look is the map's now
    const groups = expand(raw).filter((g) => !LOOKS.includes(g));
    if (!groups.length) throw new Error(t('Выбери, что убрать с карты'));
    const vpk = await runSteps((function* () {
      const { pak, plan } = yield* planOf();
      const game = gamePath()!;
      yield* spareSteps(plan, pak, path.join(game, 'dota', 'pak01_dir.vpk'), modsParticles(otherModsPaks(library.list(), installer.langFolder())));
      return decorPak(pak, plan, groups);
    })());
    const g: DecorGenerated = { decor: groups };
    const name = groups.every((x) => DECOR_ONLY.includes(x)) ? t('Карта без декора') : t('Оптимизация');
    const old = mine();
    if (old) {
      const off = keepOff && old.enabled === false;
      const files = swapPak(installer, old, vpk, off);
      return library.update(old.id, { name, files, generated: g, enabled: !off, updatedAt: Date.now() }) as LibRecord;
    }
    const rec = library.add({ name, categoryId: 'optimization', styleLabel: null, fileRef: null, preview: null, files: writePak(installer, vpk) });
    return library.update(rec.id, { generated: g }) as LibRecord;
  }

  return {
    /** The map counted and sampled ahead, unless it is already: what the first opening of the window waited for. */
    async warm(map?: string): Promise<void> {
      const game = gamePath();
      const file = map ?? (game ? mapFile(game) : null);
      if (file && keyOf(file) && keyOf(file) === counted?.key) return;
      await runSteps(planOf(file ?? undefined));
    },

    /** The record on now, and the counts of the last scan of the map that is there now (scanned again when it changed). */
    async state(): Promise<DecorState> {
      const game = gamePath();
      if (game) {
        const key = keyOf(mapFile(game));
        if (key && counted?.key !== key) await runSteps(planOf());
      }
      const rec = mine();
      const g = rec?.generated as DecorGenerated | undefined;
      return {
        installed: rec && g ? { id: rec.id, groups: g.decor, enabled: rec.enabled !== false } : null,
        counts: counted?.counts ?? null,
        samples: counted?.samples ?? null,
        // another map's ground is no longer offered: the map's base is a terrain of the catalog
        grounds: [],
      };
    },

    /** The groups asked for taken off the map in force, put in My mods in place of the record before. */
    async install(raw: unknown): Promise<LibRecord> {
      const groups = clampGroups(raw);
      const rec = await put(groups, false);
      log(`map decor: ${groups.join(', ')} off the map`);
      return rec;
    },

    /** After a Dota update: the record among `ids` built again from the new map, after this returns. */
    rebuild(ids: string[]): string[] {
      const rec = mine();
      const g = rec?.generated as DecorGenerated | undefined;
      if (!rec || !g || !ids.includes(rec.id)) return [];
      setTimeout(() => {
        put(g.decor, true).then(() => onRebuilt(rec.id), (err) => log(`map decor: could not build again after the update: ${(err as Error).message}`));
      }, 0);
      return [];
    },

    /** Built again now from the map there now, kept off when it was off (after the map record changed). */
    async rebuildNow(): Promise<string | null> {
      const rec = mine();
      const g = rec?.generated as DecorGenerated | undefined;
      if (!rec || !g) return null;
      try { await put(g.decor, true); return rec.id; } catch (err) { log(`map decor: could not build again: ${(err as Error).message}`); return null; }
    },
  };
}
