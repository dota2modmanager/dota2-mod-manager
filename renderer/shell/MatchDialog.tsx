/* The match mode dialog, opened from the status bar's pill (shell/MatchPill.tsx): how it works, and
 * what a restart costs. The pill's own switch turns match mode on. Two sections follow, each of which
 * folds: "Plan to play as" lets the player name their hero before Dota starts, in the Hero builder's
 * grid, and the launch option section says whether Steam's launch options have the flag Dota needs to
 * report the match: when they lack it, it offers the flag to copy; when they have it, it says it was
 * detected. With match mode off both are shown all the same, their buttons out of reach, so a player
 * sees what turning it on adds. What a section is for stays on its title line, folded or not (the
 * hero with the buttons to choose and clear, or the flag itself); what folds is the text under it.
 * It is a sibling of the pill's group, not inside it: the group clips what overflows it. */
import { useEffect, useRef, useState, type ReactNode } from 'react';
import type { MatchState } from '../api/app.ts';
import { heroName } from '../ui/hero-name.ts';
import { flagSection, waitLines } from './match-pill.ts';
import { markPlanSeen, planIsNew } from './match-new.ts';
import { useHeroPortrait } from './match-portrait.ts';

/** The launch option Dota needs to report the match. */
export const LAUNCH_FLAG = '-gamestateintegration';

/** Which sections are folded: both start folded, since what each is for is on its title line, and the
 * launch option is one Windows needs none of. Kept while the app runs, so a dialog closed and opened
 * again is as it was left. */
const folded = { plan: true, flag: true };

/** A section's fold: whether it is open, and the click that turns it over. */
function useFold(key: keyof typeof folded): [boolean, () => void] {
  const [, draw] = useState(0);
  return [!folded[key], () => { folded[key] = !folded[key]; draw((n) => n + 1); }];
}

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

/** A section that folds: its title with an arrow, which turns it over, `badge` after the title, `aside`
 * at the right of the title whether folded or not, and under it, when open, the text. */
function Fold({ className, title, open, onToggle, badge, aside, children }: {
  className: string; title: string; open: boolean; onToggle: () => void; badge?: ReactNode; aside: ReactNode; children: ReactNode;
}) {
  return (
    <div className={className}>
      <div className="md-fold-head">
        <button type="button" className="md-fold-toggle" aria-expanded={open} onClick={onToggle}>
          <span className={`ms md-fold-chev${open ? '' : ' folded'}`} aria-hidden="true">expand_more</span>
          <span className="md-label">{title}</span>
          {badge}
        </button>
        <div className="md-fold-aside">{aside}</div>
      </div>
      {open && children}
    </div>
  );
}

/** What hovering a control says while match mode is off: it is there to be seen, not used. */
const offTip = (): string => L`Включи матч-режим, чтобы пользоваться этим.`;

/** "Plan to play as": the hero the player will play, named before Dota starts. Choosing happens in the
 * Hero builder's grid (`onChoose`); with Dota open it waits, since the game holds its files. With match
 * mode off the section is shown with its controls out of reach. `fresh`: it says "New" beside its title. */
