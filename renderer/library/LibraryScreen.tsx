/* My mods: what is installed, and in the order the game loads it.
 *
 * A row here is rarely just a row. It can be a pack that folds open into its members, a cosmetic
 * pick, a font with no switch at all, or a file somebody dropped into the mods folder by hand.
 * Each draws its own row, yet all of them share one selection and one bulk bar. */
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AnimatePresence } from 'motion/react';
import { bindContextMenu } from '../ui/menu.ts';
import { bindNotice } from '../ui/notice.ts';
import { LegacyHtml } from '../catalog/screen/LegacyHtml.tsx';
import type { LibraryActions, LibraryModel } from './model.ts';
import { Banners } from './Banners.tsx';
import { RewardsShelf } from './RewardsShelf.tsx';
import { BulkBar, CosmeticsHead, LibToolbar, ListHead } from './Toolbar.tsx';
import { ExternalRow, ModRow, PackRow } from './Rows.tsx';
import { useOrderDrag, type DragSource } from './drag.ts';
import { plural } from '../ui/format.ts';
import { GrowMarker } from '../ui/growing.ts';
import { useWindowed } from '../ui/windowed.ts';

export function LibraryScreen({ m, actions }: { m: LibraryModel; actions: LibraryActions }) {
  const bindBanner = useCallback((el: HTMLElement) => bindNotice(el, actions.noticeRead), [actions]);
  return (
    <>
      <div className="view-header"><h1 className="view-title">{L`Мои моды`}</h1></div>
      {m.noticeHtml && <LegacyHtml html={m.noticeHtml} bind={bindBanner} />}
      <Banners b={m.banners} actions={actions} />
      <LibToolbar m={m} actions={actions} />
      {m.rewards && <RewardsShelf shelf={m.rewards} actions={actions} />}
      {m.listHead && <ListHead m={m} actions={actions} />}
      <LibList m={m} actions={actions} />
      {m.external && (
        <>
          <div className="section-h spaced"><span className="ms">folder_zip</span>{L`Внешние файлы в папке модов`}</div>
          <div className="view-intro">
            {L`Моды, положенные в папку мимо менеджера. «Принять» берёт файл к себе — с превью, переключателем и всем остальным.`}
            {m.external.dupes > 0 && (
              <>
                {' '}<b>{m.external.dupes}</b>
                {` ${plural(m.external.dupes, 'из них — копия уже установленного мода', 'из них — копии уже установленных модов', 'из них — копии уже установленных модов')}.`}
              </>
            )}
          </div>
          <div className="lib-list" id="extList">
            {m.external.rows.map((f) => <ExternalRow key={f.key} f={f} actions={actions} />)}
          </div>
        </>
      )}
      <BulkBar m={m} actions={actions} />
    </>
  );
}

/** Rows drawn before the list has been measured: more than a tall window shows. */
const FIRST = 40;
const HEAD = 'cosmetics-head';
const NONE: never[] = [];
const guess = (kind: string) => (kind === 'head' ? 40 : 66);

/* The rows are drawn only near the screen (ui/windowed.ts): a library of six hundred mods was six
 * hundred rows, each with its picture, switch and buttons, for a window showing about twelve.
 * The mods in load order, the cosmetics' heading and the cosmetics are one list to it, so one
 * scroll covers both. A row that leaves because it scrolled away is simply not drawn; one that
 * leaves the list still folds away (custom "fold", read by the rows in Rows.tsx). */
function LibList({ m, actions }: { m: LibraryModel; actions: LibraryActions }) {
  const ref = useRef<HTMLDivElement>(null);
  const [dragging, setDragging] = useState(false);
  // what a row does beyond its switch and its delete is a right-click away (views/library/menus.ts)
  const menu = useRef(actions.menu);
  menu.current = actions.menu;
  useEffect(() => {
    if (ref.current) bindContextMenu(ref.current, '.lib-row[data-row]', (row: HTMLElement) => menu.current(row.dataset.row || ''));
  }, []);

  const cos = m.cosmetics?.rows ?? NONE;
  const head = m.cosmetics ? 1 : 0;
  const keys = useMemo(() => [...m.rows.map((r) => r.id), ...(head ? [HEAD] : []), ...cos.map((r) => r.id)], [m.rows, cos, head]);
  const at = useMemo(() => new Map(keys.map((k, i) => [k, i])), [keys]);
  const w = useWindowed(() => ref.current, {
    keys,
    kindOf: (i) => (keys[i] === HEAD ? 'head' : 'row'),
    guess,
    // an open pack's members follow its row, and are part of it
    rowOf: (el, prev) => (el.dataset.row ? at.get(el.dataset.row) ?? null
      : el.classList.contains('pack-fold') ? prev
        : el.classList.contains('lib-section-head') ? at.get(HEAD) ?? null : null),
    first: FIRST,
    resetKey: 'library',
    hold: dragging,
  });

  // the drag works on the whole load order, drawn or not (drag.ts)
  const source = useRef<DragSource>(null as unknown as DragSource);
  source.current = {
    order: () => m.rows.flatMap((r, i) => (r.order == null ? [] : [{ id: r.id, at: i }])),
    geometry: w.geometry,
    hold: setDragging,
  };
  useOrderDrag(ref, actions.reorder, source);

  // a redraw with the same rows is the window moving, not the list changing
  const shownRows = useRef(m.rows);
  const shownCos = useRef(cos);
  const why = shownRows.current !== m.rows || shownCos.current !== cos ? 'fold' : 'out';
  useEffect(() => { shownRows.current = m.rows; shownCos.current = cos; });

  if (m.empty) return <div className="lib-list" id="libList" ref={ref}><div className="empty-note">{m.empty}</div></div>;
  const drawn = w.segs.find((s) => s.drawn) ?? { start: 0, end: 0 };
  const before = w.segs[0] && !w.segs[0].drawn ? w.segs[0] : null;
  const last = w.segs[w.segs.length - 1];
  const after = last && !last.drawn ? last : null;
  const from = (lo: number, hi: number) => ({ start: Math.max(lo, drawn.start), end: Math.min(hi, drawn.end) });
  const mods = from(0, m.rows.length);
  const cosAt = m.rows.length + head;
  const cosShown = from(cosAt, keys.length);
  return (
    <div className="lib-list" id="libList" ref={ref}>
      {before && <GrowMarker total={m.rows.length} className="lib-more" height={w.spacer(before)} />}
      {/* a row that goes folds away before it leaves the page (row-motion.ts) */}
      <AnimatePresence initial={false} custom={why}>
        {m.rows.slice(mods.start, mods.end).map((r) => (r.kind === 'pack'
          ? <PackRow key={r.id} p={r} masterOff={m.masterOff} actions={actions} motionKey={m.motion} />
          : <ModRow key={r.id} r={r} masterOff={m.masterOff} actions={actions} motionKey={m.motion} />))}
      </AnimatePresence>
      {head > 0 && drawn.start <= m.rows.length && drawn.end > m.rows.length && <CosmeticsHead m={m} actions={actions} />}
      <AnimatePresence initial={false} custom={why}>
        {cos.slice(cosShown.start - cosAt, cosShown.end - cosAt).map((r) => <ModRow key={r.id} r={r} masterOff={m.masterOff} actions={actions} motionKey={m.motion} />)}
      </AnimatePresence>
      {after && <GrowMarker total={m.rows.length} className="lib-more" height={w.spacer(after)} />}
    </div>
  );
}
