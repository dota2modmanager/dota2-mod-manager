/* Motion between one screen of the window and the next.
 *
 * The new screen rises into place: its pane fades in from a few pixels down, on the compositor,
 * while the page stays live under the pointer.
 *
 * It used to be the browser's view transition: a picture of the whole window before and after,
 * animated one into the other. Each change cost 60-120 ms of the page's thread on a slow machine
 * (the two pictures, the forced style and layout around them, tools/dev/perf-stress.mjs,
 * 2026-12-11), and while the pictures were on show every press and wheel tick landed on the page
 * root: a tab or a category pressed then was replayed by hand, anything else (a card, a button)
 * was lost. Users read that as "buttons sometimes do not work". Animating the pane itself costs a
 * layer and nothing else, and a press during it goes where it was aimed.
 *
 * A screen change is armed here by the router and spent by whichever screen paints next, so the
 * entrance plays on the paint that puts the new markup up, not on an empty pane waiting for data.
 * Redrawing a screen in place (toggling a mod, ticking a row) deliberately gets nothing: motion
 * there reads as a flicker.
 */

const stillness = window.matchMedia('(prefers-reduced-motion: reduce)');

// The router says a screen change is coming; the next paint spends it.
let armed = false;
// Screens keep their own element, so somebody has to put the new one on screen. Doing it at
// switch time would show an empty screen for as long as the fetch takes, so it rides along with
// the paint instead and lands in the same frame as the markup.
let swap: (() => void) | null = null;
let entering: Animation | null = null;

/**
 * Called by the router when the user asked for a different screen.
 * @param showPane swap the visible screen; runs first, with the paint
 */
export function screenChanging(showPane?: () => void): void {
  armed = true;
  swap = showPane || null;
}

const ms = (token: string, fallback: number): number => {
  const v = parseFloat(getComputedStyle(document.documentElement).getPropertyValue(token));
  return Number.isFinite(v) ? v : fallback;
};

/** The screen on show rises into place. */
function enter(): void {
  const pane = document.querySelector<HTMLElement>('#view-root > .view-pane:not([hidden])');
  if (!pane) return;
  entering?.cancel();
  entering = pane.animate(
    [{ opacity: 0, transform: 'translateY(10px)' }, { opacity: 1, transform: 'none' }],
    { duration: ms('--dur-base', 200), easing: 'cubic-bezier(0.16, 1, 0.3, 1)' },
  );
  const a = entering;
  a.finished.catch(() => {}).finally(() => { if (entering === a) entering = null; });
}

/**
 * Run a DOM update, with the new screen's entrance if it is the paint of a screen change.
 * The markup is on the page when this returns; the promise is kept for the callers that await it.
 *
 * @param update writes the new markup; must be synchronous
 */
export function paint(update: () => void): Promise<void> {
  const wanted = armed;
  const showPane = swap;
  armed = false;
  swap = null;
  if (showPane) showPane();
  update();
  if (wanted && !stillness.matches) enter();
  return Promise.resolve();
}

/** The nearest element under a point that can scroll up or down. */
export function scrollerAt(x: number, y: number): HTMLElement | null {
  for (let el = document.elementFromPoint(x, y); el instanceof HTMLElement; el = el.parentElement) {
    if (el.scrollHeight > el.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(el).overflowY)) return el;
  }
  return null;
}

/* A mod's window used to grow out of the card it was clicked on, as one named box the
   browser moved and resized. It was one movement on paper and two on screen: the picture
   travelled across the window while the frame did something else, and no amount of matching
   the curves fixed the impression. The window now opens where windows open and the picture
   arrives inside it - plain CSS, see the top of modal.css for the clock. */

/** Whether a screen's entrance is playing right now (ui/scroll-watch.ts reports it). */
export const transitioning = (): boolean => entering !== null;
