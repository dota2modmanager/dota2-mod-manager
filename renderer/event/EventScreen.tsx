/* The winter event's screen: a banner, the road of rewards, the two sides, and three tabs under them:
 * hide-and-seek, the mini-games and the feed. Drawn from what views/event.ts works out (model.ts);
 * nothing here knows where the numbers come from. */
import { useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { flushSync } from 'react-dom';
import { MotionConfig } from 'motion/react';
import { pane } from '../core/router.ts';
import { cosmeticName } from '../ui/cosmetic-name.ts';
import { EVENTS, eventEnds } from '../ui/season.ts';
import { GameFrame } from './games/frame.tsx';
import { gamesFor } from './games/games.ts';
import { ago, attrName, clock, sideName, sideRole, type EventActions, type EventModel, type FeedRow, type Panel, type StashRow } from './model.ts';
import { DAILY_GAME_CAP, HIDDEN, MILESTONES, MIN_AGE_DAYS, REINFORCE_BONUS, REINFORCE_SHARE, ROUND_MS, SIDES, VOTES, WATCH_VOTES, type Join, type Side } from './source.ts';

const SIDE_ICON: Record<Side, string> = { keepers: 'shield', pranksters: 'theater_comedy' };
const ATTR_ICON: Record<string, string> = { str: 'fitness_center', agi: 'bolt', int: 'psychology', all: 'stars' };
const fmt = (n: number) => n.toLocaleString(window.I18N_LANG === 'ru' ? 'ru-RU' : 'en-US');
const FLAKES = [0, 1, 2, 3, 4, 5, 6, 7];

type Tab = 'hide' | 'games' | 'feed';

/** The moment the event ends (the end of its last day), or null when it is not running by the calendar. */
function eventEnd(now: Date): number | null {
  // the exact end the event's worker keeps, when there is one
  const exact = eventEnds('winter');
  if (exact !== null) return now.getTime() < exact ? exact : null;
  const e = EVENTS.find((x) => x.look === 'winter');
  if (!e) return null;
  const wraps = e.from[0] * 100 + e.from[1] > e.to[0] * 100 + e.to[1];
  for (const y of [now.getFullYear() - 1, now.getFullYear()]) {
    const start = new Date(y, e.from[0] - 1, e.from[1]);
    const end = new Date(wraps ? y + 1 : y, e.to[0] - 1, e.to[1] + 1);
    if (now >= start && now < end) return end.getTime();
  }
  return null;
}

/** How many days the event lasts, both ends included: as many points of a day are played for. */
function eventDays(): number {
  const e = EVENTS.find((x) => x.look === 'winter');
  if (!e) return 0;
  const wraps = e.from[0] * 100 + e.from[1] > e.to[0] * 100 + e.to[1];
  const start = Date.UTC(2001, e.from[0] - 1, e.from[1]);
  const end = Date.UTC(wraps ? 2002 : 2001, e.to[0] - 1, e.to[1]);
  return Math.round((end - start) / 86_400_000) + 1;
}

function TimeLeft() {
  const [, tick] = useState(0);
  useEffect(() => {
    const t = window.setInterval(() => tick((n) => n + 1), 60_000);
    return () => clearInterval(t);
  }, []);
  const end = eventEnd(new Date());
  if (end === null) return null;
  const ms = Math.max(0, end - Date.now());
  const d = Math.floor(ms / 86_400_000);
  const h = Math.floor((ms % 86_400_000) / 3_600_000);
  const min = Math.floor((ms % 3_600_000) / 60_000);
  return <span className="ev-left"><span className="ms">hourglass_top</span>{d > 0 ? L`Осталось ${d} дн ${h} ч` : L`Осталось ${h} ч ${min} мин`}</span>;
}

function Banner({ m, actions }: { m: EventModel; actions: EventActions }) {
  const levels = [L`Нет`, L`Немного`, L`Снегопад`, L`Метель`];
  return (
    <header className="ev-banner">
      <div className="ev-flakes" aria-hidden="true">
        {FLAKES.map((i) => <span key={i} className="ms">ac_unit</span>)}
      </div>
      <div className="ev-banner-main">
        <span className="ev-dates">{m.dates}</span>
        <h1 className="ev-title">{L`Зимний ивент`}</h1>
        <TimeLeft />
      </div>
      <div className="ev-banner-tools">
        <div className="ev-seg" role="group" aria-label={L`Снег`}>
          <span className="ms" aria-hidden="true">ac_unit</span>
          {levels.map((name, i) => (
            <button key={name} className={m.snow === i ? 'active' : ''} aria-pressed={m.snow === i} onClick={() => actions.setSnow(i)}>{name}</button>
          ))}
        </div>
        <button className="btn" disabled={m.wearing} onClick={actions.wear}>
          <span className="ms">palette</span>{m.wearing ? L`Зимняя тема надета` : L`Надеть зимнюю тему`}
        </button>
        <button className="btn" onClick={actions.giftCode}>
          <span className="ms">redeem</span>{L`Код с сайта`}
        </button>
      </div>
    </header>
  );
}

/** How far along the road the count is. The marks are spaced evenly, so the bar runs between them by the count. */
function roadFill(downloads: number): number {
  let from = 0;
  for (let i = 0; i < MILESTONES.length; i++) {
    const at = MILESTONES[i].at;
    if (downloads < at) return ((i + (downloads - from) / (at - from)) / MILESTONES.length) * 100;
    from = at;
  }
  return 100;
}

/* The stop's gift: the manifest's webp once the mark is done and the picture loads, the category's
 * icon otherwise. A mark not reached gets no <img> at all, so its preview cannot leak through the DOM. */
function StopGift({ s }: { s: EventModel['milestones'][number] }) {
  const [broken, setBroken] = useState(false);
  if (s.done && s.preview && !broken) {
    return <span className="ev-gift pic"><img src={s.preview} alt="" loading="lazy" onError={() => setBroken(true)} /></span>;
  }
  return <span className="ev-gift"><span className="ms">{s.icon || 'help'}</span></span>;
}

function Road({ m }: { m: EventModel }) {
  const next = m.milestones.findIndex((s) => !s.done);
  return (
    <section className="ev-card ev-road">
      <div className="ev-road-head">
        <span className="ms">download</span>
        <b className="ev-road-count num">{fmt(m.downloads)}</b>
        <span className="ev-road-cap">{L`скачано всеми. Награда откроется для каждого`}</span>
      </div>
      <div className="ev-lane" role="progressbar" aria-valuemin={0} aria-valuemax={MILESTONES[MILESTONES.length - 1].at} aria-valuenow={m.downloads}>
        <div className="ev-track"><div className="ev-track-fill" style={{ width: `${roadFill(m.downloads)}%` }} /></div>
        {m.milestones.map((s, i) => (
          <div key={s.at} className={`ev-stop ${s.done ? 'done' : ''} ${i === next ? 'next' : ''}`} style={{ left: `${((i + 1) / m.milestones.length) * 100}%` }}>
            <StopGift s={s} />
            <b>{s.reward}</b>
            <small className="num">{fmt(s.at)}</small>
          </div>
        ))}
      </div>
    </section>
  );
}

function whyBlocked(j: Join & { ok: false }): string {
  if (j.why === 'signin') return L`Войди через Discord, чтобы выбрать сторону`;
  if (j.why === 'young') return L`Сторону выбирают аккаунты старше ${MIN_AGE_DAYS} дн., твоему ${j.days} дн.`;
  if (j.why === 'unknown') return L`Не удалось узнать возраст аккаунта, сторона закрыта`;
  if (j.why === 'offline') return L`Сервер ивента не отвечает, стороны появятся, когда он ответит`;
  return '';
}

function Sides({ m, actions }: { m: EventModel; actions: EventActions }) {
  if (m.side) {
    const total = m.days.keepers + m.days.pranksters;
    const lead = total ? (m.days.keepers / total) * 100 : 50;
    return (
      <section className={`ev-card ev-mine ${m.side}`}>
        <div className="ev-you">
          <span className="ms">{SIDE_ICON[m.side]}</span>
          <b>{L`Ты — ${sideRole(m.side)}`}</b>
        </div>
        <div className="ev-versus-wrap">
          <small className="ev-v-cap">{L`Выиграно дней`}</small>
          <div className="ev-versus" role="img" aria-label={L`Счёт по дням: Хранители ${m.days.keepers}, Проказники ${m.days.pranksters}`}>
            <span className="ev-v-score keepers"><span className="ms">{SIDE_ICON.keepers}</span>{sideName('keepers')}<b className="num">{m.days.keepers}</b></span>
            <div className="ev-v-bar"><i style={{ width: `${lead}%` }} /></div>
            <span className="ev-v-score pranksters"><b className="num">{m.days.pranksters}</b>{sideName('pranksters')}<span className="ms">{SIDE_ICON.pranksters}</span></span>
          </div>
          <small className="ev-v-today">
            {L`Сегодня, очков на игрока:`}
            <b className="num keepers">{fmt(m.dayAvg.keepers)}</b>:<b className="num pranksters">{fmt(m.dayAvg.pranksters)}</b>
            <span>· {L`итог дня через`} <Countdown endsAt={m.dayEndsAt} /></span>
          </small>
        </div>
        <div className="ev-pts">
          <b>{L`Твои очки: ${fmt(m.mine)}`}</b>
          <small>{L`Сегодня из игр: ${m.today} / ${DAILY_GAME_CAP}`}</small>
        </div>
        <ScoreHelp />
      </section>
    );
  }
  const blocked = !m.join.ok ? whyBlocked(m.join) : '';
  if (blocked) return <p className="ev-lock"><span className="ms">lock</span>{blocked}</p>;
  const what: Record<Side, string> = {
    keepers: L`Находи спрятанные предметы в конструкторе`,
    pranksters: L`Голосуй, что спрятать, и копи очки`,
  };
  return (
    <section className="ev-pick">
      {SIDES.map((s) => (
        <div key={s} className={`ev-side ${s}`}>
          <span className="ms ev-side-icon">{SIDE_ICON[s]}</span>
          <h3>{sideName(s)}</h3>
          <p>{what[s]}</p>
          {m.reinforce === s && <span className="ev-reinforce"><span className="ms">add_moderator</span>{L`Нужно подкрепление · +${REINFORCE_BONUS}`}</span>}
          <button className="btn btn-primary" disabled={!m.join.ok} onClick={() => actions.join(s)}>{L`Встать на сторону`}</button>
        </div>
      ))}
    </section>
  );
}

/** What the bar of days and the player's points count, and what the end of the event gives. */
function ScoreHelp() {
  const [open, setOpen] = useState(false);
  const roundH = ROUND_MS / 3_600_000;
  return (
    <>
      <button className="ev-score-q" aria-expanded={open} title={L`Как считается счёт сторон`} aria-label={L`Как считается счёт сторон`} onClick={() => setOpen(!open)}>
        <span className="ms">{open ? 'close' : 'help'}</span>
      </button>
      {open && (
        <div className="ev-score-help">
          <section>
            <h4><span className="ms">emoji_events</span>{L`Счёт сторон — по дням`}</h4>
            <ul>
              <li>{L`Все очки, которые игроки стороны набирают за день, идут в её счёт дня.`}</li>
              <li>{L`В 00:00 сравнивается среднее на игрока, считая только тех, кто набрал за день хоть одно очко. У кого оно больше, тот получает балл. Ни размер стороны, ни её неактивные игроки не решают.`}</li>
              <li>{L`Побеждает сторона, у которой к концу ивента больше баллов. Всего за ивент разыгрывается ${eventDays()}.`}</li>
            </ul>
          </section>
          <section>
            <h4><span className="ms">stars</span>{L`Откуда очки`}</h4>
            <ul>
              <li><span className="ms">timer</span>{L`Раунд пряток длится ${roundH} ч, в нём прячут ${HIDDEN} предмета.`}</li>
              <li><span className="ms keepers">{SIDE_ICON.keepers}</span>{L`Хранитель за находку получает от 400 очков сразу после пряток до 100 в конце раунда.`}</li>
              <li><span className="ms pranksters">{SIDE_ICON.pranksters}</span>{L`Предмет не нашли до конца раунда — Проказники, голосовавшие за него, получают по очку за каждую минуту, пока он был спрятан, и ещё 100.`}</li>
              <li><span className="ms">sports_esports</span>{L`Мини-игры дают очки по счёту игры, но не больше ${DAILY_GAME_CAP} в день.`}</li>
              <li><span className="ms">add_moderator</span>{L`Встал в меньшую сторону, когда в другой больше ${Math.round(REINFORCE_SHARE * 100)}% игроков, — ещё ${REINFORCE_BONUS}.`}</li>
            </ul>
          </section>
          <section>
            <h4><span className="ms">redeem</span>{L`В конце ивента`}</h4>
            <ul>
              <li>{L`Скин получают все участники.`}</li>
              <li>{L`Значок победителя получают все игроки победившей стороны.`}</li>
            </ul>
          </section>
        </div>
      )}
    </>
  );
}

function Countdown({ endsAt }: { endsAt: number }) {
  const [, tick] = useState(0);
  useEffect(() => {
    const t = window.setInterval(() => tick((n) => n + 1), 1000);
    return () => clearInterval(t);
  }, []);
  return <b className="num">{clock(endsAt - Date.now())}</b>;
}

function Rules() {
  const [open, setOpen] = useState(false);
  return (
    <div className="ev-rules">
      <button className="btn" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="ms">help</span>{L`Как играть?`}
      </button>
      {open && (
        <ul className="ev-rules-body">
          <li><span className="ms">{SIDE_ICON.pranksters}</span>{L`Проказники голосуют, что спрятать, и получают очки за каждую минуту, пока не нашли предмет, за который они голосовали.`}</li>
          <li><span className="ms">{SIDE_ICON.keepers}</span>{L`Хранители ищут спрятанное в конструкторе: чем раньше находка, тем больше очков.`}</li>
          <li><span className="ms">emoji_events</span>{L`Очки игроков идут в счёт их стороны. В 00:00 сторона с большим средним на игравшего за день берёт балл дня.`}</li>
          <li><span className="ms">visibility</span>{L`Дозор даёт подсказку, у героя какой силы спрятан предмет.`}</li>
        </ul>
      )}
    </div>
  );
}

function StashCard({ t, keeper }: { t: StashRow; keeper: boolean }) {
  return (
    <li className={`ev-stash ${t.found ? 'found' : ''}`}>
      <span className="ev-stash-icon ms">{t.found ? 'check_circle' : 'inventory_2'}</span>
      <div className="ev-stash-body">
        <small>{t.cat} · {t.hero}</small>
        <b>{cosmeticName(t.name)}</b>
        {t.found ? <span className="ev-stash-note">{L`нашёл ${t.found}`}</span> : keeper && (
          <span className="ev-stash-hint">
            {t.watched && <span className="ev-watched"><span className="ms">visibility</span>{L`под дозором`}</span>}
            {t.watched && t.attr && <span className="ev-attr"><span className="ms">{ATTR_ICON[t.attr] ?? 'help'}</span>{L`у героя ${attrName(t.attr)}`}</span>}
          </span>
        )}
      </div>
    </li>
  );
}

function SidePanel({ panel, actions }: { panel: Panel; actions: EventActions }) {
  if (panel.kind === 'pranksters') {
    return (
      <section className="ev-card ev-panel pranksters">
        <div className="ev-row-head">
          <h3 className="ev-h"><span className="ms">{SIDE_ICON.pranksters}</span>{L`Голосование проказников`}</h3>
          <span className="ev-chip">{L`Голосов: ${panel.used} из ${VOTES}`}</span>
        </div>
        {panel.cands.length > 0 && (
          <ul className="ev-cands">
            {panel.cands.map((c) => (
              <li key={c.itemId} className={`${c.top ? 'top' : ''} ${c.mine ? 'mine' : ''}`}>
                <div><small>{c.cat}</small><b>{cosmeticName(c.name)}</b></div>
                <span className="num">{c.votes}</span>
              </li>
            ))}
          </ul>
        )}
        <p className="ev-muted">{L`Открой предмет в конструкторе и нажми «Голос: спрятать»`}</p>
        <button className="btn btn-primary" onClick={actions.toBuilder}><span className="ms">how_to_vote</span>{L`В конструктор`}</button>
      </section>
    );
  }
  return (
    <section className="ev-card ev-panel keepers">
      <div className="ev-row-head">
        <h3 className="ev-h"><span className="ms">{SIDE_ICON.keepers}</span>{L`Дозор хранителей`}</h3>
        <span className="ev-chip">{L`Голосов: ${panel.used} из ${WATCH_VOTES}`}</span>
      </div>
      {panel.cats.length > 0 && (
        <div className="ev-cats">
          {panel.cats.map((c) => (
            <button key={c.cat} className={`ev-cat ${c.top ? 'top' : ''} ${c.mine ? 'mine' : ''}`} onClick={() => actions.watch(c.cat)} aria-pressed={c.mine}>
              {c.cat}{c.votes > 0 && <span className="num">{c.votes}</span>}
            </button>
          ))}
        </div>
      )}
      <p className="ev-muted">{L`Выбери разделы под дозор: по ним будет подсказка`}</p>
    </section>
  );
}

function Hide({ m, actions }: { m: EventModel; actions: EventActions }) {
  const keeper = m.side === 'keepers';
  return (
    <div className="ev-pane">
      <div className="ev-hide-top">
        {m.panel && (
          <div className="ev-timer">
            <span className="ms">timer</span>
            <Countdown endsAt={m.panel.endsAt} />
            <small>{L`до конца раунда`}</small>
          </div>
        )}
        {m.hidden > 0 && <span className="ev-chip">{L`Найдено ${m.found} из ${m.hidden}`}</span>}
        <span className="ev-grow" />
        {keeper && <button className="btn btn-primary" onClick={actions.toBuilder}><span className="ms">search</span>{L`Искать в конструкторе`}</button>}
        <Rules />
      </div>
      {m.stashes.length ? (
        <ul className="ev-stashes">{m.stashes.map((t) => <StashCard key={t.id} t={t} keeper={keeper} />)}</ul>
      ) : <p className="ev-empty"><span className="ms">inventory_2</span>{L`Тайники появятся, когда кончится раунд`}</p>}
      {m.panel ? <SidePanel panel={m.panel} actions={actions} /> : <p className="ev-muted">{L`Выбери сторону, чтобы участвовать`}</p>}
    </div>
  );
}

function Games({ m, actions }: { m: EventModel; actions: EventActions }) {
  const list = gamesFor(m.side);
  const [id, setId] = useState<string | null>(null);
  const game = list.find((g) => g.id === id);
  if (game) {
    return (
      <div className="ev-pane ev-play">
        <GameFrame key={game.id} game={game} best={m.bests[game.id] ?? 0} onEnd={(score) => actions.finish(game.id, score)} onBack={() => setId(null)} />
      </div>
    );
  }
  return (
    <div className="ev-pane">
      <div className="ev-tiles">
        {list.map((g) => (
          <button key={g.id} className={`ev-tile ${g.side ?? ''}`} onClick={() => setId(g.id)}>
            <span className="ms ev-tile-icon">{g.icon}</span>
            <b>{g.title()}</b>
            <small>{L`Рекорд: ${m.bests[g.id] ?? 0}`}</small>
          </button>
        ))}
      </div>
      {!m.side && <p className="ev-muted">{L`Выбери сторону, и откроются её игры`}</p>}
    </div>
  );
}

function Feed({ rows }: { rows: FeedRow[] }) {
  if (!rows.length) return <p className="ev-empty"><span className="ms">forum</span>{L`В ленте пока пусто`}</p>;
  return (
    <ul className="ev-feed">
      {rows.map((r) => (
        <li key={r.id}>
          <span className={`ev-avatar ${r.side ?? ''}`}>{[...r.who][0]?.toUpperCase() ?? '?'}</span>
          <span className="ev-feed-text"><b>{r.who}</b> {r.text}</span>
          <span className="ev-muted ev-feed-time">{ago(r.at)}</span>
          {r.points ? <span className="ev-plus num">+{r.points}</span> : null}
        </li>
      ))}
    </ul>
  );
}

function EventScreen({ m, actions }: { m: EventModel; actions: EventActions }) {
  const [tab, setTab] = useState<Tab>('hide');
  const tabs: Array<{ id: Tab; icon: string; label: string }> = [
    { id: 'hide', icon: 'visibility', label: L`Прятки` },
    { id: 'games', icon: 'sports_esports', label: L`Мини-игры` },
    { id: 'feed', icon: 'forum', label: L`Лента` },
  ];
  return (
    <div className="ev">
      <Banner m={m} actions={actions} />
      <Road m={m} />
      <Sides m={m} actions={actions} />
      <div className="ev-tabbar" role="tablist">
        {tabs.map((t) => (
          <button key={t.id} role="tab" aria-selected={tab === t.id} className={tab === t.id ? 'active' : ''} onClick={() => setTab(t.id)}>
            <span className="ms">{t.icon}</span>{t.label}
          </button>
        ))}
      </div>
      {tab === 'hide' && <Hide m={m} actions={actions} />}
      {tab === 'games' && <Games m={m} actions={actions} />}
      {tab === 'feed' && <Feed rows={m.feed} />}
    </div>
  );
}

const root = createRoot(pane('event'));

/** Drawn synchronously, inside the caller's paint(). The key stays the same between draws, so a game in play is not thrown away. */
export function showEvent(model: EventModel, actions: EventActions): void {
  flushSync(() => root.render(<MotionConfig reducedMotion="user"><EventScreen key={model.key} m={model} actions={actions} /></MotionConfig>));
}
