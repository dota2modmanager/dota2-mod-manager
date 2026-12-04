/* The profile page as React draws it (views/profile.ts gathers it, profile/model.ts holds the rules).
 *
 * The head is the account as the catalog's site shows it: the avatar ringed in the role's colour
 * and the role's name. Under it the tabs; a mod maker's page opens on their own mods, everyone
 * else's on what they used most. The overview says plainly that its numbers are this computer's.
 * Up to three badges stand by the name, a badge just won gets a card under the head, and the
 * Badges tab is the shelf (ProfileBadges.tsx). */
import { motion } from 'motion/react';
import { dur, ease } from '../motion/tokens.ts';
import { ModGrid } from '../catalog/card/ModGrid.tsx';
import { catIcon, catName } from '../core/categories.ts';
import { shortCount } from '../home/model.ts';
import { daysSince, type ProfileTab, type TopMod } from './model.ts';
import type { ProfileActions, ProfileModel } from '../views/profile.ts';
import { BadgesTab, FeaturedBadges, WonBadge } from './ProfileBadges.tsx';
import { PrivacyTab } from './ProfilePrivacy.tsx';
import { AuthorLink } from './AuthorLink.tsx';
import { ModerationTab } from './ProfileModeration.tsx';
import { LinkButtons } from './ProfileLinks.tsx';
import { PublicationHistory } from './PublicationHistory.tsx';
import { publications } from './publications.ts';
import { pinKey, pinnedFirst, MAX_PINS } from './pins.ts';
import { previewUrl } from '../ui/media.ts';
import { downloadsOf } from '../core/download-counts.ts';
import { WorkCard } from './WorkCard.tsx';
import { useState } from 'react';

const TAB_LABEL = (): Record<ProfileTab, { label: string; icon: string }> => ({
  mods: { label: L`Мои работы`, icon: 'palette' },
  overview: { label: L`Обзор`, icon: 'insights' },
  badges: { label: L`Значки`, icon: 'military_tech' },
  liked: { label: L`Понравилось`, icon: 'favorite' },
  following: { label: L`Подписки`, icon: 'group' },
  presets: { label: L`Пресеты`, icon: 'bookmarks' },
  privacy: { label: L`Настройки профиля`, icon: 'manage_accounts' },
  moderation: { label: L`Модерация`, icon: 'shield_person' },
});

function Head({ m, a }: { m: ProfileModel; a: ProfileActions }) {
  const acc = m.account;
  return (
    <header className="profile-head">
      <span className="profile-avatar">
        {acc?.avatar ? <img src={acc.avatar} alt="" /> : <span className="ms" aria-hidden="true">person</span>}
      </span>
      <div className="profile-who">
        <div className="profile-name-row">
          <h1 className="profile-name">{acc ? acc.name : L`Профиль`}</h1>
          <FeaturedBadges m={m} />
        </div>
        {acc?.label && <span className="profile-role" data-frame={acc.frame || 'none'}>{acc.label}</span>}
        <LinkButtons links={m.links} open={a.openLink} />
        <AuthorLink m={m} a={a} />
        <span className="profile-sub">
          {m.cloud ? L`Вход через сервер Dota2PornFx` : acc ? L`Вход через Discord без сервиса каталога` : L`Без входа видна только статистика этого компьютера`}
        </span>
      </div>
      <div className="profile-head-actions">
        {(m.cloud || !acc) && (
          <button type="button" className="btn btn-ghost btn-sm" id="profileSignIn" onClick={() => void a.signIn()}
            title={m.cloud ? L`Сервер читает роли при входе: войти ещё раз, чтобы увидеть новую` : undefined}>
            <span className="ms">{m.cloud ? 'badge' : 'login'}</span>{m.cloud ? L`Обновить роли` : L`Войти`}
          </button>
        )}
      </div>
    </header>
  );
}

function Tabs({ m, a }: { m: ProfileModel; a: ProfileActions }) {
  const labels = TAB_LABEL();
  return (
    <nav className="profile-tabs" role="tablist" aria-label={L`Разделы профиля`}>
      {m.tabs.map((t) => (
        <button key={t} type="button" role="tab" data-tab={t} aria-selected={m.tab === t}
          className={`profile-tab${m.tab === t ? ' on' : ''}`} onClick={() => a.pick(t)}>
          <span className="ms" aria-hidden="true">{labels[t].icon}</span>{labels[t].label}
        </button>
      ))}
    </nav>
  );
}

