/* The profile's settings tab: the links (ProfileLinks.tsx), then who sees what (profile/privacy.ts
 * holds the rules): open or closed, which sections an open profile shows, and beside them the
 * profile as other people would see it. Saved at once into
 * the app's settings; other people see profiles once the catalog's service serves them. */
import { useState } from 'react';
import { Toggle } from '../settings/Toggle.tsx';
import { previewUrl } from '../ui/media.ts';
import { Badge } from './Badge.tsx';
import { EventBadge } from './EventBadge.tsx';
import { featuredId } from './badges.ts';
import { LinkButtons, LinksEditor } from './ProfileLinks.tsx';
import { SECTIONS, visibleSections, withSection, withVisibility, type PrivacySection, type ProfileVisibility } from './privacy.ts';
import type { ProfileActions, ProfileModel } from '../views/profile.ts';
import type { Mod } from '../catalog/types.ts';
import { pinnedFirst } from './pins.ts';

const SECTION = (): Record<PrivacySection, { label: string; icon: string; about: string }> => ({
  works: { label: L`Мои работы`, icon: 'palette', about: L`Моды в каталоге под твоим именем` },
  badges: { label: L`Значки`, icon: 'military_tech', about: L`Вся полка; три у ника видны всегда` },
  links: { label: L`Ссылки`, icon: 'link', about: L`GitHub, Telegram, Steam и другие под ником` },
  presets: { label: L`Пресеты`, icon: 'bookmarks', about: L`Опубликованные пресеты` },
  likes: { label: L`Понравилось`, icon: 'favorite', about: L`Моды с твоим лайком` },
  follows: { label: L`Подписки`, icon: 'group', about: L`Авторы в твоих подписках` },
  stats: { label: L`Статистика`, icon: 'insights', about: L`Чем пользуешься чаще всего и что стоит` },
});

function Level({ m, a, value, icon, title, about }: {
  m: ProfileModel; a: ProfileActions; value: ProfileVisibility; icon: string; title: string; about: string;
}) {
  const on = m.privacy.profile === value;
  return (
    <button type="button" className={`profile-level${on ? ' on' : ''}`} aria-pressed={on} data-level={value}
      onClick={() => { if (!on) a.setPrivacy(withVisibility(m.privacy, value)); }}>
      <span className="ms" aria-hidden="true">{icon}</span>
      <span className="profile-level-body"><b>{title}</b><span>{about}</span></span>
    </button>
  );
}

const still = (url: string | null): string | null => (url && !/\.(mp4|webm)(\?|$)/i.test(url) ? url : null);

/** Up to three mods as small cards: their picture and name. */
export function MiniMods({ mods, empty, onOpen, max = 3 }: { mods: Mod[]; empty: string; onOpen?: (mod: Mod, from: Element) => void; max?: number }) {
  if (!mods.length) return <p className="profile-mini-empty">{empty}</p>;
  return (
    <div className="profile-mini-mods">
      {mods.slice(0, max).map((mod) => {
        const pic = still(previewUrl(mod._cat || '', mod.preview));
        const body = (
          <>
            {pic ? <img src={pic} alt="" loading="lazy" /> : <span className="ms">image</span>}
            <b>{mod.name}</b>
          </>
        );
        return onOpen
          ? <button type="button" key={`${mod._cat}/${mod.name}`} className="profile-mini-mod linked" onClick={(e) => onOpen(mod, e.currentTarget)}>{body}</button>
          : <span key={`${mod._cat}/${mod.name}`} className="profile-mini-mod">{body}</span>;
      })}
    </div>
  );
}

/** What the selected tab would show: the real content, a little of it. */
function MiniBody({ m, section }: { m: ProfileModel; section: PrivacySection }) {
  switch (section) {
    case 'works': {
      // the pinned first, as the profile itself shows them, then the newest
      const newest = [...m.ownMods].sort((x, y) => (Number(y.meta?.date) || 0) - (Number(x.meta?.date) || 0));
      const { pinned, rest } = pinnedFirst(newest, m.pins);
      return <MiniMods mods={[...pinned, ...rest]} empty={L`В каталоге пока нет модов под твоим именем`} />;
    }
    case 'likes':
      return <MiniMods mods={m.liked} empty={L`Лайков пока нет`} />;
    case 'badges': {
      const earned = m.badges.filter((b) => b.tier > 0);
      if (!earned.length) return <p className="profile-mini-empty">{L`Значков пока нет`}</p>;
      return (
        <div className="profile-mini-badges">
          {earned.map((b) => (
            <span key={b.def.id}><Badge icon={b.def.icon} tier={b.tier} move={b.def.move} size={34} />{b.def.tiers[b.tier - 1].name()}</span>
          ))}
        </div>
      );
    }
    case 'links':
      return m.links.length ? <LinkButtons links={m.links} open={() => {}} /> : <p className="profile-mini-empty">{L`Ссылок пока нет`}</p>;
    case 'presets':
      return m.published.length ? (
        <ul className="profile-mini-list">
          {m.published.slice(0, 4).map((p) => (
            <li key={p.id}><span className="ms" aria-hidden="true">bookmarks</span>{p.name}<span>{p.likes} / {p.dislikes}</span></li>
          ))}
        </ul>
      ) : <p className="profile-mini-empty">{L`Опубликованных пресетов пока нет.`}</p>;
    case 'follows':
      return m.following.length ? (
        <ul className="profile-mini-list">
          {m.following.slice(0, 4).map((f) => <li key={f.name}><span className="ms" aria-hidden="true">person</span>{f.name}<span>{L`Модов: ${f.mods}`}</span></li>)}
        </ul>
      ) : <p className="profile-mini-empty">{L`Подписок пока нет`}</p>;
    case 'stats':
      return (
        <div className="profile-mini-stats">
          <span><b>{m.installed}</b>{L`модов стоит`}</span>
          <span><b>{m.stats?.launches || 0}</b>{L`запусков игры`}</span>
          <span><b>{Math.round(m.stats?.playedHours || 0)}</b>{L`часов в Dota`}</span>
        </div>
      );
    default:
      return null;
  }
}

