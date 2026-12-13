/* The map the Optimization window's 3D view draws, by the name the window gives (main's
 * owner_preview3d.rs world_of and decor:paint): the default map, another of the game's maps
 * ("winter", "game:winter"), or a catalog terrain ("catalog:LowPoly.zip"). A catalog terrain that is
 * a whole map is exported like the game's own (src/map-world.ts), lit by its own zones; one that is a
 * pak of materials goes on the default map, its pictures out side by side (src/map-paint.ts). Either
 * is downloaded as an install would, once, and kept (src/map-base.ts). Another of the game's maps can
 * lend its ground instead (src/map-ground.ts), in facets if asked (src/ground-facets.ts).
 */
import fs from 'node:fs';
import path from 'node:path';
import { errorText } from './error-text.ts';
import { openVpkIndex } from './vpk-read.ts';
import { catalogKept, catalogMap, catalogPak, catalogPreview, parseBase, pointAtGame, takeCatalogMap } from './map-base.ts';
import { lookTextures, pakLook, paintAnswer } from './map-paint.ts';
import { mapLights } from './map-lights.ts';
import { blendsOf, groundsFor, terrainItems, weatherItems } from './map-ground.ts';
import { listItems } from './schema-items.ts';
import { videoSettings } from './video-settings.ts';
import { layersOf, type GroundLayer } from './map-paint.ts';
import { facetPng, parseFacets } from './ground-facets.ts';
import { readLoadoutMaterial } from './loadout-material.ts';
import { sharedVpkIndex } from './vpk-shared.ts';
import { createMapWorld } from './map-world.ts';
import type { AppProgress } from './app-context.ts';

type Sprites = (vpk: string, key: string, textures: string[]) => Promise<Record<string, Buffer | null>>;

/** The window's name for a map: null for the default one. */
const named = (name: unknown) => (typeof name === 'string' && name && name !== 'undefined' && name !== 'null' ? name : null);

