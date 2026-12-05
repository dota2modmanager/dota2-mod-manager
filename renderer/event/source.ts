/* Where the winter event's numbers come from: the road of rewards, the two sides, the feed and the
 * hide-and-seek of the item builder. Everything the screen and the builder know of the event goes
 * through `EventSource`; the one implementation today keeps it all in this window's localStorage
 * (`mm-event`), with example numbers to start from (event/demo.ts). The day the catalog's worker
 * serves the event, the screen swaps this for a channel and nothing else moves (docs/winter-event).
 *
 * The rules are the real ones, and the checks here are only a hint: a server has to repeat them.
 *
 * The sides play by rounds, not by points: a round goes to the pranksters when any item hidden in it
 * outlasts HOLD_MS (found later than that, or never), and to the keepers when every one was found
 * inside it; the event ends on the count of rounds won. Points (games, finds, escapes) are personal and
 * decide nothing; games count for at most DAILY_GAME_CAP a day. Joining the smaller side when the other
 * holds over REINFORCE_SHARE of the members pays REINFORCE_BONUS.
 *
 * A round lasts three hours. Pranksters vote for the items of the builder to hide, three votes each,
 * one to an item; keepers vote for sections of the builder to watch, two votes each. When the round
 * ends the three top items are hidden in the slots of three other heroes, the watched sections are
 * told to the keepers by a hint, and the votes start again. A hidden item is found by a click in the
 * builder: the keepers get more points the sooner, the pranksters one a minute for as long as it
 * stayed hidden. That is why the count is by the clock and not by a click (`advance`).
 */
import { seed } from './demo.ts';

export type Side = 'keepers' | 'pranksters';
export const SIDES: Side[] = ['keepers', 'pranksters'];

/** An account has to be this old to take a side. */
export const MIN_AGE_DAYS = 14;
/** One round, ms; `localStorage['mm-event-round']` (seconds) shortens it for trying. */
export const ROUND_MS = 3 * 3600 * 1000;
/** how many items are hidden per round, votes a prankster has, votes a keeper has, and sections watched */
export const HIDDEN = 3;
export const VOTES = 3;
export const WATCH_VOTES = 2;
export const WATCHED = 2;
/** A hidden item that stays unfound this long wins the round for the pranksters. */
export const HOLD_MS = 60 * 60 * 1000;
/** Most personal points the mini-games give in one calendar day. */
export const DAILY_GAME_CAP = 300;
/** A side with more than this share of the members is full; the smaller one is paid for joining. */
export const REINFORCE_SHARE = 0.6;
export const REINFORCE_BONUS = 150;

const KEY = 'mm-event';
const ROUND_KEY = 'mm-event-round';
const FEED_LIMIT = 80;
const SHOWN = 6;

/** The road: the count of downloads, and the mod everyone gets on reaching it (an example until the owner decides). */
export const MILESTONES = [
  { at: 5000, icon: 'visibility' },
  { at: 15000, icon: 'map' },
  { at: 30000, icon: 'pets' },
  { at: 50000, icon: 'local_fire_department' },
  { at: 80000, icon: 'person' },
] as const;

/** Who is at the screen: a signed-in account, or the test one the event alone knows. */
export interface Me { id: string; name: string }

export type Join = { ok: true; bonus?: number } | { ok: false; why: 'signin' | 'young' | 'unknown' | 'chosen'; days: number };

/** When a Discord account was made: the time is in its id (a snowflake). null for an id that is not one. */
export function accountMade(id: string): number | null {
  if (!/^\d{15,21}$/.test(id)) return null;
  return Number(BigInt(id) >> 22n) + 1420070400000;
}

/** Whether this account may take a side: signed in, and at least MIN_AGE_DAYS old. */
export function mayJoin(me: Me | null, now: number = Date.now()): Join {
  if (!me) return { ok: false, why: 'signin', days: 0 };
  const made = accountMade(me.id);
  if (made === null) return { ok: false, why: 'unknown', days: 0 };
  const days = Math.floor((now - made) / 86_400_000);
  return days >= MIN_AGE_DAYS ? { ok: true } : { ok: false, why: 'young', days };
}

