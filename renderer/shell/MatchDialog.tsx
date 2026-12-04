/* The match mode dialog, opened from the status bar's pill (shell/MatchPill.tsx): how it works, and
 * what a restart costs. It only explains; the pill's own switch turns match mode on. When Steam's
 * launch options lack the flag Dota needs to report the match, a row says so and puts it on the
 * clipboard. It is a sibling of the pill's group, not inside it: the group clips what overflows it. */
import type { MatchState } from '../api/app.ts';

export function MatchDialog({ state, onSteam }: { state: MatchState | null; onSteam: () => void }) {
  const flag = state?.flag;
  return (
    <div className="match-dialog" role="dialog" aria-label={L`Матч-режим`}>
      <span className="md-title">{L`Матч-режим`}</span>
      <p className="md-note">{L`Образы остаются только у твоего героя. Остальные на паузе, поэтому все видят те предметы, которые надели сами.`}</p>
      <div className="md-how">
        <span className="md-label">{L`Как это работает:`}</span>
        <p className="md-steps">{L`Включи матч-режим → выбери героя → перезапусти из приложения → переподключись`}</p>
      </div>
      <p className="md-warn">
        <span className="ms" role="img" aria-label={L`Предупреждение`} title={L`Предупреждение`}>warning</span>
        <span>{L`Перезапуск занимает время, можно потерять игровое время.`}</span>
      </p>
      <p className="md-tip">
        <span className="ms" role="img" aria-label={L`Совет`} title={L`Совет`}>lightbulb</span>
        <span>{L`Перезапускай сразу после выбора героя.`}</span>
      </p>
      {state?.on && flag === false && (
        <div className="md-flag">
          <span className="md-label">{L`Параметр запуска`}</span>
          <p className="md-note">{L`Dota сообщает о матче, только если запущена с «-gamestateintegration». «Играть» здесь добавляет его сам, а Steam спросит, можно ли; при запуске из Steam допиши его в параметры запуска Dota 2.`}</p>
          <div className="md-flag-row">
            <span className="md-flag-state warn">{L`В параметрах Steam параметра нет`}</span>
            <button type="button" className="btn btn-sm" onClick={onSteam}>
              <span className="ms" aria-hidden="true">content_copy</span>{L`Скопировать и открыть Steam`}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
