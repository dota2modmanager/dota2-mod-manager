/* The author's publication history on the profile (profile/publications.ts works it out): the
 * first publication, what came lately and what waits, then month by month every submission and
 * listed mod with its picture, section, day and state. A click opens the mod's window, or the
 * submission's pull request on GitHub while the catalog does not list the mod. */
import { useState } from 'react';
import { previewUrl } from '../ui/media.ts';
import { catName } from '../core/categories.ts';
import { downloadsOf } from '../core/download-counts.ts';
import { WorkCard, type WorkMark } from './WorkCard.tsx';
import type { PubEntry, PubMonth, PubState, Publications } from './publications.ts';
import type { Mod } from '../catalog/types.ts';
import { pinKey } from './pins.ts';

/** Works drawn at first, and added by each "Show more". An author with hundreds of works in a month
 *  (a card is a picture, a name and a line) froze the page when every one was drawn at once. */
const PAGE = 36;

const locale = (): string => ({ en: 'en-GB', ru: 'ru-RU' } as Record<string, string>)[window.I18N_LANG] ?? window.I18N_LANG;
/** "ноябрь 2026 г." with its first letter up: the locale writes Russian months in lower case */
const monthName = (at: number): string => {
  const s = new Date(at).toLocaleDateString(locale(), { month: 'long', year: 'numeric', timeZone: 'UTC' });
  return s.charAt(0).toUpperCase() + s.slice(1);
};
const dayOf = (at: number): string => new Date(at).toLocaleDateString(locale(), { day: 'numeric', month: 'short' });

const STATE = (): Record<Exclude<PubState, 'listed'>, { label: string; icon: string }> => ({
  accepted: { label: L`Принято`, icon: 'check_circle' },
  moderation: { label: L`На модерации`, icon: 'hourglass_top' },
  rejected: { label: L`Отклонено`, icon: 'cancel' },
});

function Row({ e, onOpen, openLink, pins, onPin }: {
  e: PubEntry; onOpen: (mod: Mod, from: Element | null) => void; openLink: (url: string) => void; pins: string[]; onPin: (key: string) => void;
}) {
  const pic = e.mod ? previewUrl(e.mod._cat || '', e.mod.preview) : e.preview;
  const s = e.state === 'listed' || e.state === 'accepted' ? null : STATE()[e.state];
  const mod = e.mod;
  return (
    <li className="profile-pub-item">
      <WorkCard name={e.name} picture={pic} category={e.category ? catName(e.category) : null}
        mark={s ? { ...s, kind: e.state as WorkMark } : null} update={e.kind === 'update'}
        downloads={mod ? downloadsOf(mod._cat || '', mod) : 0} day={dayOf(e.at)}
        title={mod ? undefined : e.url ? L`Открыть заявку на GitHub` : undefined}
        pin={mod ? { on: pins.includes(pinKey(mod)), toggle: () => onPin(pinKey(mod)) } : undefined}
        onOpen={(from) => { if (mod) onOpen(mod, from); else if (e.url) openLink(e.url); }} />
    </li>
  );
}

export function PublicationHistory({ p, onOpen, openLink, pins, onPin }: {
  p: Publications; onOpen: (mod: Mod, from: Element | null) => void; openLink: (url: string) => void; pins: string[]; onPin: (key: string) => void;
}) {
  const [budget, setBudget] = useState(PAGE);
  // the newest works first, up to the budget: the last month drawn may be cut short
  const months: PubMonth[] = [];
  let left = budget;
  for (const month of p.months) {
    if (left <= 0) break;
    months.push(month.entries.length <= left ? month : { ...month, entries: month.entries.slice(0, left) });
    left -= month.entries.length;
  }
  const dated = p.months.reduce((n, month) => n + month.entries.length, 0);
  const undatedShown = left > 0 ? p.undated.slice(0, left) : [];
  const more = dated + p.undated.length - budget;
  const facts = [
    p.since ? L`Первая публикация: ${monthName(p.since)}` : '',
    p.recent > 0 ? L`за последние 30 дней: ${p.recent}` : '',
    p.moderation > 0 ? L`на модерации: ${p.moderation}` : '',
    p.rejected > 0 ? L`отклонено: ${p.rejected}` : '',
  ].filter(Boolean);
  return (
    <section className="profile-history" aria-labelledby="profileHistoryH">
      <div className="profile-history-head">
        <h2 className="home-panel-title" id="profileHistoryH">{L`История публикаций`}</h2>
        <span className="text-meta">{facts.join(' · ')}</span>
      </div>
      <ol className="profile-history-months">
        {months.map((month) => (
          <li key={month.key} className="profile-history-month">
            <span className="profile-history-dot" aria-hidden="true" />
            <h3 className="profile-history-label">{monthName(month.at)}<span>{p.months.find((x) => x.key === month.key)?.entries.length ?? month.entries.length}</span></h3>
            <ul className="profile-pubs grid">{month.entries.map((e) => <Row key={e.key} e={e} onOpen={onOpen} openLink={openLink} pins={pins} onPin={onPin} />)}</ul>
          </li>
        ))}
        {undatedShown.length > 0 && (
          <li className="profile-history-month">
            <span className="profile-history-dot" aria-hidden="true" />
            <h3 className="profile-history-label">{L`Без даты`}<span>{p.undated.length}</span></h3>
            <ul className="profile-pubs grid">
              {undatedShown.map((m) => (
                <Row key={`${m._cat}/${m.name}`} onOpen={onOpen} openLink={openLink} pins={pins} onPin={onPin}
                  e={{ key: `${m._cat}/${m.name}`, name: m.name, at: 0, state: 'listed', kind: 'new', mod: m, preview: null, url: null, category: m._cat || null }} />
              ))}
            </ul>
          </li>
        )}
      </ol>
      {more > 0 && (
        <button type="button" className="btn btn-ghost btn-sm" onClick={() => setBudget(budget + PAGE * 2)}>
          {L`Показать ещё`} ({Math.min(more, PAGE * 2)})
        </button>
      )}
      {budget > PAGE && more <= 0 && (
        <button type="button" className="btn btn-ghost btn-sm" onClick={() => setBudget(PAGE)}>{L`Свернуть`}</button>
      )}
      <p className="profile-note"><span className="ms" aria-hidden="true">info</span>
        {p.fromSubmissions
          ? L`По заявкам в репозитории каталога на GitHub, где ты указан автором, и по датам каталога для модов до них.`
          : L`GitHub не ответил: пока только по датам каталога, без заявок на модерации.`}
      </p>
    </section>
  );
}
