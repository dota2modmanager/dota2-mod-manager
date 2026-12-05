/* The winter event's tab: shown while the event runs, with the screen of renderer/event/. This reads
 * the event's state (event/source.ts), the account and the builder's slots, works out what the
 * screen shows and hands it over; the links to the rest of the app are here too: the install of a
 * catalog mod counts on the road (eventDownload) and the item builder is where things are hidden
 * and found (event/hide.ts).
 *
 * The router keeps a screen it has built and shows it as it was left, so this one draws itself again
 * every time its pane is shown and every half minute while it is open: the clock of the round runs
 * whether or not anybody is looking. */
import { state } from '../core/store.ts';
import { pane, registerView, switchView } from '../core/router.ts';
import { toast } from '../ui/toast.ts';
import { confirmDialog } from '../ui/dialog.ts';
import { paint } from '../ui/transitions.ts';
import { catalogName } from '../ui/catalog-name.ts';
import { eventToday, EVENTS } from '../ui/season.ts';
import { keepBest, setSnow, snowAmount, winterPrefs } from '../ui/winter.ts';
import { wearWinter, wearingWinter } from '../ui/theme.ts';
import { cosmeticName } from '../ui/cosmetic-name.ts';
import { showEvent } from '../event/EventScreen.tsx';
import { gameTitle } from '../event/games/games.ts';
import { sideName, type EventActions, type EventModel, type FeedRow, type Panel } from '../event/model.ts';
import { eventMe } from '../event/me.ts';
import { placeIn, watchable } from '../event/place.ts';
import { DAILY_GAME_CAP, eventSource, HIDDEN, mayJoin, WATCHED, type Feed, type Place, type Side } from '../event/source.ts';
import { itemCosmeticSlots } from './item-builder.ts';

registerView('event', () => draw());

const REWARDS: Record<number, () => string> = {
  5000: () => L`вид вардов`,
  15000: () => L`карта`,
  30000: () => L`курьер`,
  50000: () => L`вид Рошана`,
  80000: () => L`набор героя`,
};

let key = 0;
let hooked = false;
let lastDraw = 0;

/** `place` for a round that is over, once the builder's slots are loaded: without them nothing can be hidden, so nothing is counted. */
function counter(): Place | undefined {
  if (!state.cosmeticSlots?.length) return undefined;
  return placeIn(itemCosmeticSlots(), state.heroAttrs || {});
}

function dates(): string {
  const e = EVENTS.find((x) => x.look === 'winter');
  if (!e) return '';
  const day = ([mo, d]: [number, number]) => new Date(2000, mo - 1, d).toLocaleDateString(window.I18N_LANG === 'ru' ? 'ru-RU' : 'en-US', { day: 'numeric', month: 'long' });
  return `${day(e.from)} — ${day(e.to)}`;
}

function feedRow(e: Feed): FeedRow {
  const title = e.title ? `«${e.kind === 'download' ? catalogName(e.title) : cosmeticName(e.title)}»` : '';
  let text = '';
  let points: number | null = null;
  switch (e.kind) {
    case 'download': text = L`скачал ${title}`; break;
    case 'game': text = e.capped ? L`сыграл в «${gameTitle(e.game || '')}» (дневной лимит игр)` : L`сыграл в «${gameTitle(e.game || '')}»`; points = e.score ?? null; break;
    case 'join': text = e.reinforce ? L`встал на сторону: ${e.side ? sideName(e.side) : ''} · подкрепление` : L`встал на сторону: ${e.side ? sideName(e.side) : ''}`; points = e.points ?? null; break;
    case 'hide': text = L`спрятали ${title}, голосов: ${e.votes ?? 0}`; break;
    case 'find': text = L`нашёл ${title} за ${e.minutes ?? 0} мин`; points = e.points ?? null; break;
    case 'round': text = e.side === 'keepers' ? L`Раунд за Хранителями` : L`Раунд за Проказниками`; break;
    case 'escape': text = L`${title}: никто не нашёл за ${e.minutes ?? 0} мин, предмет вернулся сам`; points = e.held ?? null; break;
  }
  return { id: e.id, who: e.who, side: e.side, text, points, at: e.at };
}

