/* Another person's public profile as a page (views/person.ts gathers it): the head as the profile
 * page draws it (avatar in the role's colour, the role, the badges by the name, links, follow), the
 * numbers of their mods, and the tabs. Works is first and always there, whoever the author is: it
 * is the catalog's own list of their mods. The sections after it are what the account service sent
 * (profile/person.ts says which there are). An author without an account gets the letter of their
 * name for a picture and nothing after Works. */
import { useState } from 'react';
import { motion } from 'motion/react';
import { dur, ease } from '../motion/tokens.ts';
import { ModGrid } from '../catalog/card/ModGrid.tsx';
import { FollowButton } from '../catalog/social/Social.tsx';
import { shortCount } from '../home/model.ts';
import { Badge } from './Badge.tsx';
import { EventBadge } from './EventBadge.tsx';
import { LinkButtons } from './ProfileLinks.tsx';
import { GiveBadgeBox } from './ProfileModeration.tsx';
import { awardTitle, featuredId, splitAwards } from './badges.ts';
import type { PersonSection } from './person.ts';
import { stampDate } from './server.ts';
import type { PersonActions, PersonModel } from '../views/person.ts';

type Tab = 'works' | PersonSection;

const TAB = (): Record<Tab, { label: string; icon: string }> => ({
  works: { label: L`Работы`, icon: 'palette' },
  badges: { label: L`Значки`, icon: 'military_tech' },
  links: { label: L`Ссылки`, icon: 'link' },
  presets: { label: L`Пресеты`, icon: 'bookmarks' },
  stats: { label: L`Статистика`, icon: 'insights' },
});

function Stat({ icon, value, label }: { icon: string; value: number; label: string }) {
  return (
    <div className="profile-stat">
      <span className="ms" aria-hidden="true">{icon}</span>
      <span className="profile-stat-value">{shortCount(value)}</span>
      <span className="profile-stat-label">{label}</span>
    </div>
  );
}

function Head({ m, a }: { m: PersonModel; a: PersonActions }) {
  const p = m.profile;
  const [giving, setGiving] = useState(false);
  return (
    <>
      <header className="profile-head">
        <span className="profile-avatar">
          {p?.avatar ? <img src={p.avatar} alt="" /> : <span aria-hidden="true">{m.name.slice(0, 1).toUpperCase()}</span>}
        </span>
        <div className="profile-who">
          <div className="profile-name-row">
            <h1 className="profile-name">{p?.name || m.name}</h1>
            <span className="profile-featured">
              {m.featured.map((f) => (f.kind === 'event'
                ? <EventBadge key={featuredId(f)} event={f.event} size="sm" />
                : <Badge key={featuredId(f)} icon={f.state.def.icon} tier={f.state.tier} move={f.state.def.move} size={24} label={f.state.def.name()} />))}
            </span>
          </div>
          {p?.label && <span className="profile-role" data-frame={p.frame || 'none'}>{p.label}</span>}
          {!p?.private && <LinkButtons links={p?.links || []} open={a.openLink} />}
        </div>
        <div className="profile-head-actions">
          <FollowButton author={m.name} />
          {m.moderator && p && (
            <button type="button" className="btn btn-ghost btn-sm" aria-expanded={giving} onClick={() => setGiving(!giving)}>
              <span className="ms" aria-hidden="true">military_tech</span>{L`Значки`}
            </button>
          )}
        </div>
      </header>
      {m.moderator && p && giving && <GiveBadgeBox handle={p.handle} />}
    </>
  );
}