function Stat({ icon, value, label }: { icon: string; value: number | string; label: string }) {
  return (
    <div className="profile-stat">
      <span className="ms" aria-hidden="true">{icon}</span>
      <span className="profile-stat-value">{typeof value === 'number' ? shortCount(value) : value}</span>
      <span className="profile-stat-label">{label}</span>
    </div>
  );
}

function TopRow({ t, i, a }: { t: TopMod; i: number; a: ProfileActions }) {
  const u = t.usage;
  const parts = [
    u.launches ? L`запусков игры: ${u.launches}` : '',
    u.enables ? L`включений: ${u.enables}` : '',
    u.installs ? L`установок: ${u.installs}` : '',
  ].filter(Boolean);
  const open = t.mod ? (e: { currentTarget: Element }) => a.openMod(t.mod!, e.currentTarget) : undefined;
  return (
    <li className="profile-top-row">
      <span className="profile-top-n">{i + 1}</span>
      {t.mod?.preview ? <img className="profile-top-pic" src={t.mod.preview} alt="" loading="lazy" />
        : <span className="profile-top-pic ms" aria-hidden="true">{catIcon(u.categoryId)}</span>}
      <span className="profile-top-body">
        {open ? <button type="button" className="profile-top-name linkish" onClick={open}>{u.name}</button>
          : <span className="profile-top-name">{u.name}</span>}
        <span className="profile-top-line">{catName(u.categoryId)} · {parts.join(' · ')}</span>
      </span>
    </li>
  );
}

function Overview({ m, a }: { m: ProfileModel; a: ProfileActions }) {
  const s = m.stats;
  const days = daysSince(s?.since, Date.now());
  return (
    <div className="profile-overview">
      <div className="profile-stats">
        <Stat icon="inventory_2" value={m.installed} label={L`модов стоит`} />
        <Stat icon="toggle_on" value={m.on} label={L`включено`} />
        <Stat icon="sports_esports" value={s?.launches || 0} label={L`запусков игры`} />
        <Stat icon="download" value={s?.installs || 0} label={L`установок`} />
        <Stat icon="bookmarks" value={s?.presetsApplied || 0} label={L`пресетов применено`} />
        <Stat icon="calendar_month" value={days} label={L`дней со статистикой`} />
      </div>

      <div className="profile-cols">
        <section className="home-panel profile-panel" aria-labelledby="profileTopH">
          <h2 className="home-panel-title" id="profileTopH">{L`Чем пользуешься чаще всего`}</h2>
          {m.top.length
            ? <ol className="profile-top">{m.top.map((t, i) => <TopRow key={`${t.usage.categoryId}/${t.usage.name}`} t={t} i={i} a={a} />)}</ol>
            : <p className="home-quiet">{L`Пока пусто: установи мод, включи его или запусти игру кнопкой «Играть», и он появится здесь.`}</p>}
        </section>

        <section className="home-panel profile-panel" aria-labelledby="profileCatsH">
          <h2 className="home-panel-title" id="profileCatsH">{L`Что стоит по разделам`}</h2>
          {m.categories.length
            ? (
              <ul className="profile-cats">
                {m.categories.map((c) => (
                  <li key={c.categoryId} className="profile-cat">
                    <span className="ms" aria-hidden="true">{catIcon(c.categoryId)}</span>
                    <span className="profile-cat-name">{c.categoryId === 'imported' ? L`Свои файлы` : catName(c.categoryId)}</span>
                    <span className="profile-cat-bar" aria-hidden="true"><span style={{ width: `${Math.round((c.count / m.categories[0].count) * 100)}%` }} /></span>
                    <span className="profile-cat-n">{c.on === c.count ? c.count : `${c.on} / ${c.count}`}</span>
                  </li>
                ))}
              </ul>
            )
            : <p className="home-quiet">{L`Модов пока нет.`}</p>}
          <button type="button" className="btn btn-ghost btn-sm" onClick={() => a.go('library')}>{L`Открыть «Мои моды»`}</button>
        </section>
      </div>
      <p className="profile-note"><span className="ms" aria-hidden="true">lock</span>{L`Статистика считается на этом компьютере. Раз в день она отправляется на сервер, пока не выключена в Настройки → Приватность. Цифры в профиле уходят на сервер, только пока вы их показываете.`}</p>
    </div>
  );
}

