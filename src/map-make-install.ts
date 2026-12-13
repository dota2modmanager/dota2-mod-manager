/* What decor:install does, and the two map records' build after a Dota update (main's
 * owner/owner_studios.rs decor_install and owner_tools.rs build_later): Optimization's groups, or with
 * "map" the map record's names, its ground's tint and polygons. A catalog terrain as the map's base is
 * downloaded first, as an install would, and taken again when its author re-uploaded it; the ground in
 * polygons is compiled; then the map is built, and Optimization is built again on it, since it takes
 * its files off whatever map is on. The map comes first after an update too. */
import { catalogKept, catalogMap, keptSha, noteKept, takeCatalogMap } from './map-base.ts';
import { faceted } from './ground-build.ts';
import { parseFacets, styleOf } from './ground-facets.ts';
import { createMapDecor, hidesBushes } from './map-decor.ts';
import { createMapMake, mapChoice } from './map-make.ts';
import { lineStyleOf } from './map-line-style.ts';
import { mapTimeInArchive, terrainAgesFor } from './terrain-age.ts';
import type { Installer } from './installer.ts';
import type { Settings } from './settings.ts';
import { sharedVpkIndex, type VpkEntry } from './vpk.ts';
import path from 'node:path';
import { t } from './i18n.ts';
import type { CompileJob } from './resource-compiler.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

/** The service decor:install and the update's rebuild call. */
export function createMapInstall({ mapMake, mapDecor, library, userData, gamePath, download, publishedHash = () => null, sprites, compile, onRebuilt = () => {}, log = () => {} }: {
  mapMake: Pick<ReturnType<typeof createMapMake>, 'adoptLegacy' | 'put' | 'grounds' | 'due' | 'rebuildNow'>;
  mapDecor: Pick<ReturnType<typeof createMapDecor>, 'install' | 'rebuild' | 'rebuildNow'>;
  library: Pick<Library, 'list'>;
  userData: string;
  gamePath: () => string | null | undefined;
  download: (category: string, file: string) => Promise<string>;
  publishedHash?: (category: string, file: string) => string | null;
  sprites: (textures: string[]) => Promise<Record<string, Buffer | null>>;
  compile: (job: CompileJob) => Promise<VpkEntry[]>;
  onRebuilt?: (id: string) => void;
  log?: (msg: string) => void;
}) {
  /** A catalog terrain's map kept, downloaded if it is not, or if its author re-uploaded it since:
   * the published hash says which upload the kept copy is. Offline with a re-upload pending, the old
   * copy still builds. */
  async function keepBase(file: string): Promise<void> {
    const kept = catalogKept(userData, file);
    const published = publishedHash('terrains', file);
    const outdated = kept && !!published && keptSha(userData, file)?.toLowerCase() !== published.toLowerCase();
    if (kept && !outdated) return;
    try {
      const zip = await download('terrains', file);
      const at = mapTimeInArchive(zip);
      takeCatalogMap(zip, catalogMap(userData, file));
      noteKept(userData, file, published, at);
    } catch (err) {
      if (!outdated) throw err;
      log(`decor: keeping the old map base for ${file}: ${(err as Error).message}`);
    }
  }

  return {
    /** Optimization's groups taken off the map; the map record built again when that changed whether it hides the bushes. */
    async installDecor(groups: unknown): Promise<LibRecord> {
      await mapMake.adoptLegacy();
      const bushes = hidesBushes(library.list());
      const rec = await mapDecor.install(groups);
      if (hidesBushes(library.list()) !== bushes) await mapMake.rebuildNow();
      return rec;
    },

    /** The map record built from the window's names, its ground's tint ("rrggbb") and polygons. */
    async installMap(raw: unknown, tint?: string | null, facets?: string | null): Promise<LibRecord> {
      const names = Array.isArray(raw) ? raw.filter((x): x is string => typeof x === 'string') : [];
      const base = mapChoice(names).base;
      if (base && 'catalog' in base) await keepBase(base.catalog);
      if (tint) names.push(`tint:${tint}`);
      if (parseFacets(facets)) names.push(`facets:${facets}`);
      await mapMake.adoptLegacy();
      const style = styleOf(names);
      let extra: VpkEntry[] = [];
      if (style.facets) {
        const g = gamePath();
        if (!g) throw new Error(t('Не указана папка игры'));
        extra = await faceted(sharedVpkIndex(path.join(g, 'dota', 'pak01_dir.vpk')), mapMake.grounds(names), style.facets, sprites, compile, log);
      }
      const rec = await mapMake.put(names, extra, false);
      // Optimization took its files off the map that was on: it is built again on this one
      await mapDecor.rebuildNow();
      return rec;
    },

    /** After a Dota update: the map record among `ids` built again first, then Optimization on it. */
    rebuild(ids: string[]): string[] {
      const id = mapMake.due(ids);
      if (!id) return mapDecor.rebuild(ids);
      setTimeout(() => {
        void mapMake.rebuildNow().then((done) => { if (done) onRebuilt(done); mapDecor.rebuild(ids); });
      }, 0);
      return [];
    },
  };
}

/** The three over the app's own: Optimization, the map record, and decor:install over both. The map record reads its line style from the settings and dates a
 * catalog base by the terrain ages; decor:install downloads, compiles and draws pictures with the app's tools. */
export function createMapRecords({ settings, userData, installer, library, catalog, glb, compiler, onRebuilt, log }: {
  settings: Pick<Settings, 'get'>;
  userData: string;
  installer: Installer;
  library: Library;
  catalog: { publishedHash: (category: string, file: string) => string | null };
  glb: { sprites: (textures: string[]) => Promise<Record<string, Buffer | null>> };
  compiler: { compile: (job: CompileJob) => Promise<VpkEntry[]> };
  onRebuilt: (id: string) => void;
  log: (msg: string) => void;
}) {
  const gamePath = () => settings.get('dotaGamePath');
  const mapDecor = createMapDecor({ gamePath, installer, library, onRebuilt, log });
  const mapMake = createMapMake({ gamePath, userData, installer, library, lineStyle: () => lineStyleOf(settings.get('mapLineStyle')),
    catalogBuiltAt: (f) => terrainAgesFor(installer).catalogBuiltAt(f), log });
  const mapInstall = createMapInstall({ mapMake, mapDecor, library, userData, gamePath, download: (c, f) => installer.download(c, f, f),
    publishedHash: (c, f) => catalog.publishedHash(c, f), sprites: (t) => glb.sprites(t), compile: (job) => compiler.compile(job), onRebuilt, log });
  return { mapDecor, mapMake, mapInstall };
}
