/* The event's Worker (d2pfx-event; main's catalog/event_gift.rs, event_road.rs, event_game.rs):
 * the gift key the site's mini game hands out, the road's count of catalog mods downloaded from the
 * app, and the game itself, its state and one move at a time. This only carries the window's asks
 * and the Worker's answers; nothing is retried, and a refusal comes back as a code the window puts
 * into words.
 *
 * A write is the app's: the d2pfx-api session as a Bearer, the build's app token (the one the
 * download counter carries, never committed), `X-D2PFX-Client: app` and no Origin.
 */
import { readings } from './pumpkin.ts';
import type { DirectAnswer, DirectRequest } from './net-direct.ts';

/** The event's Worker. */
export const EVENT_API = 'https://d2pfx-event.u2777052587.workers.dev';
const GIFT_TIMEOUT_MS = 15_000;
const TIMEOUT_MS = 8_000;
const MAX_FEED = 50;
const MAX_KEY = 400;
const MAX_BODY = 2048;
/** The moves the game takes. */
export const ACTIONS = ['side', 'vote', 'watch', 'seize', 'score'];

/** The one kind of network call this makes (src/net-direct.ts), handed in so tests answer it. */
export type Direct = (url: string, req?: DirectRequest) => Promise<DirectAnswer>;
type Answer = Record<string, unknown>;

const jsonOf = (b: Buffer): unknown => { try { return JSON.parse(b.toString('utf8')); } catch { return null; } };
const isObject = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);
const offline = (detail: string) => ({ error: 'offline', detail });
const appHeaders = (session: string, token: string | null): Record<string, string> => ({
  'Content-Type': 'application/json', Authorization: `Bearer ${session}`, ...(token ? { 'X-App-Token': token } : {}), 'X-D2PFX-Client': 'app',
});

/**
 * Spend a typed gift key on the signed-in account. `{ok, reward: 'gift'}` when the account keeps the
 * gift (a repeat with the same key answers the same, so a reinstall works); otherwise `{error}`:
 * signin, empty, wrong, taken, already, notoken, offline. A key typed on a Russian layout or with
 * Cyrillic look-alikes is read back as the Latin it meant, as the pumpkin key is.
 */
export async function redeem(direct: Direct, api: string, session: string | null, token: string | null, typed: string): Promise<Answer> {
  if (!session) return { error: 'signin' };
  // a build without the counter's token cannot prove it is the app; the window says so plainly
  if (!token) return { error: 'notoken' };
  const tries = readings(typed);
  if (!tries.length) return { error: typed.trim() ? 'wrong' : 'empty' };
  let answer: Answer = { error: 'wrong' };
  for (const key of tries) {
    let a: DirectAnswer;
    try {
      a = await direct(`${api}/api/gift/redeem`, { method: 'POST', headers: appHeaders(session, token), body: JSON.stringify({ key }), timeoutMs: GIFT_TIMEOUT_MS });
    } catch (err) { return offline((err as Error).message); }
    const v = jsonOf(a.body);
    if (a.status === 200) return { ok: true, reward: 'gift' };
    // this reading is not a key the Worker knows: the next reading may be
    if (a.status === 404) { answer = { error: 'wrong' }; continue; }
    if (a.status === 401 || a.status === 403) return { error: 'signin' };
    if (a.status === 409) return { error: isObject(v) && v.error === 'already' ? 'already' : 'taken' };
    return offline(`HTTP ${a.status}`);
  }
  return answer;
}

const short = (v: unknown) => (typeof v === 'string' ? [...v].slice(0, 120).join('') : null);

