/* The map file the map record builds, as Dota Effect Studio builds it (main's looks/map_build.rs):
 * the base's map archive (a terrain of the game, a catalog terrain kept whole, or the default map)
 * copied as maps/dota.vpk into the language folder, with the weather, the dark look and the trees
 * written into its entity lumps (src/map-build-lump.ts) and the high-ground line and ground marks laid
 * on it (src/highground-vmdl.ts, src/map-marks.ts). The game then loads the default map's name with
 * the terrain in it, with no item in a slot.
 *
 * A terrain's archive (maps/dota_winter.vpk) names its own files maps/dota_winter.vmap,
 * maps/dota_winter/world.vwrld and so on, and the files name one another by those paths: each file
 * moves to the default map's name, and each path it names inside it moves with it, in its RERL and in
 * its KV3 blocks. */
import { renamed } from './resource-rename.ts';
import { buildVpk, entryAt, type VpkEntry, type VpkIndex } from './vpk.ts';
import { hideModelMaterial, SHARED_BUSH_MATERIAL } from './map-optimize-files.ts';
import { dimLights, oneSizeTrees, putWeather, sideTrees, weatherLooks, zoneTypes, type ZoneLook } from './map-build-lump.ts';
import { addHighgroundLine } from './highground-vmdl.ts';
import { addMapMarks, type MarksFlags, type MarksMaterials } from './map-marks.ts';
import type { LineMaterial } from './line-material.ts';
import type { LineStyle } from './map-line-style.ts';

/** The terrain's name inside the default map's: "maps/dota_winter/x" as "maps/dota/x". */
export function moved(p: string, word: string): string {
  const from = `maps/dota_${word}`;
  if (p.toLowerCase().startsWith(from)) {
    const rest = p.slice(from.length);
    if (!rest || rest.startsWith('/') || rest.startsWith('.')) return `maps/dota${rest}`;
  }
  return p;
}

/** A compiled file of the terrain with every path it names moved to the default map's. */
export const relocate = (file: Buffer, word: string) => renamed(file, (s) => moved(s, word));

/** What a map is built with. */
export interface MapLook {
  /** the terrain's word ("winter"), or null for the default map */
  terrain: string | null;
  /** a weather's particle (WEATHERS) */
  weather: string | null;
  /** how much of its light the map keeps (1: all of it) */
  light: number | null;
  /** every tree at its model's own size, and straight */
  oneSize: boolean;
  /** every tree on its side's model */
  treesBySide: boolean;
  /** the high-ground line along the walkable ramps, and its material */
  highgroundLine: boolean;
  lineMaterial: LineMaterial | null;
  /** the ground marks asked for, their materials and the ward vision */
  marks: MarksFlags;
  markMaterials: MarksMaterials;
  lineStyle: LineStyle;
  /** Optimization takes the grass off (src/map-decor.ts hidesBushes): the map's own bush models wear
   * the transparent material. Not a look of its own: it never makes a map be built. */
  hideBushes: boolean;
}

/** Whether the look changes nothing of the default map, so no map need be built for it. */
export const isPlain = (l: MapLook) => !l.terrain && !l.weather && (l.light === null || Math.abs(l.light - 1) < 1e-9)
  && !l.oneSize && !l.treesBySide && !l.highgroundLine && !Object.values(l.marks).some(Boolean);

/** A world-node model of the map with the shared bush material pointed at the transparent one, or
 * null when it does not wear it. World nodes hold no tree a hero can cut: those keep their leaves. */
export function hiddenBushes(name: string, file: Buffer): Buffer | null {
  if (!(name.includes('/worldnodes/') && name.endsWith('.vmdl_c'))) return null;
  const out = hideModelMaterial(file, SHARED_BUSH_MATERIAL);
  return out.equals(file) ? null : out;
}

const lumpsOf = (ix: VpkIndex) => [...ix.paths()].filter((p) => p.endsWith('.vents_c')).map((p) => ix.read(p)).filter((b): b is Buffer => !!b);

/** The map built: the base's files at the default map's names, the weather, light and trees written
 * in, the lines and marks laid; the archive's bytes, and what was done, for the log. */
export function buildMap(base: VpkIndex, defaultMap: VpkIndex, look: MapLook): [Buffer, string] {
  const word = look.terrain;
  const looks: Map<string, ZoneLook> = look.weather ? weatherLooks(lumpsOf(defaultMap), look.weather) : new Map();
  const entries: VpkEntry[] = [];
  let zones = 0, lit = 0, sized = 0, sided = 0, bushes = 0;
  const paths = [...base.paths()];
  // a map with no everyday zone anywhere takes the weather in copies of its own first weather's
  let fallback: number | null = null;
  if (look.weather) {
    const types = lumpsOf(base).flatMap(zoneTypes);
    const weathers = types.filter((t) => t > 0);
    if (!types.some((t) => t === 0 || t === -1) && weathers.length) fallback = Math.min(...weathers);
  }
  const light = look.light !== null && Math.abs(look.light - 1) > 1e-9 ? look.light : null;
  for (const p of paths) {
    let data = base.read(p);
    if (!data) continue;
    let name = p;
    if (word) { name = moved(p, word); if (p.endsWith('_c')) data = relocate(data, word); }
    if (name.endsWith('.vents_c')) {
      if (look.weather) { const [d, n] = putWeather(data, look.weather, looks, fallback); data = d; zones += n; }
      if (light !== null) { try { const [d, n] = dimLights(data, light); data = d; lit += n; } catch { /* a lump with no light */ } }
      if (look.oneSize) { const [d, n] = oneSizeTrees(data); data = d; sized += n; }
      if (look.treesBySide) { const [d, n] = sideTrees(data); data = d; sided += n; }
    }
    if (look.hideBushes) { const d = hiddenBushes(name, data); if (d) { data = d; bushes++; } }
    entries.push(entryAt(name, data));
  }
  if (look.weather && !zones) throw new Error('no lighting zone of this map takes a weather');
  const lines = look.highgroundLine ? addHighgroundLine(entries, defaultMap, look.lineMaterial, look.lineStyle) : 0;
  const m = addMapMarks(entries, defaultMap, look.marks, look.markMaterials, look.lineStyle);
  const said = `map: terrain ${word ?? 'default'}, weather in ${zones} zones, light in ${lit} zones, ${sized} trees to their own size, `
    + `${sided} trees to their side, ${bushes} bush models hidden, ${lines} high-ground lines, ${m.campBorders ?? 0} camps, `
    + `${m.wardSpots ?? 0} ward spots, ${m.noWardZones ?? 0} no-ward zones, ${m.runeSpots ?? 0} runes, ${m.wardHills ?? 0} ward hills, `
    + `${m.roshanPit ?? 0} roshan pits, ${m.tormentorArea ?? 0} tormentors`;
  return [buildVpk(entries), said];
}
