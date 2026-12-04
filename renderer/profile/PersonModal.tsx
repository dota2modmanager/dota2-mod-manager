/* Another person's public profile in a window: the head as the profile page draws it (avatar in the
 * role's colour, the role, the badges by the name) and the sections the service sent, as the
 * profile settings' preview shows them (profile/person.ts says which there are). */
import { useState } from 'react';
import { Badge } from './Badge.tsx';
import { EventBadge } from './EventBadge.tsx';
import { LinkButtons } from './ProfileLinks.tsx';
import { MiniMods } from './ProfilePrivacy.tsx';
import { GiveBadgeBox } from './ProfileModeration.tsx';
import { awardTitle, featuredId, splitAwards, type BadgeState, type FeaturedItem } from './badges.ts';
import type { PersonPreset, PersonSection } from './person.ts';
import { stampDate } from './server.ts';
import type { PersonProfile, ProfileNumbers } from '../api/app.ts';
import type { Mod } from '../catalog/types.ts';

export interface PersonModel {
  profile: PersonProfile;
  sections: PersonSection[];
  mods: Mod[];
  badges: BadgeState[];
  featured: FeaturedItem[];
  presets: PersonPreset[];
  numbers: ProfileNumbers | null;
  /** the viewer is one of the service's moderators: they may give this person badges */
  moderator?: boolean;
}
export interface PersonActions {
  close: () => void;
  openMod: (mod: Mod, from: Element) => void;
  openLink: (url: string) => void;
}

const SECTION = (): Record<PersonSection, { label: string; icon: string }> => ({
  works: { label: L`Работы`, icon: 'palette' },
  badges: { label: L`Значки`, icon: 'military_tech' },
  links: { label: L`Ссылки`, icon: 'link' },
  presets: { label: L`Пресеты`, icon: 'bookmarks' },
  stats: { label: L`Статистика`, icon: 'insights' },
});

function Body({ m, a, section }: { m: PersonModel; a: PersonActions; section: PersonSection }) {
  const p = m.profile;
  switch (section) {
    case 'works': {
      const order = new Map((p.pinnedWorks || []).map((k, i) => [k, i]));
      const key = (x: Mod) => `${x._cat || ''}/${x.name}`;
      const sorted = [...m.mods].sort((x, y) => (order.get(key(x)) ?? 99) - (order.get(key(y)) ?? 99));
      return <MiniMods mods={sorted} max={9} onOpen={a.openMod} empty={L`В каталоге пока нет работ`} />;
    }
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

export function PersonModal({ m, a }: { m: PersonModel; a: PersonActions }) {
  const p = m.profile;
  const text = SECTION();
  const [picked, setPicked] = useState<PersonSection | null>(null);
  const [giving, setGiving] = useState(false);
  const tab = picked && m.sections.includes(picked) ? picked : m.sections[0];
  return (
    <div className={`modal-body profile-person${p.frame ? ` profile-role--${p.frame}` : ''}`}>
      <div className="modal-title-row">
        <div className="modal-title">{L`Профиль`}</div>
        <button className="modal-close" id="modalCloseBtn" aria-label={L`Закрыть`} onClick={a.close}><span className="ms">close</span></button>
      </div>
      <div className="profile-mini">
        <div className="profile-mini-head">
          <span className="profile-mini-ava">
            {p.avatar ? <img src={p.avatar} alt="" /> : <span className="ms">person</span>}
          </span>
          <div className="profile-mini-who">
            <div className="profile-mini-name">
              <b>{p.name}</b>
              <span className="profile-featured">
                {m.featured.map((f) => (f.kind === 'event'
                  ? <EventBadge key={featuredId(f)} event={f.event} size="sm" />
                  : <Badge key={featuredId(f)} icon={f.state.def.icon} tier={f.state.tier} move={f.state.def.move} size={24} label={f.state.def.name()} />))}
              </span>
            </div>
            {p.label && <span className="profile-role">{p.label}</span>}
          </div>
          {m.moderator && (
            <button type="button" className="btn btn-ghost btn-sm profile-mini-give" aria-expanded={giving} onClick={() => setGiving(!giving)}>
              <span className="ms" aria-hidden="true">military_tech</span>{L`Значки`}
            </button>
          )}
        </div>
        {m.moderator && giving && <GiveBadgeBox handle={p.handle} />}
        {m.sections.length ? (
          <>
            <div className="profile-mini-tabs" role="tablist">
              {m.sections.map((s) => (
                <button key={s} type="button" role="tab" aria-selected={s === tab} className={`profile-mini-tab${s === tab ? ' on' : ''}`} onClick={() => setPicked(s)}>
                  <span className="ms" aria-hidden="true">{text[s].icon}</span>{text[s].label}
                </button>
              ))}
            </div>
            <div className="profile-mini-body"><Body m={m} a={a} section={tab} /></div>
          </>
        ) : (
          <div className="profile-mini-closed"><span className="ms">lock</span>{p.private ? L`Профиль закрыт` : L`Здесь пока ничего нет`}</div>
        )}
      </div>
    </div>
  );
}