/** The works pinned to the top: the first thing others see on "My work". */
function PinnedWorks({ m, a }: { m: ProfileModel; a: ProfileActions }) {
  const { pinned } = pinnedFirst(m.ownMods, m.pins);
  return (
    <section className="profile-pinned" aria-labelledby="profilePinnedH">
      <div className="profile-history-head">
        <h2 className="home-panel-title" id="profilePinnedH"><span className="ms" aria-hidden="true">push_pin</span>{L`Закреплённые работы`}</h2>
        <span className="text-meta">{pinned.length ? L`${pinned.length} из ${MAX_PINS}` : L`Закрепи до ${MAX_PINS} работ булавкой в истории публикаций: они встанут здесь первыми`}</span>
      </div>
      {pinned.length > 0 && (
        <ul className="profile-pinned-list grid">
          {pinned.map((mod) => (
            <li key={pinKey(mod)}>
              <WorkCard name={mod.name} picture={previewUrl(mod._cat || '', mod.preview)} category={catName(mod._cat || '')}
                downloads={downloadsOf(mod._cat || '', mod)} onOpen={(el) => a.openMod(mod, el)}
                pin={{ on: true, toggle: () => void a.pinWork(pinKey(mod)) }} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function OwnMods({ m, a }: { m: ProfileModel; a: ProfileActions }) {
  const [view, setView] = useState<'history' | 'grid'>('history');
  if (!m.authors.length) {
    return (
      <div className="profile-empty">
        <p className="home-quiet">{m.claim?.canClaim ? L`Свяжи аккаунт с автором каталога (кнопка наверху страницы): тогда здесь появятся твои моды.` : L`Твои моды появятся здесь, когда аккаунт будет связан с автором каталога.`}</p>
        <button type="button" className="btn btn-sm" onClick={() => a.go('catalog')}>{L`Открыть каталог`}</button>
      </div>
    );
  }
  if (!m.ownMods.length) {
    return (
      <div className="profile-empty">
        <p className="home-quiet">{L`В каталоге нет модов под именем «${m.authors.join(', ')}».`}</p>
        <button type="button" className="btn btn-sm" onClick={() => a.go('catalog')}>{L`Открыть каталог`}</button>
      </div>
    );
  }
  return (
    <div className="profile-list">
      <div className="profile-stats">
        <Stat icon="palette" value={m.ownMods.length} label={L`модов в каталоге`} />
        <Stat icon="download" value={m.ownDownloads} label={L`скачиваний`} />
        <Stat icon="favorite" value={m.ownLikes} label={L`лайков`} />
      </div>
      <PinnedWorks m={m} a={a} />
      <div className="profile-switch" role="tablist" aria-label={L`Как показать работы`}>
        <button type="button" role="tab" aria-selected={view === 'history'} className={view === 'history' ? 'on' : ''} onClick={() => setView('history')}>
          <span className="ms" aria-hidden="true">timeline</span>{L`История публикаций`}</button>
        <button type="button" role="tab" aria-selected={view === 'grid'} className={view === 'grid' ? 'on' : ''} onClick={() => setView('grid')}>
          <span className="ms" aria-hidden="true">grid_view</span>{L`Все моды`}</button>
      </div>
      {view === 'history'
        ? <PublicationHistory p={publications(m.ownMods, m.submissions, Date.now())} onOpen={a.openMod} openLink={a.openLink} pins={m.pins} onPin={(k) => void a.pinWork(k)} />
        : (
          <div className="grid">
            <ModGrid mods={m.ownMods} withCat onOpen={a.openMod} onFavChanged={() => {}} listKey="profile-mods" />
          </div>
        )}
      {m.authors[0] && <button type="button" className="btn btn-ghost btn-sm" onClick={() => a.openAuthor(m.authors[0])}>{L`Страница автора в каталоге`}</button>}
    </div>
  );
}

function Liked({ m, a }: { m: ProfileModel; a: ProfileActions }) {
  return (
    <div className="profile-list">
      {m.liked.length
        ? <div className="grid"><ModGrid mods={m.liked} withCat onOpen={a.openMod} onFavChanged={() => {}} listKey="profile-liked" /></div>
        : <p className="home-quiet">{L`Лайков пока нет: нажми на сердце в окне мода.`}</p>}
      {m.likedGone > 0 && <p className="profile-note">{L`Ещё ${m.likedGone} — моды, которых в каталоге больше нет.`}</p>}
    </div>
  );
}

function Following({ m, a }: { m: ProfileModel; a: ProfileActions }) {
  if (!m.following.length) return <p className="home-quiet">{L`Подписок пока нет: подписаться можно на странице автора.`}</p>;
  return (
    <ul className="profile-follows">
      {m.following.map((f, i) => (
        <motion.li key={f.name} initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }}
          transition={{ duration: dur('--dur-medium'), ease: ease('--ease-out'), delay: Math.min(i, 10) * 0.03 }}>
          <button type="button" className="home-dest profile-follow" onClick={() => a.openAuthor(f.name)}>
            <span className="ms home-dest-icon" aria-hidden="true">person</span>
            <span className="home-dest-body">
              <span className="home-dest-title">{f.name}</span>
              <span className="home-dest-line">{L`Модов: ${f.mods}`} · {L`подписчиков: ${f.followers}`}</span>
            </span>
          </button>
        </motion.li>
      ))}
    </ul>
  );
}

function Presets({ m, a }: { m: ProfileModel; a: ProfileActions }) {
  return (
    <div className="profile-cols">
      <section className="home-panel profile-panel" aria-labelledby="profileMyPresetsH">
        <h2 className="home-panel-title" id="profileMyPresetsH">{L`Мои пресеты`}</h2>
        {m.presets.length
          ? (
            <ul className="profile-presets">
              {m.presets.map((p) => (
                <li key={p.id}>
                  <span className="ms" aria-hidden="true">{p.on === 'active' ? 'radio_button_checked' : 'bookmark'}</span>
                  <span className="profile-preset-name">{p.name}</span>
                  <span className="profile-preset-n">{L`модов: ${p.modIds.length}`}{p.source?.published ? ` · ${L`опубликован`}` : ''}</span>
                </li>
              ))}
            </ul>
          )
          : <p className="home-quiet">{L`Своих пресетов пока нет.`}</p>}
        <button type="button" className="btn btn-ghost btn-sm" onClick={() => a.go('presets')}>{L`Открыть «Пресеты»`}</button>
      </section>
      {m.cloud && (
        <section className="home-panel profile-panel" aria-labelledby="profilePublishedH">
          <h2 className="home-panel-title" id="profilePublishedH">{L`Опубликовано для всех`}</h2>
          {m.published.length
            ? (
              <ul className="profile-presets">
                {m.published.map((p) => (
                  <li key={p.id}>
                    <span className="ms" aria-hidden="true">public</span>
                    <span className="profile-preset-name">{p.name}</span>
                    <span className="profile-preset-n">
                      <span className="ms" aria-hidden="true">thumb_up</span>{p.likes}
                      <span className="ms" aria-hidden="true">thumb_down</span>{p.dislikes}
                    </span>
                  </li>
                ))}
              </ul>
            )
            : <p className="home-quiet">{L`Опубликованных пресетов пока нет.`}</p>}
        </section>
      )}
    </div>
  );
}

export function ProfileScreen({ m, a }: { m: ProfileModel; a: ProfileActions }) {
  return (
    <div className={`home profile${m.account?.frame ? ` profile-role--${m.account.frame}` : ''}`}>
      <Head m={m} a={a} />
      <WonBadge m={m} a={a} />
      <Tabs m={m} a={a} />
      <motion.div key={m.tab} className="profile-body" role="tabpanel"
        initial={{ opacity: 0, y: 4 }} animate={{ opacity: 1, y: 0 }}
        transition={{ duration: dur('--dur-medium'), ease: ease('--ease-out') }}>
        {m.tab === 'overview' && <Overview m={m} a={a} />}
        {m.tab === 'badges' && <BadgesTab m={m} a={a} />}
        {m.tab === 'mods' && <OwnMods m={m} a={a} />}
        {m.tab === 'liked' && <Liked m={m} a={a} />}
        {m.tab === 'following' && <Following m={m} a={a} />}
        {m.tab === 'presets' && <Presets m={m} a={a} />}
        {m.tab === 'privacy' && <PrivacyTab m={m} a={a} />}
        {m.tab === 'moderation' && <ModerationTab a={a} />}
      </motion.div>
    </div>
  );
}
