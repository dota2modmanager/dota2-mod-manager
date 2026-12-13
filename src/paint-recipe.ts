/* A hero's paint finer than a layer: what each pixel of a texture gets (src/hero-paint-service.ts).
 * From main's looks/paint_recipe.rs. A layer's key can name one part of its model and one colour
 * zone of its texture:
 *
 *   body                       the whole layer
 *   body@helmet_color          one part: the model's meshes drawn from one colour texture
 *   body~light                 one zone: the pixels of the texture whose own colour falls in it
 *   body@helmet_color~yellow   both
 *
 * The more precise key wins, zone over part over layer. A value is a colour and how it is taken
 * ('#rrggbb' or '#rrggbb:mode', src/recolor-modes.ts) or `keep` for the texture's own, then the
 * material, each 0 to 100, the game's own where it is not given: m metalness (masks 1, blue),
 * g gloss (masks 2, alpha), s shine (masks 2, red), r rim light (masks 2, green), d detail (masks 1,
 * red). `grad` is a gradient map: brightness picks between the colour (dark) and `t=rrggbb` (light),
 * `b=0..100` where they meet. `trio` is a set in three colours: coloured pixels take the colour, the
 * greys and metals go from `k=rrggbb` (dark) to `t=rrggbb` (light). Zones meet softly: a pixel near
 * a border belongs to both by a weight, so a gradient across a border does not break into patches.
 * The 3D preview's shader (vendor/dota-loadout/src/material.js) draws by the same rules.
 */
import { fromHsv, hsv, paintPixel, parsePaint, rgbOfHex, type PaintMode, type Rgb } from './recolor-modes.ts';

/** The colour zones of a texture, by its own colour: near black, grey, and seven hues. */
export const ZONES = ['dark', 'light', 'red', 'orange', 'yellow', 'green', 'cyan', 'blue', 'purple'] as const;
/** The material's channels, in the order a value names them and the shader reads them. */
export const MATS = ['m', 'g', 's', 'r', 'd'] as const;

const step = (a: number, b: number, x: number) => { const t = Math.min(Math.max((x - a) / (b - a), 0), 1); return t * t * (3 - 2 * t); };

/** The zone a pixel's own colour (0-255 channels) is in. */
export function zoneOf(px: Rgb): number {
  const [h, s, v] = hsv(px);
  if (v < 0.2) return 0;
  if (s < 0.18) return 1;
  if (!(h >= 0.042 && h < 0.92)) return 2;
  if (h < 0.11) return 3;
  if (h < 0.19) return 4;
  if (h < 0.45) return 5;
  if (h < 0.53) return 6;
  if (h < 0.72) return 7;
  return 8;
}

const BORDERS = [0.042, 0.11, 0.19, 0.45, 0.53, 0.72, 0.92];
/** How much a pixel's own colour is in each zone, summing to 1: the borders of `zoneOf` softened. */
export function zoneWeights(px: Rgb): number[] {
  const [h, s, v] = hsv(px);
  const dark = 1 - step(0.15, 0.25, v);
  const grey = (1 - dark) * (1 - step(0.12, 0.24, s));
  const hue = 1 - dark - grey;
  const at = BORDERS.map((b) => step(b - 0.025, b + 0.025, h));
  const out = [dark, grey, hue * ((1 - at[0]) + at[6])];
  for (let i = 0; i < 6; i++) out.push(hue * (at[i] - at[i + 1]));
  return out;
}

const lum = (c: Rgb) => (0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]) / 255;

/** A pixel by a gradient map: its brightness between `dark` and `light`, meeting at `at` (0-1). */
export function gradientPixel(from: Rgb, dark: Rgb, light: Rgb, at: number): Rgb {
  const t = step(0, 1, (lum(from) - (at - 0.2)) / 0.4);
  return [0, 1, 2].map((c) => dark[c] + (light[c] - dark[c]) * t) as Rgb;
}

const TRIO_DARK: Rgb = [23, 23, 29];
const TRIO_LIGHT: Rgb = [232, 228, 224];

