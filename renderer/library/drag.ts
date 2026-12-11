/* Dragging a mod to a new place in the load order.
 *
 * The moves in a row's menu shift a mod one slot per press. Somebody who wants a mod to load
 * before thirty others pressed thirty times, which is what people wrote in to say.
 *
 * The rows make room under the pointer as it moves rather than at the moment it is released, so
 * the drop lands where the eye is already looking; the dragged row follows the pointer instead of
 * snapping between slots, and where it lands is decided by how many other rows the pointer has
 * passed the middle of. The list scrolls itself near the edges, because the row a mod has to end
 * up above is usually not on screen together with the one it started on.
 *
 * React owns the rows, so none of them moves in the page while the pointer is down: each is
 * shifted with a transform to where it would stand. Only the rows near the screen are drawn
 * (ui/windowed.ts), so where a row stands comes from the list's layout, not from the page: a mod
 * can be carried past rows that were not drawn when it was picked up. The game folder is touched once, on release -
 * each slot is a real file name, so a new order renames files - and the list is drawn in its new
 * order when that is done, with the shifts taken off in the same frame. */
import { useEffect, useRef, type RefObject } from 'react';

/** What the list tells the drag about the rows it has not drawn (LibraryScreen.tsx). */
export interface DragSource {
  /** the rows in load order: each one's id and its place among the list's rows */
  order: () => { id: string; at: number }[];
  /** where each of the list's rows starts, from the first row's top (ui/windowed.ts) */
  geometry: () => { off: Float64Array; gap: number; origin: number };
  /** keep every row drawn that has been drawn, until the drag is over */
  hold: (on: boolean) => void;
}

interface Unit {
  id: string;
  top: number;
  height: number;
  /** from this unit's top to the next one's: how far the rest moves when it leaves */
  span: number;
}

const EDGE = 76;

function scrollerOf(el: HTMLElement): HTMLElement {
  for (let n = el.parentElement; n; n = n.parentElement) {
    const oy = getComputedStyle(n).overflowY;
    if ((oy === 'auto' || oy === 'scroll') && n.scrollHeight > n.clientHeight + 2) return n;
  }
  return (document.scrollingElement || document.documentElement) as HTMLElement;
}

/* Every row in load order, drawn or not, where the list's own layout puts it. Taken afresh on
 * every frame: a row the scroll brings in is measured, and the ones after it move with it. A
 * row's height (for "has the pointer passed its middle") is its own box's where it is drawn;
 * the spacer's guess will do for one that is not, which is never near the pointer. */
function unitsOf(src: DragSource, drawn: Map<string, HTMLElement>): Unit[] {
  const { off, gap, origin } = src.geometry();
  return src.order().map(({ id, at }) => {
    const span = off[at + 1] - off[at];
    return { id, top: origin + off[at], height: drawn.get(id)?.offsetHeight ?? span - gap, span };
  });
}

/** The rows in the page now, by id: the ones a scroll has brought in during the drag included. */
function drawnRows(list: HTMLElement): Map<string, HTMLElement> {
  const out = new Map<string, HTMLElement>();
  for (const row of list.querySelectorAll<HTMLElement>('.lib-row[data-order]')) {
    // a row on its way out with no box of its own is not one to move
    if (row.dataset.row && row.offsetParent) out.set(row.dataset.row, row);
  }
  return out;
}

/** An open pack's members, which travel with its row. */
const tailOf = (row: HTMLElement): HTMLElement | null => {
  const next = row.nextElementSibling as HTMLElement | null;
  return next?.classList.contains('pack-fold') ? next : null;
};

const shift = (row: HTMLElement | undefined, dy: number) => {
  if (!row) return;
  const t = dy ? `translateY(${dy}px)` : '';
  for (const el of [row, tailOf(row)]) if (el && el.style.transform !== t) el.style.transform = t;
};

