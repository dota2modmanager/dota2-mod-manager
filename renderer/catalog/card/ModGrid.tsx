/* The cards of one list, with a heading wherever the group changes when the list is grouped.
 *
 * Only the lines of cards within a screen or so of the visible part are drawn, with a spacer as
 * tall as the rest above and below them (ui/windowed.ts). Heroes is over six hundred cards: drawn
 * a page at a time (issue #358) they were all in the page again by the end of a scroll, and every
 * chip, star and install had React compare each of them.
 *
 * The lines are laid out here the way the grid itself lays them out (ui/windowing.ts, gridRows):
 * so many cards to a line, a heading on a line of its own, and the screen's own cards before the
 * list (an arcana's colours, a map's looks) taking the start of the first line, which is why that
 * line is always drawn. A list in something other than a grid (the home screen's strip of new
 * mods) is one line, drawn whole. */
import { useCallback, useEffect, useMemo, useRef, useState, type ReactElement } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import { cardMotion, type Leaving } from './card-motion.ts';
import type { Mod } from '../types.ts';
import { keyOf } from '../../core/keys.ts';
import { ModCard } from './ModCard.tsx';
import { heroName } from '../../ui/hero-name.ts';
import { catalogLabel } from '../../ui/catalog-name.ts';
import { GrowMarker } from '../../ui/growing.ts';
import { gridRows } from '../../ui/windowing.ts';
import { useWindowed } from '../../ui/windowed.ts';

/** Cards that move when a chip changes the list: more than a 4K window shows at the smallest card size. */
const FIRST_PASS = 60;
/** Columns taken before the grid has been measured: what a common window shows. */
const GUESS_COLS = 6;
const guess = (kind: string) => (kind === 'title' ? 34 : 260);

interface GridProps {
  mods: Mod[];
  /** a heading above each run of one group (a hero, a creep type) */
  grouped?: boolean;
  withCat?: boolean;
  /** what an empty list says; nothing at all when left out */
  emptyText?: string;
  /** a button under the empty text that takes the toolbar's filters off */
  onReset?: () => void;
  onOpen: (mod: Mod, card: HTMLElement) => void;
  onFavChanged: () => void;
  /** the screen's key: another screen starts again from the top */
  listKey?: string;
  /** the screen's own cards standing in the same grid before these */
  lead?: number;
}

const cardKey = (m: Mod) => keyOf(m._cat ?? '', m.name, null);

