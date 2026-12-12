/* Where the winter event's numbers come from: the road of rewards, the two sides, the feed and the
 * hide-and-seek of the item builder. Everything the screen and the builder know of the event goes
 * through `EventSource`, and all of it is kept by the event's Worker (d2pfx-event):
 *   - the road's count of downloads: GET /event/downloads (event:road, catalog/event_road.rs);
 *   - the game: GET /api/event/state and the moves POST /api/event/{side,vote,watch,seize,score}
 *     (event:state and event:act, catalog/event_game.rs).
 * This window keeps nothing of the game: it asks again every half minute and after every move, and
 * draws the last answer. Every rule is the Worker's; the checks here only spare a call that would fail.
 *
 * The sides play by days: every point a player earns (a find, an item that held, a game, the bonus for
 * joining the smaller side) counts for the player's side that day too. At the day's end the sides'
 * points are compared as an average per player who earned any, and the higher takes the day; the
 * event ends on the count of days won. A round lasts three hours. Pranksters vote for the items of the
 * builder to hide, three votes each; keepers vote for two sections of the builder to watch. When the
 * round ends the Worker hides the three top items in slots of other heroes, and an item hidden from a
 * watched section comes with a hint: the attribute of the hero it went to.
 *
 * Where an item went is not told: the Worker gives a key made of the stash's id and its slot, and this
 * window finds the slot by trying the builder's own (`useSlots`). */
import { REWARD_LIST } from './rewards.ts';
import type { EventGameState } from '../api/app.ts';

export type Side = 'keepers' | 'pranksters';
export const SIDES: Side[] = ['keepers', 'pranksters'];

/** An account has to be this old to take a side. */
export const MIN_AGE_DAYS = 14;
/** One round, ms. */
export const ROUND_MS = 3 * 3600 * 1000;
/** how many items are hidden per round, votes a prankster has, votes a keeper has, and sections watched */
export const HIDDEN = 3;
export const VOTES = 3;
export const WATCH_VOTES = 2;
export const WATCHED = 2;
/** Most personal points the mini-games give in one day. */
export const DAILY_GAME_CAP = 300;
/** A side with more than this share of the members is full; the smaller one is paid for joining. */
export const REINFORCE_SHARE = 0.6;
export const REINFORCE_BONUS = 150;

const FEED_LIMIT = 80;
const SHOWN = 6;
// The Worker is on a daily request quota shared by every open app, so a window asks rarely:
// often while the event screen is open, seldom otherwise, never while the window is hidden.
const POLL_TICK_MS = 30_000;
const POLL_WATCHED_MS = 60_000;
const POLL_IDLE_MS = 600_000;
let watching = false;
/** The event screen is on (true) or left (false): the game is asked for more often while it is seen. */
export const watchEvent = (on: boolean): void => { watching = on; };

/** The road: the count of downloads and the mark's gift. The one table, with the mod each mark
 *  pays and the marks kept for good, lives in event/rewards.ts. */
export const MILESTONES = REWARD_LIST.map(({ at, icon }) => ({ at, icon }));

/** Who is at the screen: the account signed in to the app. */
export interface Me { id: string; name: string }

export type Join = { ok: true; bonus?: number } | { ok: false; why: 'signin' | 'young' | 'unknown' | 'chosen' | 'offline'; days: number };

/** When a Discord account was made: the time is in its id (a snowflake). null for an id that is not one. */
export function accountMade(id: string): number | null {
  if (!/^\d{15,21}$/.test(id)) return null;
  return Number(BigInt(id) >> 22n) + 1420070400000;
}

/** Whether this account may take a side, as far as this window can tell: signed in, and at least MIN_AGE_DAYS old. */
export function mayJoin(me: Me | null, now: number = Date.now()): Join {
  if (!me) return { ok: false, why: 'signin', days: 0 };
  const made = accountMade(me.id);
  if (made === null) return { ok: false, why: 'unknown', days: 0 };
  const days = Math.floor((now - made) / 86_400_000);
  return days >= MIN_AGE_DAYS ? { ok: true } : { ok: false, why: 'young', days };
}

/** One item the pranksters voted for. */
export interface Candidate { itemId: string; name: string; votes: number; cat: string }

/** A hidden item: taken out of `from`, shown in `to`, a slot of another hero ('' until found among the builder's slots). */
export interface Stash {
  id: string;
  itemId: string;
  name: string;
  from: string;
  to: string;
  /** the attribute of the hero it is hidden with: the one hint the keepers get, and only for a watched section */
  toAttr: string;
  /** the section it was taken from, and the hero */
  fromCat: string;
  fromHero: string;
  /** its section was under watch when it was hidden (the keeper's hint came with it) */
  watched: boolean;
  found?: { by: string };
}

