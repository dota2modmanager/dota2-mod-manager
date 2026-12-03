/* What the status bar's match mode pill says (shell/MatchPill.tsx), from the state Rust tells
 * (crates/mm-core/src/owner/owner_match.rs). */
import type { MatchState } from '../api/app.ts';

export interface PillModel {
  on: boolean;
  /** the words beside the switch; empty while match mode is off */
  text: string;
  /** what hovering the words says */
  title: string;
  /** the words open the dialog, and say so with an arrow */
  chevron: boolean;
  /** the looks are not paused yet: Dota is running and holds its files */
  pending: boolean;
  /** the looks are paused: a pause icon stands beside the words */
  paused: boolean;
  /** off, and never turned on: the first click opens the dialog that explains it, the next turns it on */
  explain: boolean;
}

export function pillModel(s: MatchState | null): PillModel {
  if (!s?.on) {
    // the first time the switch explains itself; after that it just turns on
    const explain = !s?.seen;
    return { on: false, text: '', chevron: false, pending: false, paused: false, explain,
      title: explain ? L`Матч-режим: нажми, чтобы узнать подробности, нажми ещё раз, чтобы включить.` : L`Матч-режим: нажми, чтобы включить.` };
  }
  if (s.pending) {
    return { on: true, chevron: true, pending: true, paused: false, explain: false, text: L`Пауза после закрытия Dota`,
      title: L`Dota открыта и держит свои файлы: пауза начнётся, когда ты её закроешь.` };
  }
  return { on: true, chevron: true, pending: false, paused: true, explain: false, text: L`Образы героев на паузе`,
    title: L`Образы из Конструктора героев на паузе, у каждого героя в игре его собственные образы.` };
}
