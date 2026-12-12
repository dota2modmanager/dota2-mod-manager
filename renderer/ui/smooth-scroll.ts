/* The mouse wheel glides instead of stepping.
 *
 * A notch of the wheel used to move a pane 100 px at once, in a short jump. Here each notch moves
 * where the pane is headed, and the pane glides there over the next few frames, slowing as it
 * arrives (smooth-scroll-math.ts glide). Notches that come quickly add up, so a fast spin runs on
 * smoothly instead of in steps.
 *
 * Left to the browser, as it was:
 * - a touchpad, which glides on its own (smooth-scroll-math.ts isWheelNotch);
 * - Ctrl + wheel (the zoom, ui/chrome.ts), Shift + wheel and sideways moves;
 * - a wheel something else has taken (the 3D preview zooms on it, the tab strip scrolls sideways):
 *   this listens last, on the window, and steps aside when the event was already taken;
 * - less motion asked for by the system, or the lite look (data-gfx="lite").
 *
 * The pane under the pointer scrolls, or the nearest one around it with room in that direction,
 * as the browser chains a wheel; a pane that keeps its scroll to itself (overscroll-behavior other
 * than auto) is not passed over. Anything else that moves a pane while it glides (its scrollbar
 * dragged, a key, the library's drag scrolling at the edge, a jump to a section) wins: the glide
 * sees the pane is not where it left it and lets go. */
import { glide, isWheelNotch, retarget, wheelPixels } from './smooth-scroll-math.ts';

interface Glide {
  /** where the wheel has asked the pane to be */
  target: number;
  /** where the glide is, fractions of a pixel included */
  at: number;
  /** what the glide last wrote, to tell its own moves from anyone else's */
  wrote: number;
  last: number;
  raf: number;
}
const glides = new Map<HTMLElement, Glide>();

const stillness = (): boolean =>
  document.documentElement.dataset.gfx === 'lite' || window.matchMedia('(prefers-reduced-motion: reduce)').matches;

const scrollsY = (el: HTMLElement): boolean => {
  if (el.scrollHeight <= el.clientHeight + 1) return false;
  const o = getComputedStyle(el).overflowY;
  return o === 'auto' || o === 'scroll' || (o === 'overlay');
};

/** The pane this move scrolls: the nearest around `from` with room that way, or null for the browser. */
function paneFor(from: Element | null, dy: number): HTMLElement | null {
  for (let el = from; el instanceof HTMLElement; el = el.parentElement) {
    if (!scrollsY(el)) continue;
    const g = glides.get(el);
    const top = g ? g.target : el.scrollTop;
    const max = el.scrollHeight - el.clientHeight;
    if (dy < 0 ? top > 0.5 : top < max - 0.5) return el;
    // at its end: the browser would pass the wheel on, unless the pane says not to
    if (getComputedStyle(el).overscrollBehaviorY !== 'auto') return null;
  }
  return null;
}

function stop(el: HTMLElement): void {
  const g = glides.get(el);
  if (g) cancelAnimationFrame(g.raf);
  glides.delete(el);
}

function frame(el: HTMLElement, now: number): void {
  const g = glides.get(el);
  if (!g) return;
  // moved by something else since the last frame: that move stands, the glide is over
  if (!el.isConnected || Math.abs(el.scrollTop - g.wrote) > 1.5) { stop(el); return; }
  // the list may have grown or shrunk under the glide (rows drawn near the screen, ui/windowed.ts)
  const max = Math.max(0, el.scrollHeight - el.clientHeight);
  g.target = Math.min(g.target, max);
  g.at = glide(g.at, g.target, now - g.last);
  g.last = now;
  el.scrollTo({ top: g.at, behavior: 'instant' });
  g.wrote = el.scrollTop;
  if (g.at === g.target) { glides.delete(el); return; }
  g.raf = requestAnimationFrame((t) => frame(el, t));
}

function onWheel(e: WheelEvent): void {
  if (e.defaultPrevented || e.ctrlKey || e.shiftKey || e.altKey || !e.deltaY) return;
  if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
  // wheelDeltaY is old and not in the types, but every Chromium has it
  const notches = (e as WheelEvent & { wheelDeltaY?: number }).wheelDeltaY ?? 0;
  if (!isWheelNotch(e.deltaY, e.deltaMode, notches) || stillness()) return;
  const el = paneFor(e.target instanceof Element ? e.target : null, e.deltaY);
  if (!el) return;
  e.preventDefault();
  const max = el.scrollHeight - el.clientHeight;
  const by = wheelPixels(e.deltaY, e.deltaMode, el.clientHeight);
  const g = glides.get(el);
  if (g) { g.target = retarget(g.target, by, max); return; }
  const now = performance.now();
  const at = el.scrollTop;
  glides.set(el, { target: retarget(at, by, max), at, wrote: at, last: now, raf: requestAnimationFrame((t) => frame(el, t)) });
}

/** A press on the page ends every glide where it stands, so the button under the pointer is the one
 that was pressed and the click lands on it, not on whatever slid under it. */
function onPress(): void {
  for (const el of [...glides.keys()]) stop(el);
}

if (typeof window !== 'undefined') {
  window.addEventListener('wheel', onWheel, { passive: false });
  window.addEventListener('pointerdown', onPress, { capture: true, passive: true });
}