export interface Feed {
  id: number;
  who: string;
  side: Side | null;
  /** What makes news: a join, a round's hiding, a find, an escape, a personal record, the day's cap of
   *  the games reached, the download that opened a milestone of the road, and a day won. */
  kind: 'join' | 'hide' | 'find' | 'escape' | 'record' | 'cap' | 'milestone' | 'day';
  title?: string;
  /** everything hidden in a round, for its one 'hide' line */
  titles?: string[];
  /** a day won: the winner's days and the other side's after it; a draw: the keepers' and the pranksters' */
  tally?: [number, number];
  /** a day: the two averages per player, in the order of `tally` */
  avg?: [number, number];
  game?: string;
  score?: number;
  minutes?: number;
  /** what the keepers got, and what the pranksters got, for a find or an escape */
  points?: number;
  held?: number;
  /** a join that paid the reinforcement bonus (in `points`) */
  reinforce?: boolean;
  at: number;
}

/** Days won by each side. */
export interface Days { keepers: number; pranksters: number }
export type Members = Record<Side, number>;

export interface EventState {
  /** the Worker answered at least once */
  live: boolean;
  downloads: number;
  milestones: { at: number; icon: string; done: boolean }[];
  mine: number;
  /** points the games gave today, of DAILY_GAME_CAP */
  today: number;
  days: Days;
  /** today's points of each side so far, as an average per player */
  dayAvg: Record<Side, number>;
  /** the moment that ends today and gives its point */
  dayEndsAt: number;
  members: Members;
  /** the side a join is paid for now, or null */
  reinforce: Side | null;
  feed: Feed[];
  stashes: Stash[];
  side: Side | null;
  /** whether this account may take a side, as the Worker says */
  join: Join;
  round: {
    endsAt: number;
    candidates: Candidate[];
    myVotes: string[];
    /** every section a keeper can watch, most votes first */
    watch: { cat: string; votes: number }[];
    myWatch: string[];
  };
  source: 'worker';
}

export type VoteResult = { ok: true } | { ok: false; why: 'side' | 'spent' | 'signin' | 'offline' };
export type SeizeResult = { ok: true; points: number; minutes: number } | { ok: false; why: 'side' | 'gone' | 'signin' | 'offline' };

/** The builder's slots as the source needs them: the id (`item:<hero>:<equip>`) and the section's title. */
export interface SlotRef { slot: string; cat: string }

export interface EventSource {
  /** The event as the Worker last told it. */
  state(): EventState;
  /** Ask the Worker for the game again; resolves once the answer is drawn. */
  refresh(): Promise<void>;
  /** The builder's slots, for the sections' titles and to find where an item went. */
  useSlots(slots: () => SlotRef[]): void;
  join(side: Side, me: Me | null): Promise<Join>;
  /** a mod of the catalog came down through the app: it goes up to the road's Worker */
  download(key: string, title: string, me: Me | null): void;
  /** the road's count and its last downloads, asked of the event's Worker again */
  refreshRoad(): Promise<void>;
  /** a game ended with `score`: personal points, up to the day's cap. Says how many were counted. */
  score(game: string, score: number): Promise<{ counted: number }>;
  /** a prankster's vote for an item; a second vote for it takes the first back */
  vote(itemId: string, name: string, from: string): Promise<VoteResult>;
  /** a keeper's vote for a section (by its title); a second one takes it back */
  watch(cat: string): Promise<VoteResult>;
  /** a keeper found a hidden item */
  seize(id: string): Promise<SeizeResult>;
  /** the event changed: draw it again. Returns the way to stop listening. */
  onEvent(fn: () => void): () => void;
}

const equipOf = (slot: string): string => slot.split(':')[2] ?? '';
/** A line the Worker says on a side's behalf (a hiding, an escape, a day) names the side by its id, or `draw`: in words. */
const named = (f: Feed): Feed => {
  const who = f.who === 'keepers' ? L`Дозорные` : f.who === 'pranksters' ? L`Проказники` : f.who === 'draw' ? L`День` : null;
  return who ? { ...f, who } : f;
};
const hex = (b: ArrayBuffer): string => [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, '0')).join('');
/** The Worker's key of a stash in a slot: the first 8 bytes of sha256("<id>:<slot>"), hex. */
export async function stashKey(id: string, slot: string): Promise<string> {
  const d = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(`${id}:${slot}`));
  return hex(d.slice(0, 8));
}

