/* Linking the account to an author of the catalog, in the profile's head: the claim's state and,
 * while nothing is confirmed, a picker over the catalog's authors that nobody has taken. The service
 * decides (moderators confirm); the names in profile/server.ts say what each refusal means. */
import { useEffect, useState } from 'react';
import type { ProfileActions, ProfileModel } from '../views/profile.ts';

type Choice = { name: string; count: number };

function Picker({ a, close }: { a: ProfileActions; close: () => void }) {
  const [query, setQuery] = useState('');
  const [list, setList] = useState<Choice[] | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let live = true;
    void a.authorChoices(query).then((r) => { if (live) setList(r); });
    return () => { live = false; };
  }, [a, query]);
  const pick = async (name: string) => {
    setBusy(true);
    const ok = await a.claim(name);
    setBusy(false);
    if (ok) close();
  };
  return (
    <div className="profile-claim-picker" role="dialog" aria-label={L`Выбери автора каталога`}>
      <div className="profile-claim-search">
        <span className="ms" aria-hidden="true">search</span>
        <input className="input" value={query} placeholder={L`Имя автора в каталоге`} maxLength={80} autoFocus
          aria-label={L`Имя автора в каталоге`} onChange={(e) => setQuery(e.currentTarget.value)} />
        <button type="button" className="btn btn-ghost btn-xs" aria-label={L`Закрыть`} onClick={close}><span className="ms">close</span></button>
      </div>
      {list === null ? <p className="profile-mini-empty">{L`Загружаю…`}</p> : list.length === 0
        ? <p className="profile-mini-empty">{L`Таких авторов нет или их уже заняли`}</p>
        : (
          <ul className="profile-claim-list">
            {list.map((c) => (
              <li key={c.name}>
                <button type="button" disabled={busy} onClick={() => void pick(c.name)}>
                  <span className="ms" aria-hidden="true">person</span>
                  <b>{c.name}</b>
                  <span>{L`Модов: ${c.count}`}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      <p className="profile-note"><span className="ms" aria-hidden="true">info</span>{L`Заявку проверят модераторы. Выбирай только своё имя.`}</p>
    </div>
  );
}

export function AuthorLink({ m, a }: { m: ProfileModel; a: ProfileActions }) {
  const [picking, setPicking] = useState(false);
  const claim = m.claim;
  if (!claim) return null;
  const { confirmed, pending, rejected } = claim.view;
  if (!claim.canClaim && !confirmed.length && !pending.length) return null;
  return (
    <div className="profile-claim">
      <div className="profile-claim-row">
        {confirmed.map((name) => (
          <span key={name} className="profile-claim-chip ok">
            <span className="ms" aria-hidden="true">verified</span>{L`Автор в каталоге: ${name}`}
            <button type="button" className="profile-claim-x" aria-label={L`Отвязать «${name}»`} title={L`Отвязать`} onClick={() => void a.unclaim(name, true)}>
              <span className="ms">link_off</span>
            </button>
          </span>
        ))}
        {pending.map((c) => (
          <span key={c.author} className="profile-claim-chip wait">
            <span className="ms" aria-hidden="true">hourglass_top</span>{L`На проверке: ${c.author}`}
            <button type="button" className="btn btn-ghost btn-xs" onClick={() => void a.unclaim(c.author, false)}>{L`Отозвать`}</button>
          </span>
        ))}
        {!confirmed.length && claim.canClaim && !picking && (
          <button type="button" className="btn btn-ghost btn-sm" id="profileClaim" onClick={() => setPicking(true)}>
            <span className="ms">link</span>{L`Связать с автором каталога`}
          </button>
        )}
      </div>
      {!confirmed.length && rejected.map((c) => (
        <span key={c.author} className="profile-claim-chip no">
          <span className="ms" aria-hidden="true">block</span>
          {c.reason ? L`Отклонено: ${c.author} — ${c.reason}` : L`Отклонено: ${c.author}`}
        </span>
      ))}
      {picking && <Picker a={a} close={() => setPicking(false)} />}
    </div>
  );
}
