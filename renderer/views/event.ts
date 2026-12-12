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
import { confirmDialog, promptDialog } from '../ui/dialog.ts';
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
import { slotRefs } from '../event/place.ts';
import { DAILY_GAME_CAP, eventSource, HIDDEN, watchEvent, WATCHED, type Feed, type Side } from '../event/source.ts';
import { GIFT_AT, REWARD_LIST, ensureRewardMods, giftRefusal, giftReward, redeemGift, rewardId, syncUnlocked } from '../event/rewards.ts';
import { showReveal } from '../event/reveal.ts';
import { installReward } from './library/rewards.ts';
import { itemCosmeticSlots } from './item-builder.ts';

registerView('event', () => draw());

let key = 0;
let hooked = false;
let lastDraw = 0;

/** The builder's slots for the event's source, once they are loaded: the sections' titles, and where hidden items went. */
const slotsForEvent = () => (state.cosmeticSlots?.length ? slotRefs(itemCosmeticSlots()) : []);

function dates(): string {
  const e = EVENTS.find((x) => x.look === 'winter');
  if (!e) return '';
  const day = ([mo, d]: [number, number]) => new Date(2000, mo - 1, d).toLocaleDateString(window.I18N_LANG === 'ru' ? 'ru-RU' : 'en-US', { day: 'numeric', month: 'long' });
  return `${day(e.from)} — ${day(e.to)}`;
}

/** One of a few ways to say a line, chosen by its id: the same line keeps its words on every redraw. */
const pick = (id: number, ways: string[]): string => ways[id % ways.length];
const num = (n: number) => n.toLocaleString(window.I18N_LANG === 'ru' ? 'ru-RU' : 'en-US');
/** «A», «B» and «C» */
function list(names: string[]): string {
  const q = names.map((n) => `«${cosmeticName(n)}»`);
  return q.length > 1 ? L`${q.slice(0, -1).join(', ')} и ${q[q.length - 1]}` : (q[0] ?? '');
}

/** A line of the feed in words, or null for one that is not news (the downloads and games of older saves). */
function feedRow(e: Feed): FeedRow | null {
  const title = e.title ? `«${e.kind === 'milestone' ? catalogName(e.title) : cosmeticName(e.title)}»` : '';
  const m = e.minutes ?? 0;
  const side = e.side ? sideName(e.side) : '';
  let text: string;
  let points: number | null = null;
  switch (e.kind) {
    case 'join':
      text = e.reinforce
        ? pick(e.id, [L`приходит на подмогу: ${side}`, L`усиливает меньшую сторону — ${side}`, L`выравнивает силы и встаёт за сторону «${side}»`])
        : pick(e.id, [L`теперь за сторону «${side}»`, L`вступает в ряды: ${side}`, L`делает выбор — ${side}`]);
      points = e.points ?? null;
      break;
    case 'hide': {
      const what = e.titles?.length ? list(e.titles) : title;
      text = pick(e.id, [L`спрятали ${what}. Дозорные, ищите`, L`растащили по чужим героям ${what}`, L`начали раунд: пропали ${what}`]);
      break;
    }
    case 'find':
      text = m < 2 ? L`и пары минут не понадобилось: ${title}`
        : m < 10 ? L`моментально вычисляет ${title} — ${m} мин`
        : m >= 45 ? pick(e.id, [L`в последний момент вытаскивает ${title} — ${m} мин`, L`успевает впритык: ${title}, ${m} мин`])
        : pick(e.id, [L`находит ${title} за ${m} мин`, L`раскрывает тайник: ${title}, ${m} мин`, L`возвращает на место ${title} — ${m} мин поисков`]);
      points = e.points ?? null;
      break;
    case 'escape':
      text = pick(e.id, [L`уберегли ${title}: ${m} мин, и никто не нашёл`, L`смеются последними: ${title} так и не нашли за ${m} мин`, L`спрятали ${title} так, что ${m} мин поисков ничего не дали`]);
      points = e.held ?? null;
      break;
    case 'day': {
      const [a, b] = e.tally ?? [0, 0];
      const [x, y] = e.avg ?? [0, 0];
      if (!e.side) {
        text = L`закончился вничью: по ${x} очков на игрока, балл никому · счёт ${a}:${b}`;
        break;
      }
      const how = pick(e.id, [
        L`забирают день: ${x} очков на игрока против ${y}`,
        L`берут балл дня — ${x} на игрока против ${y}`,
        L`оказались сильнее за день: ${x} против ${y} в среднем`,
      ]);
      text = how + (a > b ? L` · ведут ${a}:${b}` : a === b ? L` · счёт сравнялся, ${a}:${b}` : L` · отстают ${a}:${b}`);
      break;
    }
    case 'record':
      text = pick(e.id, [L`ставит личный рекорд в «${gameTitle(e.game || '')}»: ${e.score ?? 0}`, L`бьёт свой рекорд в «${gameTitle(e.game || '')}» — ${e.score ?? 0}`]);
      points = e.points ?? null;
      break;
    case 'cap':
      text = pick(e.id, [L`выжимает из мини-игр всё за сегодня: ${e.score ?? 0} очков`, L`добирает дневной максимум мини-игр — ${e.score ?? 0}`]);
      break;
    case 'milestone':
      text = L`скачивает ${title}, и это ${num(e.score ?? 0)}-е скачивание: открыт новый этап дороги`;
      break;
    default:
      return null;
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
    // the sections are the Worker's, most votes first; the two on top are watched if the round ended now
    const top = new Set(r.watch.filter((w) => w.votes > 0).slice(0, WATCHED).map((w) => w.cat));
    return {
      kind: 'keepers', endsAt: r.endsAt, used: r.myWatch.length,
      cats: r.watch.map((w) => ({ cat: w.cat, votes: w.votes, mine: r.myWatch.includes(w.cat), top: top.has(w.cat) })),
    };
  }
  return null;
}