const empty = (): EventGameState => ({
  active: false, startsAt: '', endsAt: '', day: 0, dayEndsAt: '', roundEndsAt: '',
  days: { keepers: 0, pranksters: 0 }, today: { keepers: 0, pranksters: 0 }, members: { keepers: 0, pranksters: 0 },
  reinforce: null, watchable: [], stashes: [], feed: [], me: null,
});

type Act = 'side' | 'vote' | 'watch' | 'seize' | 'score';
type Answer = Record<string, unknown> & { error?: string };

function workerSource(): EventSource {
  let g: EventGameState = empty();
  let live = false;
  let slots: () => SlotRef[] = () => [];
  /** stash id -> the slot found for its key; a stash never moves within its round */
  const placed = new Map<string, string>();
  /** the road's count, and the milestone lines this window saw opened (the Worker's feed is the game's) */
  let downloads = 0;
  let roadSeen = false;
  const local: Feed[] = [];
  let localId = -1;
  const listeners = new Set<() => void>();
  const changed = () => { for (const fn of [...listeners]) fn(); };

  /** equip -> the section's title in the builder ('Head'), the equip itself when no slot has it */
  const catOf = (equip: string): string => slots().find((s) => equipOf(s.slot) === equip)?.cat || equip;
  const equipFor = (cat: string): string => g.watchable.find((e) => catOf(e) === cat) ?? cat;

  /** Where each open stash went: tried against the builder's slots once per stash. */
  async function place(): Promise<boolean> {
    const open = g.stashes.filter((t) => !t.found && !placed.has(t.id));
    const all = open.length ? slots().map((s) => s.slot) : [];
    let any = false;
    for (const t of open) {
      for (const slot of all) {
        if (await stashKey(t.id, slot) === t.toKey) { placed.set(t.id, slot); any = true; break; }
      }
    }
    return any;
  }

  let lastAsk = 0;
  async function ask(): Promise<void> {
    lastAsk = Date.now();
    const r = await window.api.event.state().catch(() => null);
    if (!r || r.error) return;
    g = r;
    live = true;
    for (const id of [...placed.keys()]) if (!g.stashes.some((t) => t.id === id)) placed.delete(id);
    changed();
    if (await place()) changed();
  }
  let asking: Promise<void> | null = null;
  const refresh = (): Promise<void> => (asking ??= ask().finally(() => { asking = null; }));

  /** One move, then the game asked again so everybody's part of it is drawn; returns once it is. */
  async function act(action: Act, body: Record<string, unknown>): Promise<Answer> {
    const r: Answer = await window.api.event.act(action, body).catch(() => ({ error: 'offline' }));
    // the caller redraws on return: the state asked before the move would draw it undone
    await (asking ?? Promise.resolve());
    await refresh();
    return r;
  }
  /** the error codes every move shares */
  const common = (e: string | undefined): 'signin' | 'offline' => (e === 'signin' ? 'signin' : 'offline');

  const take = (n: number, last: { who: string; title: string } | null) => {
    const was = downloads;
    if (n === was && roadSeen) return;
    downloads = n;
    // a mark the count crossed while this window watched is news, in the name of the download that crossed it
    const opened = roadSeen ? MILESTONES.filter((m) => was < m.at && n >= m.at).pop() : undefined;
    roadSeen = true;
    if (opened && last) {
      local.unshift({ id: localId--, who: last.who, side: null, kind: 'milestone', title: last.title, score: opened.at, at: Date.now() });
      local.length = Math.min(local.length, 10);
    }
    changed();
  };

  // the game moves by the clock (rounds, days) even when nobody plays: asked again while the window is seen
  window.setInterval(() => {
    if (document.hidden) return;
    if (Date.now() - lastAsk >= (watching ? POLL_WATCHED_MS : POLL_IDLE_MS)) void refresh();
  }, POLL_TICK_MS);
  // a sign-in or a sign-out changes the personal part at once, not at the next tick
  document.addEventListener('mm:account', () => { void (asking ?? Promise.resolve()).then(refresh); });

  return {
    state() {
      const me = g.me;
      const hints = me?.hints ?? {};
      const feed = [...local, ...(g.feed as unknown as Feed[]).map(named)].sort((a, b) => b.at - a.at).slice(0, FEED_LIMIT);
      const join: Join = !me ? { ok: false, why: live ? 'signin' : 'offline', days: 0 }
        : me.join.ok ? { ok: true }
          // the Worker says how many days are left; the screen tells the account's age
          : { ok: false, why: me.join.why, days: me.join.why === 'young' ? Math.max(0, MIN_AGE_DAYS - (me.join.days ?? 0)) : 0 };
      const watchVotes = new Map((me?.watch ?? []).map((w) => [w.equip, w.votes]));
      return {
        live,
        downloads,
        milestones: MILESTONES.map((m) => ({ ...m, done: downloads >= m.at })),
        mine: me?.mine ?? 0,
        today: me?.todayGames ?? 0,
        days: { ...g.days },
        dayAvg: { ...g.today },
        dayEndsAt: Date.parse(g.dayEndsAt) || 0,
        members: { ...g.members },
        reinforce: g.reinforce,
        feed,
        stashes: g.stashes.map((t) => ({
          id: t.id, itemId: t.itemId ?? '', name: t.name, from: t.from ?? '', to: placed.get(t.id) ?? '',
          toAttr: hints[t.id] ?? '', fromCat: catOf(t.fromEquip), fromHero: t.fromHero, watched: t.id in hints,
          ...(t.found ? { found: { by: t.found } } : {}),
        })),
        side: me?.side ?? null,
        join,
        round: {
          endsAt: Date.parse(g.roundEndsAt) || 0,
          candidates: (me?.candidates ?? []).slice(0, SHOWN)
            .map((c) => ({ itemId: c.itemId, name: c.name, votes: c.votes, cat: catOf(c.fromEquip) })),
          myVotes: me?.myVotes?.slice() ?? [],
          watch: g.watchable.map((e) => ({ cat: catOf(e), votes: watchVotes.get(e) ?? 0 }))
            .sort((a, b) => b.votes - a.votes || a.cat.localeCompare(b.cat)),
          myWatch: (me?.myWatch ?? []).map(catOf),
        },
        source: 'worker',
      };
    },
    refresh,
    useSlots(fn) {
      slots = fn;
      void place().then((any) => { if (any) changed(); });
    },
    async join(side, me) {
      const may = mayJoin(me);
      if (!may.ok) return may;
      const r = await act('side', { side });
      if (!r.error) return r.bonus ? { ok: true, bonus: Number(r.bonus) } : { ok: true };
      if (r.error === 'side_chosen') return { ok: false, why: 'chosen', days: 0 };
      if (r.error === 'account_too_new') return { ok: false, why: 'young', days: 0 };
      return { ok: false, why: common(r.error), days: 0 };
    },
    download(key, title, me) {
      if (!key) return;
      // the Worker counts a mod once per account; its answer is the road's count right after it.
      // Nothing waits on it and a failure is dropped: the install has already happened.
      void window.api.event.download(key).then((r) => {
        if ('error' in r || typeof r.downloads !== 'number') return;
        if (r.counted) take(r.downloads, { who: me?.name || L`Ты`, title });
      }).catch(() => {});
    },
    async refreshRoad() {
      const r = await window.api.event.road().catch(() => null);
      if (!r || 'error' in r) return;
      take(r.downloads, r.feed[0] ?? null);
    },
    async score(game, score) {
      if (score <= 0 || !g.me?.side) return { counted: 0 };
      const r = await act('score', { game, score: Math.floor(score) });
      return { counted: typeof r.counted === 'number' ? r.counted : 0 };
    },
    async vote(itemId, name, from) {
      if (g.me?.side !== 'pranksters') return { ok: false, why: 'side' };
      const r = await act('vote', { itemId, name, from });
      if (!r.error) return { ok: true };
      if (r.error === 'votes_spent') return { ok: false, why: 'spent' };
      if (r.error === 'wrong_side') return { ok: false, why: 'side' };
      return { ok: false, why: common(r.error) };
    },
    async watch(cat) {
      if (g.me?.side !== 'keepers') return { ok: false, why: 'side' };
      const r = await act('watch', { equip: equipFor(cat) });
      if (!r.error) return { ok: true };
      if (r.error === 'votes_spent') return { ok: false, why: 'spent' };
      if (r.error === 'wrong_side') return { ok: false, why: 'side' };
      return { ok: false, why: common(r.error) };
    },
    async seize(id) {
      if (g.me?.side !== 'keepers') return { ok: false, why: 'side' };
      const slot = placed.get(id);
      if (!slot) return { ok: false, why: 'gone' };
      const r = await act('seize', { stashId: id, slot });
      if (!r.error) return { ok: true, points: Number(r.points) || 0, minutes: Number(r.minutes) || 0 };
      if (r.error === 'wrong_side') return { ok: false, why: 'side' };
      if (r.error === 'signin' || r.error === 'offline' || r.error === 'slow') return { ok: false, why: common(r.error) };
      return { ok: false, why: 'gone' };
    },
    onEvent(fn) {
      listeners.add(fn);
      return () => { listeners.delete(fn); };
    },
  };
}

let source: EventSource | null = null;
/** The one source of the window. */
export const eventSource = (): EventSource => (source ??= workerSource());