function panelOf(side: Side | null, ev: ReturnType<ReturnType<typeof eventSource>['state']>): Panel | null {
  const r = ev.round;
  if (side === 'pranksters') {
    return {
      kind: 'pranksters', endsAt: r.endsAt, used: r.myVotes.length,
      cands: r.candidates.map((c, i) => ({ itemId: c.itemId, name: c.name, cat: c.cat, votes: c.votes, mine: r.myVotes.includes(c.itemId), top: i < HIDDEN })),
    };
  }
  if (side === 'keepers') {
    const votes = new Map(r.watch.map((w) => [w.cat, w.votes]));
    const top = new Set(r.watch.slice(0, WATCHED).map((w) => w.cat));
    const cats = [...new Set([...watchable(itemCosmeticSlots()), ...votes.keys()])];
    return {
      kind: 'keepers', endsAt: r.endsAt, used: r.myWatch.length,
      cats: cats.map((cat) => ({ cat, votes: votes.get(cat) ?? 0, mine: r.myWatch.includes(cat), top: top.has(cat) })),
    };
  }
  return null;
}

function model(): EventModel {
  const ev = eventSource().state(counter());
  const { me, test } = eventMe();
  const keeper = ev.side === 'keepers';
  return {
    key,
    dates: dates(),
    snow: snowAmount(),
    wearing: wearingWinter(),
    test: test && me ? me.name : null,
    downloads: ev.downloads,
    milestones: ev.milestones.map((s) => ({ ...s, reward: REWARDS[s.at]?.() ?? '' })),
    rounds: ev.rounds,
    mine: ev.mine,
    today: ev.today,
    members: ev.members,
    reinforce: ev.reinforce,
    verdict: ev.verdict,
    holdEndsAt: ev.holdEndsAt,
    side: ev.side,
    join: mayJoin(me),
    stashes: ev.stashes.map((t) => ({
      id: t.id, name: t.name, cat: t.fromCat, hero: t.fromHero,
      // the one hint: only for a keeper, and only for an item taken from a watched section
      attr: keeper && t.watched ? t.toAttr : '', watched: t.watched, found: t.found?.by ?? null,
    })),
    hidden: ev.stashes.length,
    found: ev.stashes.filter((t) => t.found).length,
    panel: panelOf(ev.side, ev),
    feed: ev.feed.map(feedRow),
    bests: winterPrefs().bests ?? {},
  };
}

const actions: EventActions = {
  setSnow: (n) => { setSnow(n); void draw(); },
  wear: () => { wearWinter(); void draw(); },
  join: async (side) => {
    if (!await confirmDialog(L`Встать на сторону «${sideName(side)}»? Сторона выбирается один раз за весь ивент.`, { okLabel: L`Встать`, danger: false })) return;
    const r = eventSource().join(side, eventMe().me);
    if (!r.ok) toast(r.why === 'chosen' ? L`Сторона уже выбрана` : L`Сторону сейчас выбрать нельзя`, 'warn');
    else if (r.bonus) toast(L`Подкрепление: +${r.bonus} очков`, 'ok');
  },
  toBuilder: () => { void switchView('items'); },
  watch: (cat) => {
    const r = eventSource().watch(cat);
    if (!r.ok && r.why === 'spent') toast(L`Голоса дозора потрачены: сними один из них`, 'warn');
  },
  finish: (game, score) => {
    const best = keepBest(game, score);
    const { counted } = eventSource().score(game, score, eventMe().me);
    if (score > 0 && counted < score) {
      toast(counted > 0 ? L`Засчитано ${counted} из ${score}: дневной лимит игр ${DAILY_GAME_CAP}` : L`Дневной лимит игр (${DAILY_GAME_CAP}) исчерпан: очки не засчитаны`, 'warn');
    }
    return best;
  },
};

async function draw(): Promise<void> {
  lastDraw = Date.now();
  await paint(() => showEvent(model(), actions));
}

/** The tab, and the event's own clock. Called once at start. */
export function initEventTab(): void {
  const tab = document.getElementById('eventTab');
  if (!tab || !eventToday('winter')) return;
  tab.hidden = false;
  const src = eventSource();
  // a round may have ended while the app was shut: counted now, when the slots are there to hide in
  const count = () => { if (counter()) src.state(counter()); };
  window.setInterval(count, 30_000);
  if (hooked) return;
  hooked = true;
  const el = pane('event');
  // the router shows a kept screen as it was left; this one has moved on since
  new MutationObserver(() => { if (!el.hidden && Date.now() - lastDraw > 400) void draw(); }).observe(el, { attributes: true, attributeFilter: ['hidden'] });
  window.setInterval(() => { if (state.view === 'event' && !document.hidden) void draw(); }, 30_000);
  src.onEvent(() => { if (state.view === 'event') void draw(); });
}

/** A catalog mod was installed from the app: it goes on the road while the event runs. Not tools. */
export function eventDownload(categoryId: string, name: string, groupId?: string): void {
  if (categoryId === 'tools' || !eventToday('winter')) return;
  eventSource().download([categoryId, groupId, name].filter(Boolean).join('/'), name, eventMe().me);
}
