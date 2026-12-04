/* The match mode dialog, opened from the status bar's pill (shell/MatchPill.tsx): how it works, and
 * what a restart costs. It only explains; the pill's own switch turns match mode on. It is a sibling
 * of the pill's group, not inside it: the group clips what overflows it. */
export function MatchDialog() {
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
    </div>
  );
}
