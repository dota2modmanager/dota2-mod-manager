/* Where the winter event's numbers come from: the road of rewards, the two sides, the feed and the
 * hide-and-seek of the item builder. Everything the screen and the builder know of the event goes
 * through `EventSource`; the one implementation today keeps it all in this window's localStorage
 * (`mm-event`), with example numbers to start from (event/demo.ts). The day the catalog's worker
 * serves the event, the screen swaps this for a channel and nothing else moves (docs/winter-event).
 *
 * The rules are the real ones, and the checks here are only a hint: a server has to repeat them.
 *
 * The sides play by days: every point a player earns (a find, an item that held, a game, the bonus for
 * joining the smaller side) is the player's and counts for the player's side that day too. At midnight
 * the sides' points of the day are compared as an average per player who earned any that day, so
 * neither the larger side nor the one with fewer idle members wins by numbers alone, and the higher
 * takes the day; the event ends on the count of days won. The rounds
 * of the hide-and-seek are where points come from and decide nothing by themselves. Games count for at
 * most DAILY_GAME_CAP a day. Joining the smaller side when the other holds over REINFORCE_SHARE of the
 * members pays REINFORCE_BONUS.
 *
 * A round lasts three hours. Pranksters vote for the items of the builder to hide, three votes each,
 * one to an item; keepers vote for sections of the builder to watch, two votes each. When the round
 * ends the three top items are hidden in the slots of three other heroes, the watched sections are
 * told to the keepers by a hint, and the votes start again. A hidden item is found by a click in the
 * builder: the keeper who finds it gets more points the sooner; an item nobody found pays the
 * pranksters who voted for it, one a minute for as long as it stayed hidden, and 100 more. Each item
 * pays only the people behind it on both sides, so neither side's average swells by a whole side. That is why the count is by the clock and not by a click (`advance`).
 */
import { seed } from './demo.ts';
import { REWARD_LIST } from './rewards.ts';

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
/** Most personal points the mini-games give in one calendar day. */
export const DAILY_GAME_CAP = 300;
/** A side with more than this share of the members is full; the smaller one is paid for joining. */
export const REINFORCE_SHARE = 0.6;
export const REINFORCE_BONUS = 150;

const KEY = 'mm-event';
const ROUND_KEY = 'mm-event-round';
const FEED_LIMIT = 80;
const SHOWN = 6;

/** The road: the count of downloads and the mark's gift. The one table, with the mod each mark
 *  pays and the marks kept for good, lives in event/rewards.ts. */
export const MILESTONES = REWARD_LIST.map(({ at, icon }) => ({ at, icon }));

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
  /** the player voted for it to be hidden: only the voters are paid when it holds */
  mine?: boolean;
  found?: { by: string; at: number };
}

export interface Feed {
  id: number;
  who: string;
  side: Side | null;
  /** Only what makes news is written: a join, a round's hiding, a find, an escape, a round won, a
   *  personal record, the day's cap of the games reached, the download that opened a milestone, and
   *  a day won. 'download', 'game' and 'round' are lines of older saves, which the screen leaves out. */
  kind: 'download' | 'game' | 'join' | 'hide' | 'find' | 'escape' | 'round' | 'record' | 'cap' | 'milestone' | 'day';
  title?: string;
  /** everything hidden in a round, for its one 'hide' line */
  titles?: string[];
  /** a day won: the winner's days and the other side's after it; a draw: the keepers' and the pranksters' */
  tally?: [number, number];
  /** a day: the two averages per player, in the order of `tally` */
  avg?: [number, number];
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

/** Days won by each side. */
export interface Days { keepers: number; pranksters: number }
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
/** The midnight that starts the day of `t`, and the one that ends it. */
const dayStart = (t: number): number => new Date(t).setHours(0, 0, 0, 0);
const dayEnd = (t: number): number => new Date(t).setHours(24, 0, 0, 0);

/** How many points a day the other players of a side bring on average, in this example: steady
 *  through the day, a little different every day and for each side, the same on every look. */
function exampleRate(side: Side, day: string): number {
  let h = 2166136261;
  for (const ch of `${side}/${day}`) h = Math.imul(h ^ ch.charCodeAt(0), 16777619);
  return 200 + ((h >>> 0) % 160);
}

/** The share of a side's members who earn anything on a day, in this example. */
function exampleActive(side: Side, day: string): number {
  let h = 2166136261;
  for (const ch of `${day}/${side}`) h = Math.imul(h ^ ch.charCodeAt(0), 16777619);
  return 0.3 + ((h >>> 0) % 20) / 100;
}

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
  days: Days;
  members: Members;
  /** points the games gave on `day` */
  games: { day: string; points: number };
  /** the day being played, and the points the player earned in it; '' before the first look */
  today: { day: string; mine: number };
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
  days: Days;
  /** today's points of each side so far, as an average per player */
  dayAvg: Record<Side, number>;
  /** the midnight that ends today and gives its point */
  dayEndsAt: number;
  members: Members;
  /** the side a join is paid for now, or null */
  reinforce: Side | null;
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
  /** a mod of the catalog came down through the app: it goes up to the road's Worker */
  download(key: string, title: string, me: Me | null): void;
  /** the road's count and its last downloads, asked of the event's Worker again */
  refreshRoad(): Promise<void>;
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
      s.days ??= base.days;
      s.today ??= base.today;
      delete s.rounds;
      delete s.decided;
      s.members ??= base.members;
      s.mine = typeof s.mine === 'number' ? s.mine : 0;
      s.games ??= base.games;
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