/** The profile as somebody else would open it, by the choice made: the same head as the real one
 *  in small, the tabs they would get with a little of what each holds, and one quiet line for what
 *  stays hidden. */
function Preview({ m }: { m: ProfileModel }) {
  const shown = visibleSections(m.privacy);
  const hidden = SECTIONS.filter((s) => !shown.includes(s));
  const text = SECTION();
  const [picked, setPicked] = useState<PrivacySection | null>(null);
  const tab = picked && shown.includes(picked) ? picked : shown[0];
  return (
    <section className="profile-preview" aria-labelledby="profilePreviewH">
      <h2 className="home-panel-title" id="profilePreviewH">{L`Так тебя увидят другие`}</h2>
      <div className="profile-mini">
        <div className="profile-mini-head">
          <span className="profile-mini-ava">
            {m.account?.avatar ? <img src={m.account.avatar} alt="" /> : <span className="ms">person</span>}
          </span>
          <div className="profile-mini-who">
            <div className="profile-mini-name">
              <b>{m.account?.name || L`Профиль`}</b>
              <span className="profile-featured">
                {m.featured.map((f) => (f.kind === 'event'
                  ? <EventBadge key={featuredId(f)} event={f.event} size="sm" />
                  : <Badge key={featuredId(f)} icon={f.state.def.icon} tier={f.state.tier} move={f.state.def.move} size={20} />))}
              </span>
            </div>
            {m.account?.label && <span className="profile-role">{m.account.label}</span>}
            {shown.includes('links') && <LinkButtons links={m.links} open={() => {}} />}
          </div>
        </div>
        {shown.length ? (
          <>
            <div className="profile-mini-tabs" role="tablist" aria-label={L`Разделы, которые увидят другие`}>
              {shown.map((s) => (
                <button key={s} type="button" role="tab" aria-selected={s === tab} className={`profile-mini-tab${s === tab ? ' on' : ''}`} onClick={() => setPicked(s)}>
                  <span className="ms" aria-hidden="true">{text[s].icon}</span>{text[s].label}
                </button>
              ))}
            </div>
            <div className="profile-mini-body"><MiniBody m={m} section={tab} /></div>
          </>
        ) : (
          <div className="profile-mini-closed"><span className="ms">lock</span>{L`Профиль закрыт`}</div>
        )}
      </div>
      <p className="profile-preview-hidden">
        <span className="ms" aria-hidden="true">visibility_off</span>
        {shown.length
          ? (hidden.length ? L`Скрыто от других: ${hidden.map((s) => text[s].label).join(', ')}` : L`Видны все разделы`)
          : L`Видны только ник, аватар, роль и три значка у ника`}
      </p>
    </section>
  );
}

export function PrivacyTab({ m, a }: { m: ProfileModel; a: ProfileActions }) {
  const text = SECTION();
  const open = m.privacy.profile === 'public';
  return (
    <div className="profile-cols profile-privacy">
      <div className="profile-settings-col">
      <LinksEditor links={m.links} save={(l) => void a.setLinks(l)} open={a.openLink} />
      <section className="home-panel profile-panel" aria-labelledby="profilePrivacyH">
        <h2 className="home-panel-title" id="profilePrivacyH">{L`Кто видит профиль`}</h2>
        <div className="profile-levels">
          <Level m={m} a={a} value="public" icon="public" title={L`Открыт`} about={L`Ник в пресетах и у модов кликабельный, другие видят выбранные разделы`} />
          <Level m={m} a={a} value="private" icon="lock" title={L`Закрыт`} about={L`Видны только ник, аватар, роль и три значка у ника`} />
        </div>
        <h3 className="profile-privacy-h">{L`Что показывать в открытом профиле`}</h3>
        <ul className="profile-switches">
          {SECTIONS.map((s) => (
            <li key={s} className={open ? '' : 'off'}>
              <span className="ms" aria-hidden="true">{text[s].icon}</span>
              <span className="profile-switch-body"><b>{text[s].label}</b><span>{text[s].about}</span></span>
              <Toggle id={`privacy-${s}`} on={m.privacy.show[s]} label={text[s].label} disabled={!open}
                onClick={() => a.setPrivacy(withSection(m.privacy, s, !m.privacy.show[s]))} />
            </li>
          ))}
        </ul>
        <p className="profile-note"><span className="ms" aria-hidden="true">info</span>{m.cloud ? L`Сохраняется сразу и уходит на сервер каталога: так тебя увидят другие.` : L`Сохраняется сразу. Чтобы другие увидели профиль, войди через сервер Dota2PornFx.`}</p>
      </section>
      </div>
      <Preview m={m} />
    </div>
  );
}
