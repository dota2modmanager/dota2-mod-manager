/* The author's own mods as the catalog lists them, each with the way to send it a new version
 * (the "My mods in the catalog" tab of CreatorModal.tsx). Who the author is comes from the picker
 * in Header.tsx; views/creator.ts remembers the pick and works out the list (catalog/author-mods.ts). An update is a draft like any
 * other, with `replaces` set, so a second press continues the one already started. */
import { Picture } from '../ui/Picture.tsx';
import { categoryCounts, filterPublished, recentSubmission, updateDraftOf } from './published.ts';
import { stateOf, type HistoryState } from './history.ts';
import type { CreatorActions, CreatorModel, PublishedMod } from './CreatorModal.tsx';

const CHIP = (): Record<HistoryState, { label: string; icon: string }> => ({
  moderation: { label: L`на модерации`, icon: 'hourglass_top' },
  accepted: { label: L`принято`, icon: 'check_circle' },
  rejected: { label: L`отклонено`, icon: 'cancel' },
});

function Row({ p, m, actions }: { p: PublishedMod; m: CreatorModel; actions: CreatorActions }) {
  const draft = updateDraftOf(m.drafts, p);
  const last = recentSubmission(m.historyItems, p.name, Date.now());
  const chip = last ? CHIP()[stateOf(last)] : null;
  const why = last && stateOf(last) === 'rejected' ? last.reason || last.note : '';
  return (
    <li className="creator-pub">
      {p.preview ? <Picture url={p.preview} cls="creator-pub-pic" fallback="image" /> : <span className="creator-pub-pic"><span className="ms">image</span></span>}
      <div className="creator-pub-body">
        <div className="creator-pub-name">{p.name}</div>
        <div className="creator-pub-meta">
          <span>{p.categoryLabel}</span>
          {p.date && <span>{p.date}</span>}
          {p.styles > 1 && <span>{L`Стилей: ${p.styles}`}</span>}
        </div>
        {chip && last && (
          <span className={`creator-pub-chip ${stateOf(last)}`} title={why || undefined}>
            <span className="ms" aria-hidden="true">{chip.icon}</span>
            {last.kind === 'update' ? L`Обновление: ${chip.label}` : chip.label}
          </span>
        )}
      </div>
      <div className="creator-pub-actions">
        <button type="button" className="btn btn-primary btn-sm" disabled={m.busy} onClick={() => actions.startUpdate(p.key)}>
          <span className="ms">{draft ? 'edit_note' : 'upgrade'}</span>{draft ? L`Продолжить обновление` : L`Обновить`}</button>
        <button type="button" className="btn btn-ghost btn-sm" title={L`Открыть в каталоге`} aria-label={L`Открыть в каталоге`}
          onClick={() => actions.openInCatalog(p.key)}>
          <span className="ms">open_in_new</span></button>
      </div>
    </li>
  );
}

/** Search, category and order over the author's mods: an author with fifty of them looks for one. */
function Toolbar({ list, m, actions }: { list: PublishedMod[]; m: CreatorModel; actions: CreatorActions }) {
  const f = m.filter;
  const cats = categoryCounts(list);
  const chip = (id: string, label: string, n: number) => (
    <button key={id || 'all'} type="button" aria-pressed={f.category === id} className={`creator-tag${f.category === id ? ' on' : ''}`}
      onClick={() => actions.setFilter({ category: id })}>{label} <span className="creator-tag-n">{n}</span></button>
  );
  return (
    <div className="creator-pub-tools">
      <div className="creator-pub-row">
        <label className="creator-pub-search">
          <span className="ms" aria-hidden="true">search</span>
          <input className="input" id="creatorPubSearch" type="search" value={f.query} placeholder={L`Найти мод`} maxLength={80}
            aria-label={L`Найти мод`} onChange={(e) => actions.setFilter({ query: e.currentTarget.value })} />
        </label>
        <div className="creator-choices" role="group" aria-label={L`Порядок`}>
          {([['new', L`Новые`], ['name', L`По названию`]] as const).map(([v, label]) => (
            <button key={v} type="button" aria-pressed={f.sort === v} className={`creator-choice${f.sort === v ? ' on' : ''}`}
              onClick={() => actions.setFilter({ sort: v })}>{label}</button>
          ))}
        </div>
      </div>
      {cats.length > 1 && (
        <div className="creator-tags">
          {chip('', L`Все`, list.length)}
          {cats.map((c) => chip(c.id, c.label, c.n))}
        </div>
      )}
    </div>
  );
}

/** The tab: who the author is, how their mods stand, and one row per mod. */
export function MyMods({ m, actions }: { m: CreatorModel; actions: CreatorActions }) {
  const list = m.published || [];
  const shown = filterPublished(list, m.filter);
  return (
    <>
      {m.published === null ? (
        <div className="share-hint creator-empty">{L`Каталог ещё не загружен: открой «Каталог», и здесь появятся твои моды`}</div>
      ) : !m.author ? (
        <div className="share-hint creator-empty">{L`Выбери своё имя автора, чтобы увидеть свои моды`}</div>
      ) : list.length ? (
        <>
          <Toolbar list={list} m={m} actions={actions} />
          {shown.length
            ? <ul className="creator-pubs">{shown.map((p) => <Row key={p.key} p={p} m={m} actions={actions} />)}</ul>
            : <div className="creator-history-empty"><span className="ms">search_off</span>{L`Ничего не нашлось`}</div>}
        </>
      ) : (
        <div className="creator-history-empty big">
          <span className="ms">inventory_2</span>
          <b>{L`Модов в каталоге пока нет`}</b>
          <span>{L`Новый мод собирается на вкладке «Черновики»: после модерации он появится здесь.`}</span>
          <button type="button" className="btn btn-primary btn-sm" id="creatorPubNew" disabled={m.busy}
            onClick={() => { actions.tab('drafts'); actions.create(); }}><span className="ms">add</span>{L`Новый мод`}</button>
        </div>
      )}
    </>
  );
}