/** One item the pranksters voted for. `from` is its slot. */
export interface Candidate { itemId: string; name: string; from: string; votes: number; cat: string }

/** A hidden item: taken out of `from`, shown in `to`, a slot of another hero. */
export interface Stash {
  id: string;
  itemId: string;
  name: string;
  from: string;
  to: string;
  toHero: string;
  /** the attribute of the hero it is hidden with: the one hint the keepers get, and only for a watched section */
  toAttr: string;
  votes: number;
  at: number;
  /** the section it was taken from, and the hero */
  fromCat: string;
  fromHero: string;
  /** its section was under watch when it was hidden */
  watched: boolean;
  found?: { by: string; at: number };
}

export interface Feed {
  id: number;
  who: string;
  side: Side | null;
  /** Only what makes news is written: a join, a round's hiding, a find, an escape, a round won, a
   *  personal record, the day's cap of the games reached, and the download that opened a milestone.
   *  'download' and 'game' are lines of older saves, which the screen leaves out. */
  kind: 'download' | 'game' | 'join' | 'hide' | 'find' | 'escape' | 'round' | 'record' | 'cap' | 'milestone';
  title?: string;
  /** everything hidden in a round, for its one 'hide' line */
  titles?: string[];
  /** a round won: the winner's rounds and the other side's, after it */
  tally?: [number, number];
  game?: string;
  score?: number;
  votes?: number;
  minutes?: number;
  /** what the keepers got, and what the pranksters got, for a find or an escape */
  points?: number;
  held?: number;
  /** a join that paid the reinforcement bonus (in `points`) */
  reinforce?: boolean;
  /** a game whose points were cut by the daily cap */
  capped?: boolean;
  at: number;
}

/** Rounds won by each side, and the last one. */
export interface Rounds { keepers: number; pranksters: number; last?: { winner: Side; at: number } }
export type Members = Record<Side, number>;

/** The side that is short of people (the other holds over REINFORCE_SHARE), or null when they are even enough. */
export function reinforcing(m: Members): Side | null {
  const total = m.keepers + m.pranksters;
  if (total <= 0) return null;
  if (m.keepers / total > REINFORCE_SHARE) return 'pranksters';
  if (m.pranksters / total > REINFORCE_SHARE) return 'keepers';
  return null;
}

const dayKey = (t: number): string => { const d = new Date(t); return `${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`; };

/** What `place` says of the slot it picked for an item. */
export interface Placed { to: string; toHero: string; toAttr: string; fromCat: string; fromHero: string }
/** Picks a slot of another hero for an item taken from `from`, never one of `taken` (event/place.ts). */
export type Place = (from: string, taken: { slots: string[]; heroes: string[] }) => Placed | null;

/** What is kept between runs. */
export interface Saved {
  v: 1;
  downloads: number;
  /** the player's own points */
  mine: number;
  rounds: Rounds;
  members: Members;
  /** points the games gave on `day` */
  games: { day: string; points: number };
  /** the round of the current stashes already has its winner */
  decided: boolean;
  side: Side | null;
  next: number;
  feed: Feed[];
  stashes: Stash[];
  round: { endsAt: number; cands: Candidate[]; myVotes: string[]; watch: { cat: string; votes: number }[]; myWatch: string[] };
}

export interface EventState {
  downloads: number;
  milestones: { at: number; icon: string; done: boolean }[];
  mine: number;
  /** points the games gave today, of DAILY_GAME_CAP */
  today: number;
  rounds: Rounds;
  members: Members;
  /** the side a join is paid for now, or null */
  reinforce: Side | null;
  /** who took the round of the current stashes, once it is known */
  verdict: Side | null;
  /** when the freshest unfound stash turns HOLD_MS old; null when none is open */
  holdEndsAt: number | null;
  feed: Feed[];
  stashes: Stash[];
  side: Side | null;
  round: {
    endsAt: number;
    candidates: Candidate[];
    myVotes: string[];
    watch: { cat: string; votes: number }[];
    myWatch: string[];
  };
  source: 'local';
}

