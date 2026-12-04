/* "Profile" beside an author's name in the catalog: every author has a page (views/person.ts), with
 * an account or without. The service is asked only to pick the lock for a closed profile
 * (profile/lookup.ts). */
import { useEffect, useState } from 'react';
import { state } from '../core/store.ts';
import { lookupPerson } from './lookup.ts';
import { isMyAuthor } from './identity.ts';

export function PersonButton({ author, onOpen }: { author: string; onOpen: (name: string) => void }) {
  const [closed, setClosed] = useState(false);
  useEffect(() => {
    let live = true;
    setClosed(false);
    if (author && !isMyAuthor(state.settings?.account, author)) void lookupPerson(author).then((p) => { if (live) setClosed(!!p?.private); });
    return () => { live = false; };
  }, [author]);
  if (!author.trim()) return null;
  return (
    <button type="button" className="btn btn-sm person-btn" id="authorProfile" onClick={() => onOpen(author)}
      title={closed ? L`Профиль закрыт` : L`Открыть профиль`}>
      <span className="ms">{closed ? 'lock' : 'account_circle'}</span>{L`Профиль`}
    </button>
  );
}