/** The road as the window draws it, or `{error}`: the count, the last downloads and the dates. */
export async function road(direct: Direct, api: string): Promise<Answer> {
  let a: DirectAnswer;
  try { a = await direct(`${api}/event/downloads`, { timeoutMs: TIMEOUT_MS }); } catch (err) { return offline((err as Error).message); }
  if (a.status !== 200) return offline(`HTTP ${a.status}`);
  const v = jsonOf(a.body);
  const downloads = isObject(v) ? v.downloads : null;
  if (typeof downloads !== 'number' || !Number.isFinite(downloads) || downloads < 0) return { error: 'broken' };
  const feed = (isObject(v) && Array.isArray(v.feed) ? v.feed : []).slice(0, MAX_FEED).flatMap((e) => {
    if (!isObject(e) || typeof e.t !== 'number') return [];
    const who = short(e.n);
    const title = short(e.m);
    return who === null || title === null ? [] : [{ who, title, cat: short(e.c) ?? '', at: e.t }];
  });
  const date = (k: string) => (isObject(v) && typeof v[k] === 'string' ? v[k] : null);
  return { ok: true, downloads: Math.floor(downloads), feed, startsAt: date('startsAt'), endsAt: date('endsAt') };
}

/** One catalog mod downloaded by the signed-in account: `{counted, downloads}`, or `{error}`:
 *  signin, notoken, bad, slow, offline. A user and a mod count once. */
export async function hit(direct: Direct, api: string, session: string | null, token: string | null, modKey: string): Promise<Answer> {
  if (!session) return { error: 'signin' };
  if (!token) return { error: 'notoken' };
  const key = modKey.trim();
  if (!key || Buffer.byteLength(key) > MAX_KEY) return { error: 'bad' };
  let a: DirectAnswer;
  try {
    a = await direct(`${api}/event/download`, { method: 'POST', headers: appHeaders(session, token), body: JSON.stringify({ modKey: key }), timeoutMs: TIMEOUT_MS });
  } catch (err) { return offline((err as Error).message); }
  const v = jsonOf(a.body);
  if (a.status === 200) {
    const o = isObject(v) ? v : {};
    return { ok: true, counted: o.counted === true, downloads: typeof o.downloads === 'number' ? o.downloads : null };
  }
  if (a.status === 401 || a.status === 403) return { error: 'signin' };
  if (a.status === 429) return { error: 'slow' };
  return offline(`HTTP ${a.status}`);
}

/** The game's state; with a session the Worker adds the personal part, `me`. */
export async function state(direct: Direct, api: string, session: string | null): Promise<Answer> {
  let a: DirectAnswer;
  try {
    a = await direct(`${api}/api/event/state`, { headers: { 'X-D2PFX-Client': 'app', ...(session ? { Authorization: `Bearer ${session}` } : {}) }, timeoutMs: TIMEOUT_MS });
  } catch (err) { return offline((err as Error).message); }
  if (a.status !== 200) return offline(`HTTP ${a.status}`);
  const v = jsonOf(a.body);
  return isObject(v) ? { ...v, ok: true } : { error: 'broken' };
}

/**
 * One move of the signed-in account. The Worker's answer, or `{error}`: bad (an unknown move or a
 * body it would not read), signin, slow, its own refusal code with the status (side_chosen,
 * account_too_new, ...), offline. The app token goes when the build has one.
 */
export async function act(direct: Direct, api: string, session: string | null, token: string | null, action: string, body: unknown): Promise<Answer> {
  if (!ACTIONS.includes(action) || !isObject(body)) return { error: 'bad' };
  const text = JSON.stringify(body);
  if (Buffer.byteLength(text) > MAX_BODY) return { error: 'bad' };
  if (!session) return { error: 'signin' };
  let a: DirectAnswer;
  try {
    a = await direct(`${api}/api/event/${action}`, { method: 'POST', headers: appHeaders(session, token), body: text, timeoutMs: TIMEOUT_MS });
  } catch (err) { return offline((err as Error).message); }
  const v = jsonOf(a.body);
  if (a.status === 200) return isObject(v) ? { ...v, ok: true } : { error: 'broken' };
  if (a.status === 401) return { error: 'signin' };
  if (a.status === 429) return { error: 'slow' };
  // the Worker names its refusals (409 side_chosen, 403 account_too_new, 404 not_here, ...)
  const code = isObject(v) && typeof v.error === 'string' && /^[a-z_]{1,40}$/.test(v.error) ? v.error : null;
  return code ? { error: code, status: a.status } : offline(`HTTP ${a.status}`);
}
