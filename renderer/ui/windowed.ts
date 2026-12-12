/* A long list drawn only around the part of it that is on screen.
 *
 * Drawing a list a page at a time (ui/growing.ts, issue #358) kept the first screen quick, but a
 * list only ever grew: scrolled to its end, Heroes had all six hundred cards in the page again,
 * each compared by React on every chip, star and install, and each a box the browser kept. Now
 * only the rows within a screen or so of the visible part are drawn, and a spacer as tall as the
 * rest stands in for them above and below, so the scrollbar is as long as the whole list.
 *
 * A row's height is measured once it has been drawn and remembered by its key; one never drawn
 * is taken to be as tall as the others of its kind. The spacers carry the whole length
 * (data-total), like the marker they replace, for whatever counts the list by it.
 *
 * Heights come from offsetTop and offsetHeight, never the bounding box: rows are moved with
 * transforms (Motion's layout travel, library/drag.ts), and a measure taken mid-move would be
 * remembered as the row's place. So the list's box has to be the rows' offsetParent. */
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { covers, offsetsOf, rangeAt, segments, spacerHeight, type Segment, type Span } from './windowing.ts';
import { scroller } from './growing.ts';

export interface WindowOptions {
  /** one per row: a height measured on a row stays with it when the rows around it change */
  keys: readonly string[];
  /** rows of one kind share a guess until they are measured */
  kindOf: (i: number) => string;
  /** the height of a row of this kind before any of them has been measured */
  guess: (kind: string) => number;
  /** which row a child of the list belongs to, from the row of the child before it; null for a
   *  spacer or anything else that is not a row */
  rowOf: (el: HTMLElement, prev: number | null) => number | null;
  /** rows drawn wherever the window is */
  keep?: readonly number[];
  /** while true the window only grows: a row being dragged, and the rows it has shifted, stay */
  hold?: boolean;
  /** rows drawn before the list has been measured: the first paint, and the tests */
  first: number;
  /** another list (another category, another search): its top rows until it is measured */
  resetKey: unknown;
  /** told about the list each time it is measured, for what the rows depend on (a grid's
   *  columns); false when that has just changed, and the rows drawn are not the ones in the page */
  onMeasure?: (list: HTMLElement) => boolean;
}

export interface Windowed {
  /** the rows in order, cut into runs that are drawn and runs a spacer stands in for */
  segs: Segment[];
  /** how tall the spacer for a run of rows is */
  spacer: (s: Span) => number;
  /** the rows as they stand now: where each starts from the first row's top, the gap between
   *  them, and where the first row stands in the list's own box */
  geometry: () => { off: Float64Array; gap: number; origin: number };
}

const same = (a: Span | null, b: Span) => a !== null && a.start === b.start && a.end === b.end;

/* A screen not on show (.view-pane[hidden] is content-visibility: hidden) has nothing to measure:
 * what its rows would say there is not what they are. */
const shown = (el: HTMLElement) => (typeof el.checkVisibility === 'function' ? el.checkVisibility() : el.getClientRects().length > 0);

