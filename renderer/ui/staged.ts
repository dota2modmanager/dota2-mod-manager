/* A list that joins the page a few items at a time, one batch a frame.
 *
 * React's part of drawing a screen is the small part. What held the window was the browser's:
 * styling, laying out and painting every element of a list in the frame it arrived, and
 * decoding its pictures right after. The community presets were 24 cards and some 1,900
 * elements in one go, and the window stood still for up to 220 ms when they came (measured
 * 2026-12-11, while React's own render took 13 ms). Arriving a batch a frame, each frame has a
 * few cards' work, and the first of them are on screen at once.
 *
 * Each batch is a transition, so a click or a key press in the meantime goes first. */
import { startTransition, useEffect, useState } from 'react';

/**
 * How many of `total` to draw now: `step` at first, then `step` more each frame until all are.
 * @param resetKey  a different list (another search, another order): back to the first batch
 */
export function useStaged(total: number, step: number, resetKey: unknown = null): number {
  const [n, setN] = useState(step);
  const [key, setKey] = useState(resetKey);
  if (key !== resetKey) { setKey(resetKey); setN(step); }
  useEffect(() => {
    if (n >= total) return undefined;
    const frame = requestAnimationFrame(() => startTransition(() => setN((c) => c + step)));
    return () => cancelAnimationFrame(frame);
  }, [n, total, step]);
  return Math.min(n, total);
}
