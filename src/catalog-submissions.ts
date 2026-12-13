/* An author's submissions to the catalog, for the profile's publication history and the author's
 * window's upload history (main's catalog/submissions.rs). Every upload, from the site or from the
 * app, becomes a pull request in the catalog's data repository, and its description names who
 * made the mod. GitHub's search finds the ones that name the author; the description says in which
 * role, and the pull request's state says what became of it: merged is accepted, closed without
 * merging is turned down, open is on moderation.
 *
 * The descriptions come in two shapes over the catalog's history: the older
 * `**Links:** author: \`Name\`, modder: \`Other\``, and the newer
 * `👤 **Author:** **Name, Other** _(new)_`. A source (`**Source:**`, `source:`) credits a place,
 * not a person, and does not count.
 *
 * GitHub answers ten searches a minute without a key, so one author's answer is kept for ten
 * minutes, and the last good one stands in when GitHub does not answer. Nothing here needs an
 * account: the repository is public.
 */
import { direct, jsonOf } from './net-direct.ts';

const REPO = 'h6rd/Dota2PornFxData';
/** GitHub's search of issues and pull requests. */
export const SEARCH_API = 'https://api.github.com/search/issues';
const PR_PAGE = 'https://github.com/h6rd/Dota2PornFxData/pull/';
/** Where a submission's picture may be: the data repository itself. */
export const PREVIEW_PREFIX = 'https://raw.githubusercontent.com/h6rd/Dota2PornFxData/';
const FRESH_MS = 10 * 60_000;
/** The longest author name the catalog takes. */
export const MAX_AUTHOR = 64;

/** One submission as the profile draws it. */
export interface Submission {
  number: number; name: string; kind: 'new' | 'update'; state: 'accepted' | 'rejected' | 'moderation';
  role: string; createdAt: string | null; closedAt: string | null; category: string | null; preview: string | null; url: string;
}

const kept = new Map<string, { at: number; items: Submission[] }>();

/** The search for pull requests whose description mentions the name. */
export function searchUrl(author: string): string {
  const q = `repo:${REPO} is:pr "${author.replaceAll('"', '')}" in:body`;
  return `${SEARCH_API}?q=${new URLSearchParams({ q }).toString().slice(2)}&per_page=100&sort=created&order=desc`;
}

const names = (list: string) => list.split(',').map((n) => n.trim().replace(/^`+|`+$/g, '').trim()).filter(Boolean);

/** The credits of a "Links" line: `label: value` pairs, a value in backticks or up to the next
 *  comma. Only people count: author, co-author, modder (or "modded"). */
function links(line: string): [string, string][] {
  const out: [string, string][] = [];
  let rest = line;
  for (let colon = rest.indexOf(':'); colon >= 0; colon = rest.indexOf(':')) {
    const label = rest.slice(0, colon).trim().replace(/^,+/, '').trim().toLowerCase();
    const after = rest.slice(colon + 1).trimStart();
    let value: string;
    let next: string;
    if (after.startsWith('`')) {
      const end = after.indexOf('`', 1);
      [value, next] = end >= 0 ? [after.slice(1, end), after.slice(end + 1)] : [after.slice(1), ''];
    } else {
      const end = after.indexOf(',');
      [value, next] = end >= 0 ? [after.slice(0, end), after.slice(end + 1)] : [after, ''];
    }
    const role = label === 'author' || label === 'co-author' ? label
      : label === 'modder' || label === 'modded' || label === 'modded by' ? 'modder' : null;
    if (role) for (const n of names(value)) out.push([role, n]);
    rest = next;
  }
  return out;
}

/** Who a description credits, as [role, name]: author, co-author or modder; sources left out. */
export function credited(body: string): [string, string][] {
  const out: [string, string][] = [];
  for (const line of body.split(/\r?\n/)) {
    const at = line.indexOf('**');
    if (at < 0) continue;
    const rest = line.slice(at + 2);
    const colon = rest.indexOf(':**');
    if (colon < 0) continue;
    const role = rest.slice(0, colon).trim().toLowerCase();
    const after = rest.slice(colon + 3).trimStart();
    // the newer shape: "👤 **Author:** **A, B** _(new)_"
    if (['author', 'co-author', 'coauthor', 'modded by', 'modder'].includes(role) && after.startsWith('**')) {
      const v = after.slice(2).split('**')[0];
      for (const n of names(v)) out.push([role.startsWith('mod') ? 'modder' : role, n]);
    }
    // the older shapes: "**Links:** author: `A`, modded: `B`" and, oldest,
    // "**Links:** author: A, author: B, preview: https://…"
    if (role === 'links') out.push(...links(after));
  }
  return out;
}

