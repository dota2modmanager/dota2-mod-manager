/* Map ground-line appearance controls: per-mark colour swatch + popover (8 presets + hex input),
 * plus a compact "Вид линий" group with Brightness ("Яркость") and Width ("Толщина") sliders. */
import { useEffect, useRef, useState } from 'react';
import type { MapLineStyle } from '../../api/app.ts';
import {
  LINE_OPACITY_MAX,
  LINE_OPACITY_MIN,
  LINE_WIDTH_MAX,
  LINE_WIDTH_MIN,
  MARK_DEFAULT_COLORS,
  type MapMarkKey,
  isDefaultLineStyle,
  markColorHex,
  markPresets,
  normalizeHex,
} from './line-style.ts';

export function MarkColorButton({
  mark,
  style,
  onPick,
}: {
  mark: MapMarkKey;
  style: MapLineStyle;
  onPick: (hex: string | null) => void;
}) {
  const [open, setOpen] = useState(false);
  const current = markColorHex(style, mark);
  const stock = MARK_DEFAULT_COLORS[mark];
  const [draft, setDraft] = useState(current);
  const wrapRef = useRef<HTMLDivElement>(null);

  useEffect(() => { setDraft(current); }, [current]);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: PointerEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node)) setOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    document.addEventListener('pointerdown', onDown);
    document.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('pointerdown', onDown);
      document.removeEventListener('keydown', onKey);
    };
  }, [open]);

  const presets = markPresets(mark);

  return (
    <div className="opt-mark-color" ref={wrapRef}>
      <button
        type="button"
        className="opt-mark-swatch"
        aria-label={L`Цвет линии`}
        aria-expanded={open}
        title={current}
        style={{ backgroundColor: current }}
        onClick={() => setOpen((was) => !was)}
      />
      {open && (
        <div className="opt-color-pop" role="dialog" aria-label={L`Цвет линии`}>
          <div className="opt-color-presets">
            {presets.map((hex) => {
              const active = current === hex;
              const isStock = hex === stock;
              return (
                <button
                  key={hex}
                  type="button"
                  className={`opt-color-chip ${active ? 'active' : ''}`}
                  style={{ backgroundColor: hex }}
                  title={isStock ? `${hex} (${L`По умолчанию`})` : hex}
                  aria-label={isStock ? L`По умолчанию` : hex}
                  onClick={() => {
                    onPick(isStock ? null : hex);
                    setOpen(false);
                  }}
                />
              );
            })}
          </div>
          <div className="opt-color-hex-row">
            <input
              type="text"
              className="opt-color-hex"
              value={draft}
              maxLength={7}
              spellCheck={false}
              aria-label={L`HEX-код цвета`}
              placeholder="#rrggbb"
              onChange={(e) => {
                const next = e.currentTarget.value;
                setDraft(next);
                const valid = normalizeHex(next);
                if (valid) onPick(valid === stock ? null : valid);
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter') setOpen(false);
              }}
            />
          </div>
        </div>
      )}
    </div>
  );
}

export function LineStyleGroup({
  style,
  onChange,
  onCommit,
  onReset,
}: {
  style: MapLineStyle;
  onChange: (next: MapLineStyle) => void;
  onCommit: () => void;
  onReset: () => void;
}) {
  const isDefault = isDefaultLineStyle(style);
  return (
    <div className="opt-line-style">
      <div className="opt-line-style-head">
        <span>{L`Вид линий`}</span>
        <button type="button" className="opt-line-reset" disabled={isDefault} onClick={onReset}>
          {L`Сбросить`}
        </button>
      </div>
      <label className="opt-line-row">
        <span className="opt-line-label">
          <span>{L`Яркость`}</span>
          <span className="opt-line-val">{`${Math.round(style.opacity * 100)}%`}</span>
        </span>
        <input
          type="range"
          min={LINE_OPACITY_MIN}
          max={LINE_OPACITY_MAX}
          step={0.05}
          value={style.opacity}
          aria-label={L`Яркость`}
          onChange={(e) => onChange({ ...style, opacity: Number(e.currentTarget.value) })}
          onPointerUp={onCommit}
          onKeyUp={onCommit}
          onBlur={onCommit}
        />
      </label>
      <label className="opt-line-row">
        <span className="opt-line-label">
          <span>{L`Толщина`}</span>
          <span className="opt-line-val">{`${style.width.toFixed(1)}×`}</span>
        </span>
        <input
          type="range"
          min={LINE_WIDTH_MIN}
          max={LINE_WIDTH_MAX}
          step={0.1}
          value={style.width}
          aria-label={L`Толщина`}
          onChange={(e) => onChange({ ...style, width: Number(e.currentTarget.value) })}
          onPointerUp={onCommit}
          onKeyUp={onCommit}
          onBlur={onCommit}
        />
      </label>
    </div>
  );
}
