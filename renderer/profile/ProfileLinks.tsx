/* The profile's links (profile/links.ts holds the rules): shown as buttons under the name, and
 * edited in the profile's settings, one service and an address or a nickname at a time. */
import { useState } from 'react';
import { Dropdown } from '../ui/Dropdown.tsx';
import { LINK_KINDS, LINK_TYPES, MAX_LINKS, normalizeLink, shortLink, type LinkType, type ProfileLink } from './links.ts';

const kindLabel = (t: LinkType): string => LINK_KINDS[t].label || L`Сайт`;

/** The links as small buttons under the name; each opens in the browser. */
export function LinkButtons({ links, open }: { links: ProfileLink[]; open: (url: string) => void }) {
  if (!links.length) return null;
  return (
    <span className="profile-links">
      {links.map((l) => (
        <button key={l.url} type="button" className="profile-link" title={l.url} onClick={() => open(l.url)}>
          <span className="ms" aria-hidden="true">{LINK_KINDS[l.type].icon}</span>{kindLabel(l.type)}
        </button>
      ))}
    </span>
  );
}

const ERROR = (): Record<string, string> => ({
  empty: L`Впиши адрес или ник`,
  scheme: L`Нужна ссылка https://`,
  host: L`Это не адрес выбранного сервиса`,
  name: L`Такой ник не подходит: впиши ссылку целиком`,
});

export function LinksEditor({ links, save, open }: { links: ProfileLink[]; save: (links: ProfileLink[]) => void; open: (url: string) => void }) {
  const [type, setType] = useState<LinkType>('github');
  const [text, setText] = useState('');
  const [error, setError] = useState('');
  const full = links.length >= MAX_LINKS;
  const add = () => {
    const r = normalizeLink(type, text);
    if ('error' in r) { setError(ERROR()[r.error]); return; }
    if (links.some((l) => l.url === r.url)) { setError(L`Эта ссылка уже есть`); return; }
    save([...links, { type, url: r.url }]);
    setText('');
    setError('');
  };
  const move = (i: number, by: number) => {
    const next = [...links];
    const [l] = next.splice(i, 1);
    next.splice(i + by, 0, l);
    save(next);
  };
  return (
    <section className="home-panel profile-panel" aria-labelledby="profileLinksH">
      <h2 className="home-panel-title" id="profileLinksH">{L`Ссылки`}</h2>
      <p className="profile-links-about">{L`GitHub, Telegram, Steam и другие: появятся под ником в профиле. До ${MAX_LINKS}.`}</p>
      {links.length > 0 && (
        <ul className="profile-link-list">
          {links.map((l, i) => (
            <li key={l.url}>
              <span className="ms" aria-hidden="true">{LINK_KINDS[l.type].icon}</span>
              <span className="profile-link-body">
                <b>{kindLabel(l.type)}</b>
                <button type="button" className="profile-link-url" title={L`Открыть`} onClick={() => open(l.url)}>{shortLink(l.url)}</button>
              </span>
              <button type="button" className="btn btn-ghost btn-xs" aria-label={L`Выше`} disabled={i === 0} onClick={() => move(i, -1)}><span className="ms">arrow_upward</span></button>
              <button type="button" className="btn btn-ghost btn-xs" aria-label={L`Убрать ссылку`} onClick={() => save(links.filter((_, j) => j !== i))}><span className="ms">close</span></button>
            </li>
          ))}
        </ul>
      )}
      {full ? <p className="profile-note">{L`Больше ${MAX_LINKS} ссылок не поместится.`}</p> : (
        <form className="profile-link-add" onSubmit={(e) => { e.preventDefault(); add(); }}>
          <Dropdown id="profileLinkType" icon={LINK_KINDS[type].icon} value={type} first={L`Сервис`}
            options={LINK_TYPES.map((t) => ({ value: t, label: kindLabel(t) }))} onPick={(v) => { setType(v as LinkType); setError(''); }} />
          <input className="input" id="profileLinkUrl" value={text} placeholder={LINK_KINDS[type].hint} maxLength={300}
            aria-label={L`Адрес или ник`} aria-invalid={!!error} onChange={(e) => { setText(e.currentTarget.value); setError(''); }} />
          <button type="submit" className="btn btn-sm" id="profileLinkAdd"><span className="ms">add_link</span>{L`Добавить`}</button>
        </form>
      )}
      {error && <p className="profile-link-error" role="alert"><span className="ms" aria-hidden="true">error</span>{error}</p>}
    </section>
  );
}
