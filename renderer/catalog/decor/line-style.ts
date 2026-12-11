/* Pure rules for map ground-line customization (`mapLineStyle` setting; mirrors
 * crates/mm-core/src/looks/map_line_style.rs). Keeps defaults, clamping, hex validation,
 * per-mark presets and equality checks testable without a DOM. */
import type { MapLineStyle } from '../../api/app.ts';

export const LINE_OPACITY_MIN = 0.3;
export const LINE_OPACITY_MAX = 1.0;
export const LINE_OPACITY_DEFAULT = 0.7;

export const LINE_WIDTH_MIN = 0.5;
export const LINE_WIDTH_MAX = 2.0;
export const LINE_WIDTH_DEFAULT = 1.0;

/** Stock sRGB colours from `highground_vmdl.rs` (`LINE_SRGB`) and `map_marks.rs` (`*_SRGB`). */
export const MARK_DEFAULT_COLORS = {
  'terrain:highground-line': '#f2291f',
  'terrain:camp-borders': '#fac747',
  'terrain:ward-spots': '#29f057',
  'terrain:ward-vision': '#dbe6ff',
  'terrain:no-ward-zones': '#eb2438',
  'terrain:rune-spots': '#1fe0f5',
  'terrain:roshan-pit': '#fa7a1f',
  'terrain:tormentor-area': '#f53dc7',
} as const;

export type MapMarkKey = keyof typeof MARK_DEFAULT_COLORS;

export const MAP_MARK_KEYS = Object.keys(MARK_DEFAULT_COLORS) as MapMarkKey[];

export const DEFAULT_LINE_STYLE: MapLineStyle = {
  opacity: LINE_OPACITY_DEFAULT,
  width: LINE_WIDTH_DEFAULT,
  colors: {},
};

const HEX_RE = /^#[0-9a-f]{6}$/i;

/** Shared preset pool; `markPresets` puts the mark's stock colour first and always keeps a red. */
const BASE_PRESETS = [
  '#eb2438',
  '#fac747',
  '#29f057',
  '#1fe0f5',
  '#3b82f6',
  '#f53dc7',
  '#fa7a1f',
  '#f0f4ff',
] as const;

export function isValidHex(value: string): boolean {
  return HEX_RE.test(value);
}

export function normalizeHex(value: string): string | null {
  const trimmed = value.trim();
  const withHash = trimmed.startsWith('#') ? trimmed : `#${trimmed}`;
  return HEX_RE.test(withHash) ? withHash.toLowerCase() : null;
}

const clamp = (n: number, min: number, max: number) => Math.min(max, Math.max(min, n));
const round2 = (n: number) => Math.round(n * 100) / 100;

/** Normalize raw setting / record data into a clean, clamped `MapLineStyle`. */
export function normalizeLineStyle(raw: Partial<MapLineStyle> | null | undefined): MapLineStyle {
  if (!raw || typeof raw !== 'object') return { ...DEFAULT_LINE_STYLE, colors: {} };
  const opacity = typeof raw.opacity === 'number' && Number.isFinite(raw.opacity)
    ? round2(clamp(raw.opacity, LINE_OPACITY_MIN, LINE_OPACITY_MAX))
    : LINE_OPACITY_DEFAULT;
  const width = typeof raw.width === 'number' && Number.isFinite(raw.width)
    ? round2(clamp(raw.width, LINE_WIDTH_MIN, LINE_WIDTH_MAX))
    : LINE_WIDTH_DEFAULT;
  const colors: Record<string, string> = {};
  if (raw.colors && typeof raw.colors === 'object') {
    for (const key of MAP_MARK_KEYS) {
      const v = raw.colors[key];
      if (typeof v === 'string' && isValidHex(v)) {
        colors[key] = v.toLowerCase();
      }
    }
  }
  return { opacity, width, colors };
}

/** Displayed colour for a mark: its custom override or its stock colour. */
export function markColorHex(style: MapLineStyle, mark: MapMarkKey): string {
  const custom = style.colors[mark];
  return custom && isValidHex(custom) ? custom.toLowerCase() : MARK_DEFAULT_COLORS[mark];
}

/** Return 8 preset swatches for `mark`: always starts with the mark's stock default and includes a red. */
export function markPresets(mark: MapMarkKey): string[] {
  const stock = MARK_DEFAULT_COLORS[mark];
  const out: string[] = [stock];
  for (const hex of BASE_PRESETS) {
    if (out.length >= 8) break;
    if (!out.includes(hex)) out.push(hex);
  }
  return out;
}

/** Return a copy of `style` with `mark` set to `hex`, or cleared back to stock when `hex` is null or matches stock. */
export function withMarkColor(style: MapLineStyle, mark: MapMarkKey, hex: string | null): MapLineStyle {
  const colors = { ...style.colors };
  const clean = hex ? normalizeHex(hex) : null;
  if (!clean || clean === MARK_DEFAULT_COLORS[mark]) {
    delete colors[mark];
  } else {
    colors[mark] = clean;
  }
  return { ...style, colors };
}

export function isDefaultLineStyle(style: MapLineStyle): boolean {
  return sameLineStyle(style, DEFAULT_LINE_STYLE);
}

export function sameLineStyle(a: MapLineStyle, b: MapLineStyle): boolean {
  const na = normalizeLineStyle(a);
  const nb = normalizeLineStyle(b);
  if (Math.abs(na.opacity - nb.opacity) > 1e-4 || Math.abs(na.width - nb.width) > 1e-4) return false;
  const keysA = Object.keys(na.colors);
  const keysB = Object.keys(nb.colors);
  if (keysA.length !== keysB.length) return false;
  return keysA.every((k) => na.colors[k] === nb.colors[k]);
}