export type VoteResult = { ok: true } | { ok: false; why: 'side' | 'spent' };
export type SeizeResult = { ok: true; points: number; minutes: number } | { ok: false; why: 'side' | 'gone' };

export interface EventSource {
  /** The event as it stands. With `place`, a round that is over is counted first. */
  state(place?: Place): EventState;
  join(side: Side, me: Me | null): Join;
  /** a mod of the catalog came down through the app */
  download(key: string, title: string, me: Me | null): void;
  /** a game ended with `score`: personal points, up to the day's cap. Says how many were counted. */
  score(game: string, score: number, me: Me | null, record: boolean): { counted: number };
  /** a prankster's vote for an item; a second vote for it takes the first back */
  vote(itemId: string, name: string, from: string, cat: string): VoteResult;
  /** a keeper's vote for a section; a second one takes it back */
  watch(cat: string): VoteResult;
  /** a keeper found a hidden item */
  seize(id: string, me: Me | null): SeizeResult;
  /** the event changed: draw it again. Returns the way to stop listening. */
  onEvent(fn: () => void): () => void;
}

/** What finding a stash is worth to the keepers, by how long into the round it was: 400, falling in a line to 100. */
export const findPoints = (since: number, round: number): number => Math.round(400 - 300 * Math.min(1, Math.max(0, since / round)));
/** What a stash is worth to the pranksters, a point a minute for as long as it was hidden. */
export const hiddenPoints = (ms: number): number => Math.floor(Math.max(0, ms) / 60_000);

/** Highest first, a tie settled by the draw. */
function top<T extends { votes: number }>(list: T[], n: number): T[] {
  return list.filter((x) => x.votes > 0).map((x) => ({ x, r: Math.random() }))
    .sort((a, b) => b.x.votes - a.x.votes || a.r - b.r).slice(0, n).map((e) => e.x);
}

function roundMs(): number {
  try {
    const s = Number(localStorage.getItem(ROUND_KEY));
    if (s >= 5) return s * 1000;
  } catch { /* no storage */ }
  return ROUND_MS;
}

function read(): Saved | null {
  try {
    const s = JSON.parse(localStorage.getItem(KEY) || 'null');
    if (s && s.v === 1 && Array.isArray(s.feed) && s.round) {
      // an older save lacks the round count and the personal score: fill them in, keep the rest
      const base = seed(Date.now(), ROUND_MS);
      s.rounds ??= base.rounds;
      s.members ??= base.members;
      s.mine = typeof s.mine === 'number' ? s.mine : 0;
      s.games ??= base.games;
      s.decided ??= false;
      delete s.points;
      return s as Saved;
    }
  } catch { /* nothing kept, or not readable */ }
  return null;
}

