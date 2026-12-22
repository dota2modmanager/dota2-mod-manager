/* The category rail down the left: everything, the favourites, then the catalog's sections and the
 * free cosmetics. views/catalog.ts works out what is in it; this draws it, in the element the
 * window already has for it (#catRail). */
import { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { flushSync } from 'react-dom';
import { AnimatePresence, MotionConfig, motion } from 'motion/react';
import { dur, ease } from '../../motion/tokens.ts';
import { COSMETIC_PREFIX } from '../../core/constants.ts';
import { groupOf, shuffling } from '../shuffle/rules.ts';
import { RailReshuffle } from '../shuffle/RailReshuffle.tsx';
import { useShuffleOf } from '../shuffle/store.ts';

interface RailItem {
  id: string;
  icon: string;
  name: string;
  /** how many are starred, beside the favourites */
  count?: number;
  /** something picked in this cosmetic slot */
  dot?: boolean;
  fav?: boolean;
  /** works through the game's item table, which is off: drawn as not active yet (ui/game-files.ts) */
  muted?: boolean;
}

export interface RailModel {
  active: string;
  /** `key`: the section's name in any language, for remembering it folded; a section without one does not fold */
  sections: { key?: string; label: string | null; items: RailItem[] }[];
}

/* Sections folded by the user, kept between starts: the rail is 40-odd categories long, and a
 * newcomer reported scrolling past "Мир"'s thirteen to reach the sound ones. */
const FOLDED = 'railFolded';
const readFolded = (): string[] => {
  try { const v = JSON.parse(localStorage.getItem(FOLDED) ?? '[]'); return Array.isArray(v) ? v.filter((x) => typeof x === 'string') : []; } catch { return []; }
};

function Rail({ model, pick }: { model: RailModel; pick: (id: string) => void }) {
  const [folded, setFolded] = useState<string[]>(readFolded);
  const save = (next: string[]) => { setFolded(next); try { localStorage.setItem(FOLDED, JSON.stringify(next)); } catch { /* private storage: folded for this run only */ } };
  // a category picked from elsewhere (search, a link, the home screen) opens its section
  const home = model.sections.find((s) => s.items.some((it) => it.id === model.active))?.key;
  useEffect(() => { if (home && folded.includes(home)) save(folded.filter((k) => k !== home)); }, [model.active]); // eslint-disable-line react-hooks/exhaustive-deps
  return (
    <>
      {model.sections.map((s, si) => (
        <RailSection key={s.key ?? s.label ?? `top:${si}`} label={s.label} items={s.items} active={model.active} pick={pick}
          open={!s.key || !folded.includes(s.key)}
          toggle={s.key ? () => { const k = s.key!; save(folded.includes(k) ? folded.filter((x) => x !== k) : [...folded, k]); } : undefined} />
      ))}
    </>
  );
}

function RailSection({ label, items, active, pick, open, toggle }: {
  label: string | null; items: RailItem[]; active: string; pick: (id: string) => void; open: boolean; toggle?: () => void;
}) {
  const marked = !open && items.some((it) => it.dot);
  return (
    <>
      {label && (toggle
        ? <button type="button" className={`rail-section rail-fold${open ? '' : ' is-folded'}`} aria-expanded={open} onClick={toggle}>
          <span className="rail-fold-name">{label}</span>
          {!open && <span className="rail-cnt">{items.length}</span>}
          {marked && <span className="rail-dot" />}
          <span className="ms" aria-hidden="true">expand_more</span>
        </button>
        : <div className="rail-section">{label}</div>)}
      <AnimatePresence initial={false}>
        {open && <motion.div key="items" className="rail-group" initial={{ height: 0, opacity: 0, overflow: 'hidden' }}
          animate={{ height: 'auto', opacity: 1, transitionEnd: { overflow: 'visible' } }}
          exit={{ height: 0, opacity: 0, overflow: 'hidden' }} transition={slide()}>
      {items.map((it) => <Row key={it.id} item={it} active={active === it.id} pick={pick} />)}
        </motion.div>}
      </AnimatePresence>
    </>
  );
}

/** One category. While it shuffles, the sign at its end is a button, beside it rather than in it: a button cannot hold another. */
function Row({ item: it, active, pick }: { item: RailItem; active: boolean; pick: (id: string) => void }) {
  const slot = it.id.startsWith(COSMETIC_PREFIX) ? it.id.slice(COSMETIC_PREFIX.length) : '';
  const shuffles = useShuffleOf((s) => !!slot && shuffling(s.groups, groupOf(slot)));
  const button = (
    <button className={`rail-item ${it.fav ? 'fav ' : ''}${it.muted ? 'muted ' : ''}${active ? 'active' : ''}`}
      data-cat={it.id} aria-current={active ? 'true' : undefined} onClick={() => pick(it.id)}>
      {/* one highlight for the whole rail: it travels to the category picked, so the eye
          follows the move instead of seeing one pill go out and another come on */}
      {active && <motion.span layoutId="rail-active" className="rail-active" transition={slide()} />}
      <span className="ms">{it.icon}</span>{it.name}
      {it.count ? <span className="rail-cnt">{it.count}</span> : null}
      {it.dot && !shuffles && <span className="rail-dot" />}
    </button>
  );
  if (!shuffles) return button;
  return <div className="rail-row">{button}<RailReshuffle slot={slot} /></div>;
}

const slide = () => ({ duration: dur('--dur-medium'), ease: ease('--ease-standard') });

let root: ReturnType<typeof createRoot> | null = null;

export function renderRail(el: HTMLElement, model: RailModel, pick: (id: string) => void): void {
  if (!root) {
    el.replaceChildren();
    root = createRoot(el);
  }
  const r = root;
  flushSync(() => r.render(<MotionConfig reducedMotion="user"><Rail model={model} pick={pick} /></MotionConfig>));
}
