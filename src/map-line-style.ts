/* How the map's ground lines look (`mapLineStyle` in settings, main's looks/map_line_style.rs): a
 * colour per mark, one brightness for all of them and one width. The high-ground line
 * (src/highground-vmdl.ts) and every ground mark (src/map-marks.ts) read it when the map is built.
 *
 * Brightness, not see-through: the lines are static meshes of the world node wearing a stock opaque
 * white material, which ignores a draw call's alpha, so the "opacity" scales the colour (and the
 * window calls the slider brightness). The setting's shape is checked in src/channel-args.ts. */

/** The high-ground line's name in a map record (main's map_make.rs), and each mark's after it. */
export const HIGHGROUND_LINE = 'terrain:highground-line';
/** The neutral camps' spawn boxes. */
export const CAMP_BORDERS = 'terrain:camp-borders';
/** The cliffs' ward spots. */
export const WARD_SPOTS = 'terrain:ward-spots';
/** Where no ward may stand: the fountains, Roshan's pits, the Dire secret shop. */
export const NO_WARD_ZONES = 'terrain:no-ward-zones';
/** The rune spawns. */
export const RUNE_SPOTS = 'terrain:rune-spots';
/** The vision a ward on each cliff would have, dashed (it took the place of `terrain:watcher-radius`, which now draws nothing). */
export const WARD_VISION = 'terrain:ward-vision';
/** Roshan's pits, where Roshan can be attacked. */
export const ROSHAN_PIT = 'terrain:roshan-pit';
/** The Tormentor's area round both pads. */
export const TORMENTOR_AREA = 'terrain:tormentor-area';
/** Every mark a colour may be kept for. */
export const MARKS = [HIGHGROUND_LINE, CAMP_BORDERS, WARD_SPOTS, NO_WARD_ZONES, RUNE_SPOTS, WARD_VISION, ROSHAN_PIT, TORMENTOR_AREA];

/** The settings key. */
export const SETTING = 'mapLineStyle';
/** The brightness every line colour is scaled by unless the user sets one: lines blend into the ground. */
export const LINE_TINT_SCALE = 0.7;
const OPACITY = [0.3, 1] as const;
const WIDTH = [0.5, 2] as const;

/** A colour, each channel 0 to 1. */
export type Rgb = [number, number, number];

/** A line style as main reads it. */
export interface LineStyle {
  /** uniform sRGB brightness factor */
  opacity: number;
  /** scale of every line's half-width (a float32, as main keeps it) */
  width: number;
  /** a colour of the user's (sRGB 0..1) per mark; a mark not here keeps its own */
  colors: Map<string, Rgb>;
}

/** `#rrggbb` as sRGB 0..1. */
export function parseHex(s: unknown): Rgb | null {
  const m = typeof s === 'string' ? /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(s) : null;
  return m ? [1, 2, 3].map((i) => parseInt(m[i], 16) / 255) as Rgb : null;
}

const clamp = (v: number, [lo, hi]: readonly [number, number]) => Math.min(hi, Math.max(lo, v));
const finite = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

/** A `mapLineStyle` value read, numbers out of range clamped and bad colours dropped, so a
 * hand-edited settings file never breaks a map build. */
export function lineStyleOf(v: unknown): LineStyle {
  const s: LineStyle = { opacity: LINE_TINT_SCALE, width: 1, colors: new Map() };
  if (!v || typeof v !== 'object' || Array.isArray(v)) return s;
  const o = v as Record<string, unknown>;
  if (finite(o.opacity)) s.opacity = clamp(o.opacity, OPACITY);
  if (finite(o.width)) s.width = Math.fround(clamp(o.width, WIDTH));
  const colors = o.colors && typeof o.colors === 'object' && !Array.isArray(o.colors) ? o.colors as Record<string, unknown> : {};
  for (const [k, c] of Object.entries(colors).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) {
    const rgb = MARKS.includes(k) ? parseHex(c) : null;
    if (rgb) s.colors.set(k, rgb);
  }
  return s;
}

/** The colour a mark is drawn in before the brightness: the user's, else its own. */
export const colorOf = (s: LineStyle, mark: string, stock: Rgb): Rgb => s.colors.get(mark) ?? stock;

/** The sRGB tint written into the material: the mark's colour times the brightness. */
export const tintOf = (s: LineStyle, mark: string, stock: Rgb): Rgb => colorOf(s, mark, stock).map((c) => c * s.opacity) as Rgb;

/** A line's half-width, scaled by the style's width (float32). */
export const halfWidth = (s: LineStyle, base: number) => Math.fround(base * s.width);

const hex = (c: Rgb) => `#${c.map((v) => Math.round(Math.min(1, Math.max(0, v)) * 255).toString(16).padStart(2, '0')).join('')}`;

/** The style in the `mapLineStyle` shape, as decor:state sends it. */
export function lineStyleJson(s: LineStyle): { opacity: number; width: number; colors: Record<string, string> } {
  return { opacity: s.opacity, width: s.width, colors: Object.fromEntries([...s.colors].map(([k, c]) => [k, hex(c)])) };
}
