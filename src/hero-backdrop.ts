/* The backdrop behind a hero on the game's hero page, for the 3D preview (main's
 * models/hero_backdrop.rs): not part of the 3D scene but 2D panels under it, styled per hero in
 * panorama/styles/hero_loadout_background_images (the compiled .vcss_c keeps the stylesheet's text).
 * A container with a top-to-bottom gradient, over it a painted picture (a 4K JPEG inside a .vtex_c)
 * washed with a colour and shown at 0.3, and dark edges. The window composes them
 * (renderer/catalog/preview3d/backdrop.ts) and keeps a small copy of the picture it made.
 */
import fs from 'node:fs';
import path from 'node:path';
import type { StageBackdrop } from '../renderer/api/preview3d.ts';

/** The stylesheet, in pak01. */
export const STYLE = 'panorama/styles/hero_loadout_background_images.vcss_c';
/** The picture's opacity on the hero page (dashboard_page_hero_new_v2.css #HeroLoadoutBackgroundImage). */
const OPACITY = 0.3;

type Rgba = [number, number, number, number];

/** "#163b39" or "#163b39ff" as 0-255 numbers. */
function hex(s: string): Rgba | null {
  const m = /^#([0-9a-f]{6}|[0-9a-f]{8})$/i.exec(s.trim());
  if (!m) return null;
  const n = (i: number) => parseInt(m[1].slice(i, i + 2), 16);
  return [n(0), n(2), n(4), m[1].length === 8 ? n(6) : 255];
}

/** The rules of a stylesheet: [selector, body], with what came before a selector on its line (an @define) left out. */
function rules(css: string): [string, string][] {
  return css.split('}').flatMap((chunk) => {
    const at = chunk.indexOf('{');
    if (at < 0) return [];
    const sel = chunk.slice(0, at).split(';').pop()!;
    return [[sel.split(/\s+/).filter(Boolean).join(' '), chunk.slice(at + 1)] as [string, string]];
  });
}

/** A property's value in a rule body. */
function prop(body: string, name: string): string | null {
  for (const p of body.split(';')) {
    const at = p.indexOf(':');
    if (at >= 0 && p.slice(0, at).trim() === name) return p.slice(at + 1).trim();
  }
  return null;
}

/** A colour as the sheet writes it: "#rrggbb", or a name it @defines; "&66" after it is its alpha. */
function colour(v: string, css: string): Rgba | null {
  const [name, alphaText] = v.includes('&') ? [v.slice(0, v.indexOf('&')).trim(), v.slice(v.indexOf('&') + 1).trim()] : [v.trim(), null];
  let c = hex(name);
  if (!c) {
    for (const line of css.split(';')) {
      const rest = line.trim();
      if (!rest.startsWith('@define ')) continue;
      const kv = rest.slice('@define '.length), at = kv.indexOf(':');
      if (at >= 0 && kv.slice(0, at).trim() === name) { c = hex(kv.slice(at + 1)); break; }
    }
  }
  if (!c) return null;
  const alpha = alphaText !== null && /^[0-9a-f]{1,2}$/i.test(alphaText) ? parseInt(alphaText, 16) : null;
  if (alpha !== null) c[3] = alpha;
  return c;
}

/** The backdrop of a hero (`npc_dota_hero_tidehunter` or `tidehunter`) from the stylesheet's text;
 *  null when the sheet says nothing of it. */
export function backdrop(css: string, hero: string): StageBackdrop | null {
  const short = hero.replace(/^npc_dota_hero_/, '');
  const container = '#HeroLoadoutBackgroundImageContainer';
  const mine = (sel: string, tail: string) => sel.split(',').some((s) => s.trim() === `.${short} ${container}${tail}`);
  let top: Rgba | null = null, bottom: Rgba | null = null, image: string | null = null, wash: Rgba | null = null, opacity = OPACITY;
  for (const [sel, body] of rules(css)) {
    if (mine(sel, '')) {
      const g = prop(body, 'background-color');
      if (g) {
        const stops = ['from(', 'to('].map((k) => { const r = g.split(k)[1]; return r === undefined ? null : colour(r.split(')')[0], css); }).filter((c): c is Rgba => !!c);
        if (stops.length === 2) [top, bottom] = stops;
      }
    } else if (mine(sel, ' #HeroLoadoutBackgroundImage')) {
      const u = prop(body, 'background-image');
      const p = u?.split('"')[1];
      if (p?.startsWith('s2r://')) {
        const file = `${p.slice('s2r://'.length)}_c`;
        image = file.startsWith('panorama/images/') && file.endsWith('.vtex_c') ? file : null;
      }
      const w = prop(body, 'wash-color');
      if (w) wash = colour(w, css);
      const o = Number(prop(body, 'opacity'));
      if (prop(body, 'opacity') !== null && Number.isFinite(o)) opacity = o;
    }
  }
  if (!top && !image) return null;
  const rgb = (c: Rgba | null) => (c ? [c[0], c[1], c[2]] as [number, number, number] : null);
  return { top: rgb(top), bottom: rgb(bottom), image, wash: wash ? [wash[0], wash[1], wash[2], Math.round((wash[3] / 255) * 1000) / 1000] : null, opacity };
}

/** A hero's backdrop out of the game's files (`read` takes a pak01 path). */
export function backdropOf(read: (p: string) => Buffer | null, hero: string): StageBackdrop | null {
  const b = read(STYLE);
  return b ? backdrop(b.toString('latin1'), hero) : null;
}

/** The JPEG a .vtex_c carries (the loadout backgrounds are kept that way), or null. */
export function jpegFromVtex(buf: Buffer): Buffer | null {
  if (buf.length < 4) return null;
  const jpeg = buf.subarray(buf.readUInt32LE(0));
  const ok = jpeg.length >= 5 && jpeg[0] === 0xff && jpeg[1] === 0xd8 && jpeg[2] === 0xff && jpeg[jpeg.length - 2] === 0xff && jpeg[jpeg.length - 1] === 0xd9;
  return ok ? jpeg : null;
}

/** Where the window's small copy of a backdrop picture is kept; null for a name that is not one. */
export function keptPath(userData: string, image: string): string | null {
  const name = String(image).split('/').pop()!;
  if (!name.endsWith('.vtex_c')) return null;
  const stem = name.slice(0, -'.vtex_c'.length);
  return /^\w+$/.test(stem) ? path.join(userData, 'preview-backdrops', `${stem}.webp`) : null;
}

/** The picture the window kept before, as a data URI, or the game's JPEG for it to shrink; null for neither. */
export function backdropPicture(userData: string, image: string, read: (p: string) => Buffer | null): { kept: string } | { jpeg: Buffer } | null {
  const kept = keptPath(userData, image);
  if (!kept) return null;
  try { return { kept: `data:image/webp;base64,${fs.readFileSync(kept).toString('base64')}` }; } catch { /* not made yet */ }
  const file = read(image);
  const jpeg = file && jpegFromVtex(file);
  return jpeg ? { jpeg } : null;
}

/** Keep the small copy the window made of a backdrop picture: a WebP. */
export function keepBackdrop(userData: string, image: string, webp: Uint8Array): void {
  const kept = keptPath(userData, image);
  if (!kept) throw new Error('not a backdrop');
  const b = Buffer.from(webp);
  if (b.subarray(0, 4).toString('latin1') !== 'RIFF') throw new Error('not a webp');
  fs.mkdirSync(path.dirname(kept), { recursive: true });
  fs.writeFileSync(kept, b);
}
