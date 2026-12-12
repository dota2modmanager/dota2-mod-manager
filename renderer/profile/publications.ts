/* An author's publication history, worked out without the DOM (test/profile-publications.test.ts).
 *
 * Two sources, one timeline. The submissions are the catalog's own record: every upload becomes a
 * pull request in its data repository that names the author, and its state says what became of
 * it (crates/mm-core/src/catalog/submissions.rs). The catalog mods under the author's name fill in
 * what came before uploads went through pull requests, each by the date the catalog gives it
 * (meta.date, unix seconds). A catalog mod that a submission already covers by name is not counted
 * twice. Newest first, grouped by month. */
import type { Submission } from '../api/app.ts';
import type { Mod } from '../catalog/types.ts';

export type PubState = 'accepted' | 'moderation' | 'rejected' | 'listed';

export interface PubEntry {
  key: string;
  name: string;
  /** ms */
  at: number;
  state: PubState;
  kind: 'new' | 'update';
  /** the catalog's mod by that name, for its picture and its window */
  mod: Mod | null;
  /** the picture the submission was sent with */
  preview: string | null;
  /** the submission's pull request */
  url: string | null;
  category: string | null;
}

export interface PubMonth {
  /** YYYY-MM, for a key */
  key: string;
  /** the first day of the month, in ms */
  at: number;
  entries: PubEntry[];
}

export interface Publications {
  total: number;
  /** the oldest dated entry, in ms, or null when none is dated */
  since: number | null;
  /** entries in the last thirty days */
  recent: number;
  moderation: number;
  rejected: number;
  months: PubMonth[];
  /** catalog mods with no date and no submission, last */
  undated: Mod[];
  /** the submissions answered: false when only the catalog's dates are shown */
  fromSubmissions: boolean;
}

const DAY = 86_400_000;
const norm = (s: string): string => s.trim().toLowerCase();
const msOf = (m: Mod): number | null => {
  const d = Number(m.meta?.date);
  return Number.isFinite(d) && d > 0 ? d * 1000 : null;
};

export function publications(mods: Mod[], submissions: Submission[] | null, now: number): Publications {
  const byName = new Map(mods.map((m) => [norm(m.name), m]));
  const entries: PubEntry[] = [];
  const covered = new Set<string>();
  for (const s of submissions || []) {
    const at = Date.parse(s.createdAt || '');
    if (!Number.isFinite(at)) continue;
    const mod = byName.get(norm(s.name)) || null;
    if (s.state === 'accepted') covered.add(norm(s.name));
    entries.push({
      key: `pr-${s.number}`, name: s.name, at, state: s.state, kind: s.kind, mod,
      preview: s.preview, url: s.url, category: mod?._cat || s.category,
    });
  }
  const undated: Mod[] = [];
  for (const m of mods) {
    if (covered.has(norm(m.name))) continue;
    const at = msOf(m);
    if (at === null) { undated.push(m); continue; }
    entries.push({ key: `cat-${m._cat}/${m.name}`, name: m.name, at, state: 'listed', kind: 'new', mod: m, preview: null, url: null, category: m._cat || null });
  }
  entries.sort((a, b) => b.at - a.at);
  const months: PubMonth[] = [];
  for (const e of entries) {
    const d = new Date(e.at);
    const key = `${d.getUTCFullYear()}-${String(d.getUTCMonth() + 1).padStart(2, '0')}`;
    let month = months[months.length - 1];
    if (!month || month.key !== key) {
      month = { key, at: Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), 1), entries: [] };
      months.push(month);
    }
    month.entries.push(e);
  }
  return {
    total: entries.length + undated.length,
    since: entries.length ? entries[entries.length - 1].at : null,
    recent: entries.filter((e) => now - e.at <= 30 * DAY && e.at <= now + DAY).length,
    moderation: entries.filter((e) => e.state === 'moderation').length,
    rejected: entries.filter((e) => e.state === 'rejected').length,
    months,
    undated,
    fromSubmissions: submissions !== null,
  };
}