export function useWindowed(getList: () => HTMLElement | null, o: WindowOptions): Windowed {
  const n = o.keys.length;
  const sizes = useRef(new Map<string, { size: number; kind: string }>());
  const [ver, setVer] = useState(0);
  const [gap, setGap] = useState(0);
  const [span, setSpan] = useState<Span | null>(null);
  const [reset, setReset] = useState(o.resetKey);
  if (reset !== o.resetKey) { setReset(o.resetKey); setSpan(null); }

  const off = useMemo(() => {
    const avg = new Map<string, [number, number]>();
    for (const v of sizes.current.values()) {
      const a = avg.get(v.kind) ?? [0, 0];
      a[0] += v.size; a[1] += 1;
      avg.set(v.kind, a);
    }
    const guess = new Map<string, number>();
    const est = (k: string) => {
      let g = guess.get(k);
      if (g === undefined) { const a = avg.get(k); g = a ? a[0] / a[1] : o.guess(k); guess.set(k, g); }
      return g;
    };
    const s = new Float64Array(n);
    for (let i = 0; i < n; i++) s[i] = sizes.current.get(o.keys[i])?.size ?? est(o.kindOf(i));
    return offsetsOf(s, gap);
    // ver: a row measured anew; kindOf and guess are read fresh, keys already say what changed
  }, [o.keys, ver, gap]);

  const spans: Span[] = [span ?? { start: 0, end: o.first }];
  for (const k of o.keep ?? []) spans.push({ start: k, end: k + 1 });
  const segs = segments(n, spans);

  // what the listeners and the measure read: this render's, not the one they were bound in
  const live = useRef({ o, off, gap, segs, getList, origin: 0 });
  const held = Boolean(o.hold);
  live.current = { ...live.current, o, off, gap, segs, getList };

  const measure = useCallback(() => {
    const L = live.current;
    const list = L.getList();
    if (!list || !shown(list)) return;
    // rows cut for a guessed number of columns would be measured two lines tall, and that guess
    // would stay in the average for every row not yet seen
    if (L.o.onMeasure && !L.o.onMeasure(list)) return;
    const g = parseFloat(getComputedStyle(list).rowGap) || 0;
    const drawn = (r: number) => L.segs.some((s) => s.drawn && r >= s.start && r < s.end);
    const tops = new Map<number, number>();
    const bottoms = new Map<number, number>();
    let prev: number | null = null;
    for (const c of list.children) {
      if (!(c instanceof HTMLElement)) continue;
      const r = L.o.rowOf(c, prev);
      prev = r;
      // a row already out of the window but still on its way out is not measured: it has no box
      if (r === null || r >= L.o.keys.length || !drawn(r) || !c.offsetParent) continue;
      const cs = getComputedStyle(c);
      const t = c.offsetTop - (parseFloat(cs.marginTop) || 0);
      const b = c.offsetTop + c.offsetHeight + (parseFloat(cs.marginBottom) || 0);
      tops.set(r, Math.min(tops.get(r) ?? t, t));
      bottoms.set(r, Math.max(bottoms.get(r) ?? b, b));
    }
    let first = Infinity;
    let changed = false;
    for (const [r, t] of tops) {
      if (r < first) first = r;
      const key = L.o.keys[r];
      const size = (bottoms.get(r) as number) - t;
      const had = sizes.current.get(key);
      if (!had || Math.abs(had.size - size) > 0.5) { sizes.current.set(key, { size, kind: L.o.kindOf(r) }); changed = true; }
    }
    // the rows above the first drawn one are a spacer drawn from these same offsets
    if (first !== Infinity) L.origin = (tops.get(first) as number) - L.off[first];
    if (g !== L.gap) setGap(g);
    if (changed) setVer((v) => v + 1);
  }, []);

  const update = useCallback((force: boolean) => {
    const L = live.current;
    const list = L.getList();
    if (!list || !shown(list)) return;
    const sc = scroller(list);
    const h = sc ? sc.clientHeight : window.innerHeight;
    const y = (sc ? sc.getBoundingClientRect().top : 0) - list.getBoundingClientRect().top - L.origin;
    const over = Math.max(600, h);
    // a window already reaching half the margin past both edges is kept: a scroll redraws once
    // every few rows rather than on every one
    const need = rangeAt(L.off, y - over / 2, y + h + over / 2);
    setSpan((cur) => {
      if (!force && cur && covers(cur, need)) return cur;
      let next = rangeAt(L.off, y - over, y + h + over);
      if (L.o.hold && cur) next = { start: Math.min(cur.start, next.start), end: Math.max(cur.end, next.end) };
      return same(cur, next) ? cur : next;
    });
  }, []);

  useLayoutEffect(() => { measure(); });
  // and once more when a hold lets go, to give back what it kept
  useLayoutEffect(() => { update(true); }, [off, held, update]);

  // the scroll, the window's size, and the list's own size (a pack folding open, a narrower window)
  const bound = useRef<{ el: HTMLElement; off: () => void } | null>(null);
  useEffect(() => {
    const el = getList();
    if (bound.current?.el === el) return;
    bound.current?.off();
    bound.current = null;
    if (!el) return;
    const sc: HTMLElement | Window = scroller(el) ?? window;
    let raf = 0;
    const onScroll = () => { if (!raf) raf = requestAnimationFrame(() => { raf = 0; update(false); }); };
    const ro = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(() => { measure(); update(true); });
    // a screen shown again (core/router.ts) may come back to the scroll it left with no scroll event
    const onView = () => requestAnimationFrame(() => { measure(); update(true); });
    sc.addEventListener('scroll', onScroll, { passive: true });
    window.addEventListener('resize', onScroll);
    document.addEventListener('mm:view', onView);
    ro?.observe(el);
    bound.current = {
      el,
      off: () => {
        sc.removeEventListener('scroll', onScroll);
        window.removeEventListener('resize', onScroll);
        document.removeEventListener('mm:view', onView);
        ro?.disconnect();
        cancelAnimationFrame(raf);
      },
    };
  });
  useEffect(() => () => { bound.current?.off(); bound.current = null; }, []);

  const spacer = useCallback((s: Span) => spacerHeight(off, s, gap), [off, gap]);
  const geometry = useCallback(() => ({ off: live.current.off, gap: live.current.gap, origin: live.current.origin }), []);
  return { segs, spacer, geometry };
}