function model(): EventModel {
  const ev = eventSource().state();
  syncUnlocked(ev.downloads);
  const { me, test } = eventMe();
  const keeper = ev.side === 'keepers';
  return {
    key,
    dates: dates(),
    snow: snowAmount(),
    wearing: wearingWinter(),
    test: test && me ? me.name : null,
    downloads: ev.downloads,
    milestones: ev.milestones.map((s) => {
      const r = REWARD_LIST.find((x) => x.at === s.at);
      // the road never shows what a reward is, reached or not: the category's name and icon only.
      // The skin itself is seen when it is handed over, and in the collection in My mods.
      return { ...s, reward: r ? r.label() : '', preview: null };
    }),
    days: ev.days,
    dayAvg: ev.dayAvg,
    dayEndsAt: ev.dayEndsAt,
    mine: ev.mine,
    today: ev.today,
    members: ev.members,
    reinforce: ev.reinforce,
    side: ev.side,
    join: me ? ev.join : { ok: false, why: 'signin', days: 0 },
    stashes: ev.stashes.map((t) => ({
      id: t.id, name: t.name, cat: t.fromCat, hero: t.fromHero,
      // the one hint: only for a keeper, and only for an item taken from a watched section
      attr: keeper && t.watched ? t.toAttr : '', watched: t.watched, found: t.found?.by ?? null,
    })),
    hidden: ev.stashes.length,
    found: ev.stashes.filter((t) => t.found).length,
    panel: panelOf(ev.side, ev),
    feed: ev.feed.map(feedRow).filter((r): r is FeedRow => r !== null),
    bests: winterPrefs().bests ?? {},
  };
}

