/* The map of one's own (main's looks/map_make.rs): the window builds maps/dota.vpk out of a base (the
 * game's default map, one of its terrains or a catalog terrain, src/map-base.ts) with the weather, the
 * dark look, the trees, the lines and the marks written in (src/map-build.ts), and a pak of its own
 * beside it for what goes on the ground: a catalog terrain's materials, the ground darkened with the
 * map, in a colour or in polygons (src/ground-build.ts). A record of its own in My mods, apart from
 * Optimization (src/map-decor.ts), which reads whatever map is on and takes things off it.
 *
 * The record keeps what it was made of as names, `generated.map`: "base:game:winter", "weather:snow",
 * "dusk" or "dark", "facets:small", "tint:rrggbb", "trees:one-size", "trees:by-side" and the line and
 * mark names of src/map-line-style.ts. */
import fs from 'node:fs';
import path from 'node:path';
import { openVpkIndex, sharedVpkIndex, type VpkEntry } from './vpk.ts';
import { runSteps } from './steps.ts';
import { swapPak, writePak, type PakInstaller } from './generated-pak.ts';
import { baseFile, baseName, catalogEntries, catalogPak, keptBuiltAt, parseBase, type Base } from './map-base.ts';
import { buildMap, isPlain, type MapLook } from './map-build.ts';
import { DARK, DUSK } from './map-build-lump.ts';
import { WEATHERS, WEATHER_KEYS } from './map-lights.ts';
import { styleOf } from './ground-facets.ts';
import { blendsOf } from './map-ground.ts';
import { planSteps } from './map-optimize.ts';
import { decorPak, hidesBushes, LOOKS } from './map-decor.ts';
import { pickLineMaterial, LINE_MATERIAL } from './line-material.ts';
import { flagsOf, LAYERS, pickMarkMaterials } from './map-marks.ts';
import { HIGHGROUND_LINE, lineStyleJson, MARKS, type LineStyle } from './map-line-style.ts';
import { gameMapTime, isStale } from './terrain-age.ts';
import { entryAt } from './vpk.ts';
import { t } from './i18n.ts';
import type { Library } from './library.ts';
import type { LibFile, LibRecord } from './types.ts';

/** Where the built map goes, in the language folder. */
export const MAP_REL = 'maps/dota.vpk';
/** Every tree at its model's own size; every tree on its side's model. */
export const ONE_SIZE = 'trees:one-size', BY_SIDE = 'trees:by-side';

/** What a map record keeps. */
export interface MapGenerated { map: string[]; lineStyle?: ReturnType<typeof lineStyleJson> }
/** The base and the weather the names ask for. */
export interface MapChoice { base: Base | null; weather: number | null }

/** The base and the weather out of a record's names. */
export function mapChoice(names: Iterable<string>): MapChoice {
  const c: MapChoice = { base: null, weather: null };
  for (const n of names) {
    if (n.startsWith('base:')) c.base = parseBase(n.slice(5));
    else if (n.startsWith('weather:')) { const i = WEATHER_KEYS.indexOf(n.slice(8)); c.weather = i < 0 ? null : i; }
  }
  return c;
}

/** A name a map record keeps, as against one of Optimization's groups. */
export const isMapName = (n: string) => LOOKS.includes(n) || ['base:', 'weather:', 'facets:', 'tint:', 'ground:', 'trees:', 'terrain:'].some((p) => n.startsWith(p));

const namesOf = (raw: unknown) => (Array.isArray(raw) ? raw.filter((x): x is string => typeof x === 'string') : []);
const isMapFile = (f: LibFile) => f.root === 'lang' && f.relPath.replace(/\\/g, '/').toLowerCase() === MAP_REL;
const isMine = (r: LibRecord) => Array.isArray((r.generated as MapGenerated | undefined)?.map);
/** The record this window made. */
export const mapRecordOf = (records: LibRecord[]) => records.find(isMine) ?? null;

/** The record on now, its names, its line style and whether it is on; null with none. */
export function mapState(records: LibRecord[]) {
  const rec = mapRecordOf(records);
  if (!rec) return null;
  const g = rec.generated as MapGenerated;
  return { id: rec.id, names: g.map, lineStyle: g.lineStyle ?? null, enabled: rec.enabled !== false };
}