/** A pixel of a `trio` look: how coloured it is picks between the `accent` (HSV), at the pixel's
 *  brightness, and the neutral from `dark` to `light`. */
export function trioPixel(from: Rgb, accent: Rgb, dark: Rgb, light: Rgb, at: number): Rgb {
  const [, s, v] = hsv(from);
  const own = step(0.22, 0.48, s) * step(0.04, 0.14, v);
  // a wide, straight ramp: the metal keeps its shades instead of falling into the two ends
  const t = Math.min(Math.max((lum(from) - (at - 0.35)) / 0.7, 0), 1);
  const neutral = [0, 1, 2].map((c) => dark[c] + (light[c] - dark[c]) * t);
  const hot = fromHsv([accent[0], accent[1], Math.min(1, v * accent[2])]);
  return [0, 1, 2].map((c) => neutral[c] + (hot[c] - neutral[c]) * own) as Rgb;
}

/** A colour and how it is taken, and the material: what one key gives. */
export interface Look {
  color: { rgb: Rgb; mode: PaintMode } | null;
  /** the light end of a gradient map or a trio, and where its colours meet, 0-100 */
  to: Rgb | null;
  at: number | null;
  /** the dark end of a trio's neutrals */
  dark: Rgb | null;
  /** metalness, gloss, shine, rim light and detail, 0 to 100; null: the game's own */
  mats: (number | null)[];
}

/** A look that changes nothing. */
export const emptyLook = (): Look => ({ color: null, to: null, at: null, dark: null, mats: [null, null, null, null, null] });
const lookEmpty = (l: Look) => !l.color && l.mats.every((m) => m === null);
/** `other` laid over `l`: what it sets wins. */
function over(l: Look, other: Look): void {
  if (other.color) Object.assign(l, { color: other.color, to: other.to, at: other.at, dark: other.dark });
  other.mats.forEach((m, i) => { if (m !== null) l.mats[i] = m; });
}

/** A value out of the window: '#rrggbb[:mode]' or 'keep', then ';m=80' and the like. Null for
 *  anything else, and for one that changes nothing. */
export function parseLook(value: unknown): Look | null {
  if (typeof value !== 'string' || value.length > 80) return null;
  const [head, ...pieces] = value.split(';');
  const look = emptyLook();
  if (head !== 'keep') {
    const p = parsePaint(head);
    if (!p) return null;
    look.color = { rgb: rgbOfHex(p.hex), mode: p.mode };
  }
  for (const piece of pieces) {
    const eq = piece.indexOf('=');
    if (eq < 0) return null;
    const k = piece.slice(0, eq), n = piece.slice(eq + 1);
    if (k === 't' || k === 'k') {
      if (!/^[0-9a-f]{6}$/i.test(n)) return null;
      look[k === 't' ? 'to' : 'dark'] = rgbOfHex(`#${n}`);
      continue;
    }
    const num = /^\d{1,3}$/.test(n) ? Number(n) : NaN;
    if (!(num <= 100)) return null;
    if (k === 'b') { look.at = num; continue; }
    const i = (MATS as readonly string[]).indexOf(k);
    if (i < 0) return null;
    look.mats[i] = num;
  }
  return lookEmpty(look) ? null : look;
}

/** A key split: its layer, the part of the model, the zone. */
export interface Key { layer: string; part: string | null; zone: number | null }

/** The window's `layer@part~zone` key taken apart; null for a zone this app has no name for. */
export function splitKey(key: string): Key | null {
  let rest = key, zone: number | null = null;
  const tilde = key.indexOf('~');
  if (tilde >= 0) {
    zone = (ZONES as readonly string[]).indexOf(key.slice(tilde + 1));
    if (zone < 0) return null;
    rest = key.slice(0, tilde);
  }
  let layer = rest, part: string | null = null;
  const at = rest.indexOf('@');
  if (at >= 0) {
    part = rest.slice(at + 1);
    if (!/^[a-z0-9_]{1,80}$/.test(part)) return null;
    layer = rest.slice(0, at);
  }
  return layer ? { layer, part, zone } : null;
}