export function ModGrid({ mods, grouped = false, withCat = false, emptyText, onReset, onOpen, onFavChanged, listKey = '', lead = 0 }: GridProps) {
  const grid = useRef<HTMLElement | null>(null);
  // any element of the list finds the grid it stands in; the grid outlives each of them
  const found = useCallback((el: HTMLElement | null) => { if (el?.parentElement) grid.current = el.parentElement; }, []);
  const [cols, setCols] = useState(0);
  const width = cols || GUESS_COLS;
  const n = mods.length;

  const rows = useMemo(() => gridRows(n, width, lead, grouped ? (i) => mods[i]._group : undefined), [mods, n, width, lead, grouped]);
  const keys = useMemo(() => rows.map((r) => (r.title ? `title:${mods[r.start]._group ?? ''}` : `${width}:${cardKey(mods[r.start])}`)), [rows, mods, width]);
  const where = useMemo(() => {
    const at = new Map<string, number>();
    rows.forEach((r, i) => { for (let j = r.start; j < r.end; j++) at.set(cardKey(mods[j]), i); });
    return at;
  }, [rows, mods]);
  const first = useMemo(() => {
    const i = rows.findIndex((r) => r.start >= FIRST_PASS);
    return i === -1 ? rows.length : i;
  }, [rows]);

  const w = useWindowed(() => grid.current, {
    keys,
    kindOf: (i) => (rows[i].title ? 'title' : 'cards'),
    guess,
    rowOf: (el) => {
      const r = el.dataset.key ? where.get(el.dataset.key) : el.dataset.line ? Number(el.dataset.line) : undefined;
      return r ?? null;
    },
    keep: lead % width ? [0] : undefined,
    first,
    resetKey: listKey,
    onMeasure: (list) => {
      const shown = getComputedStyle(list);
      // a strip, not a grid: one line, and all of it drawn
      const c = shown.display.includes('grid') ? shown.gridTemplateColumns.split(' ').filter(Boolean).length : Math.max(1, n);
      if (c === cols) return true;
      setCols(c);
      return false;
    },
  });

  // the same list drawn again is the window moving along it: what that brings in is simply there,
  // and what it takes away is out of sight
  const listed = useRef<Mod[] | null>(null);
  const anew = listed.current !== mods;
  useEffect(() => { listed.current = mods; });
  const leaving: Leaving = anew ? 'list' : 'scroll';

  if (!n) return emptyText ? <EmptyNote text={emptyText} onReset={onReset} /> : null;

  /* The top of the list moves: a chip that narrows it slides the cards that stay into their new
   * places and fades out the ones that go (popLayout: a leaving card stops holding its place, so
   * the rest move at once). That is the first cards; everything else is plain markup, changed in
   * place. Which of the two a card is follows from its place in the list alone, never from where
   * the window stands: React draws a card that changes kind from scratch, and while the kind
   * depended on the first row still being drawn, a scroll redrew every card on screen, the old
   * one fading out over the new one fading in (4.15.1). A motion element per
   * card cost up to 100 ms a chip on all 614 heroes, where the same change unanimated stayed
   * under 10 ms, and cards off screen are not seen moving anyway. */
  const moving: ReactElement[] = [];
  const still: ReactElement[] = [];
  /* The spacer above the drawn rows is always in the page, boxless while there is nothing above
   * them. AnimatePresence keeps a child that goes for one more frame, and a spacer three thousand
   * pixels tall kept for a frame beside the rows it stood for threw the scroll that far. */
  const above = (height: number) => <GrowMarker key="before" total={n} className="grid-more" height={height} />;
  if (!w.segs.some((s) => !s.drawn && s.end < rows.length)) moving.push(above(0));
  for (const seg of w.segs) {
    if (!seg.drawn) {
      if (seg.end < rows.length) moving.push(above(w.spacer(seg)));
      else still.push(<GrowMarker key="after" total={n} className="grid-more" height={w.spacer(seg)} />);
      continue;
    }
    for (let r = seg.start; r < seg.end; r++) {
      const row = rows[r];
      if (row.title) {
        const moves = row.start < FIRST_PASS;
        const g = mods[row.start]._group;
        const title = catalogLabel(heroName(g || '')) || tr('Прочее');
        (moves ? moving : still).push(moves
          ? <motion.div key={`group:${g ?? ''}`} ref={found} data-line={r} layout="position" layoutDependency={mods} {...cardMotion()}
            className="group-title">{title}</motion.div>
          : <div key={`group:${g ?? ''}`} ref={found} data-line={r} className="group-title">{title}</div>);
        continue;
      }
      for (let i = row.start; i < row.end; i++) {
        const m = mods[i];
        const moves = i < FIRST_PASS;
        (moves ? moving : still).push(<ModCard key={cardKey(m)} ref={found} mod={m} index={i} withCat={withCat} moves={moves} enters={anew} list={mods}
          onOpen={onOpen} onFavChanged={onFavChanged} />);
      }
    }
  }
  return (
    <>
      <AnimatePresence mode="popLayout" initial={false} custom={leaving}>{moving}</AnimatePresence>
      {still}
    </>
  );
}
/** What an empty list says, with a way out when the toolbar's filters are what emptied it. */
export function EmptyNote({ text, onReset }: { text: string; onReset?: () => void }) {
  return (
    <div className="empty-note">
      {text}
      {onReset && (
        <div>
          <button className="btn btn-sm btn-ghost" id="emptyReset" onClick={onReset}>
            <span className="ms">filter_alt_off</span>{L`Сбросить фильтры`}
          </button>
        </div>
      )}
    </div>
  );
}
