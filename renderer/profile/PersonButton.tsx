/* "Profile" on an author's page in the catalog: shown when the author has a profile page on the
 * account service (profile/lookup.ts). A closed profile gets the button too, with a lock. */
import { useEffect, useState } from 'react';
import { state } from '../core/store.ts';
import { lookupPerson } from './lookup.ts';
import { isMyAuthor } from './identity.ts';
import type { PersonProfile } from '../api/app.ts';

export function PersonButton({ author, onOpen }: { author: string; onOpen: (name: string, from: HTMLElement) => void }) {
  const [person, setPerson] = useState<PersonProfile | null>(null);
  useEffect(() => {
    let live = true;
    setPerson(null);
    if (author && !isMyAuthor(state.settings?.account, author)) void lookupPerson(author).then((p) => { if (live) setPerson(p); });
    return () => { live = false; };
  }, [author]);
  if (!person) return null;
  return (
    <button type="button" className="btn btn-sm person-btn" id="authorProfile" onClick={(e) => onOpen(author, e.currentTarget)}
      title={person.private ? L`Профиль закрыт` : L`Открыть профиль`}>
      <span className="ms">{person.private ? 'lock' : 'account_circle'}</span>{L`Профиль`}
    </button>
  );
}