function localSource(): EventSource {
  const now = Date.now();
  let s: Saved = read() ?? seed(now, roundMs());
  // stored at once: without a round on disk its end is a new one every run, and it never comes
  const save = () => { try { localStorage.setItem(KEY, JSON.stringify(s)); } catch { /* full or private */ } };
  save();
  const listeners = new Set<() => void>();
  const changed = () => { save(); for (const fn of [...listeners]) fn(); };
  const name = (me: Me | null) => me?.name || L`Ты`;
  const say = (e: Omit<Feed, 'id' | 'at'> & { at?: number }) => {
    s.feed.unshift({ ...e, id: s.next++, at: e.at ?? Date.now() });
    s.feed.length = Math.min(s.feed.length, FEED_LIMIT);
  };

  /** Decide the round of the current stashes once its winner is known: an item that outlasted HOLD_MS
   *  (or is still open at the end of the round) is the pranksters', all found in time is the keepers'. */
  function settle(at: number, final: boolean): boolean {
    if (s.decided || !s.stashes.length) return false;
    let win: Side | null = null;
    let when = at;
    for (const t of s.stashes) {
      if ((t.found?.at ?? at) - t.at > HOLD_MS) { win = 'pranksters'; when = Math.min(when, t.at + HOLD_MS); break; }
    }
    const open = s.stashes.some((t) => !t.found);
    if (!win && open && final) win = 'pranksters';
    if (!win && !open) { win = 'keepers'; when = Math.max(...s.stashes.map((t) => t.found?.at ?? 0)); }
    if (!win) return false;
    s.decided = true;
    s.rounds[win] += 1;
    s.rounds.last = { winner: win, at: when };
    const lose: Side = win === 'keepers' ? 'pranksters' : 'keepers';
    say({ who: win === 'keepers' ? L`Хранители` : L`Проказники`, side: win, kind: 'round', tally: [s.rounds[win], s.rounds[lose]], at: when });
    return true;
  }

  /** Count a round that ended, once, by the clock: what stayed hidden, what the votes chose, where it goes. */
  function advance(place: Place, at: number): void {
    const r = s.round;
    if (at < r.endsAt) return;
    const len = roundMs();
    for (const t of s.stashes) {
      if (t.found) continue;
      const minutes = hiddenPoints(r.endsAt - t.at);
      // the points are the player's own: only a prankster gets them
      if (s.side === 'pranksters') s.mine += minutes + 100;
      say({ who: L`Проказники`, side: 'pranksters', kind: 'escape', title: t.name, minutes, held: minutes + 100, at: r.endsAt });
    }
    settle(r.endsAt, true);
    s.decided = false;
    const watched = top(r.watch, WATCHED).map((w) => w.cat);
    // a round that was missed whole is skipped: the next end is the first one still to come
    const ends = r.endsAt + (Math.floor((at - r.endsAt) / len) + 1) * len;
    const stashes: Stash[] = [];
    const taken = { slots: [] as string[], heroes: [] as string[] };
    for (const c of top(r.cands, HIDDEN)) {
      const p = place(c.from, taken);
      if (!p) continue;
      taken.slots.push(p.to);
      taken.heroes.push(p.toHero);
      stashes.push({
        id: `${ends}-${stashes.length}`, itemId: c.itemId, name: c.name, from: c.from, ...p, votes: c.votes,
        at: ends - len, watched: watched.includes(p.fromCat),
      });
    }
    // one line for the whole round's hiding, not one per item
    if (stashes.length) say({ who: L`Проказники`, side: 'pranksters', kind: 'hide', titles: stashes.map((t) => t.name), at: ends - len });
    s.stashes = stashes;
    s.round = { endsAt: ends, cands: [], myVotes: [], watch: [], myWatch: [] };
    changed();
  }

  return {
    state(place) {
      if (place) advance(place, Date.now());
      if (settle(Date.now(), false)) changed();
      const r = s.round;
      const open = s.stashes.filter((t) => !t.found);
      return {
        downloads: s.downloads,
        milestones: MILESTONES.map((m) => ({ ...m, done: s.downloads >= m.at })),
        mine: s.mine,
        today: s.games.day === dayKey(Date.now()) ? s.games.points : 0,
        rounds: { ...s.rounds },
        members: { ...s.members },
        reinforce: reinforcing(s.members),
        verdict: s.decided ? (s.rounds.last?.winner ?? null) : null,
        holdEndsAt: open.length ? Math.max(...open.map((t) => t.at)) + HOLD_MS : null,
        feed: s.feed.slice(),
        stashes: s.stashes.map((t) => ({ ...t })),
        side: s.side,
        round: {
          endsAt: r.endsAt,
          candidates: [...r.cands].sort((a, b) => b.votes - a.votes || a.name.localeCompare(b.name)).slice(0, SHOWN),
          myVotes: r.myVotes.slice(),
          watch: [...r.watch].sort((a, b) => b.votes - a.votes || a.cat.localeCompare(b.cat)),
          myWatch: r.myWatch.slice(),
        },
        source: 'local',
      };
    },
    join(side, me) {
      const may = mayJoin(me);
      if (!may.ok) return may;
      if (s.side) return { ok: false, why: 'chosen', days: 0 };
      // a side that is short of people pays the one who joins it
      const bonus = reinforcing(s.members) === side ? REINFORCE_BONUS : 0;
      s.side = side;
      s.members[side] += 1;
      s.mine += bonus;
      say({ who: name(me), side, kind: 'join', ...(bonus ? { reinforce: true, points: bonus } : {}) });
      changed();
      return bonus ? { ok: true, bonus } : may;
    },
    download(key, title, me) {
      if (!key) return;
      s.downloads += 1;
      // a download is news only when it opens a milestone of the road
      const opened = MILESTONES.find((m) => m.at === s.downloads);
      if (opened) say({ who: name(me), side: s.side, kind: 'milestone', title, score: opened.at });
      changed();
    },
    score(game, score, me, record) {
      if (score <= 0) return { counted: 0 };
      const day = dayKey(Date.now());
      if (s.games.day !== day) s.games = { day, points: 0 };
      // past the cap the game is played but does not count
      const counted = Math.max(0, Math.min(score, DAILY_GAME_CAP - s.games.points));
      const before = s.games.points;
      s.games.points += counted;
      s.mine += counted;
      // a game is news when it beats the player's record, or when it fills the day's cap
      if (record) say({ who: name(me), side: s.side, kind: 'record', game, score, ...(counted ? { points: counted } : {}) });
      if (before < DAILY_GAME_CAP && s.games.points >= DAILY_GAME_CAP) say({ who: name(me), side: s.side, kind: 'cap', score: DAILY_GAME_CAP });
      changed();
      return { counted };
    },
    vote(itemId, itemName, from, cat) {
      const r = s.round;
      const mine = r.myVotes.indexOf(itemId);
      if (mine >= 0) {
        r.myVotes.splice(mine, 1);
        const c = r.cands.find((x) => x.itemId === itemId);
        if (c && --c.votes <= 0) r.cands.splice(r.cands.indexOf(c), 1);
        changed();
        return { ok: true };
      }
      if (s.side !== 'pranksters') return { ok: false, why: 'side' };
      if (r.myVotes.length >= VOTES) return { ok: false, why: 'spent' };
      r.myVotes.push(itemId);
      // the other pranksters of the example sometimes vote along
      const along = Math.random() < 0.7 ? 1 + Math.floor(Math.random() * 4) : 0;
      const c = r.cands.find((x) => x.itemId === itemId);
      if (c) c.votes += 1 + along;
      else r.cands.push({ itemId, name: itemName, from, cat, votes: 1 + along });
      changed();
      return { ok: true };
    },
    watch(cat) {
      const r = s.round;
      const mine = r.myWatch.indexOf(cat);
      if (mine >= 0) {
        r.myWatch.splice(mine, 1);
        const w = r.watch.find((x) => x.cat === cat);
        if (w && --w.votes <= 0) r.watch.splice(r.watch.indexOf(w), 1);
        changed();
        return { ok: true };
      }
      if (s.side !== 'keepers') return { ok: false, why: 'side' };
      if (r.myWatch.length >= WATCH_VOTES) return { ok: false, why: 'spent' };
      r.myWatch.push(cat);
      const along = Math.random() < 0.7 ? 1 + Math.floor(Math.random() * 4) : 0;
      const w = r.watch.find((x) => x.cat === cat);
      if (w) w.votes += 1 + along;
      else r.watch.push({ cat, votes: 1 + along });
      changed();
      return { ok: true };
    },
    seize(id, me) {
      if (s.side !== 'keepers') return { ok: false, why: 'side' };
      const t = s.stashes.find((x) => x.id === id);
      if (!t || t.found) return { ok: false, why: 'gone' };
      const at = Date.now();
      const minutes = hiddenPoints(at - t.at);
      const points = findPoints(at - t.at, roundMs());
      t.found = { by: name(me), at };
      s.mine += points;
      say({ who: name(me), side: 'keepers', kind: 'find', title: t.name, minutes, points });
      settle(at, false);
      changed();
      return { ok: true, points, minutes };
    },
    onEvent(fn) {
      listeners.add(fn);
      return () => { listeners.delete(fn); };
    },
  };
}

let source: EventSource | null = null;
/** The one source of the window. */
export const eventSource = (): EventSource => (source ??= localSource());
