/* The match mode dialog, opened from the status bar's pill (shell/MatchPill.tsx): how it works, and
 * what a restart costs. It only explains; the pill's own switch turns match mode on. With match mode
 * on, a section says whether Steam's launch options have the flag Dota needs to report the match: when
 * they lack it, it offers the flag to copy; when they have it, it says it was detected. It is a
 * sibling of the pill's group, not inside it: the group clips what overflows it. */
import { useEffect, useRef, useState } from 'react';
import type { MatchState } from '../api/app.ts';
import { launchFlagState, refreshButton, waitLines } from './match-pill.ts';

/** The launch option Dota needs to report the match. */
export const LAUNCH_FLAG = '-gamestateintegration';

/** The app's clock, kept from the last state: the window's own clock is never compared with it. */
function useAppClock(state: MatchState | null, counting: boolean): () => number {
  const offset = useRef(0);
  const [, setTick] = useState(0);
  if (state) offset.current = state.now - Date.now();
  useEffect(() => {
    if (!counting) return;
    const id = setInterval(() => setTick((t) => t + 1), 1000);
    return () => clearInterval(id);
  }, [counting]);
  return () => Date.now() + offset.current;
}

export function MatchDialog({ state, busy, onSteam, onRefresh }: {
  state: MatchState | null; busy: boolean; onSteam: () => void; onRefresh: () => void;
}) {
  const flag = launchFlagState(state);
  const counting = !!state && (state.closeAt !== null || state.revertAt !== null || (!state.silent && state.silentAt !== null));
  const now = useAppClock(state, counting);
  const waits = waitLines(state, now());
  const refresh = refreshButton(state);
  return (
    <div className="match-dialog" role="dialog" aria-label={L`Матч-режим`}>
      <span className="md-title">{L`Матч-режим`}</span>
      <p className="md-note">{L`Образы остаются только у твоего героя. Остальные на паузе, поэтому все видят те предметы, которые надели сами.`}</p>
      {(refresh !== 'hidden' || waits.close || waits.revert || waits.silent) && (
        <div className="md-state">
          {refresh !== 'hidden' && (
            <button type="button" className="md-refresh" disabled={refresh === 'disabled' || busy} onClick={onRefresh}>
              <span className="ms" aria-hidden="true">refresh</span>{L`Обновить состояние`}
            </button>
          )}
          {([['revert', waits.revert], ['close', waits.close], ['silent', waits.silent]] as const).map(([key, words]) => words && (
            <p key={key} className="md-timer">
              <span className="ms" aria-hidden="true">timer</span>
              <span>{words}</span>
            </p>
          ))}
        </div>
      )}
      <div className="md-how">
        <span className="md-label">{L`Как это работает:`}</span>
        <p className="md-steps">{L`Включи матч-режим → выбери героя → перезапусти из приложения → переподключись`}</p>
        <p className="md-warn">
          <span className="ms" role="img" aria-label={L`Предупреждение`} title={L`Предупреждение`}>warning</span>
          <span>{L`Перезапуск занимает время, можно потерять игровое время.`}</span>
        </p>
        <p className="md-tip">
          <span className="ms" role="img" aria-label={L`Совет`} title={L`Совет`}>lightbulb</span>
          <span>{L`Перезапускай сразу после выбора героя.`}</span>
        </p>
      </div>
      {flag === 'missing' && (
        <div className="md-flag">
          <span className="md-label">{L`Флаг параметра запуска`}</span>
          <p className="md-note">{L`Dota сообщает о состоянии матча, только если в параметрах запуска есть следующий флаг. При запуске прямо из Steam без параметров запуска приложение может не распознать состояние матча`}</p>
          <button type="button" className="md-flag-pill" title={L`Скопировать и открыть Steam`} aria-label={`${LAUNCH_FLAG}. ${L`Скопировать и открыть Steam`}`} onClick={onSteam}>
            <span className="md-flag-text">{LAUNCH_FLAG}</span>
            <span className="ms" aria-hidden="true">content_copy</span>
            <span className="ms" aria-hidden="true">open_in_new</span>
          </button>
          <p className="md-note">{L`Кнопка «Играть» добавляет его сама, а Steam просит подтвердить.`}</p>
          <p className="md-warn">
            <span className="ms" aria-hidden="true">warning</span>
            <span>{L`Нет флага в параметрах запуска`}</span>
          </p>
        </div>
      )}
      {flag === 'found' && (
        <div className="md-flag">
          <span className="md-label">{L`Флаг параметра запуска`}</span>
          <button type="button" className="md-flag-pill" title={L`Скопировать и открыть Steam`} aria-label={`${LAUNCH_FLAG}. ${L`Скопировать и открыть Steam`}`} onClick={onSteam}>
            <span className="md-flag-text">{LAUNCH_FLAG}</span>
            <span className="ms" aria-hidden="true">content_copy</span>
            <span className="ms" aria-hidden="true">open_in_new</span>
          </button>
          <p className="md-ok">
            <span className="ms" aria-hidden="true">check_circle</span>
            <span>{L`Флаг найден в параметрах запуска`}</span>
          </p>
        </div>
      )}
    </div>
  );
}
