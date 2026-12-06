/* A watch on the wheel, for issue #330: now and then a pane stops scrolling although its
 * scrollbar says there is more below, and it has not been caught on a machine that could look
 * inside. When a few ticks in a row leave a pane that has room exactly where it was, the window
 * writes what it sees into the app's log (diag:rendererError), so the next report that says
 * "scrolling broke" carries the state it broke in: the pane, its sizes, the zoom, what was under
 * the pointer, whether a screen change was on show. Once a minute at most.
 *
 * The first such report from a machine that could look (2026-11-04) showed the wheel reaching the
 * main pane with 1580 px still below, no screen change and no dialog: nothing of ours held it, the
 * browser just did not move. Clicking around let it go. For a while the watch scrolled the pane
 * itself from the second stuck tick on; that swallowed the first tick and then jumped a whole
 * tick at a time, and it felt like somebody else had the wheel. The cause it was covering for is
 * fixed where it lived: the content zoom sat on #main, the box that scrolls (base.css), and the
 * pictures arrived as data URIs that stalled the page mid-scroll (src-tauri/src/icons.rs). The
 * watch reports, so a stuck pane that is still out there shows up in the log, and after three stuck ticks in a row it scrolls the pane by what the wheel asked for, so the page is never left dead. A tick
 * something took on purpose (the 3D preview zooms on it) is left alone. */
import { scrollerAt, transitioning } from './transitions.ts';
import { stuck, type Tick } from '../core/scroll-stuck.ts';

const IN_A_ROW = 3;
const QUIET_MS = 60_000;
let streak = 0;
let said = 0;

/** A short name for an element in the log: tag, id and first class. */
const nameOf = (el: Element | null): string =>
  el ? `${el.tagName.toLowerCase()}${el.id ? `#${el.id}` : ''}${el.classList[0] ? `.${el.classList[0]}` : ''}` : 'none';

function report(pane: HTMLElement, tick: Tick, e: WheelEvent): void {
  const style = getComputedStyle(pane);
  const state = {
    pane: nameOf(pane), under: nameOf(document.elementFromPoint(e.clientX, e.clientY)), target: nameOf(e.target as Element),
    scrollTop: Math.round(tick.after), scrollHeight: pane.scrollHeight, clientHeight: pane.clientHeight, max: tick.max,
    overflowY: style.overflowY, zoom: style.zoom, contentZoom: document.documentElement.style.getPropertyValue('--content-zoom') || '1',
    window: `${innerWidth}x${innerHeight}@${devicePixelRatio}`, screenChange: transitioning(),
    view: document.querySelector('.view-pane:not([hidden])')?.id || '', modal: Boolean(document.querySelector('.overlay:not(.hidden)')),
  };
  window.api.diag.reportError(`scroll stuck (#330): ${JSON.stringify(state)}`);
}

document.addEventListener('wheel', (e) => {
  if (e.ctrlKey || !e.deltaY) return;
  const pane = scrollerAt(e.clientX, e.clientY);
  if (!pane) return;
  const before = pane.scrollTop;
  // the browser scrolls after the event; two frames is when it has
  requestAnimationFrame(() => requestAnimationFrame(() => {
    const tick = { dy: e.deltaY, before, after: pane.scrollTop, max: pane.scrollHeight - pane.clientHeight };
    streak = !e.defaultPrevented && stuck(tick) ? streak + 1 : 0;
    // Still stuck after a few ticks: the browser has lost this scroller (settings stopped below
    // "Game" until something was clicked). This tick demonstrably moved nothing, so moving the
    // pane by what it asked for cannot double up; a pane that works never gets here.
    if (streak >= IN_A_ROW) {
      const px = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? pane.clientHeight : 1;
      pane.scrollBy({ top: e.deltaY * px, behavior: 'instant' });
    }
    if (streak < IN_A_ROW || Date.now() - said < QUIET_MS) return;
    said = Date.now();
    report(pane, tick, e);
  }));
}, { capture: true, passive: true });