export function useOrderDrag(listRef: RefObject<HTMLElement | null>, onDrop: (id: string, to: number) => Promise<void>, source: RefObject<DragSource>): void {
  const drop = useRef(onDrop);
  drop.current = onDrop;

  useEffect(() => {
    const list = listRef.current;
    if (!list) return;
    let drag: {
      id: string; from: number; to: number; clientY: number; grab: number; scroller: HTMLElement; raf: number;
      /** rows already given their transition; one drawn mid-drag is put in place first, then given it */
      seen: WeakSet<HTMLElement>;
    } | null = null;

    const listY = () => (drag ? drag.clientY - list.getBoundingClientRect().top : 0);
    // where a row that is not being dragged stands with the dragged one out of the list and put
    // back in at `to`
    const offset = (i: number, o: Unit, to: number, me: Unit) => (i >= to ? me.span : 0) - (o.top > me.top ? me.span : 0);

    const layout = (id: string) => {
      const rows = drawnRows(list);
      const units = unitsOf(source.current, rows);
      const me = units.find((u) => u.id === id);
      return { rows, me, others: units.filter((u) => u !== me) };
    };

    const ease = (el: HTMLElement) => {
      for (const x of [el, tailOf(el)]) if (x) x.style.transition = 'transform 180ms var(--ease)';
    };

    /* One frame of the drag: the dragged row under the pointer, the slot it would drop into, and
     * every drawn row where that slot puts it. */
    const frame = () => {
      if (!drag) return;
      const d = drag;
      const { rows, me, others } = layout(d.id);
      if (!me) return;
      const y = listY();
      shift(rows.get(me.id), y - d.grab - me.top);
      let at = others.findIndex((o, i) => y < o.top + offset(i, o, d.to, me) + o.height / 2);
      if (at === -1) at = others.length;
      d.to = at;
      others.forEach((o, i) => {
        const el = rows.get(o.id);
        if (!el) return;
        if (!d.seen.has(el)) {
          d.seen.add(el);
          for (const x of [el, tailOf(el)]) if (x) x.style.transition = 'none';
          shift(el, offset(i, o, at, me));
          requestAnimationFrame(() => ease(el));
          return;
        }
        shift(el, offset(i, o, at, me));
      });
    };

    const tick = () => {
      if (!drag) return;
      const b = drag.scroller.getBoundingClientRect();
      const overTop = EDGE - (drag.clientY - b.top);
      const overBottom = EDGE - (b.bottom - drag.clientY);
      const dy = overTop > 0 ? -Math.ceil(overTop / 3) : overBottom > 0 ? Math.ceil(overBottom / 3) : 0;
      if (dy) drag.scroller.scrollTop += dy;
      frame();
      drag.raf = requestAnimationFrame(tick);
    };

    const settle = (id: string) => {
      const rows = [...drawnRows(list).values()];
      const els = rows.flatMap((r) => [r, tailOf(r)]).filter((el): el is HTMLElement => Boolean(el));
      for (const el of els) { el.style.transition = 'none'; el.style.transform = ''; el.style.zIndex = ''; el.style.position = ''; }
      const row = rows.find((r) => r.dataset.row === id);
      if (row) {
        // its entrance has been seen; taking the class off must not play it again
        row.style.animation = 'none';
        row.classList.remove('lib-dragging');
      }
      requestAnimationFrame(() => { for (const el of els) el.style.transition = ''; });
      source.current.hold(false);
    };

    const stop = async () => {
      if (!drag) return;
      const d = drag;
      drag = null;
      cancelAnimationFrame(d.raf);
      document.body.classList.remove('is-dragging-row');
      const { rows, me, others } = layout(d.id);
      if (d.to === d.from || !me) { settle(d.id); return; }
      // the dragged row slides into its slot while main renames the files
      const into = d.to > d.from
        ? others.slice(d.from, d.to).reduce((n, o) => n + o.span, 0)
        : -others.slice(d.to, d.from).reduce((n, o) => n + o.span, 0);
      const row = rows.get(d.id);
      if (row) { ease(row); shift(row, into); }
      try {
        await drop.current(d.id, d.to);
      } finally {
        settle(d.id);
      }
    };

    const down = (e: PointerEvent) => {
      const grip = (e.target as Element).closest<HTMLElement>('.lib-grip');
      if (!grip || e.button !== 0 || drag) return;
      const row = grip.closest<HTMLElement>('.lib-row');
      const id = row?.dataset.row;
      const from = id ? source.current.order().findIndex((u) => u.id === id) : -1;
      if (!row || !id || from === -1) return;
      e.preventDefault();
      try { grip.setPointerCapture(e.pointerId); } catch { /* a pointer already let go of: the list still hears it */ }
      row.classList.add('lib-dragging');
      const tail = tailOf(row);
      if (tail) Object.assign(tail.style, { position: 'relative', zIndex: '5', transition: 'none' });
      document.body.classList.add('is-dragging-row');
      const seen = new WeakSet<HTMLElement>([row]);
      for (const [other, el] of drawnRows(list)) if (other !== id) { seen.add(el); ease(el); }
      // the rows drawn now stay drawn, wherever the list scrolls to, until the drop
      source.current.hold(true);
      drag = {
        id, from, to: from, seen,
        clientY: e.clientY, grab: e.clientY - row.getBoundingClientRect().top,
        scroller: scrollerOf(list), raf: 0,
      };
      frame();
      drag.raf = requestAnimationFrame(tick);
    };

    const move = (e: PointerEvent) => {
      if (!drag) return;
      drag.clientY = e.clientY;
      frame();
    };

    list.addEventListener('pointerdown', down);
    list.addEventListener('pointermove', move);
    list.addEventListener('pointerup', stop);
    list.addEventListener('pointercancel', stop);
    return () => {
      list.removeEventListener('pointerdown', down);
      list.removeEventListener('pointermove', move);
      list.removeEventListener('pointerup', stop);
      list.removeEventListener('pointercancel', stop);
    };
  }, [listRef, source]);
}
