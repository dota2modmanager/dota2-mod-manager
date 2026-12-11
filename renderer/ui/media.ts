/* Where a preview lives and how it is drawn. The catalog stores previews as repo-relative
 * paths, absolute links, or nothing at all, and each of those has to end up as one tag. */
import { RAW_BASE, MIRROR_BASE } from '../core/constants.ts';
export function previewUrl(categoryId: string, preview: string): string;
export function previewUrl(categoryId: string, preview: string | null | undefined): string | null;
export function previewUrl(categoryId: string, preview: string | null | undefined): string | null {
  if (!preview) return null;
  // a picture carried in the record itself (an adopted file, the pumpkin's prize) is its own address
  if (/^(https?:\/\/|data:image\/)/i.test(preview)) return preview;
  if (preview.startsWith('assets/previews/')) return `${RAW_BASE}/${preview.split('/').map(encodeURIComponent).join('/')}`;
  return `${RAW_BASE}/assets/previews/${encodeURIComponent(categoryId)}/${encodeURIComponent(preview)}`;
}

/** How wide a picture drawn as a category tile is asked for, and one drawn as a row's or a
 *  preset's thumbnail (about 76x47 on screen): the app keeps a copy each size
 *  (preview_cache.rs, get_small), and the mirror and GitHub ignore the query. Mod previews are
 *  854x480 and up to 4619x2598, and every one was decoded whole for a box a few dozen pixels
 *  wide: twelve of them arriving together held the Presets screen for 68 ms. */
export const TILE_WIDTH = 480;
export const THUMB_WIDTH = 160;

/** A catalog picture's address asking for its copy `width` wide; anything else is left as it
 *  is: a clip or a sound, and a picture from anywhere but the catalog, which only the catalog's
 *  own store knows how to shrink. */
export function sized(url: string | null, width: number): string | null {
  if (!url || isMedia(url) || !url.startsWith(`${RAW_BASE}/assets/previews/`)) return url;
  return `${url}${url.includes('?') ? '&' : '?'}w=${width}`;
}

export const tileSized = (url: string | null): string | null => sized(url, TILE_WIDTH);
export const thumbSized = (url: string | null): string | null => sized(url, THUMB_WIDTH);

/**
 * The same address on the mirror, or null when the picture did not come from the catalog.
 *
 * Only rewrites what raw.githubusercontent was serving. A preview that already carries an
 * absolute link belongs to whoever wrote it, and pointing that at our bucket would ask for a
 * file nobody ever put there.
 */
export function mirrorOf(url: unknown): string | null {
  return typeof url === 'string' && url.startsWith(`${RAW_BASE}/`)
    ? `${MIRROR_BASE}/${url.slice(RAW_BASE.length + 1)}`
    : null;
}

export function isVideo(src: string | null | undefined): boolean { return /\.(mp4|webm)$/i.test(src || ''); }
export function isAudio(src: string | null | undefined): boolean { return /\.(mp3|wav|ogg)$/i.test(src || ''); }
export function isMedia(src: string | null | undefined): boolean { return isVideo(src) || isAudio(src); }

/**
 * The address a picture or clip starts from. The main process answers for catalog pictures
 * (crates/mm-core/src/catalog/preview_cache.rs) but a clip has to stream, so the window asks for it itself, and it asks
 * the mirror first: a blocked GitHub hangs instead of failing, and nothing here would move on.
 */
export function firstSrc<T extends string | null>(url: T): T | string {
  return (isVideo(url) && mirrorOf(url)) || url;
}

/** Where to ask next once `src` has failed for `url`, or null when nobody else has it. */
export function spareSrc(src: string, url: string | null): string | null {
  if (src === url) return isVideo(url) ? null : mirrorOf(url);
  return src === firstSrc(url) ? url : null;
}

// resolve a repo-relative or absolute link to a full URL
export function resolveUrl(url: string | null | undefined): string | null {
  if (!url) return null;
  if (/^https?:\/\//i.test(url)) return url;
  return `${RAW_BASE}/${url.split('/').map(encodeURIComponent).join('/')}`;
}

/**
 * What to do when a picture does not arrive.
 *
 * Until now: nothing. A preview that failed left the browser's own empty box, so somebody
 * behind a blocked GitHub saw a catalog full of grey rectangles and no reason for any of it -
 * the app looked broken while working perfectly. Two things happen instead.
 *
 * The picture is asked for again from the mirror, which is the same file from a host that is
 * not GitHub. If that fails too, the tile gets the placeholder it would have had if the mod
 * carried no picture at all, which at least reads as deliberate.
 *
 * And after a handful of them, the user is told once. Not per picture: a hundred toasts is
 * the same silence with more noise in it.
 *
 * One listener in the capture phase, because error events from an <img> do not bubble and a
 * strict CSP has no room for an onerror attribute.
 *
 * onTrouble is called once when pictures keep failing.
 */
let failures = 0;
let told = false;
let trouble: () => void = () => {};

/** Counts a picture that failed from both hosts, and tells the user once after a handful. A
 *  picture drawn by React (catalog/card/Media.tsx) retries and gives up on its own, then calls
 *  this, because the listener below must not swap out an element React owns. */
export function mediaGaveUp(): void {
  failures += 1;
  if (failures >= 3 && !told) {
    told = true;
    trouble();
  }
}

/** Whether React drew this element, and so is the only one that may replace it (ui/Picture.tsx).
 *  React marks the nodes it manages with a property of its own; data-owned is the explicit form. */
export function reactOwns(el: Element): boolean {
  return (el as HTMLElement).dataset?.owned === 'react' || Object.keys(el).some((k) => k.startsWith('__reactFiber$'));
}

export function watchMedia(onTrouble: () => void = () => {}): void {
  trouble = onTrouble;
  document.addEventListener('error', (e) => {
    const el = e.target;
    if (!(el instanceof HTMLImageElement) && !(el instanceof HTMLVideoElement)) return;
    if (el.dataset.mediaGaveUp || reactOwns(el)) return;

    const spare = el.dataset.mediaRetried ? null : mirrorOf(el.currentSrc || el.src);
    if (spare) {
      el.dataset.mediaRetried = '1';
      el.src = spare;
      return;
    }

    el.dataset.mediaGaveUp = '1';
    const box = document.createElement('div');
    // the picture's own classes stay: they are what gave it its size where it sat
    box.className = [el.className, 'noimg'].filter(Boolean).join(' ');
    const icon = document.createElement('span');
    icon.className = 'ms';
    icon.textContent = 'image_not_supported';
    box.appendChild(icon);
    el.replaceWith(box);
    mediaGaveUp();
  }, true);
}
