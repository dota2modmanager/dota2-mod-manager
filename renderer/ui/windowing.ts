/* The arithmetic of a list drawn only where it is seen (ui/windowed.ts): where each row starts,
 * which rows a stretch of the page covers, and what is drawn and what stands in for the rest.
 * Plain numbers, no page, so it is tested on its own. */

/** Rows [start, end). */
export interface Span { start: number; end: number }

/** A run of rows that is drawn, or one that a single spacer of the same height stands in for. */
export interface Segment extends Span { drawn: boolean }

/**
 * Where each row starts, from the top of the first: off[i], and off[n] one gap past the last
 * row's end. A row's share of the list is its height and the gap after it.
 */
export function offsetsOf(sizes: ArrayLike<number>, gap: number): Float64Array {
  const off = new Float64Array(sizes.length + 1);
  for (let i = 0; i < sizes.length; i++) off[i + 1] = off[i] + sizes[i] + gap;
  return off;
}

/** The rows any part of which lies between top and bottom (in the list's own coordinates). */
export function rangeAt(off: ArrayLike<number>, top: number, bottom: number): Span {
  const n = off.length - 1;
  let lo = 0;
  let hi = n;
  while (lo < hi) { const mid = (lo + hi) >> 1; if (off[mid + 1] > top) hi = mid; else lo = mid + 1; }
  const start = lo;
  hi = n;
  while (lo < hi) { const mid = (lo + hi) >> 1; if (off[mid] >= bottom) hi = mid; else lo = mid + 1; }
  return { start, end: Math.max(start, lo) };
}

/** Whether `outer` holds every row of `inner`. */
export const covers = (outer: Span, inner: Span): boolean => outer.start <= inner.start && outer.end >= inner.end;

/** The list cut into what is drawn (the spans, merged) and the stretches between them. */
export function segments(n: number, spans: Span[]): Segment[] {
  const parts = spans
    .map((s) => ({ start: Math.max(0, s.start), end: Math.min(n, s.end) }))
    .filter((s) => s.end > s.start)
    .sort((a, b) => a.start - b.start);
  const out: Segment[] = [];
  let at = 0;
  for (const s of parts) {
    const last = out[out.length - 1];
    if (last?.drawn && s.start <= last.end) { last.end = Math.max(last.end, s.end); at = last.end; continue; }
    if (s.start > at) out.push({ drawn: false, start: at, end: s.start });
    out.push({ drawn: true, start: s.start, end: s.end });
    at = s.end;
  }
  if (at < n) out.push({ drawn: false, start: at, end: n });
  return out;
}

/**
 * The height of a spacer standing in for rows [start, end): their heights and the gaps between
 * them. The gap after the last of them is the list's own, after the spacer.
 */
export const spacerHeight = (off: ArrayLike<number>, s: Span, gap: number): number => Math.max(0, off[s.end] - off[s.start] - gap);

/**
 * A list with one drawn run, as its ends: the run a spacer stands in for above it, the rows drawn,
 * and the run below. Scrolled right past the list nothing is drawn and one run is all of it: that
 * is the spacer above and nothing below, or the page would hold the list's length twice.
 */
export function ends(segs: Segment[]): { before: Segment | null; drawn: Span; after: Segment | null } {
  const before = segs[0] && !segs[0].drawn ? segs[0] : null;
  const last = segs[segs.length - 1];
  return { before, drawn: segs.find((s) => s.drawn) ?? { start: 0, end: 0 }, after: last && !last.drawn && last !== before ? last : null };
}

/** The part of a span within rows [lo, hi). It never ends before it starts: slice() counts a
 *  negative end from the back, and an empty window drew nearly every row of My mods. */
export function within(s: Span, lo: number, hi: number): Span {
  const start = Math.max(lo, s.start);
  return { start, end: Math.max(start, Math.min(hi, s.end)) };
}

/** A line of a card grid: a group's heading on a line of its own, or up to a line's worth of cards. */
export interface GridRow extends Span {
  /** a heading, for the group that item `start` opens; it holds no cards (start === end) */
  title: boolean;
}

/**
 * The lines a grid lays its items out in, the way CSS grid's auto-placement does it: cards fill a
 * line `cols` wide, and a heading spans a whole line, so it ends the line before it.
 * @param lead     cards of the screen's own already standing in the grid before these (an arcana's
 *                 colours, a map's looks): the first line of cards has only the room they leave
 * @param groupOf  when the list is grouped, each item's group; a heading goes wherever it changes
 */
export function gridRows(n: number, cols: number, lead = 0, groupOf?: (i: number) => unknown): GridRow[] {
  const width = Math.max(1, Math.floor(cols));
  const rows: GridRow[] = [];
  let cur: GridRow | null = null;
  // the first line of cards is short by whatever the lead cards left on theirs; a heading before
  // it starts a line of its own, and every line after it is whole
  let room = width - (lead % width);
  let last: unknown;
  for (let i = 0; i < n; i++) {
    if (groupOf) {
      const g = groupOf(i);
      if (g !== last) { rows.push({ title: true, start: i, end: i }); cur = null; room = width; last = g; }
    }
    if (!cur || cur.end - cur.start >= room) {
      if (cur) room = width;
      cur = { title: false, start: i, end: i };
      rows.push(cur);
    }
    cur.end = i + 1;
  }
  return rows;
}
