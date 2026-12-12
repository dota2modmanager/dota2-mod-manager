/* The arithmetic of the smooth wheel (ui/smooth-scroll.ts), apart from the page so it can be
 * tested without one. */

/** How long the glide takes to close most of the way to where the wheel asked, ms: the scroll
 *  closes 63% of what is left every TAU_MS, whatever the screen's refresh rate. 80 ms keeps the
 *  glide soft but over in about a third of a second, so a button under the pointer is not left
 *  sliding away from the click. */
export const TAU_MS = 80;
/** Closer than this to the target, px, the glide lands on it and stops. */
export const LAND_PX = 1;

/** One frame of the glide: where the scroll stands `dt` ms after `current`, heading for `target`. */
export function glide(current: number, target: number, dt: number, tau = TAU_MS): number {
  const left = target - current;
  if (Math.abs(left) <= LAND_PX) return target;
  const next = current + left * (1 - Math.exp(-Math.max(0, dt) / tau));
  return Math.abs(target - next) <= LAND_PX ? target : next;
}

/** A wheel event's vertical move in pixels: lines are 16 px, a page is the box's height. */
export function wheelPixels(deltaY: number, deltaMode: number, pageHeight: number): number {
  return deltaMode === 1 ? deltaY * 16 : deltaMode === 2 ? deltaY * pageHeight : deltaY;
}

/* A touchpad already glides: Windows sends its moves as a stream of small pixel steps with their
 * own momentum, and smoothing them again makes the page trail behind the fingers. A mouse wheel
 * comes in whole notches. The pixel size of a notch is no help (WebView2 divides it by the page
 * zoom, so 100 px becomes 90.9 at 110%), but the old wheelDelta counts notches as 120 each, zoom
 * or not, and a touchpad step is almost never a whole number of them. Line and page steps are
 * always a wheel. */
export function isWheelNotch(deltaY: number, deltaMode: number, wheelDeltaY: number): boolean {
  if (deltaMode !== 0) return true;
  if (!wheelDeltaY) return Math.abs(deltaY) >= 50;
  return wheelDeltaY % 120 === 0;
}

/** Where a new notch puts the target: added to the one still being glided to, kept inside the box. */
export function retarget(target: number, by: number, max: number): number {
  return Math.min(Math.max(target + by, 0), Math.max(0, max));
}