/** The 3D view's maps, by name, and the catalog terrains' looks. */
export function createMapTerrain({ userData, glb, toolchain, world, getGamePath, langFolder, vanilla = () => '', download, progress = () => {}, log = () => {} }: {
  userData: string;
  glb: Parameters<typeof createMapWorld>[0]['glb'] & { spritesIn: Sprites; sprites: (textures: string[]) => Promise<Record<string, Buffer | null>> };
  /** the game's language folder, where a whole-map terrain put in lies */
  langFolder: () => string;
  /** the game's own item table, for its terrain and weather items */
  vanilla?: () => string;
  toolchain: { pathOf: (name: string) => string | null };
  /** the game's maps made light; made here over `glb` unless a test brings its own */
  world?: Pick<ReturnType<typeof createMapWorld>, 'world' | 'worldAt'>;
  getGamePath: () => string | null;
  download: (category: string, file: string) => Promise<string>; progress?: (evt: AppProgress) => void; log?: (msg: string) => void;
}) {
  const maps = world ?? createMapWorld({ glb, toolchain, getGamePath, log });
  const hasTool = () => !!toolchain.pathOf('vrf');
  /** A catalog terrain downloaded and taken out of its archive, if it is not kept already; why not, or null. */
  async function fetch(file: string): Promise<string | null> {
    if (catalogKept(userData, file)) return null;
    try {
      const zip = await download('terrains', file);
      progress({ type: 'done', label: file });
      takeCatalogMap(zip, catalogMap(userData, file));
      return null;
    } catch (err) {
      progress({ type: 'error', label: file, message: errorText(err) });
      return errorText(err);
    }
  }

  /** The light copy of the map the name names, made if need be; `fetching` lets a catalog terrain download. */
  async function worldOf(name: unknown, fetching: boolean): Promise<string | null> {
    const n = named(name);
    if (!n) return maps.world();
    const base = parseBase(n) ?? { game: n };
    if ('game' in base) return maps.world(base.game);
    const f = base.catalog;
    const file = catalogMap(userData, f);
    if (fetching) {
      const why = await fetch(f);
      if (why) { log(`decor scene: ${why}`); return null; }
    }
    const game = getGamePath();
    if (!game) return null;
    pointAtGame(game, userData, f);
    // "2": the copies made before the gameinfo.gi had no materials
    const key = `map-cat2-${path.basename(path.dirname(file))}`;
    // a pak of materials draws on the default map, in its materials
    if (!fs.existsSync(file)) {
      const preview = catalogPreview(game, userData, f);
      return preview ? maps.worldAt(preview, key) : null;
    }
    return maps.worldAt(file, key);
  }

  /** decor:scene's answer: whether the map is ready (made now, minutes the first time), and whether the toolchain is here. */
  async function scene(name?: unknown): Promise<{ ready: boolean; tool: boolean; size?: number }> {
    if (!hasTool()) return { ready: false, tool: false };
    const p = await worldOf(name, true);
    return p ? { ready: true, tool: true, size: fs.statSync(p).size } : { ready: false, tool: true };
  }

  /** decor:map's answer: the light map's bytes; null when there is none. */
  async function bytes(name?: unknown): Promise<Buffer | null> {
    const p = await worldOf(name, false);
    return p ? fs.readFileSync(p) : null;
  }

  /**
   * decor:paint's answer for a catalog terrain: a whole map (`{kind: 'map', light}`, lit by its own
   * zones), a pak's look (src/map-paint.ts paintAnswer), `{error}` when its download failed, or null
   * without a game or with a pak that will not read.
   */
  async function paint(file: string) {
    const game = getGamePath();
    if (!game) return null;
    const why = await fetch(file);
    if (why) return { error: why };
    const pak = catalogPak(userData, file);
    if (!fs.existsSync(pak)) return { kind: 'map' as const, light: mapLights(catalogMap(userData, file)) };
    pointAtGame(game, userData, file);
    let look;
    try { look = pakLook(openVpkIndex(pak)); } catch (err) { log(`decor paint: ${errorText(err)}`); return null; }
    const pictures = await glb.spritesIn(pak, path.basename(path.dirname(pak)), lookTextures(look));
    return paintAnswer(look, pictures);
  }

  /** The map in force: a whole-map terrain's in the language folder, else the game's. */
  function mapInForce(game: string): string {
    const own = path.join(langFolder(), 'maps', 'dota.vpk');
    return fs.existsSync(own) ? own : path.join(game, 'dota', 'maps', 'dota.vpk');
  }

  /** Each of the game's terrains with a ground to give the map in force, and which of its grounds go where. */
  function grounds(): [string, Map<string, string>][] {
    const game = getGamePath();
    if (!game) return [];
    try { return groundsFor(blendsOf(openVpkIndex(mapInForce(game))), path.join(game, 'dota', 'maps'), openVpkIndex); } catch { return []; }
  }

  /**
   * decor:ground's answer: for each of the map in force's grounds that `word`'s map has one for (an
   * empty word: the map's own), that ground's layers, each picture as PNG (in `facets` if asked), its
   * tint and scale; a ground with a picture missing is left out. Null without the game's archive.
   */
  async function ground(word?: unknown, facets?: unknown): Promise<{ materials: Record<string, { png: Buffer; tint: GroundLayer[1]; scale: number }[]> } | null> {
    const game = getGamePath();
    if (!game) return null;
    const w = named(word), f = parseFacets(facets);
    let pairs: [string, string][] = [];
    try {
      const ours = blendsOf(openVpkIndex(mapInForce(game)));
      pairs = w ? [...(grounds().find(([x]) => x === w)?.[1] ?? [])] : ours.map((m) => [m, m]);
    } catch { /* no map, no grounds */ }
    let pak;
    try { pak = sharedVpkIndex(path.join(game, 'dota', 'pak01_dir.vpk')); } catch { return null; }
    const rows: [string, GroundLayer[]][] = [];
    for (const [ours, theirs] of pairs) {
      const m = readLoadoutMaterial(pak.read(`${theirs}_c`));
      if (m) rows.push([ours, layersOf(m)]);
    }
    const pictures = await glb.sprites([...new Set(rows.flatMap(([, layers]) => layers.map((l) => l[0])))]);
    if (f) for (const [t, png] of Object.entries(pictures)) if (png) { try { pictures[t] = facetPng(png, f); } catch { /* as it is */ } }
    const materials: Record<string, { png: Buffer; tint: GroundLayer[1]; scale: number }[]> = {};
    for (const [ours, layers] of rows) {
      const list = layers.flatMap(([t, tint, scale]) => { const png = pictures[t]; return png ? [{ png, tint, scale }] : []; });
      if (list.length && list.length === layers.length) materials[ours] = list;
    }
    return { materials };
  }

  /**
   * What decor:state carries beside the decor's own: the default map's zones' light, the game's
   * terrain and weather items and the default weather, the player's video settings, and no other
   * map's ground offered (main dropped it once a catalog terrain could be the base).
   */
  function stateExtras() {
    const game = getGamePath();
    let text = '';
    try { text = game ? vanilla() : ''; } catch (err) { log(`decor state: no item table (${errorText(err)})`); }
    const items = text ? listItems(text) : [];
    const { weathers, plain } = weatherItems(items, text);
    return {
      weatherLight: game ? mapLights(path.join(game, 'dota', 'maps', 'dota.vpk')) : null,
      terrains: terrainItems(items, text).map(([id, name, map]) => ({ id, name, map })),
      weathers: weathers.map(([id, name, key]) => ({ id, name, key })),
      defaultWeather: plain ? { id: plain[0], name: plain[1] } : null,
      video: videoSettings(game),
      grounds: [] as { id: string; count: number }[],
    };
  }

  return { worldOf, scene, bytes, paint, grounds, ground, stateExtras };
}
