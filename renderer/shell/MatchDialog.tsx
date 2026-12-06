/* The match mode dialog, opened from the status bar's pill (shell/MatchPill.tsx): how it works, and
 * what a restart costs. The pill's own switch turns match mode on. With match mode on, "Plan to play
 * as" lets the player name their hero before Dota starts, in the Hero builder's grid, and a section
 * says whether Steam's launch options have the flag Dota needs to report the match: when they lack
 * it, it offers the flag to copy; when they have it, it says it was detected. It is a sibling of the
 * pill's group, not inside it: the group clips what overflows it. */
import { useEffect, useRef, useState } from 'react';
import type { MatchState } from '../api/app.ts';
import { heroName } from '../ui/hero-name.ts';
import { launchFlagState, waitLines } from './match-pill.ts';
import { useHeroPortrait } from './match-portrait.ts';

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

/** "Plan to play as": the hero the player will play, named before Dota starts. Choosing happens in the
 * Hero builder's grid (`onChoose`); with Dota open it waits, since the game holds its files. */
function PlanRow({ state, busy, onChoose, onClear }: { state: MatchState; busy: boolean; onChoose: () => void; onClear: () => void }) {
  const closed = !state.dotaRunning;
  const working = busy || !!state.step;
  const named = state.applied && state.appliedName ? heroName(state.appliedName) : null;
  const picture = useHeroPortrait(state.applied);
  const clear = L`Убрать выбор`;
  const another = L`Выбрать другого героя`;
  // what the button says when hovered: why it waits; with a hero, who it is and that it picks another; with none its words say it
  const tip = !closed ? L`Закрой Dota, чтобы выбрать героя.` : named ? `${named}. ${another}` : undefined;
  const face = picture ? <img className="md-plan-portrait" src={picture} alt="" /> : <span className="ms md-plan-portrait" aria-hidden="true">person</span>;
  return (
    <div className="md-plan">
      <span className="md-label">{L`Планирую играть за`}</span>
      <p className="md-note">{L`Ставит на паузу надетые предметы всех остальных героев, пока Dota не закроется или ты не сбросишь выбор.`}</p>
      {/* one line: one pill that chooses, with the hero in it and only the icon to say so, and a red button to give the choice up */}
      <div className="md-plan-row">
        <button type="button" className={`md-plan-btn${named ? ' has-hero' : ''}`} id="matchPlanChoose" title={tip}
          aria-label={named ? `${named}. ${another}` : undefined} disabled={!closed || working} onClick={onChoose}>
          {named ? <>{face}<span className="md-plan-name">{named}</span><span className="ms" aria-hidden="true">ads_click</span></>
            : <><span className="ms" aria-hidden="true">ads_click</span>{L`Выбрать героя`}</>}
        </button>
        {named && (
          <button type="button" className="md-plan-icon danger" id="matchPlanClear" title={clear} aria-label={clear} disabled={!closed || working} onClick={onClear}>
            <span className="ms" aria-hidden="true">close</span>
          </button>
        )}
      </div>
      {!closed && (
        <p className="md-warn">
          <span className="ms" aria-hidden="true">warning</span>
          <span>{L`Закрой Dota, чтобы выбрать героя.`}</span>
        </p>
      )}
    </div>
  );
}

export function MatchDialog({ state, busy, onSteam, onChoose, onClear }: {
  state: MatchState | null; busy: boolean; onSteam: () => void; onChoose: () => void; onClear: () => void;
}) {
  const flag = launchFlagState(state);
  const counting = !!state && (state.closeAt !== null || state.revertAt !== null);
  const now = useAppClock(state, counting);
  const waits = waitLines(state, now());
  const lines = ([['revert', waits.revert], ['close', waits.close]] as const).filter(([, words]) => words);
  return (
    <div className="match-dialog" role="dialog" aria-label={L`Матч-режим`}>
      <span className="md-title">{L`Матч-режим`}</span>
      {/* what it does, what is true until the hero is chosen (in bold, so it is not read as a caveat), what everyone else sees */}
      <p className="md-note">
        {L`Образы остаются только у твоего героя.`}{' '}
        <strong className="md-lead">{L`Ничего не приостановлено, пока ты не выберешь героя: сейчас или во время драфта.`}</strong>{' '}
        {L`Тогда все остальные герои в матче показывают свои внутриигровые предметы, то есть без модов.`}
      </p>
      {lines.length > 0 && (
        <div className="md-state">
          {lines.map(([key, words]) => (
            <p key={key} className="md-timer">
              <span className="ms" aria-hidden="true">timer</span>
              <span>{words}</span>
            </p>
          ))}
        </div>
      )}
      <div className="md-how">
        <span className="md-label">{L`Как это работает:`}</span>
        {/* two ways in: the hero named before Dota starts (no restart), or picked in the draft and restarted for */}
        <p className="md-steps"><span className="md-path-label">{L`Заранее:`}</span> {L`Включи матч-режим → Выбери героя → Запусти Dota`}</p>
        <p className="md-steps"><span className="md-path-label">{L`В драфте:`}</span> {L`Включи матч-режим → Выбери героя → Перезапусти из приложения → Переподключись`}</p>
        <p className="md-warn">
          <span className="ms" role="img" aria-label={L`Предупреждение`} title={L`Предупреждение`}>warning</span>
          <span>{L`Перезапуск занимает время, можно потерять игровое время.`}</span>
        </p>
        <p className="md-tip">
          <span className="ms" role="img" aria-label={L`Совет`} title={L`Совет`}>lightbulb</span>
          <span>{L`Перезапускай сразу после выбора героя.`}</span>
        </p>
      </div>
      {state?.on && <PlanRow state={state} busy={busy} onChoose={onChoose} onClear={onClear} />}
      {flag === 'missing' && (
        <div className="md-flag">
          <span className="md-label">{L`Флаг параметра запуска`}</span>
          <p className="md-note">{L`Dota может сообщать о состоянии матча, только если в параметрах запуска есть следующий флаг. Если при запуске прямо из Steam приложение не распознаёт состояние матча, добавь его.`}</p>
          <button type="button" className="md-flag-pill" title={L`Скопировать и открыть Steam`} aria-label={`${LAUNCH_FLAG}. ${L`Скопировать и открыть Steam`}`} onClick={onSteam}>
            <span className="md-flag-text">{LAUNCH_FLAG}</span>
            <span className="ms" aria-hidden="true">content_copy</span>
            <span className="ms" aria-hidden="true">open_in_new</span>
          </button>
          <p className="md-warn">
            <span className="ms" aria-hidden="true">warning</span>
            <span>{L`Нет флага в параметрах запуска. Добавь его, только если состояние матча не распознаётся.`}</span>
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
