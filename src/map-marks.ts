/* The map's ground marks, laid beside the high-ground line (main's looks/map_marks.rs), each layer a
 * model and material of its own (src/highground-vmdl.ts) in a colour of src/map-line-style.ts:
 * - the neutral camps' spawn boxes (the trigger volumes their spawners name);
 * - the cliffs' ward spots, traced round each carved-eye marker (src/map-marks-ward.ts);
 * - the no-ward zones (fountains, Roshan's pits, the Dire secret shop);
 * - the rune spawns, a circle hugging each spawn's glow;
 * - a ward's vision from each hill of cliff ward spots, dashed: what a ward placed there would see
 *   (a Watcher circle was here until 2026-12-11: its vision changes by day and night, a static mark cannot);
 * - Roshan's pits, the volume where Roshan can be attacked;
 * - the Tormentor's area, the 1200 of its shield's reflection around both pads.
 * Where each goes is read off the map (src/map-marks-extract.ts). */
import { blockBounds, eachChild, type Bounds } from './schema-kv.ts';
import { parseGridNav, parseHeightGrid, type HeightGrid } from './highground.ts';
import { buildPolylinesRibbon, type RibbonPolyline, type RibbonStyle } from './highground-ribbon.ts';
import { injectRibbonLayer, readEntry } from './highground-vmdl.ts';
import { pickTintedMaterial, srgbToLinear, type LineMaterial } from './line-material.ts';
import { extractBrushClass, extractCampBorders, extractRuneSpots, extractTormentors, extractWardSpots, type MarkPolygon } from './map-marks-extract.ts';
import { circlePolyline, wardSpotOutline } from './map-marks-ward.ts';
import * as N from './map-line-style.ts';
import type { VpkEntry, VpkIndex } from './vpk.ts';

const f = Math.fround;
/** Each layer: its record name, model, material, colour (sRGB before the brightness) and ribbon.
 * Every mark is 7 units wide; each floats a little higher than the last so crossings do not flicker. */
const mark = (name: string, file: string, srgb: N.Rgb, zLift: number, clearRadius = 32, maxSegmentLen = 64) => ({
  name, model: `maps/dota/worldnodes/mm_${file}.vmdl`, material: `materials/d2mm_${file}.vmat`, srgb,
  style: { halfWidth: 3.5, zLift, clearRadius, maxSegmentLen } as RibbonStyle,
});
/** Every mark's layer by its key in a map record's flags. */
export const LAYERS = {
  campBorders: mark(N.CAMP_BORDERS, 'camp_borders', [0.98, 0.78, 0.28], 8.5),
  // clear radius 40 as the high-ground line's: the outline stays at the cliff top, not down its sides
  wardSpots: mark(N.WARD_SPOTS, 'ward_spots', [0.16, 0.94, 0.34], 9.5, 40, 32),
  noWardZones: mark(N.NO_WARD_ZONES, 'no_ward_zones', [0.92, 0.14, 0.22], 9),
  runeSpots: mark(N.RUNE_SPOTS, 'rune_spots', [0.12, 0.88, 0.96], 11.5, 32, 0),
  wardVision: mark(N.WARD_VISION, 'ward_vision', [0.86, 0.9, 1], 11),
  roshanPit: mark(N.ROSHAN_PIT, 'roshan_pit', [0.98, 0.48, 0.12], 10),
  tormentorArea: mark(N.TORMENTOR_AREA, 'tormentor_area', [0.96, 0.24, 0.78], 10.5),
};
/** A mark's key. */
export type Layer = keyof typeof LAYERS;
/** Which layers a map record asks for. */
export type MarksFlags = Partial<Record<Layer, boolean>>;

/** A rune spawn's circle, and a Tormentor's area. */
export const RUNE_SPOT_RADIUS = 44, TORMENTOR_AREA_RADIUS = 1200;
/** An Observer Ward's day vision, unless the game's npc_units.txt says otherwise; its dashes; and how near two spots are to be one hill. */
export const WARD_VISION_RADIUS = 1600, WARD_VISION_DASHES = 72, WARD_HILL_GAP = 400;

/** The flags a map record's names ask for. */
export const flagsOf = (names: string[]): MarksFlags =>
  Object.fromEntries(Object.entries(LAYERS).map(([k, l]) => [k, names.includes(l.name)]));

/** A positive number of a unit's block in npc_units.txt (any case). */
export function parseUnitProperty(text: string, unit: string, prop: string): number | null {
  const child = (b: Bounds, want: string) => {
    let found: { value: string | null; body: Bounds | null } | null = null;
    eachChild(text, b, (c) => { if (!found && c.key.toLowerCase() === want.toLowerCase()) found = { value: c.value, body: c.body }; });
    return found as { value: string | null; body: Bounds | null } | null;
  };
  try {
    const u = child(blockBounds(text, 0), unit)?.body;
    const v = u ? Number.parseFloat(child(u, prop)?.value?.trim().split(/\s+/)[0] ?? '') : NaN;
    return Number.isFinite(v) && v > 0 ? f(v) : null;
  } catch { return null; }
}

/** The cliffs a ward stands on, one per hill (spots nearer each other than WARD_HILL_GAP, or through
 * a chain of them), each its middle. */