  /** Points the player earned: theirs, and their side's for today. */
  function earn(points: number): void {
    // a point earned after midnight belongs to the new day: close the old one first
    rollDay(Date.now());
    s.mine += points;
    s.today.mine += points;
  }

  /** Today's points of a side as an average per player who earned any: the player's own, counted
   *  once they earned something, and the active other players of the example, who earn at their
   *  steady rate through the day (`frac` of it gone). */
  function dayAvg(side: Side, day: string, frac: number): number {
    const others = Math.max(1, Math.round((s.members[side] - (s.side === side ? 1 : 0)) * exampleActive(side, day)));
    const mine = s.side === side ? s.today.mine : 0;
    return Math.round((exampleRate(side, day) * frac * others + mine) / (others + (mine > 0 ? 1 : 0)));
  }

  /** Give the point of a day that is over to the side with the higher average, once; a draw gives none. */
  function rollDay(now: number): boolean {
    const day = dayKey(now);
    if (s.today.day === day) return false;
    if (s.today.day) {
      const avg: Record<Side, number> = { keepers: dayAvg('keepers', s.today.day, 1), pranksters: dayAvg('pranksters', s.today.day, 1) };
      const win: Side | null = avg.keepers > avg.pranksters ? 'keepers' : avg.pranksters > avg.keepers ? 'pranksters' : null;
      const at = dayStart(now);
      if (win) {
        const lose: Side = win === 'keepers' ? 'pranksters' : 'keepers';
        s.days[win] += 1;
        say({ who: win === 'keepers' ? L`Хранители` : L`Проказники`, side: win, kind: 'day', tally: [s.days[win], s.days[lose]], avg: [avg[win], avg[lose]], at });
      } else {
        say({ who: L`День`, side: null, kind: 'day', tally: [s.days.keepers, s.days.pranksters], avg: [avg.keepers, avg.pranksters], at });
      }
    }
    s.today = { day, mine: 0 };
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
      if (s.side === 'pranksters' && t.mine) earn(minutes + 100);
      say({ who: L`Проказники`, side: 'pranksters', kind: 'escape', title: t.name, minutes, held: minutes + 100, at: r.endsAt });
    }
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
        at: ends - len, watched: watched.includes(p.fromCat), mine: r.myVotes.includes(c.itemId),
      });
    }
    // one line for the whole round's hiding, not one per item
    if (stashes.length) say({ who: L`Проказники`, side: 'pranksters', kind: 'hide', titles: stashes.map((t) => t.name), at: ends - len });
    s.stashes = stashes;
    s.round = { endsAt: ends, cands: [], myVotes: [], watch: [], myWatch: [] };
    changed();
  }

  // The road's count is the Worker's (catalog/event_road.rs), never this window's. A mark the count
  // crossed while this window watched is news, said in the name of the download that crossed it;
  // the first answer of a run only sets the count, so an old mark is not announced again.
  let roadSeen = false;
  const take = (downloads: number, last: { who: string; title: string } | null) => {
    const was = s.downloads;
    if (downloads === was && roadSeen) return;
    s.downloads = downloads;
    const opened = roadSeen ? MILESTONES.filter((m) => was < m.at && downloads >= m.at).pop() : undefined;
    roadSeen = true;
    if (opened && last) say({ who: last.who, side: null, kind: 'milestone', title: last.title, score: opened.at });
    changed();
  };

  return {
    state(place) {
      const now = Date.now();
      if (rollDay(now)) changed();
      if (place) advance(place, now);
      const r = s.round;
      const frac = (now - dayStart(now)) / (dayEnd(now) - dayStart(now));
      return {
        downloads: s.downloads,
        milestones: MILESTONES.map((m) => ({ ...m, done: s.downloads >= m.at })),
        mine: s.mine,
        today: s.games.day === dayKey(Date.now()) ? s.games.points : 0,
        days: { ...s.days },
        dayAvg: { keepers: dayAvg('keepers', s.today.day, frac), pranksters: dayAvg('pranksters', s.today.day, frac) },
        dayEndsAt: dayEnd(now),
        members: { ...s.members },
        reinforce: reinforcing(s.members),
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
      earn(bonus);
      say({ who: name(me), side, kind: 'join', ...(bonus ? { reinforce: true, points: bonus } : {}) });
      changed();
      return bonus ? { ok: true, bonus } : may;
    },
    download(key, title, me) {
      if (!key) return;
      // the Worker counts a mod once per account; its answer is the road's count right after it.
      // Nothing waits on it and a failure is dropped: the install has already happened.
      void window.api.event.download(key).then((r) => {
        if ('error' in r || typeof r.downloads !== 'number') return;
        if (r.counted) take(r.downloads, { who: name(me), title });
      }).catch(() => {});
    },
    async refreshRoad() {
      const r = await window.api.event.road().catch(() => null);
      if (!r || 'error' in r) return;
      take(r.downloads, r.feed[0] ?? null);
    },
    score(game, score, me, record) {
      if (score <= 0) return { counted: 0 };
      const day = dayKey(Date.now());
      if (s.games.day !== day) s.games = { day, points: 0 };
      // past the cap the game is played but does not count
      const counted = Math.max(0, Math.min(score, DAILY_GAME_CAP - s.games.points));
      const before = s.games.points;
      s.games.points += counted;
      earn(counted);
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
      earn(points);
      say({ who: name(me), side: 'keepers', kind: 'find', title: t.name, minutes, points });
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
