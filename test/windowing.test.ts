/* A list drawn only near the screen (renderer/ui/windowing.ts, renderer/ui/windowed.ts): where
 * each row starts, which rows a stretch of the page covers, the lines a card grid lays its items
 * out in, and the spacer that stands in for what is not drawn carrying the whole length, which
 * is what a list is counted by when not all of it is in the page. */
import test from 'node:test';
import assert from 'node:assert/strict';
import { createElement, Fragment } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';

import { covers, ends, gridRows, offsetsOf, rangeAt, segments, spacerHeight, within } from '../renderer/ui/windowing.ts';
import { useWindowed } from '../renderer/ui/windowed.ts';
import { GrowMarker } from '../renderer/ui/growing.ts';

test('offsets: each row starts after the ones before it and their gaps', () => {
  assert.deepEqual([...offsetsOf([10, 20, 30], 5)], [0, 15, 40, 75]);
  assert.deepEqual([...offsetsOf([], 5)], [0]);
});

test('range: the rows any part of which is between two heights', () => {
  const off = offsetsOf([100, 100, 100, 100, 100], 0);
  assert.deepEqual(rangeAt(off, 0, 100), { start: 0, end: 1 });
  assert.deepEqual(rangeAt(off, 150, 250), { start: 1, end: 3 });
  assert.deepEqual(rangeAt(off, -500, 50), { start: 0, end: 1 });
  assert.deepEqual(rangeAt(off, 450, 9000), { start: 4, end: 5 });
  assert.deepEqual(rangeAt(off, 9000, 9500), { start: 5, end: 5 });
  assert.deepEqual(rangeAt(offsetsOf([], 0), 0, 100), { start: 0, end: 0 });
});

test('ends: scrolled past the list, one spacer stands in for it and no row is drawn', () => {
  const past = ends(segments(120, [{ start: 120, end: 120 }]));
  assert.deepEqual(past.before, { drawn: false, start: 0, end: 120 });
  assert.equal(past.after, null);
  // the cosmetics start at row 2: a span ending before that drew all but the last two of them
  assert.deepEqual(within(past.drawn, 2, 120), { start: 2, end: 2 });

  const mid = ends(segments(120, [{ start: 30, end: 50 }]));
  assert.deepEqual([mid.before?.end, mid.after?.start], [30, 50]);
  assert.deepEqual(within(mid.drawn, 40, 120), { start: 40, end: 50 });
  assert.deepEqual(within(mid.drawn, 60, 120), { start: 60, end: 60 });
});

test('segments: what is drawn, merged, and the stretches between', () => {
  assert.deepEqual(segments(10, [{ start: 3, end: 6 }]), [
    { drawn: false, start: 0, end: 3 }, { drawn: true, start: 3, end: 6 }, { drawn: false, start: 6, end: 10 },
  ]);
  // the first line kept, the window further down
  assert.deepEqual(segments(10, [{ start: 5, end: 7 }, { start: 0, end: 1 }]), [
    { drawn: true, start: 0, end: 1 }, { drawn: false, start: 1, end: 5 }, { drawn: true, start: 5, end: 7 }, { drawn: false, start: 7, end: 10 },
  ]);
  // touching and overlapping spans are one run; spans past the end are cut to it
  assert.deepEqual(segments(4, [{ start: 0, end: 2 }, { start: 2, end: 9 }]), [{ drawn: true, start: 0, end: 4 }]);
  assert.deepEqual(segments(0, [{ start: 0, end: 5 }]), []);
});

test('a spacer is as tall as its rows and the gaps between them, not the one after', () => {
  const off = offsetsOf([10, 20, 30, 40], 5);
  assert.equal(spacerHeight(off, { start: 1, end: 3 }, 5), 20 + 5 + 30);
  // drawn rows, spacers and the gaps after each add up to the whole list's height
  const whole = off[4] - 5;
  assert.equal(10 + 5 + spacerHeight(off, { start: 1, end: 4 }, 5), whole);
});

test('covers: one span holding every row of another', () => {
  assert.ok(covers({ start: 0, end: 10 }, { start: 2, end: 10 }));
  assert.ok(!covers({ start: 3, end: 10 }, { start: 2, end: 5 }));
});

test('grid lines: cards fill each line, and the lead cards shorten the first', () => {
  assert.deepEqual(gridRows(7, 3).map((r) => [r.start, r.end]), [[0, 3], [3, 6], [6, 7]]);
  // two of the screen's own cards before the list: one cell left on their line
  assert.deepEqual(gridRows(5, 3, 2).map((r) => [r.start, r.end]), [[0, 1], [1, 4], [4, 5]]);
  // a whole line of them: the list starts on a line of its own
  assert.deepEqual(gridRows(4, 3, 3).map((r) => [r.start, r.end]), [[0, 3], [3, 4]]);
  assert.deepEqual(gridRows(0, 3), []);
  assert.deepEqual(gridRows(2, 0).map((r) => [r.start, r.end]), [[0, 1], [1, 2]]);
});

test('grid lines: a heading has a line of its own and ends the one before it', () => {
  const groups = ['a', 'a', 'a', 'a', 'b', 'c', 'c'];
  const rows = gridRows(groups.length, 3, 0, (i) => groups[i]);
  assert.deepEqual(rows.map((r) => (r.title ? `#${r.start}` : `${r.start}-${r.end}`)), ['#0', '0-3', '3-4', '#4', '4-5', '#5', '5-7']);
  // a heading after the lead cards takes a new line; the cards under it get the whole of theirs
  assert.deepEqual(gridRows(4, 3, 1, () => 'x').map((r) => (r.title ? 'title' : r.end - r.start)), ['title', 3, 1]);
  // an item with no group at the start opens no heading, as the grid always drew it
  assert.deepEqual(gridRows(2, 3, 0, (i) => (i ? 'b' : undefined)).map((r) => (r.title ? `#${r.start}` : `${r.start}-${r.end}`)), ['0-1', '#1', '1-2']);
});

function List({ n, first }: { n: number; first: number }) {
  const keys = Array.from({ length: n }, (_, i) => `row${i}`);
  const w = useWindowed(() => null, { keys, kindOf: () => 'row', guess: () => 50, rowOf: () => null, first, resetKey: 'list' });
  const out = [];
  for (const s of w.segs) {
    if (!s.drawn) { out.push(createElement(GrowMarker, { key: `gap${s.start}`, total: n, className: 'grid-more', height: w.spacer(s) })); continue; }
    for (let i = s.start; i < s.end; i++) out.push(createElement('i', { key: i }));
  }
  return createElement(Fragment, null, ...out);
}

test('before it is measured, a long list draws its first rows and a spacer carrying its whole length', () => {
  const html = renderToStaticMarkup(createElement(List, { n: 611, first: 40 }));
  assert.equal((html.match(/<i>/g) || []).length, 40);
  // 571 rows of the guessed 50px, no gap measured yet
  assert.match(html, /class="grid-more" style="height:28550px;margin-top:0" data-total="611" aria-hidden="true"/);
});

test('a list shorter than the first rows is drawn whole, with no spacer to count by', () => {
  const html = renderToStaticMarkup(createElement(List, { n: 12, first: 40 }));
  assert.equal((html.match(/<i>/g) || []).length, 12);
  assert.doesNotMatch(html, /grid-more/);
});
