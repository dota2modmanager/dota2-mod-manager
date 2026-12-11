/* What the Event screen shows, worked out by views/event.ts from the event's state
 * (event/source.ts) and drawn by EventScreen.tsx. */
import type { Days, Join, Members, Side } from './source.ts';

export interface MilestoneRow {
  at: number;
  icon: string;
  /** the manifest's name once the mark is done, the category's own name while it is not */
  reward: string;
  done: boolean;
  /** the manifest's webp for the mark's reward: only once the mark is done and the manifest is here */
  preview: string | null;
}

/** One hidden item, as the screen lists it. `attr` is the hint, only for a keeper and only for a watched section. */
export interface StashRow {
  id: string;
  name: string;
  cat: string;
  hero: string;
  /** the attribute of the hero it hides with: 'str', 'agi', 'int', 'all', or '' for no hint */
  attr: string;
  watched: boolean;
  found: string | null;
}

export interface CandidateRow { itemId: string; name: string; cat: string; votes: number; mine: boolean; top: boolean }
export interface CatRow { cat: string; votes: number; mine: boolean; top: boolean }

/** The panel of the player's own side; the other side's is never drawn. */
export type Panel =
  | { kind: 'pranksters'; endsAt: number; cands: CandidateRow[]; used: number }
  | { kind: 'keepers'; endsAt: number; cats: CatRow[]; used: number };

export interface FeedRow {
  id: number;
  who: string;
  side: Side | null;
  text: string;
  /** the points the line gave, when it gave any */
  points: number | null;
  at: number;
}

export interface EventModel {
  /** a new key draws the screen fresh; the same key updates it in place, so a game in play is not lost */
  key: number;
  dates: string;
  snow: number;
  wearing: boolean;
  /** the name of the test account the event is played under, when there is no real sign-in */
  test: string | null;
  downloads: number;
  milestones: MilestoneRow[];
  /** days won by each side: the score of the sides */
  days: Days;
  /** today's points of each side so far, an average per player, and the midnight that ends the day */
  dayAvg: Record<Side, number>;
  dayEndsAt: number;
  /** the player's own points, and what the games gave today */
  mine: number;
  today: number;
  members: Members;
  /** the side a join is paid for now */
  reinforce: Side | null;
  side: Side | null;
  join: Join;
  stashes: StashRow[];
  /** how many were hidden this round, and how many of them are found */
  hidden: number;
  found: number;
  panel: Panel | null;
  feed: FeedRow[];
  bests: Record<string, number>;
}

export interface EventActions {
  setSnow: (level: number) => void;
  wear: () => void;
  join: (side: Side) => void;
  /** to the item builder, where the hiding and the finding happen */
  toBuilder: () => void;
  watch: (cat: string) => void;
  /** a game ended: keeps the record, gives the player points (within the day cap), returns the best */
  finish: (game: string, score: number) => number;
  /** the key the site's gift game gave: a small dialog, then the worker spends it on the account */
  giftCode: () => void;
}

/** "5 min ago" and the like, for the feed. */
export function ago(at: number, now: number = Date.now()): string {
  const min = Math.max(0, Math.floor((now - at) / 60_000));
  if (min < 1) return L`только что`;
  if (min < 60) return L`${min} мин назад`;
  const h = Math.floor(min / 60);
  if (h < 24) return L`${h} ч назад`;
  return L`${Math.floor(h / 24)} дн назад`;
}

/** m:ss to the end of a round, or h:mm:ss for a long one. */
export function clock(ms: number): string {
  const s = Math.max(0, Math.ceil(ms / 1000));
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), r = s % 60;
  const two = (n: number) => String(n).padStart(2, '0');
  return h ? `${h}:${two(m)}:${two(r)}` : `${m}:${two(r)}`;
}

/** What a side is called. */
export const sideName = (s: Side): string => (s === 'keepers' ? L`Хранители` : L`Проказники`);
/** What one player of a side is called ("You are a keeper"). */
export const sideRole = (s: Side): string => (s === 'keepers' ? L`Хранитель` : L`Проказник`);
export const attrName = (a: string): string => (a === 'str' ? L`силы` : a === 'agi' ? L`ловкости` : a === 'int' ? L`интеллекта` : a === 'all' ? L`универсала` : '');