/** The part a colour texture is, out of its compiled name: helmet_color for
 *  materials/models/heroes/knight/helmet_color_tga_72202aee.vtex_c. */
export function partOf(texture: string): string {
  const name = (texture.split('/').pop() ?? texture).toLowerCase();
  return name.replace(/_(psd|tga|png|jpg)_[0-9a-f]+\.vtex_c$/, '').replace('.vtex_c', '').replace(/[^a-z0-9_]/g, '_').slice(0, 80);
}

/** What one texture gets: the look of its layer and part, and the look of each zone over it. */
export class Recipe {
  base: Look = emptyLook();
  zones: Look[] = ZONES.map(() => emptyLook());

  /** What the window's values give the texture `part` of `layer`. */
  static of(values: Record<string, unknown>, layer: string, part: string): Recipe {
    const r = new Recipe();
    for (const [k, v] of Object.entries(values)) {
      const key = splitKey(k);
      if (!key || key.layer !== layer || (key.part !== null && key.part !== part)) continue;
      const look = parseLook(v);
      if (!look) continue;
      // the part's own goes over the layer's
      const precise = key.part !== null;
      if (key.zone === null) {
        if (precise) over(r.base, look);
        else if (lookEmpty(r.base)) r.base = look;
        else { over(look, r.base); r.base = look; }
      } else if (precise) over(r.zones[key.zone], look);
      else { over(look, r.zones[key.zone]); r.zones[key.zone] = look; }
    }
    return r;
  }

  isEmpty(): boolean { return lookEmpty(this.base) && this.zones.every(lookEmpty); }
  hasColor(): boolean { return !!this.base.color || this.zones.some((z) => !!z.color); }
  hasMats(): boolean { return [this.base, ...this.zones].some((l) => l.mats.some((m) => m !== null)); }
  /** The look that gives a pixel in zone `z` its colour, and whether the zone asked for it: a zone's
   *  own colour takes its greys too, where a layer's leaves them in the plain modes. */
  lookAt(z: number): { look: Look; forced: boolean } {
    return this.zones[z].color ? { look: this.zones[z], forced: true } : { look: this.base, forced: false };
  }
  /** A material channel of a pixel in zone `z`, 0 to 100. */
  matAt(z: number, i: number): number | null { return this.zones[z].mats[i] ?? this.base.mats[i]; }
}

/** A colour texture (RGBA) painted by the recipe, in place. Answers how many pixels changed. */
export function paintTexture(pixels: Uint8Array, width: number, recipe: Recipe): number {
  const w = Math.max(width, 1);
  const height = Math.max(Math.floor(pixels.length / 4 / w), 1);
  const targets = ZONES.map((_, z) => {
    const { look, forced } = recipe.lookAt(z);
    return look.color ? { rgb: look.color.rgb, hsv: hsv(look.color.rgb), mode: look.color.mode, forced, look } : null;
  });
  if (targets.every((x) => !x)) return 0;
  const clamp = (x: number) => (Number.isNaN(x) ? 0 : Math.min(Math.max(Math.trunc(x), 0), 255));
  let changed = 0;
  for (let at = 0; at * 4 + 3 < pixels.length; at++) {
    const i = at * 4;
    if (!pixels[i + 3]) continue;
    const from: Rgb = [pixels[i], pixels[i + 1], pixels[i + 2]];
    const u = ((at % w) + 0.5) / w, v = (Math.floor(at / w) + 0.5) / height;
    // each zone's paint of the pixel, by how much the pixel is in it
    const sum = [0, 0, 0];
    let moved = false;
    zoneWeights(from).forEach((weight, z) => {
      if (weight < 0.001) return;
      const tg = targets[z];
      let own: Rgb | null = null;
      if (tg?.mode === 'grad') own = gradientPixel(from, tg.rgb, tg.look.to ?? tg.rgb, (tg.look.at ?? 50) / 100);
      else if (tg?.mode === 'trio') own = trioPixel(from, tg.hsv, tg.look.dark ?? TRIO_DARK, tg.look.to ?? TRIO_LIGHT, (tg.look.at ?? 55) / 100);
      else if (tg) own = paintPixel(from, tg.hsv, tg.mode, u, v) ?? (tg.forced ? paintPixel(from, tg.hsv, 'full', u, v) : null);
      if (own) moved = true;
      const c = own ?? from;
      for (let k = 0; k < 3; k++) sum[k] += c[k] * weight;
    });
    if (!moved) continue;
    const to = sum.map(clamp);
    if (to[0] !== pixels[i] || to[1] !== pixels[i + 1] || to[2] !== pixels[i + 2]) {
      pixels.set(to, i);
      changed++;
    }
  }
  return changed;
}

