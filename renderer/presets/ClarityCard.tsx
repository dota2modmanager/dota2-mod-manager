/* The Clarity profile: one press for a weak computer or a clean picture, one press back
 * (crates/mm-core/src/presets/clarity.rs says what it bundles and why it is not a preset). The card
 * lists each thing it puts on and where it stands, so "back as it was" never has to be taken on trust. */
import { useState } from 'react';
import { catIcon } from '../core/categories.ts';
import type { ClarityRow, ClarityView, RowState, VideoCost } from './clarity.ts';
import type { PresetsActions } from './model.ts';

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

export function ClarityCard({ v, actions }: { v: ClarityView; actions: PresetsActions['clarity'] }) {
  // installing three mods and building the map's pak takes long enough to press twice
  const [busy, setBusy] = useState(false);
  const run = (f: () => Promise<void>) => { setBusy(true); f().finally(() => setBusy(false)); };
  return (
    <div className={`preset-card clarity-card${v.applied ? ' is-active' : ''}`} id="clarityCard">
      <div className="preset-head">
        <span className="ms clarity-glyph">speed</span>
        <div className="preset-name">{L`Слабый ПК и чистая картинка`}</div>
        {v.applied && <span className="preset-on"><span className="ms">check_circle</span>{L`Включён`}</span>}
        {v.applied && (
          <button className="btn btn-sm" id="clarityRevert" disabled={busy} onClick={() => run(actions.revert)}>
            <span className="ms">undo</span>{L`Вернуть как было`}
          </button>
        )}
        <button className={`btn btn-sm${v.complete ? '' : ' btn-primary'}`} id="clarityApply" disabled={busy || v.complete}
          onClick={() => run(actions.apply)}>
          {v.complete ? L`Применён` : L`Применить`}
        </button>
      </div>
      <div className="preset-about">{L`Убирает с карты то, что тяжело рисовать и что мешает видеть бой, и ставит лёгкие моды из каталога. Добавляется к тому, что уже включено, ничего не выключает, а «Вернуть как было» убирает только то, что добавил профиль.`}</div>
      <ul className="clarity-rows">
        {v.rows.map((r) => (
          <li key={r.kind + r.name} className={`clarity-row is-${r.state}`}>
            <span className="ms">{catIcon(r.categoryId)}</span>
            <span className="clarity-name">{r.kind === 'decor' ? L`Оптимизация карты: уровень «Минимум»` : r.name}</span>
            <span className="clarity-state"><span className="ms">{ICON[r.state]}</span>{STATE[r.state](r)}</span>
          </li>
        ))}
      </ul>
      {v.costs.length > 0 && (
        <div className="preset-hint clarity-costs">
          <span className="ms">tune</span>
          <span>
            {L`В настройках видео самой Dota ещё включено:`} <b>{v.costs.map((c) => COST[c]()).join(', ')}</b>.{' '}
            {L`Их меняет только сама игра: менеджер их не трогает.`}
          </span>
        </div>
      )}
    </div>
  );
}
