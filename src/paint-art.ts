/* The player's own drawing over a recoloured part (src/hero-paint-service.ts): one PNG per model
 * part, under the app's data in `paint-art/<hero>/`, laid over the part's colour texture before the
 * recipe. It stays on this computer; the pak carries only the finished texture. Also the few PNG
 * steps the paint needs beside it. From main's looks/paint_art.rs and formats/png_paint.rs.
 */
import fs from 'node:fs';
import path from 'node:path';
import { decodePng, encodeGreyPng, encodePng } from './png-strip.ts';
import { paintTexture, splitKey, type Recipe } from './paint-recipe.ts';

/** The largest side of a drawing; the game's hero textures are not above 2048. */
const MAX_SIDE = 4096;

/** A PNG's pixels, or an error in words. */
export function decodeRgba(png: Buffer): { rgba: Buffer; width: number; height: number } {
  const got = decodePng(png);
  if (!got) throw new Error('a PNG this app cannot read');
  return got;
}

/** A picture by a recipe, its zones each in their colour. */
export function repaintPng(png: Buffer, recipe: Recipe): Buffer {
  const { rgba, width, height } = decodeRgba(png);
  paintTexture(rgba, width, recipe);
  return encodePng(width, height, rgba);
}

/** One channel of an RGBA picture as a grey PNG. */
export function channelPng(rgba: Buffer, width: number, height: number, channel: number): Buffer {
  const grey = Buffer.alloc(width * height);
  for (let i = 0; i < grey.length; i++) grey[i] = rgba[i * 4 + channel];
  return encodeGreyPng(width, height, grey);
}

/** The picture halved (each pixel the mean of four) until neither side is over `max`; null when it
 *  fits already or is no PNG this reads. */
export function shrinkPng(png: Buffer, max: number): Buffer | null {
  const got = decodePng(png);
  if (!got || Math.max(got.width, got.height) <= max) return null;
  let { rgba: px, width: w, height: h } = got;
  while (Math.max(w, h) > max && w >= 2 && h >= 2) {
    const nw = w >> 1, nh = h >> 1, row = w * 4;
    const out = Buffer.alloc(nw * nh * 4);
    for (let y = 0; y < nh; y++) {
      for (let x = 0; x < nw; x++) {
        const a = y * 2 * row + x * 8;
        for (let c = 0; c < 4; c++) out[(y * nw + x) * 4 + c] = (px[a + c] + px[a + 4 + c] + px[a + row + c] + px[a + row + 4 + c] + 2) >> 2;
      }
    }
    px = out; w = nw; h = nh;
  }
  return encodePng(w, h, px);
}

/** The file of a part's drawing, or null for a key that is not a model part's: `body@<part>` or
 *  `itemModel:<id>@<part>`. */
function fileOf(data: string, hero: string, key: string): string | null {
  const safe = (s: string) => /^[a-z0-9_]+$/.test(s);
  const k = splitKey(key);
  if (!k || k.zone !== null || !k.part) return null;
  const layerOk = k.layer === 'body' || /^itemModel:\d+$/.test(k.layer);
  if (!layerOk || !safe(hero) || !safe(k.part)) return null;
  // ':' is not a file name's on Windows
  return path.join(data, 'paint-art', hero, `${k.layer.replace(':', '-')}@${k.part}.png`);
}

/** A part's drawing, if there is one. */
export function loadArt(data: string, hero: string, key: string): Buffer | null {
  const f = fileOf(data, hero, key);
  try { return f ? fs.readFileSync(f) : null; } catch { return null; }
}

/** Keeps a part's drawing, or drops it when `png` is null. */
export function saveArt(data: string, hero: string, key: string, png: Buffer | null): void {
  const f = fileOf(data, hero, key);
  if (!f) throw new Error("not a part of a hero's model");
  if (!png) { fs.rmSync(f, { force: true }); return; }
  const { width, height } = decodeRgba(png);
  if (width > MAX_SIDE || height > MAX_SIDE) throw new Error('the drawing is too large');
  fs.mkdirSync(path.dirname(f), { recursive: true });
  fs.writeFileSync(f, png);
}

/** Every drawing of a hero, by its part's key, as data URIs. */
export function allArt(data: string, hero: string): Record<string, string> {
  const out: Record<string, string> = {};
  if (!/^[a-z0-9_]*$/.test(hero)) return out;
  let names: string[] = [];
  try { names = fs.readdirSync(path.join(data, 'paint-art', hero)); } catch { return out; }
  for (const name of names.sort()) {
    if (!name.endsWith('.png')) continue;
    const key = name.slice(0, -4).replace('itemModel-', 'itemModel:');
    const png = loadArt(data, hero, key);
    if (png) out[key] = `data:image/png;base64,${png.toString('base64')}`;
  }
  return out;
}

/** `art` laid over `base` by its alpha; the texture keeps its own alpha, which the game reads as
 *  something else. A drawing of another size (the game changed the texture) is stretched to it. */
export function composeArt(base: Buffer, art: Buffer): Buffer {
  const { rgba: px, width: w, height: h } = decodeRgba(base);
  const { rgba: top, width: tw, height: th } = decodeRgba(art);
  if (!tw || !th) return base;
  for (let at = 0; at < w * h; at++) {
    const x = at % w, y = Math.floor(at / w);
    const from = (Math.floor((y * th) / h) * tw + Math.floor((x * tw) / w)) * 4;
    if (from + 4 > top.length) continue;
    const a = top[from + 3];
    for (let c = 0; c < 3; c++) px[at * 4 + c] = Math.floor((px[at * 4 + c] * (255 - a) + top[from + c] * a + 127) / 255);
  }
  return encodePng(w, h, px);
}
