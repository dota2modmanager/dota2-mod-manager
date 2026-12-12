/* The author's own mods in the catalog, as the "My mods in the catalog" tab sees them, worked out
 * without the DOM (test/creator-published.test.ts): which name in the catalog's list of authors is
 * the author's, which draft already updates a mod, and what the catalog last said about a mod.
 *
 * Names are compared bare (naming.ts): the worker sends an update under the name with a hero's
 * apostrophe or hyphen spaced out (creator_upload.rs worker_name), so "Anti-Mage Blade" comes back
 * in the history as "Anti Mage Blade" and is still the same mod. */
import type { CreatorDraft, CreatorHistoryItem } from '../api/creator.ts';
import { bare } from './naming.ts';
import { newestFirst, stateOf } from './history.ts';
import { sameName } from '../catalog/filters.ts';

/** Two spellings of one mod's name, as the catalog and its worker write them. */
export const sameMod = (a: string | undefined, b: string | undefined): boolean => !!a && !!b && bare(a) === bare(b);

/** The catalog's own spelling of `name` among its authors, or '' when it lists nobody by that name. */
export function knownAuthor(name: string | null | undefined, authors: string[]): string {
  const want = String(name || '').trim();
  if (!want) return '';
  return authors.find((a) => sameName(a.trim(), want)) || '';
}

/** The longest author name the window keeps, as the draft's author field takes it. */
export const AUTHOR_MAX = 80;

/** The author name as it is kept: a name the catalog credits in the catalog's own spelling, any
 *  other as typed, since a new author is not in the catalog until their first mod is. */
export function authorAsTyped(value: string | null | undefined, authors: string[]): string {
  const typed = String(value || '').trim().slice(0, AUTHOR_MAX).trim();
  return typed ? knownAuthor(typed, authors) || typed : '';
}

/** The author the window opens on: the name kept before, else the signed-in Discord name, else
 *  nobody. Only a default: the author can write another. */
export function startingAuthor(saved: string | null | undefined, account: string | null | undefined, authors: string[]): string {
  return authorAsTyped(saved, authors) || authorAsTyped(account, authors);
}

/** A new draft's credit: the catalog's author when it knows the name, a new one when it does not,
 *  nobody when there is no name at all (the form's three choices, creator_upload.rs). */
export function draftAuthor(name: string, authors: string[]): { author?: string; authorMode: 'existing' | 'new' | 'skip' } {
  const author = authorAsTyped(name, authors);
  if (!author) return { authorMode: 'skip' };
  return { author, authorMode: knownAuthor(author, authors) ? 'existing' : 'new' };
}

/** The draft that already updates this mod, so a second press continues it instead of starting another. */
export function updateDraftOf(drafts: CreatorDraft[], mod: { name: string; category: string }): CreatorDraft | null {
  return drafts.find((d) => d.replaces && d.replaces.category === mod.category && sameMod(d.replaces.name, mod.name)) || null;
}

const DAY = 24 * 60 * 60 * 1000;

/** What the catalog last said about this mod, if it is worth a chip on its row: a submission still
 *  on moderation however old, a decision only for `days` after it was sent. */
export function recentSubmission(items: CreatorHistoryItem[], name: string, now: number, days = 30): CreatorHistoryItem | null {
  const last = newestFirst(items.filter((it) => sameMod(it.name, name)))[0];
  if (!last) return null;
  if (stateOf(last) === 'moderation') return last;
  const at = Date.parse(last.createdAt || '');
  return Number.isFinite(at) && now - at <= days * DAY ? last : null;
}

/** The tab's head: the author's mods, their updates waiting for a moderator, and the ones turned down. */
export function publishedStats(mods: number, items: CreatorHistoryItem[]): { mods: number; moderation: number; rejected: number } {
  const updates = items.filter((it) => it.kind === 'update');
  return {
    mods,
    moderation: updates.filter((it) => stateOf(it) === 'moderation').length,
    rejected: updates.filter((it) => stateOf(it) === 'rejected').length,
  };
}

/** What the tab's toolbar narrows the author's mods to. */
export interface PublishedFilter {
  query: string;
  /** a category id, or '' for all */
  category: string;
  sort: 'new' | 'name';
}

interface Listed { name: string; category: string; categoryLabel: string; at: number }

/** The categories the author's mods are in, with how many in each, the fullest first. */
export function categoryCounts<T extends Listed>(list: T[]): { id: string; label: string; n: number }[] {
  const out = new Map<string, { id: string; label: string; n: number }>();
  for (const p of list) {
    const c = out.get(p.category) || { id: p.category, label: p.categoryLabel, n: 0 };
    c.n += 1;
    out.set(p.category, c);
  }
  return [...out.values()].sort((a, b) => b.n - a.n || a.label.localeCompare(b.label));
}

/** The rows the toolbar leaves: a name containing the query, read either as typed or bare (so
 *  "antimage" finds "Anti-Mage Blade"), in the category picked, newest or by name. */
export function filterPublished<T extends Listed>(list: T[], f: PublishedFilter): T[] {
  const q = f.query.trim().toLowerCase();
  const qb = bare(q);
  const hit = (name: string) => !q || name.toLowerCase().includes(q) || (!!qb && bare(name).includes(qb));
  const kept = list.filter((p) => (!f.category || p.category === f.category) && hit(p.name));
  return f.sort === 'name'
    ? [...kept].sort((a, b) => a.name.localeCompare(b.name))
    : [...kept].sort((a, b) => b.at - a.at);
}