export function wardHills(spots: number[][]): [number, number, number][] {
  let hills: number[][][] = [];
  for (const s of spots) {
    const near = hills.map((h, i) => (h.some((p) => f(Math.hypot(f(p[0] - s[0]), f(p[1] - s[1]))) < WARD_HILL_GAP) ? i : -1)).filter((i) => i >= 0);
    const hill = [s];
    for (const i of [...near].reverse()) hill.push(...hills[i]);
    hills = hills.filter((_, i) => !near.includes(i));
    hills.push(hill);
  }
  return hills.map((h) => {
    const sum = h.reduce((a, p) => [f(a[0] + p[0]), f(a[1] + p[1]), f(a[2] + p[2])], [0, 0, 0]);
    return sum.map((c) => f(c / h.length)) as [number, number, number];
  });
}

/** A circle as `dashes` open arcs, each as long as the gap after it. */
export function dashedCircle(center: number[], radius: number, dashes: number): RibbonPolyline[] {
  const n = Math.max(4, dashes), step = f(f(2 * Math.PI) / n);
  return Array.from({ length: n }, (_, k) => {
    const a0 = f(k * step);
    const points = Array.from({ length: 5 }, (_, j): [number, number] => {
      const a = f(a0 + f(f(f(step * 0.5) * j) / 4));
      return [f(center[0] + f(radius * f(Math.cos(a)))), f(center[1] + f(radius * f(Math.sin(a))))];
    });
    return { points, fallbackZ: center[2], closed: false };
  });
}

/** Each asked-for layer's tinted material out of pak01, and a ward's vision read off the game. */
export interface MarksMaterials { materials: Partial<Record<Layer, LineMaterial | null>>; wardVisionRadius: number | null }

/** The materials and ward vision for the layers `flags` asks for. */
export function pickMarkMaterials(pak: VpkIndex, flags: MarksFlags, style: N.LineStyle): MarksMaterials {
  const materials: MarksMaterials['materials'] = {};
  for (const [k, l] of Object.entries(LAYERS) as [Layer, (typeof LAYERS)[Layer]][]) {
    if (!flags[k]) continue;
    const tinted = N.tintOf(style, l.name, l.srgb);
    materials[k] = pickTintedMaterial(pak, l.material, tinted, srgbToLinear(tinted));
  }
  const units = flags.wardVision ? pak.read('scripts/npc/npc_units.txt') : null;
  const radius = flags.wardVision ? (units && parseUnitProperty(units.toString('latin1'), 'npc_dota_observer_wards', 'VisionDaytimeRange')) || WARD_VISION_RADIUS : null;
  return { materials, wardVisionRadius: radius };
}

/** How many of each were laid, for the build's log and the tests. */
export type MarksCounts = Partial<Record<Layer | 'wardHills', number>>;

/** The asked-for layers put in `entries`, each its own model and material, widths and colours by the style. */
export function addMapMarks(entries: VpkEntry[], defaultMap: VpkIndex, flags: MarksFlags, mats: MarksMaterials, style: N.LineStyle): MarksCounts {
  const counts: MarksCounts = {};
  if (!Object.values(flags).some(Boolean)) return counts;
  const vhcgBytes = readEntry(entries, defaultMap, 'maps/dota.vhcg');
  if (!vhcgBytes) throw new Error('map marks: maps/dota.vhcg not found');
  const vhcg: HeightGrid = parseHeightGrid(vhcgBytes);
  const lay = (k: Layer, lines: RibbonPolyline[]) => {
    const l = LAYERS[k];
    if (!lines.length) return 0;
    const mesh = buildPolylinesRibbon(lines, vhcg, { ...l.style, halfWidth: N.halfWidth(style, l.style.halfWidth) });
    injectRibbonLayer(entries, mesh, l.model, mats.materials[k] ?? null, srgbToLinear(N.tintOf(style, l.name, l.srgb)));
    return lines.length;
  };
  const polys = (list: MarkPolygon[]) => list.map((p): RibbonPolyline => ({ points: p.points, fallbackZ: p.fallbackZ, closed: true }));
  if (flags.campBorders) counts.campBorders = lay('campBorders', polys(extractCampBorders(entries, defaultMap)));
  if (flags.wardSpots) {
    const raw = readEntry(entries, defaultMap, 'maps/dota.gnv');
    let gnv = null;
    try { gnv = raw ? parseGridNav(raw) : null; } catch { gnv = null; }
    counts.wardSpots = lay('wardSpots', extractWardSpots(entries, defaultMap).map((s) => wardSpotOutline(s, gnv, vhcg)));
  }
  if (flags.noWardZones) counts.noWardZones = lay('noWardZones', polys(extractBrushClass(entries, defaultMap, 'trigger_no_wards')));
  if (flags.runeSpots) counts.runeSpots = lay('runeSpots', extractRuneSpots(entries, defaultMap).map((s) => circlePolyline(s.pos, RUNE_SPOT_RADIUS, 24)));
  if (flags.wardVision) {
    const hills = wardHills(extractWardSpots(entries, defaultMap));
    lay('wardVision', hills.flatMap((h) => dashedCircle(h, mats.wardVisionRadius ?? WARD_VISION_RADIUS, WARD_VISION_DASHES)));
    counts.wardHills = hills.length;
  }
  if (flags.roshanPit) counts.roshanPit = lay('roshanPit', polys(extractBrushClass(entries, defaultMap, 'trigger_boss_attackable')));
  if (flags.tormentorArea) counts.tormentorArea = lay('tormentorArea', extractTormentors(entries, defaultMap).map((s) => circlePolyline(s.pos, TORMENTOR_AREA_RADIUS, 72)));
  return counts;
}