const actions: EventActions = {
  setSnow: (n) => { setSnow(n); void draw(); },
  wear: () => { wearWinter(); void draw(); },
  join: async (side) => {
    if (!await confirmDialog(L`Встать на сторону «${sideName(side)}»? Сторона выбирается один раз за весь ивент.`, { okLabel: L`Встать`, danger: false })) return;
    const r = await eventSource().join(side, eventMe().me);
    if (!r.ok) toast(r.why === 'chosen' ? L`Сторона уже выбрана` : r.why === 'offline' ? L`Сервер ивента не отвечает, попробуй позже` : L`Сторону сейчас выбрать нельзя`, 'warn');
    else if (r.bonus) toast(L`Подкрепление: +${r.bonus} очков`, 'ok');
  },
  toBuilder: () => { void switchView('items'); },
  watch: (cat) => {
    void eventSource().watch(cat).then((r) => {
      if (!r.ok && r.why === 'spent') toast(L`Голоса дозора потрачены: сними один из них`, 'warn');
      else if (!r.ok && r.why !== 'side') toast(L`Голос не принят: сервер ивента не отвечает`, 'warn');
    });
  },
  finish: (game, score) => {
    // the record is this window's; the points are the Worker's, which caps them by the day
    const best = keepBest(game, score);
    void eventSource().score(game, score).then(({ counted }) => {
      if (score > 0 && counted < score && eventSource().state().side) {
        toast(counted > 0 ? L`Засчитано ${counted} из ${score}: дневной лимит игр ${DAILY_GAME_CAP}` : L`Дневной лимит игр (${DAILY_GAME_CAP}) исчерпан: очки не засчитаны`, 'warn');
      }
    });
    return best;
  },
  giftCode: async () => {
    const code = await promptDialog(L`Введи код, который выдала игра на сайте`, { placeholder: 'XXXX-XXXX-XXXX-XXXX', okLabel: L`Открыть подарок` });
    if (!code) return;
    const r = await redeemGift(code);
    if (r.error) { toast(giftRefusal(r.error), 'warn'); return; }
    // the gift is the account's for good (redeemGift kept the flag); hand it over.
    // The id comes from the manifest by slot, never from the code.
    const id = rewardId(giftReward());
    if (id) void showReveal(id, () => installReward(GIFT_AT));
    void draw();
  },
};

async function draw(): Promise<void> {
  lastDraw = Date.now();
  // the road wears the manifest's pictures once they arrive; a changed answer redraws once
  void ensureRewardMods().then((changed) => { if (changed) void draw(); });
  await paint(() => showEvent(model(), actions));
}

/** The tab, and the event's own clock. Called once at start. */
export function initEventTab(): void {
  const tab = document.getElementById('eventTab');
  if (!tab || !eventToday('winter')) return;
  tab.hidden = false;
  const src = eventSource();
  // a round may have ended while the app was shut: counted now, when the slots are there to hide in.
  // The marks the count has reached are kept for good (event/rewards.ts), the shelf in My mods pays them out.
  // the road's count is the event Worker's, which has a daily request quota: asked again every two minutes
  // while the event screen is open, every ten otherwise, never while the window is hidden
  src.useSlots(slotsForEvent);
  void src.refresh();
  const count = () => { void src.refreshRoad().then(() => syncUnlocked(src.state().downloads)); };
  let lastRoad = Date.now();
  count();
  window.setInterval(() => {
    if (document.hidden || Date.now() - lastRoad < (state.view === 'event' ? 120_000 : 600_000)) return;
    lastRoad = Date.now();
    count();
  }, 30_000);
  if (hooked) return;
  hooked = true;
  const el = pane('event');
  // the router shows a kept screen as it was left; this one has moved on since
  new MutationObserver(() => { watchEvent(!el.hidden); if (!el.hidden && Date.now() - lastDraw > 400) void draw(); }).observe(el, { attributes: true, attributeFilter: ['hidden'] });
  window.setInterval(() => { if (state.view === 'event' && !document.hidden) void draw(); }, 30_000);
  src.onEvent(() => { if (state.view === 'event') void draw(); });
}

/** A catalog mod was installed from the app: it goes on the road while the event runs. Not tools. */
export function eventDownload(categoryId: string, name: string, groupId?: string): void {
  if (categoryId === 'tools' || !eventToday('winter')) return;
  eventSource().download([categoryId, groupId, name].filter(Boolean).join('/'), name, eventMe().me);
}