function field(body: string, name: string): string | null {
  const key = `**${name}:**`;
  const line = body.split(/\r?\n/).find((l) => l.includes(key));
  if (!line) return null;
  let v = line.slice(line.indexOf(key) + key.length).trim().replace(/^\*+|\*+$/g, '').trim();
  v = v.split('**')[0].trim();
  return v && v !== '—' ? [...v].slice(0, 60).join('') : null;
}

function preview(body: string): string | null {
  const at = body.indexOf('](');
  if (at < 0) return null;
  const end = body.indexOf(')', at + 2);
  if (end < 0) return null;
  const url = body.slice(at + 2, end);
  return url.startsWith(PREVIEW_PREFIX) && url.length < 600 && !/\s/.test(url) ? url : null;
}

type Rec = Record<string, unknown>;

/** Newest first by an ISO date, compared as text the way main does; none goes last. */
const newestFirst = (a: string, b: string) => (a < b ? 1 : a > b ? -1 : 0);

/** The search's answer, as what the profile draws: only the pull requests that credit `author`
 *  (a mention in a comment or as a source does not), newest first. */
export function parseSubmissions(answer: unknown, author: string): Submission[] {
  const want = author.trim().toLowerCase();
  const items = Array.isArray((answer as Rec | null)?.items) ? (answer as { items: Rec[] }).items : [];
  const out: Submission[] = [];
  for (const it of items) {
    const body = typeof it.body === 'string' ? it.body : '';
    const role = credited(body).find(([, n]) => n.toLowerCase() === want)?.[0];
    const number = it.number;
    if (!role || typeof number !== 'number' || !Number.isInteger(number) || number < 0) continue;
    const title = typeof it.title === 'string' ? it.title : '';
    const colon = title.indexOf(':');
    const head = colon >= 0 ? title.slice(0, colon).trim().toLowerCase() : '';
    const [kind, name] = head === 'update' ? ['update', title.slice(colon + 1).trim()] as const
      : head === 'mod' ? ['new', title.slice(colon + 1).trim()] as const : ['new', title.trim()] as const;
    const merged = (it.pull_request as Rec | undefined)?.merged_at != null;
    const state = merged ? 'accepted' : it.state === 'closed' ? 'rejected' : 'moderation';
    const text = (k: string) => (typeof it[k] === 'string' ? it[k] as string : null);
    out.push({
      number, name: [...name].slice(0, 120).join(''), kind, state, role,
      createdAt: text('created_at'), closedAt: text('closed_at'),
      category: field(body, 'Category'), preview: preview(body), url: `${PR_PAGE}${number}`,
    });
  }
  return out.sort((a, b) => newestFirst(a.createdAt ?? '', b.createdAt ?? ''));
}

/** The author's submissions: kept ten minutes, the last good answer when GitHub does not answer. */
export async function fetchSubmissions(author: string, now = Date.now()): Promise<Submission[]> {
  const key = author.trim().toLowerCase();
  if (!key || [...author].length > MAX_AUTHOR) throw new Error('no such author');
  const last = kept.get(key);
  if (last && now - last.at < FRESH_MS) return last.items;
  try {
    const answer = await direct(searchUrl(author), { headers: { accept: 'application/vnd.github+json' } });
    if (answer.status !== 200) throw new Error(`GitHub ${answer.status}`);
    const v = jsonOf(answer.body);
    if (v === null) throw new Error('GitHub answered with something that is not JSON');
    const items = parseSubmissions(v, author);
    kept.set(key, { at: now, items });
    return items;
  } catch (err) {
    if (last) return last.items;
    throw err;
  }
}

/** One submission as the author's window draws a history row (renderer/api/creator.ts): the
 *  state words are the same ones its panel reads, and the link is the pull request. */
export const historyRow = (s: Submission) => ({ name: s.name, status: s.state, kind: s.kind, createdAt: s.createdAt, url: s.url });

/** The upload key's own record and the submissions found by author name, one row per pull
 *  request, newest first. The record goes first because it can carry the moderator's reason. */
export function mergedHistory(uploads: Rec[], submissions: Submission[]): Rec[] {
  const seen = new Set(uploads.map((u) => u.url).filter((u): u is string => typeof u === 'string'));
  const out: Rec[] = [...uploads];
  for (const s of submissions) {
    if (seen.has(s.url)) continue;
    seen.add(s.url);
    out.push(historyRow(s));
  }
  // a stable sort: a row with no date goes last, in the order it came
  const date = (r: Rec) => (typeof r.createdAt === 'string' ? r.createdAt : '');
  return out.sort((a, b) => newestFirst(date(a), date(b)));
}