function PlanRow({ state, busy, fresh, onChoose, onClear }: { state: MatchState | null; busy: boolean; fresh: boolean; onChoose: () => void; onClear: () => void }) {
  const [open, toggle] = useFold('plan');
  const on = !!state?.on;
  const closed = !state?.dotaRunning;
  const working = busy || !!state?.step;
  const named = state?.applied && state.appliedName ? heroName(state.appliedName) : null;
  const picture = useHeroPortrait(state?.applied ?? null);
  const clear = L`Убрать выбор`;
  const another = L`Выбрать другого героя`;
  // what the button says when hovered: why it is out of reach (match mode off, or Dota open and holding its files); with a hero, who it is and that it picks another; with none its words say it
  const tip = !on ? offTip() : !closed ? L`Закрой Dota, чтобы выбрать героя.` : named ? `${named}. ${another}` : undefined;
  const face = picture ? <img className="md-plan-portrait" src={picture} alt="" /> : <span className="ms md-plan-portrait" aria-hidden="true">person</span>;
  // on the title line: one pill that chooses, with the hero in it and only the icon to say so, and a red button to give the choice up
  const aside = (
    <>
      <button type="button" className={`md-plan-btn${named ? ' has-hero' : ''}`} id="matchPlanChoose" title={tip}
        aria-label={!on ? offTip() : named ? `${named}. ${another}` : undefined} disabled={!on || !closed || working} onClick={onChoose}>
        {named ? <>{face}<span className="md-plan-name">{named}</span><span className="ms" aria-hidden="true">ads_click</span></>
          : <><span className="ms" aria-hidden="true">ads_click</span><span className="md-plan-label">{L`Выбрать героя`}</span></>}
      </button>
      {named && (
        <button type="button" className="md-plan-icon danger" id="matchPlanClear" title={on ? clear : offTip()} aria-label={on ? clear : offTip()} disabled={!on || !closed || working} onClick={onClear}>
          <span className="ms" aria-hidden="true">close</span>
        </button>
      )}
    </>
  );
  return (
    <Fold className="md-plan" title={L`Планирую играть за`} open={open} onToggle={toggle} aside={aside}
      badge={fresh && <span className="md-new">{L`Новое`}</span>}>
      <p className="md-note">{L`Ставит на паузу надетые предметы всех остальных героев, пока Dota не закроется или ты не сбросишь выбор.`}</p>
      {on && !closed && (
        <p className="md-warn">
          <span className="ms" aria-hidden="true">warning</span>
          <span>{L`Закрой Dota, чтобы выбрать героя.`}</span>
        </p>
      )}
    </Fold>
  );
}

/** The launch option Dota needs: the flag, to copy, on the title line, and under it, when open, why and
 * whether Steam has it. With match mode off ('off') it is there out of reach, and says why but not
 * whether Steam has it: nothing is read before match mode is on. */
function FlagSection({ flag, onSteam }: { flag: 'off' | 'missing' | 'found'; onSteam: () => void }) {
  const [open, toggle] = useFold('flag');
  const off = flag === 'off';
  const what = off ? offTip() : `${LAUNCH_FLAG}. ${L`Скопировать и открыть Steam`}`;
  const pill = (
    <button type="button" className="md-flag-pill" title={what} aria-label={off ? `${LAUNCH_FLAG}. ${what}` : what} disabled={off} onClick={onSteam}>
      <span className="md-flag-text">{LAUNCH_FLAG}</span>
      <span className="ms" aria-hidden="true">content_copy</span>
      <span className="ms" aria-hidden="true">open_in_new</span>
    </button>
  );
  return (
    <Fold className="md-flag" title={L`Флаг параметра запуска`} open={open} onToggle={toggle} aside={pill}>
      {flag !== 'found' && (
        <p className="md-note">{L`Dota может сообщать о состоянии матча, только если в параметрах запуска есть следующий флаг. Если при запуске прямо из Steam приложение не распознаёт состояние матча, добавь его.`}</p>
      )}
      {flag === 'missing' && (
        <p className="md-warn">
          <span className="ms" aria-hidden="true">warning</span>
          <span>{L`Нет флага в параметрах запуска. Добавь его, только если состояние матча не распознаётся.`}</span>
        </p>
      )}
      {flag === 'found' && (
        <p className="md-ok">
          <span className="ms" aria-hidden="true">check_circle</span>
          <span>{L`Флаг найден в параметрах запуска`}</span>
        </p>
      )}
    </Fold>
  );
}

export function MatchDialog({ state, busy, onSteam, onChoose, onClear }: {
  state: MatchState | null; busy: boolean; onSteam: () => void; onChoose: () => void; onClear: () => void;
}) {
  const flag = flagSection(state);
  // The dialog is where "Plan to play as" is, so opening it is seeing it: the dot on the pill goes at once,
  // and the tag stays for this opening, since a tag that vanished as the player looked at it would not
  // have been read.
  const [fresh] = useState(planIsNew);
  useEffect(markPlanSeen, []);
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
      <PlanRow state={state} busy={busy} fresh={fresh} onChoose={onChoose} onClear={onClear} />
      {flag && <FlagSection flag={flag} onSteam={onSteam} />}
    </div>
  );
}