function Section({ m, a, section }: { m: PersonModel; a: PersonActions; section: PersonSection }) {
  const p = m.profile;
  if (!p) return null;
  switch (section) {
    case 'badges': {
      const earned = m.badges.filter((b) => b.tier > 0);
      if (!earned.length && !p.events.length) return <p className="profile-mini-empty">{L`Значков пока нет`}</p>;
      const { awards, events } = splitAwards(p.events);
      const own = (e: typeof p.events[number]) => (
        <span key={e.id} title={e.at ? stampDate(e.at) : undefined}><EventBadge event={e} size="md" />{awardTitle(e)}</span>
      );
      return (
        <div className="profile-mini-badges">
          {awards.length > 0 && <h4 className="profile-mini-group">{L`Награды`}</h4>}
          {awards.map(own)}
          {earned.map((b) => (
            <span key={b.def.id} title={b.raised ? L`Выдано модератором` : undefined}>
              <Badge icon={b.def.icon} tier={b.tier} move={b.def.move} size={34} />{b.def.tiers[b.tier - 1].name()}
            </span>
          ))}
          {events.length > 0 && awards.length > 0 && <h4 className="profile-mini-group">{L`Ивенты`}</h4>}
          {events.map(own)}
        </div>
      );
    }
    case 'links':
      return <LinkButtons links={p.links || []} open={a.openLink} />;
    case 'presets':
      return m.presets.length ? (
        <ul className="profile-mini-list">
          {m.presets.slice(0, 8).map((x) => (
            <li key={x.name}><span className="ms" aria-hidden="true">bookmarks</span>{x.name}<span>{x.likes} / {x.dislikes}</span></li>
          ))}
        </ul>
      ) : <p className="profile-mini-empty">{L`Опубликованных пресетов пока нет.`}</p>;
    case 'stats':
      return m.numbers ? (
        <div className="profile-mini-stats">
          <span><b>{m.numbers.installed}</b>{L`модов стоит`}</span>
          <span><b>{Math.round(m.numbers.hours)}</b>{L`часов в Dota`}</span>
          <span><b>{m.mods.length}</b>{L`модов в каталоге`}</span>
        </div>
      ) : <p className="profile-mini-empty">{L`Цифры пока не пришли`}</p>;
    default:
      return null;
  }
}

export function PersonScreen({ m, a }: { m: PersonModel; a: PersonActions }) {
  const text = TAB();
  const [tab, setTab] = useState<Tab>('works');
  const tabs: Tab[] = ['works', ...m.sections];
  const now = tabs.includes(tab) ? tab : 'works';
  const p = m.profile;
  return (
    <div className={`home profile${p?.frame ? ` profile-role--${p.frame}` : ''}`}>
      <button type="button" className="btn btn-ghost btn-sm hero-back" id="personBack" onClick={a.back}>
        <span className="ms">arrow_back</span>{L`Назад`}
      </button>
      <Head m={m} a={a} />
      <div className="profile-stats">
        <Stat icon="palette" value={m.stats.mods} label={L`модов в каталоге`} />
        <Stat icon="download" value={m.stats.downloads} label={L`скачиваний`} />
        <Stat icon="favorite" value={m.stats.likes} label={L`лайков`} />
        <Stat icon="group" value={m.stats.followers} label={L`подписчиков`} />
      </div>
      <nav className="profile-tabs" role="tablist" aria-label={L`Разделы профиля`}>
        {tabs.map((t) => (
          <button key={t} type="button" role="tab" data-tab={t} aria-selected={now === t}
            className={`profile-tab${now === t ? ' on' : ''}`} onClick={() => setTab(t)}>
            <span className="ms" aria-hidden="true">{text[t].icon}</span>{text[t].label}
          </button>
        ))}
      </nav>
      <motion.div key={now} className="profile-body" role="tabpanel"
        initial={{ opacity: 0, y: 4 }} animate={{ opacity: 1, y: 0 }}
        transition={{ duration: dur('--dur-medium'), ease: ease('--ease-out') }}>
        {now === 'works'
          ? (
            <div className="profile-list">
              <div className="grid">
                <ModGrid mods={m.mods} withCat onOpen={a.openMod} onFavChanged={() => {}} listKey="person-mods"
                  emptyText={L`В каталоге пока нет работ`} />
              </div>
            </div>
          )
          : <div className="profile-list"><Section m={m} a={a} section={now} /></div>}
        {m.loading && <p className="home-quiet"><span className="spinner" aria-hidden="true" /> {L`Загрузка`}</p>}
        {!m.loading && !p && <p className="profile-note">{L`Автор ещё не входил в приложение через Discord, поэтому здесь только его моды из каталога.`}</p>}
        {!m.loading && p?.private && <p className="profile-note"><span className="ms" aria-hidden="true">lock</span>{L`Автор закрыл профиль`}</p>}
      </motion.div>
    </div>
  );
}
