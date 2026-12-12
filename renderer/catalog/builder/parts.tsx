/* What every item builder window shares: a look's picture, the header with its way back, the bar
 * along the bottom, and what an empty search says. */
import { createContext, useContext, useEffect, useRef, useState, type ReactNode, type RefObject } from 'react';
import { watchIconFor } from '../../ui/cosmetic-icons.ts';
import { useCosmeticIcon } from '../cosmetic/CosmeticCard.tsx';
import type { BuilderAction } from './model.ts';

/** A look's picture out of the game's own files, fetched once it is near the screen: the spinner
 * while it is on its way and a fade as it lands, as on the Items screens (CosmeticCard.tsx). */
export function CosThumb({ name, fallback, cls = 'card-thumb' }: { name: string | null; fallback: string; cls?: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  const icon = useCosmeticIcon(name || '');
  useEffect(() => (name && ref.current ? watchIconFor(ref.current, name) : undefined), [name]);
  const shown = name ? icon : null;
  const waited = useRef(shown === undefined);
  return (
    <span className={`${cls} ${shown === undefined ? 'loading' : ''}`} data-name={name || undefined} data-owned={name ? 'react' : undefined} ref={ref}>
      {shown ? <img src={shown} alt="" className={waited.current ? 'arrived' : undefined} />
        // the small ones elsewhere have no room for a spinner: their icon stands in meanwhile
        : shown === null || cls !== 'card-thumb' ? <div className="noimg"><span className="ms">{fallback || 'checkroom'}</span></div> : null}
    </span>
  );
}

/** The header of every builder window: the way back, the title, what it is, the close button. */
export function BuilderHead({ back, onBack, title, sub, onClose }: {
  back: string | null; onBack: () => void; title: string; sub: ReactNode; onClose: () => void;
}) {
  return (
    <div className="modal-title-row item-picker-head">
      <div>
        {back && (
          <button className="btn btn-sm btn-ghost item-back" id="itemBackBtn" onClick={onBack}>
            <span className="ms">arrow_back</span>{back}
          </button>
        )}
        <div className="modal-title">{title}</div>
        <div className="modal-sub">{sub}</div>
      </div>
      <button className="modal-close" id="modalCloseBtn" aria-label={L`Закрыть`} onClick={onClose}><span className="ms">close</span></button>
    </div>
  );
}

/** Status of the active wardrobe write and its corresponding 3D refresh. */
export const WardrobeProgress = createContext<'pending' | 'failed' | null>(null);

/** What goes along the window's bottom: what it will put on, and the one button that does it. */
export function BuilderFoot({ summary, action, onApply, extra }: { summary: ReactNode; action: BuilderAction; onApply: () => void; extra?: ReactNode }) {
  const progress = useContext(WardrobeProgress);
  return (
    <>
      <div className="item-picker-sum">{summary}</div>
      <span className="ward-equip-progress" role="status">
        {progress === 'pending' ? <><span className="ms" aria-hidden="true">progress_activity</span>{L`Надеваю скин…`}</> : progress === 'failed' ? L`Не удалось обновить 3D` : ''}
      </span>
      {extra}
      <button className="btn btn-primary" id="itemApplyBtn" disabled={action.off} onClick={onApply}>
        <span className="ms">{action.icon}</span>{action.label}
      </button>
    </>
  );
}

/* What a builder window shows when its search leaves nothing. The catalog's "clear the filters"
 * pointed at controls these windows do not have: the search is the only thing narrowing them. */
export function EmptySearch({ onClear }: { onClear: () => void }) {
  return (
    <div className="empty-note item-empty">
      {L`Ничего не найдено. Очисти поиск`}{' '}
      <button className="btn btn-sm" data-clear-search onClick={onClear}>{L`Очистить`}</button>
    </div>
  );
}

/** The search at the top of a picker; clearing it from the empty grid puts the cursor back in it. */
export function PickerSearch({ id, value, onChange, inputRef }: {
  id: string; value: string; onChange: (v: string) => void; inputRef?: RefObject<HTMLInputElement | null>;
}) {
  return (
    <div className="tb-search item-picker-search">
      <span className="ms">search</span>
      <input type="text" id={id} ref={inputRef} placeholder={L`Поиск…`} value={value} autoComplete="off" onChange={(e) => onChange(e.target.value)} />
    </div>
  );
}

/**
 * An effect's picture: its own where the builder has one, else drawn out of the game's particles
 * (preview3d/effect-thumb.ts) once the card is on screen, the glyph until then.
 */
export function FxThumb({ id, picture }: { id: string; picture: string | null }) {
  const [drawn, setDrawn] = useState<string | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // a kinetic gem is an animation: nothing to draw
    if (picture || id.startsWith('kinetic-') || !ref.current) return undefined;
    let gone = false;
    const seen = new IntersectionObserver((at) => {
      if (!at.some((e) => e.isIntersecting)) return;
      seen.disconnect();
      void import('../preview3d/effect-thumb.ts').then(({ effectThumb }) => effectThumb(id)).then((uri) => { if (!gone) setDrawn(uri); }, () => {});
    });
    seen.observe(ref.current);
    return () => { gone = true; seen.disconnect(); };
  }, [id, picture]);
  const shown = picture || drawn;
  return shown
    ? <span className="card-thumb"><img src={shown} alt="" loading="lazy" /></span>
    : <div className="fx-glyph" ref={ref}><span className="ms">{id.startsWith('kinetic-') ? 'directions_run' : 'auto_awesome'}</span></div>;
}
