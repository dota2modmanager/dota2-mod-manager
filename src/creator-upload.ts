/* The hand-off to the catalog's upload API (issue #236, main's tools/creator_upload.rs): the form
 * the site posts, one zip holding one VPK per style, the token a release build carries, and the
 * worker's answer. The draft rules and the files are in src/creator.ts; this only puts them on the
 * wire.
 *
 * The worker behind h6rd/Dota2PornFxWeb's upload.html takes the form the site posts: the same field
 * names, the same rules and the same shape of files. The desktop app identifies itself with a bearer
 * token, which is what lets the worker skip the browser captcha; the app answers a submission made
 * with its own token as consent, so the terms are recorded here first.
 */
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { t } from './i18n.ts';
import { vpkArchive } from './creator-premod.ts';
import type { Draft, UploadStyle } from './creator.ts';
import type { DirectAnswer, DirectRequest } from './net-direct.ts';

/** The worker the catalog's upload page posts to. */
export const UPLOAD_API = 'https://uploader.hrdq.workers.dev';
/** Where a release build keeps its token (tools/uploader-token.mjs). */
export const TOKEN_FILE = path.join(import.meta.dirname, 'uploader-token.bin');

const SUBMIT_TIMEOUT_MS = 120_000;
const HISTORY_TIMEOUT_MS = 20_000;
const MAGIC = Buffer.from('D2MMUP01');
const IV_BYTES = 12;
const TAG_BYTES = 16;

/** The one kind of network call this module makes (src/net-direct.ts), handed in so tests answer it. */
export type Direct = (url: string, req?: DirectRequest) => Promise<DirectAnswer>;

