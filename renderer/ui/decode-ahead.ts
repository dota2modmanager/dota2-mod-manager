/* Pictures decoded before they are scrolled to.
 *
 * A picture is decoded when it is first painted, and an <img> that arrives while the page scrolls
 * is painted on a frame of that scroll: on the catalog's front page the first pass down held
 * frames for up to 100 ms while the category pictures decoded (measured 2026-12-11). Here each
 * one is decoded in turn while the wheel is still, so the frame that shows it has nothing left
 * to do. One at a time, so the page never has more than one picture's work in hand. */
import { scrollIdle } from './scroll-idle.ts';

/** Decodes the pictures under `root` one by one during pauses in scrolling; stops when `alive` says so. */
export async function decodeAhead(root: HTMLElement, alive: () => boolean): Promise<void> {
  for (const img of root.querySelectorAll('img')) {
    await scrollIdle(150, 2000);
    if (!alive()) return;
    // decode() fetches what has not arrived yet and resolves once the picture is ready to draw
    try { await img.decode(); } catch { /* a broken picture is Media's to deal with (catalog/card/Media.tsx) */ }
  }
}