/** Which channel of a mask each material channel is: masks 1 (detail, warp, metalness, self-illum)
 *  and masks 2 (specular, rim, tint by base, exponent); [material, channel]. */
export const maskChannels = (kind: number): [number, number][] => (kind === 1 ? [[0, 2], [4, 0]] : [[2, 0], [3, 1], [1, 3]]);

/** A mask of the hero shader (RGBA, `mw` wide) set by the recipe where its colour texture's pixel
 *  (RGBA, `cw` wide) is in a zone with a material: the two pictures need not be one size. */
export function editMask(mask: Uint8Array, mw: number, kind: number, color: Uint8Array, cw: number, recipe: Recipe): number {
  mw = Math.max(mw, 1); cw = Math.max(cw, 1);
  const mh = Math.max(Math.floor(mask.length / 4 / mw), 1), ch = Math.max(Math.floor(color.length / 4 / cw), 1);
  const channels = maskChannels(kind)
    .map(([mat, c]) => ({ c, by: ZONES.map((_, z) => { const n = recipe.matAt(z, mat); return n === null ? null : (n * 255) / 100; }) }))
    .filter((x) => x.by.some((v) => v !== null));
  let changed = 0;
  for (let at = 0; at * 4 + 3 < mask.length; at++) {
    const x = at % mw, y = Math.floor(at / mw);
    const ci = (Math.min(Math.floor((y * ch) / mh), ch - 1) * cw + Math.min(Math.floor((x * cw) / mw), cw - 1)) * 4;
    if (ci + 3 > color.length) continue;
    const weights = zoneWeights([color[ci], color[ci + 1], color[ci + 2]]);
    for (const { c, by } of channels) {
      const own = mask[at * 4 + c];
      const value = Math.min(Math.max(Math.round(weights.reduce((s, wt, z) => s + wt * (by[z] ?? own), 0)), 0), 255);
      if (mask[at * 4 + c] !== value) { mask[at * 4 + c] = value; changed++; }
    }
  }
  return changed;
}

/** How much of a texture (RGBA) each zone covers, and its mean colour there, for the zones that
 *  cover at least a hundredth of what is drawn: [zone, share, '#rrggbb']. */
export function zoneShares(pixels: Uint8Array): [number, number, string][] {
  const sum = ZONES.map(() => [0, 0, 0, 0]);
  let total = 0;
  for (let i = 0; i + 3 < pixels.length; i += 4) {
    if (pixels[i + 3] <= 8) continue;
    const z = zoneOf([pixels[i], pixels[i + 1], pixels[i + 2]]);
    for (let c = 0; c < 3; c++) sum[z][c] += pixels[i + c];
    sum[z][3]++;
    total++;
  }
  const hex = (n: number) => Math.round(n).toString(16).padStart(2, '0');
  return ZONES.map((_, z) => z).filter((z) => total > 0 && sum[z][3] / total >= 0.01)
    .map((z) => { const n = sum[z][3]; return [z, Math.round((n / total) * 1000) / 1000, `#${hex(sum[z][0] / n)}${hex(sum[z][1] / n)}${hex(sum[z][2] / n)}`]; });
}