/** The service: builds and keeps the map record. */
export function createMapMake({ gamePath, userData, installer, library, lineStyle, catalogBuiltAt = () => null, log = () => {} }: {
  gamePath: () => string | null | undefined;
  userData: string;
  installer: PakInstaller & Pick<import('./installer.ts').Installer, 'setEnabled' | 'remove' | 'writeInto' | 'ensureLangFolder'>;
  library: Pick<Library, 'list' | 'add' | 'update' | 'setEnabled'>;
  lineStyle: () => LineStyle;
  catalogBuiltAt?: (file: string) => number | null;
  log?: (msg: string) => void;
}) {
  const game = () => { const g = gamePath(); if (!g) throw new Error(t('Не указана папка игры')); return g; };
  const mine = () => mapRecordOf(library.list());
  const baseIndex = (choice: MapChoice) => openVpkIndex(baseFile(game(), userData, choice.base) ?? path.join(game(), 'dota', MAP_REL));

  /** The pictures in polygons a record's paks hold, for a build that compiled none. */
  function keptPictures(rec: LibRecord): VpkEntry[] {
    const out: VpkEntry[] = [];
    for (const f of (rec.files ?? []).filter((x) => !isMapFile(x))) {
      try {
        const ix = openVpkIndex(path.join(installer.langFolder(), f.relPath));
        for (const p of ix.paths()) if (p.endsWith('.vtex_c')) { const d = ix.read(p); if (d) out.push(entryAt(p, d)); }
      } catch { /* a pak not there */ }
    }
    return out;
  }

  /** The built map written into the language folder: the game reads one maps/dota.vpk, so a terrain
   * another record put there is switched off first, as the catalog does with a second. */
  function putMap(bytes: Buffer, own: string, off: boolean): LibFile {
    const file: LibFile = { root: 'lang', relPath: MAP_REL };
    for (const r of library.list().filter((x) => x.id !== own && x.enabled !== false && (x.files ?? []).some(isMapFile))) {
      installer.setEnabled(r.files, false, r.id);
      library.setEnabled(r.id, false);
    }
    const to = path.join(installer.ensureLangFolder(), MAP_REL);
    fs.mkdirSync(path.dirname(to), { recursive: true });
    installer.writeInto(bytes, to);
    if (off) installer.setEnabled([file], false, own);
    return file;
  }

  /** The date the built map's geometry carries: a catalog whole-map base is a kept copy as old as that
   * terrain's build, the game's own map is current. Null when no map was built. */
  function mapBuiltAt(choice: MapChoice, base: string | null, old: LibRecord | null, built: boolean): number | null {
    if (!built) return null;
    const b = choice.base;
    if (b && 'catalog' in b && !fs.existsSync(catalogPak(userData, b.catalog))) {
      if (base) return keptBuiltAt(userData, b.catalog) ?? catalogBuiltAt(b.catalog);
      const was = old?.mapBuiltAt;
      return typeof was === 'number' && Number.isFinite(was) ? was : null;
    }
    return Date.now();
  }

  /** The map and its pak built from `names`, put in My mods in place of the record before. */
  async function put(names: string[], extraIn: VpkEntry[], keepOff: boolean): Promise<LibRecord> {
    const g = game();
    const choice = mapChoice(names), style = styleOf(names);
    const dark = names.includes('dark'), dusk = !dark && names.includes('dusk');
    const oneSize = names.includes(ONE_SIZE), bySide = names.includes(BY_SIDE), line = names.includes(HIGHGROUND_LINE);
    const marks = flagsOf(names);
    const anyMark = Object.values(marks).some(Boolean);
    if (!choice.base && choice.weather === null && !style.tint && !style.facets && !dark && !dusk && !oneSize && !bySide && !line && !anyMark) {
      throw new Error(t('Выбери ландшафт, погоду или вид карты'));
    }
    const old = mine();
    const pakDir = path.join(g, 'dota', 'pak01_dir.vpk');
    const pak = sharedVpkIndex(pakDir);
    const ls = lineStyle();
    const lineMaterial = line ? pickLineMaterial(pak, ls) : null;
    const markMaterials = pickMarkMaterials(pak, marks, ls);
    const look: MapLook = {
      terrain: choice.base && 'game' in choice.base ? choice.base.game : null,
      weather: choice.weather === null ? null : WEATHERS[choice.weather],
      light: dark ? DARK : dusk ? DUSK : null,
      oneSize, treesBySide: bySide, highgroundLine: line, lineMaterial, marks, markMaterials, lineStyle: ls,
      hideBushes: hidesBushes(library.list()),
    };
    // a catalog terrain that is a pak of materials needs no map of its own: it goes into the pak
    const under = catalogEntries(userData, choice.base);
    const buildsMap = (!!choice.base && !under.length) || !isPlain(look);
    const base = baseFile(g, userData, choice.base);
    let mapBytes: Buffer | null = null;
    if (buildsMap && base) {
      const [bytes, said] = buildMap(openVpkIndex(base), openVpkIndex(path.join(g, 'dota', MAP_REL)), look);
      mapBytes = bytes;
      log(said);
    } else if (buildsMap && old?.files?.some(isMapFile)) {
      // a catalog terrain this computer has not kept: the map built before stays
      try { mapBytes = fs.readFileSync(path.join(installer.langFolder(), MAP_REL)); } catch { mapBytes = null; }
    }
    const builtAt = mapBuiltAt(choice, base, old, !!mapBytes);
    // a map built on a base older than the game's map is stale as it lands: it goes in off
    const builtStale = !!mapBytes && isStale(builtAt, gameMapTime(g));
    // the pak: the terrain's materials, the ground darkened with the map, the ground in polygons
    const baseIx = baseIndex(choice);
    const plan = await runSteps(planSteps(baseIx, pak, pakDir));
    const groups = dark ? ['dark'] : dusk ? ['dusk'] : [];
    // a build with nothing compiled (the one after a Dota update) keeps the pictures it had
    const extra = old && !extraIn.length && style.facets ? keptPictures(old) : [...extraIn];
    // the line and mark materials in the pak too, so a terrain pak mounted after the map cannot shadow them
    for (const [p, m] of [[LINE_MATERIAL, lineMaterial], ...Object.entries(LAYERS).map(([k, l]) => [l.material, markMaterials.materials[k as keyof typeof LAYERS]] as const)] as const) {
      if (m && typeof m === 'object' && m.bytes) extra.push(entryAt(`${p}_c`, m.bytes));
    }
    const decorLook = { tint: style.tint, grounds: style.tint ? blendsOf(baseIx) : [], extra, under };
    const hasPak = groups.length > 0 || !!style.tint || extra.length > 0 || under.length > 0;
    const vpk = hasPak ? decorPak(pak, plan, groups, [], decorLook) : null;
    const kept: string[] = [...groups];
    if (style.tint) kept.push(`tint:${style.tint.map((c) => c.toString(16).padStart(2, '0')).join('')}`);
    if (style.facets) kept.push(`facets:${style.facets}`);
    if (choice.base) kept.push(`base:${baseName(choice.base)}`);
    if (choice.weather !== null) kept.push(`weather:${WEATHER_KEYS[choice.weather]}`);
    if (oneSize) kept.push(ONE_SIZE);
    if (bySide) kept.push(BY_SIDE);
    kept.push(...MARKS.filter((n) => (n === HIGHGROUND_LINE ? line : marks[(Object.entries(LAYERS).find(([, l]) => l.name === n)?.[0] ?? '') as keyof typeof LAYERS])));
    const generated: MapGenerated = line || anyMark ? { map: kept, lineStyle: lineStyleJson(ls) } : { map: kept };
    const name = t('Своя карта');
    if (old) {
      const off = builtStale || (keepOff && old.enabled === false);
      const hadPak = (old.files ?? []).some((f) => !isMapFile(f));
      let files: LibFile[];
      if (vpk && hadPak) files = swapPak(installer, old, vpk, off);
      else {
        installer.remove(old.files ?? [], { recId: old.id });
        files = vpk ? writePak(installer, vpk) : [];
        if (vpk && off) installer.setEnabled(files, false, old.id);
      }
      if (mapBytes) files.push(putMap(mapBytes, old.id, off));
      return library.update(old.id, { name, files, generated, enabled: !off, updatedAt: Date.now(), mapBuiltAt: builtAt } as Partial<LibRecord>) as LibRecord;
    }
    const files = vpk ? writePak(installer, vpk) : [];
    if (mapBytes) files.push(putMap(mapBytes, '', builtStale));
    const made = library.add({ name, categoryId: 'terrains', styleLabel: null, fileRef: null, preview: null, files });
    return library.update(made.id, { generated, enabled: !builtStale, mapBuiltAt: builtAt } as Partial<LibRecord>) as LibRecord;
  }

  return {
    put, keptPictures,
    /** The record on now, for decor:state. */
    state: () => mapState(library.list()),
    /** The grounds the polygons are cut for: the terrain blends of the map these names build on. */
    grounds(raw: unknown): string[] {
      try { return blendsOf(baseIndex(mapChoice(namesOf(raw)))); } catch { return []; }
    },
    /** Before the window had two records Optimization made the map too: such a record gives its map
     * file and names to a map record of their own, built at once; the old pak is Optimization's again
     * from its next build. */
    async adoptLegacy(): Promise<void> {
      if (mine()) return;
      const old = library.list().find((r) => Array.isArray((r.generated as { decor?: unknown } | undefined)?.decor));
      if (!old) return;
      const names = namesOf((old.generated as { decor: unknown }).decor);
      const mapNames = names.filter(isMapName), rest = names.filter((n) => !isMapName(n));
      const files = old.files ?? [];
      const mapFiles = files.filter(isMapFile), pakFiles = files.filter((f) => !isMapFile(f));
      if (!mapNames.length && !mapFiles.length) return;
      const pictures = keptPictures(old);
      const off = old.enabled === false;
      library.update(old.id, { files: pakFiles, generated: { decor: rest } });
      const made = library.add({ name: t('Своя карта'), categoryId: 'terrains', styleLabel: null, fileRef: null, preview: null, files: mapFiles });
      library.update(made.id, { generated: { map: mapNames }, ...(off ? { enabled: false } : {}) });
      log(`map make: the map of the Optimization record moved to a record of its own (${mapNames.join(', ')})`);
      await put(mapNames, pictures, true);
    },
    /** The record's id when a Dota update reached it (`ids`). */
    due(ids: string[]): string | null { const id = mine()?.id; return id && ids.includes(id) ? id : null; },
    /** The record built again from the game there now (after a Dota update), kept off when it was off. */
    async rebuildNow(): Promise<string | null> {
      const rec = mine();
      if (!rec) return null;
      try { await put(namesOf((rec.generated as MapGenerated).map), [], true); return rec.id; } catch (err) {
        log(`map make: could not build again after the update: ${(err as Error).message}`);
        return null;
      }
    },
  };
}
