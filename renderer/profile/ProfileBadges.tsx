/* The badges on the profile (profile/badges.ts holds the rules, Badge.tsx draws one): the three
 * by the name, the card for a badge just won, and the shelf with every badge, its tier, what it
 * was counted from and how far the next tier is. A click on an earned badge pins it by the name. */
import { Badge } from './Badge.tsx';
import { EventBadge } from './EventBadge.tsx';
import { ROMAN, TIER_NAME, FEATURED_MAX, awardTitle, eventPin, featuredId, splitAwards, type BadgeState } from './badges.ts';
import { stampDate } from './server.ts';
import type { ProfileActions, ProfileModel } from '../views/profile.ts';

const tierLabel = (s: BadgeState): string => (s.tier ? `${ROMAN[s.tier]} · ${TIER_NAME()[s.tier]}` : L`Ещё нет`);
const tierName = (s: BadgeState): string => (s.tier ? s.def.tiers[s.tier - 1].name() : s.def.name());
const raisedNote = (s: BadgeState): string | undefined => (s.raised ? L`Выдано модератором` : undefined);

/** The three by the name, still: they stand in a heading; an event badge is its own art, small. */
export function FeaturedBadges({ m }: { m: ProfileModel }) {
  if (!m.featured.length) return null;
  return (
    <span className="profile-featured">
      {m.featured.map((f) => (f.kind === 'event'
        ? <EventBadge key={featuredId(f)} event={f.event} size="sm" />
        : (
          <span key={featuredId(f)} title={`${f.state.def.name()}: ${tierName(f.state)}${f.state.raised ? ` · ${L`Выдано модератором`}` : ''}`}>
            <Badge icon={f.state.def.icon} tier={f.state.tier} move={f.state.def.move} size={30} label={`${f.state.def.name()}: ${tierName(f.state)}`} />
          </span>
        )))}
    </span>
  );
}

/** A badge won since the page last looked, at the top until closed. */
export function WonBadge({ m, a }: { m: ProfileModel; a: ProfileActions }) {
  const s = m.won[m.won.length - 1];
  if (!s) return null;
  const more = m.won.length - 1;
  return (
    <div className="profile-won" role="status">
      <Badge icon={s.def.icon} tier={s.tier} move={s.def.move} size={56} live label={s.def.name()} />
      <div className="profile-won-text">
        <b>{L`Новый значок: «${tierName(s)}»`}</b>
        <span>{s.def.name()} · {tierLabel(s)}{s.value !== null ? ` · ${s.def.what()}: ${s.def.count(s.value)}` : ''}{more > 0 ? ` · ${L`и ещё ${more}`}` : ''}</span>
      </div>
      <button type="button" className="btn btn-sm" id="profileWonOk" onClick={a.dismissWon}>{L`Здорово`}</button>
    </div>
  );
}

function line(s: BadgeState): string {
  if (s.value === null) {
    return s.def.source === 'hand' ? L`Выдают модераторы, когда это заработает на сервере` : L`Появится, когда сервер каталога начнёт его считать`;
  }
  const now = `${s.def.what()}: ${s.def.count(s.value)}`;
  if (s.next === null) return L`${now} · высшая ступень`;
  return L`${now} · до «${s.def.tiers[s.tier].name()}» — ${s.def.count(s.next)}`;
}

/** A group of the service's own badges (awards or events): each can be pinned by the name. */
function Shelf({ id, title, list, stands, a }: { id: string; title: string; list: ProfileModel['events']; stands: Set<string>; a: ProfileActions }) {
  if (!list.length) return null;
  return (
    <section className="profile-events" aria-labelledby={id}>
      <h2 className="home-panel-title" id={id}>{title}</h2>
      <div className="profile-badges">
        {list.map((e) => {
          const pinned = stands.has(eventPin(e.id));
          return (
            <button key={e.id} type="button" className={`profile-badge profile-event${pinned ? ' pinned' : ''}`} data-badge={eventPin(e.id)}
              aria-pressed={pinned} onClick={() => a.pin(eventPin(e.id))}
              title={pinned ? L`Убрать от ника` : L`Поставить рядом с ником`}>
              <EventBadge event={e} size="lg" />
              <span className="profile-badge-body">
                <span className="profile-badge-name">{awardTitle(e)}</span>
                <span className="profile-badge-line">{e.about}</span>
                {e.at > 0 && <span className="profile-badge-line">{stampDate(e.at)}</span>}
              </span>
              {pinned && <span className="ms profile-badge-pin" aria-hidden="true">push_pin</span>}
            </button>
          );
        })}
      </div>
    </section>
  );
}

export function BadgesTab({ m, a }: { m: ProfileModel; a: ProfileActions }) {
  const earned = m.badges.filter((s) => s.tier > 0).length;
  const { awards, events } = splitAwards(m.events);
  const stands = new Set(m.featured.filter((f) => m.pinned.includes(featuredId(f))).map(featuredId));
  return (
    <div className="profile-list bdg-motion">
      <p className="profile-badges-note">
        <span className="ms" aria-hidden="true">military_tech</span>
        {L`Получено ${earned} из ${m.badges.length}. Нажми на полученный значок, чтобы поставить его рядом с ником (до ${FEATURED_MAX}).`}
      </p>
      <div className="profile-badges">
        {m.badges.map((s) => {
          const pinned = stands.has(s.def.id);
          return (
            <button key={s.def.id} type="button" className={`profile-badge${pinned ? ' pinned' : ''}`} data-badge={s.def.id}
              disabled={!s.tier} aria-pressed={s.tier ? pinned : undefined} onClick={() => a.pin(s.def.id)}
              title={s.tier ? `${pinned ? L`Убрать от ника` : L`Поставить рядом с ником`}${s.raised ? ` · ${L`Выдано модератором`}` : ''}` : undefined}>
              <Badge icon={s.def.icon} tier={s.tier} move={s.def.move} size={52} />
              <span className="profile-badge-body">
                <span className="profile-badge-name">{tierName(s)}<span className="profile-badge-tier" title={raisedNote(s)}>{tierLabel(s)}{s.raised && <span className="ms profile-badge-raised" role="img" aria-label={L`Выдано модератором`}>shield_person</span>}</span></span>
                <span className="profile-badge-line">{s.tier ? `${s.def.name()} — ` : ''}{s.def.about()}</span>
                <span className="profile-badge-line">{line(s)}</span>
                {s.value !== null && s.next !== null && (
                  <span className="profile-badge-bar" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(s.progress * 100)}
                    aria-label={L`До следующей ступени`}><span style={{ width: `${Math.round(s.progress * 100)}%` }} /></span>
                )}
              </span>
              {pinned && <span className="ms profile-badge-pin" aria-hidden="true">push_pin</span>}
            </button>
          );
        })}
      </div>
      <Shelf id="profileAwardsH" title={L`Награды`} list={awards} stands={stands} a={a} />
      <Shelf id="profileEventsH" title={L`Ивенты`} list={events} stands={stands} a={a} />
      <p className="profile-badges-note">
        <span className="ms" aria-hidden="true">info</span>
        {L`Стаж, пресеты, награды и ивенты считает сервер каталога. Моды, скачивания и лайки — по каталогу, часы и коллекцию — твоё приложение. Другие видят значки, если ты открыл их в настройках профиля.`}
      </p>
    </div>
  );
}
