/* Whether an author has a public profile page on the account service: asked once a few minutes,
 * not at every redraw of the author's page. A failed ask is not kept, so the next look tries again. */
import type { PersonProfile } from '../api/app.ts';

const TTL_MS = 5 * 60 * 1000;
const cache = new Map<string, { at: number; value: Promise<PersonProfile | null> }>();

export function lookupPerson(name: string, now = Date.now()): Promise<PersonProfile | null> {
  const key = name.trim().toLowerCase();
  const hit = cache.get(key);
  if (hit && now - hit.at < TTL_MS) return hit.value;
  const value = window.api.people.get(name).then((r) => (r.error || !r.profile ? null : r.profile));
  cache.set(key, { at: now, value });
  value.catch(() => cache.delete(key));
  return value.catch(() => null);
}
