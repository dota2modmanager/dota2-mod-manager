/* The Clarity profile: one press for a weak computer or a clean picture, one press back
 * (crates/mm-core/src/presets/clarity.rs says what it bundles and why it is not a preset). It is
 * drawn as a ready-made preset is, covers, a line of chips and one button, so it reads as one of
 * them; each chip says where its mod stands, so "back as it was" never has to be taken on trust. */
import { useState, type CSSProperties } from 'react';
import { motion } from 'motion/react';
import { Thumb } from '../library/Thumb.tsx';
import { cardMotion } from './PresetCard.tsx';
import type { ClarityRow, RowState, VideoCost } from './clarity.ts';
import type { PresetsActions, PresetsModel } from './model.ts';

const STATE: Record<RowState, (r: ClarityRow) => string> = {
  todo: () => L`будет добавлен`,
  on: () => L`уже включён`,
  ours: () => L`включён профилем`,
  kept: (r) => L`оставлен твой: ${r.by || ''}`,
};

const COST: Record<VideoCost, () => string> = {
  shadows: () => L`Тени`,
  ssao: () => L`Затенение (SSAO)`,
  specular: () => L`Блики`,
  smallLights: () => L`Свет от фонарей`,
  treeWind: () => L`Ветер на деревьях`,
  water: () => L`Сложная вода`,
  shaders: () => L`Высокое качество шейдеров`,
};

const ICON: Record<RowState, string> = { todo: 'radio_button_unchecked', on: 'check_circle', ours: 'check_circle', kept: 'do_not_disturb_on' };

export function ClarityCard({ v, index, actions }: { v: NonNullable<PresetsModel['clarity']>; index: number; actions: PresetsActions['clarity'] }) {
  // installing three mods and building the map's pak takes long enough to press twice
  const [busy, setBusy] = useState(false);
  const run = (f: () => Promise<void>) => { setBusy(true); f().finally(() => setBusy(false)); };
  // one button, as on a ready-made preset: put it on, finish putting it on, or take it back
  const apply = (
    <button className="btn btn-sm btn-primary" id="clarityApply" disabled={busy} onClick={() => run(actions.apply)}>
      {v.applied ? L`Применить` : <><span className="ms">download</span>{L`Установить`}</>}
    </button>
  );
  const revert = (
    <button className="btn btn-sm" id="clarityRevert" disabled={busy} onClick={() => run(actions.revert)}>
      <span className="ms">undo</span>{L`Вернуть как было`}
    </button>
  );
  return (
    <motion.div className={`preset-card ready${v.applied ? ' is-active' : ''}`} id="clarityCard" style={{ '--i': index } as CSSProperties} {...cardMotion()}>
      <div className="preset-head">
        <div className="preset-name">{L`Слабый ПК и чистая картинка`}</div>
        {v.applied && <span className="preset-on"><span className="ms">check_circle</span>{L`Включён`}</span>}
        <span className="text-meta">{v.count}</span>
        {v.applied && !v.complete && revert}
        {v.complete ? (v.applied ? revert : <span className="text-meta" id="clarityDone">{L`Всё уже включено`}</span>) : apply}
      </div>
      <div className="preset-about">{L`Убирает с карты то, что тяжело рисовать и что мешает видеть бой, и ставит лёгкие моды из каталога. Добавляется к тому, что уже включено, ничего не выключает, а «Вернуть как было» убирает только то, что добавил профиль.`}</div>
      <div className="preset-strip">
        {v.strip.map((thumb, i) => <Thumb key={i} thumb={thumb} cls="preset-thumb" />)}
      </div>
      <div className="preset-cats">
        {v.rows.map((r) => (
          <span key={r.kind + r.name} className={`preset-cat clarity-${r.state}`} title={STATE[r.state](r)}>
            <span className="ms">{ICON[r.state]}</span>
            {r.kind === 'decor' ? L`Оптимизация карты: уровень «Минимум»` : r.name}
          </span>
        ))}
      </div>
      {v.costs.length > 0 && (
        <div className="preset-hint">
          <span className="ms">tune</span>
          <span>
            {L`В настройках видео самой Dota ещё включено:`} <b>{v.costs.map((c) => COST[c]()).join(', ')}</b>.{' '}
            {L`Их меняет только сама игра: менеджер их не трогает.`}
          </span>
        </div>
      )}
    </motion.div>
  );
}