/** A name in a Content-Disposition, with the quotes and line breaks that would end it escaped. */
const quoted = (s: string) => s.replace(/[\\"]/g, (c) => `\\${c}`).replace(/[\r\n]/g, '  ');

/** A multipart/form-data body, built by hand: what a FormData becomes on the wire. */
class Form {
  boundary = `----d2mm${crypto.randomUUID().replaceAll('-', '')}`;
  parts: Buffer[] = [];
  field(name: string, value: string) {
    this.parts.push(Buffer.from(`--${this.boundary}\r\nContent-Disposition: form-data; name="${quoted(name)}"\r\n\r\n${value}\r\n`));
  }
  file(name: string, filename: string, type: string, bytes: Buffer) {
    this.parts.push(Buffer.from(`--${this.boundary}\r\nContent-Disposition: form-data; name="${quoted(name)}"; filename="${quoted(filename)}"\r\nContent-Type: ${type}\r\n\r\n`), bytes, Buffer.from('\r\n'));
  }
  finish(): { body: Buffer; type: string } {
    this.parts.push(Buffer.from(`--${this.boundary}--\r\n`));
    return { body: Buffer.concat(this.parts), type: `multipart/form-data; boundary=${this.boundary}` };
  }
}

/** The worker's own check for a mod name: when a hero's name carries an apostrophe or a hyphen, the
 *  mod's name may not, so those become spaces and the runs of whitespace collapse. */
export function workerName(name: string, hero: string): string {
  if (!hero || !/['-]/.test(hero)) return name;
  return name.replace(/['-]/g, ' ').split(/\s+/).filter(Boolean).join(' ');
}

/** The form the site posts, built from a draft: its bytes and the Content-Type to send them with. */
export function uploadForm(draft: Draft, styles: UploadStyle[]): { body: Buffer; type: string } {
  if (!styles.length) throw new Error(t('У мода нет файлов для загрузки'));
  const update = !!draft.replaces;
  if (update && styles.length > 1) throw new Error(t('Обновить мод можно только одним стилем'));
  const existing = draft.replaces?.name ?? '';
  // an update is the published mod, under the name the catalog already knows
  const baseName = update ? existing : draft.name;
  const f = new Form();
  f.field('mode', update ? 'update' : 'new');
  if (update) f.field('existingName', existing);
  f.field('name', workerName(baseName, draft.hero));
  f.field('category', update ? draft.replaces!.category : draft.category);
  f.field('hero', draft.hero);
  if (draft.subcategory) f.field('subcategory', draft.subcategory);
  // the catalog's tag switches, as the worker stores them
  f.field('tags', JSON.stringify(draft.tags ?? {}));
  // the site's three choices: a name the catalog lists, a new one, or nobody (Anonymous)
  if (!update) {
    if (draft.authorMode === 'existing' && draft.author) {
      f.field('authorMode', 'existing');
      f.field('authorName', draft.author);
    } else if (draft.authorMode === 'new' && draft.author) {
      f.field('authorMode', 'new');
      f.field('authorName', draft.author);
      if (draft.authorUrl) f.field('authorUrl', draft.authorUrl);
    } else {
      f.field('authorMode', 'new');
      f.field('authorName', 'Anonymous');
    }
  }
  f.field('extraMode', draft.extraMode);
  if (draft.extraName && draft.extraMode !== 'none') {
    if (draft.extraOrigin === 'existing') f.field('extraExistingName', draft.extraName);
    else {
      f.field('extraName', draft.extraName);
      if (draft.extraUrl) f.field('extraUrl', draft.extraUrl);
    }
  }
  if (draft.video) f.field('previewVideo', draft.video);
  if (styles.length > 1) {
    f.field('styled', '1');
    f.field('styles', JSON.stringify(styles.map((s) => ({ label: s.label, colors: s.colors }))));
  }
  styles.forEach((s, i) => {
    const base = `${baseName}${i === 0 ? '' : ` Style ${i + 1}`}`;
    const n = i === 0 ? '' : String(i + 1);
    f.file(`modZip${n}`, `${base}.zip`, 'application/zip', vpkArchive(base, s.vpk));
    f.file(`preview${n}`, `${base}.webp`, 'image/webp', s.preview);
  });
  return f.finish();
}

const jsonOf = (b: Buffer): unknown => { try { return JSON.parse(b.toString('utf8')); } catch { return null; } };
const isObject = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);

/** The window's words for an upload that got no answer, with the network's own reason kept in. */
export const unreachableSaid = (why: string) =>
  t('Сервер загрузки не ответил ({0}). Похоже, твоя сеть не пускает на workers.dev: впиши «Прокси загрузок» в настройках или включи VPN. Или нажми «Сохранить архив» и отправь мод ведущему каталога.', why);

/** POST /api/submit with the form above; the worker answers with the pull request it opened. */
export async function submitMod(direct: Direct, draft: Draft, styles: UploadStyle[], token: string, api = UPLOAD_API): Promise<{ id: string; prUrl: string }> {
  const { body, type } = uploadForm(draft, styles);
  let a: DirectAnswer;
  // no answer at all is most often a network that refuses workers.dev: say what still works
  try {
    a = await direct(`${api}/api/submit`, { method: 'POST', headers: { Authorization: `Bearer ${token}`, 'Content-Type': type }, body, timeoutMs: SUBMIT_TIMEOUT_MS });
  } catch (err) { throw new Error(unreachableSaid((err as Error).message)); }
  const data = jsonOf(a.body);
  const o = isObject(data) ? data : {};
  const pr = typeof o.prUrl === 'string' ? o.prUrl : null;
  if (a.status < 200 || a.status >= 300 || o.error || pr === null) {
    throw new Error(String(o.message || o.error || t('Загрузка не удалась: HTTP {0}', a.status)));
  }
  return { id: o.id ? String(o.id) : '', prUrl: pr };
}

/** GET /api/history, for the key's owner; a failure is an empty history, since the list is only a convenience. */
export async function history(direct: Direct, token: string, api = UPLOAD_API): Promise<unknown[]> {
  if (!token) return [];
  try {
    const a = await direct(`${api}/api/history`, { headers: { Authorization: `Bearer ${token}` }, timeoutMs: HISTORY_TIMEOUT_MS });
    if (a.status < 200 || a.status >= 300) return [];
    const d = jsonOf(a.body);
    return isObject(d) && Array.isArray(d.items) ? d.items : [];
  } catch { return []; }
}

/* The catalog's submissions: each upload becomes a pull request here, and a moderator who turns one
 * down says why in a comment on it rather than in the upload record. */
const SUBMISSIONS_PR = 'https://github.com/h6rd/Dota2PornFxData/pull/';
const SUBMISSIONS_API = 'https://api.github.com/repos/h6rd/Dota2PornFxData/issues/';
/** Pull requests asked about in one load at most: GitHub answers 60 an hour without a key. */
const NOTES_PER_LOAD = 6;
const NOTE_CHARS = 600;

/** The pull request a history item links to, when it is one of the catalog's submissions. */
function submissionPr(url: unknown): number | null {
  if (typeof url !== 'string' || !url.startsWith(SUBMISSIONS_PR)) return null;
  const n = url.slice(SUBMISSIONS_PR.length).split(/[/#?]/)[0];
  return /^\d+$/.test(n) ? Number(n) : null;
}

/** What the moderator wrote: the last comment a person left, the bots' reports skipped, its hidden
 *  markers dropped and kept to a few lines. */
export function moderatorNote(comments: unknown): string | null {
  if (!Array.isArray(comments)) return null;
  const c = [...comments].reverse().find((x) => isObject(x) && !(isObject(x.user) && x.user.type === 'Bot'));
  if (!isObject(c) || typeof c.body !== 'string') return null;
  let text = '';
  let rest = c.body;
  for (let at = rest.indexOf('<!--'); at >= 0; at = rest.indexOf('<!--')) {
    text += rest.slice(0, at);
    const end = rest.indexOf('-->', at);
    rest = end < 0 ? '' : rest.slice(end + 3);
  }
  text = (text + rest).trim();
  const chars = [...text];
  if (chars.length > NOTE_CHARS) return `${chars.slice(0, NOTE_CHARS).join('').trimEnd()}…`;
  return text || null;
}

/** The history, a turned-down submission with no reason in its record given the moderator's comment
 *  as `note`. A rejection is final, so what its pull request said is kept in `cache` and asked for
 *  once; a few new ones per load keep the app inside GitHub's limit. */
export async function withNotes(direct: Direct, items: Record<string, unknown>[], cache: string): Promise<Record<string, unknown>[]> {
  let known: Record<string, unknown> = {};
  try { const v = JSON.parse(fs.readFileSync(cache, 'utf8')); if (isObject(v)) known = v; } catch { /* none yet */ }
  let asked = 0;
  let learned = false;
  for (const item of items) {
    const rejected = typeof item.status === 'string' && item.status.toLowerCase() === 'rejected';
    const reason = typeof item.reason === 'string' && item.reason.trim() !== '';
    const pr = rejected && !reason ? submissionPr(item.url) : null;
    if (pr === null) continue;
    const key = String(pr);
    if (!(key in known)) {
      if (asked === NOTES_PER_LOAD) continue;
      asked++;
      try {
        const a = await direct(`${SUBMISSIONS_API}${pr}/comments?per_page=100`, { headers: { accept: 'application/vnd.github+json' }, timeoutMs: HISTORY_TIMEOUT_MS });
        if (a.status < 200 || a.status >= 300) continue;
        const comments = jsonOf(a.body);
        if (comments === null) continue;
        known[key] = moderatorNote(comments) ?? '';
        learned = true;
      } catch { continue; }
    }
    const note = known[key];
    if (typeof note === 'string' && note) item.note = note;
  }
  if (learned) { try { fs.writeFileSync(cache, JSON.stringify(known)); } catch { /* asked again next time */ } }
  return items;
}

/** The key the token file is encrypted with; tools/uploader-token.mjs derives the same one. */
const KEY = crypto.createHash('sha256').update(['d2pfx-uploader-token', 'v1', 'dota2-mod-manager'].join('\0')).digest();

/** The token in the file's format (magic, IV, authentication tag, ciphertext), or null when the file
 *  is truncated or tampered with. A speed bump, not a secret: the key travels inside the app too. */
export function decodeEmbeddedToken(raw: Buffer): string | null {
  if (raw.length <= MAGIC.length + IV_BYTES + TAG_BYTES || !raw.subarray(0, MAGIC.length).equals(MAGIC)) return null;
  try {
    const iv = raw.subarray(MAGIC.length, MAGIC.length + IV_BYTES);
    const d = crypto.createDecipheriv('aes-256-gcm', KEY, iv);
    d.setAuthTag(raw.subarray(MAGIC.length + IV_BYTES, MAGIC.length + IV_BYTES + TAG_BYTES));
    const token = Buffer.concat([d.update(raw.subarray(MAGIC.length + IV_BYTES + TAG_BYTES)), d.final()]).toString('utf8').trim();
    return token || null;
  } catch { return null; }
}

/** The token built into this copy of the app; a source checkout or a fork's build has none, so
 *  sending is unavailable there. */
export function embeddedUploadToken(file = TOKEN_FILE): string | null {
  try { return decodeEmbeddedToken(fs.readFileSync(file)); } catch { return null; }
}
