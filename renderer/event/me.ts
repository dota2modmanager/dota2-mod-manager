/* Who plays the event: the account signed in to the app, or, when there is none, the test account
 * kept in `localStorage['mm-event-test-account']` (`{"id": "<Discord id>", "username": "..."}`).
 * The test one only shows the screen as a signed-in player would see it: every move goes to the
 * event's Worker, which needs the real sign-in. It never touches the real sign-in. */
import { state } from '../core/store.ts';
import type { Me } from './source.ts';

const TEST_KEY = 'mm-event-test-account';

function tested(): Me | null {
  try {
    const t = JSON.parse(localStorage.getItem(TEST_KEY) || 'null');
    if (t && typeof t.id === 'string' && t.id) return { id: t.id, name: typeof t.username === 'string' && t.username ? t.username : t.id };
  } catch { /* nothing kept, or not readable */ }
  return null;
}

/** The player, and whether it is the test account (there is no real one). */
export function eventMe(): { me: Me | null; test: boolean } {
  const a = state.settings?.account;
  if (a?.id) return { me: { id: a.id, name: a.username || a.id }, test: false };
  const t = tested();
  return { me: t, test: !!t };
}
