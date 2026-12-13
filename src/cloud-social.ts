/* Likes and follows, kept by the catalog's account service: a Cloudflare Worker the catalog's
 * author runs (d2pfx-api), the one the catalog site signs in through as well (main's
 * catalog/social.rs).
 *
 * Signing in goes through the browser like the plain Discord sign-in (src/discord-auth.ts), and
 * comes back to the same loopback page: the service answers with a session token of its own, kept
 * in `cloud-session` in userData. That token is all the app holds; the Discord token never reaches
 * it. A session lives 90 days on the service and is renewed while it is used.
 *
 * None of this runs until the signed remote config names the service (`cloud.api`): until then
 * sign-in is the plain one and the window shows no likes. Everyone's numbers are one public file,
 * asked at most once a minute. A like the service refuses is not retried.
 */
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { t } from './i18n.ts';
import { awaitToken, pictureDataUri, PORT } from './discord-loopback.ts';
import { direct, jsonOf } from './net-direct.ts';

const TIMEOUT_MS = 15_000;
const COUNTS_TTL_MS = 60_000;
/** The service's own limits (d2pfx-api MAX_MOD_KEY, MAX_AUTHOR). */
export const MAX_MOD_KEY = 200;
/** How long an author name the service takes may be. */
export const MAX_AUTHOR = 64;
/** How many author names the account keeps. */
export const MAX_ACCOUNT_AUTHORS = 20;
const TOKEN_FILE = 'cloud-session';
/** The variable that points the account service at another address, for testing. */
export const CLOUD_API_VAR = 'MM_CLOUD_API';

/** What can be marked: a mod by its counter key, or an author by name. */
export type Kind = 'like' | 'follow';
const KINDS: Record<Kind, { path: string; mine: 'likes' | 'follows'; counts: 'likes' | 'followers'; max: number }> = {
  like: { path: 'likes?mod=', mine: 'likes', counts: 'likes', max: MAX_MOD_KEY },
  follow: { path: 'follows?author=', mine: 'follows', counts: 'followers', max: MAX_AUTHOR },
};

/** A call the service or the network refused: the HTTP status (0 when it never answered), the
 *  service's error code when it gave one, and the refusal in general words. */
export class Refused extends Error {
  status: number;
  code: string | null;
  constructor(message: string, status = 0, code: string | null = null) {
    super(message);
    this.status = status;
    this.code = code;
  }
}

/** A session token as the service writes it: base64url, 40 to 64 characters. */
const isToken = (s: string) => /^[A-Za-z0-9_-]{40,64}$/.test(s);

/** A profile handle as the service writes it: ten of 0-9 and a-z. */
export const isHandle = (s: string): boolean => /^[0-9a-z]{10}$/.test(s);

/** An address a test may point the app at instead of a service: the bare origin of an https URL,
 *  or of an http one only when it is this machine (127.0.0.1, [::1], localhost). Else null. */
export function acceptBase(raw: string): string | null {
  let u: URL;
  try { u = new URL(raw.trim()); } catch { return null; }
  const host = u.hostname.toLowerCase();
  const loopback = host === 'localhost' || host === '[::1]' || /^127\.\d+\.\d+\.\d+$/.test(host);
  const scheme = u.protocol === 'https:' || (u.protocol === 'http:' && loopback);
  const bare = !u.username && !u.password && u.pathname === '/' && !u.search && !u.hash;
  return scheme && bare && !!host ? u.origin : null;
}

const saidBad = new Set<string>();
/** The address an environment variable names for a test, when it names an acceptable one. One it
 *  does not accept is ignored, and said once in the log. */
export function envBase(name: string, log: (line: string) => void = () => {}): string | null {
  const raw = (process.env[name] || '').trim();
  if (!raw) return null;
  const base = acceptBase(raw);
  if (!base && !saidBad.has(name)) {
    saidBad.add(name);
    log(`${name} ignored: expected https, or http on 127.0.0.1, [::1] or localhost`);
  }
  return base;
}

/** A key or a name the service would take: trimmed, within its length, no control characters. */
export function cleanName(raw: string, max: number): string | null {
  const s = raw.trim();
  // eslint-disable-next-line no-control-regex
  return s && [...s].length <= max && !/[\u0000-\u001f\u007f-\u009f]/.test(s) ? s : null;
}

/** One number per key out of the service's answer; anything else dropped. */
export function cleanCounts(v: unknown): Record<string, number> {
  const out: Record<string, number> = {};
  if (!v || typeof v !== 'object' || Array.isArray(v)) return out;
  for (const [k, n] of Object.entries(v).slice(0, 50_000)) {
    if (typeof n === 'number' && Number.isFinite(n) && n >= 0) out[k] = n;
  }
  return out;
}

const names = (v: unknown, max: number): string[] =>
  (Array.isArray(v) ? v : []).filter((s): s is string => typeof s === 'string').map((s) => cleanName(s, max)).filter((s): s is string => !!s);

const asObject = (v: unknown): Record<string, unknown> =>
  (v && typeof v === 'object' && !Array.isArray(v) ? v as Record<string, unknown> : {});

/** Where the browser is sent: the service's login, asked to come back to the loopback page with
 *  this sign-in's state in the query. */
export function loginUrl(api: string, state: string, port: number): string {
  return `${api}/auth/login?return=${encodeURIComponent(`http://127.0.0.1:${port}/callback?state=${state}`)}`;
}

type Counts = { likes: Record<string, number>; followers: Record<string, number> };
type Mine = { likes: string[]; follows: string[] };

/** The account as settings.account keeps it, when it came from the service. */
export interface CloudAccount {
  id: string; username: string; avatar: string | null; frame: string | null; label: string | null;
  cloud: true; authors: string[]; handle: string | null;
}

/**
 * The client: the session on disk, everyone's numbers and this person's marks in memory.
 * @param userData where `cloud-session` is kept
 * @param configApi the service's origin as the signed config names it, or null
 * @param now the time in milliseconds, which a test sets
 */
export function createSocial({ userData, configApi = () => null, now = Date.now, log = () => {} }: {
  userData: string; configApi?: () => string | null; now?: () => number; log?: (line: string) => void;
}) {
  const tokenFile = path.join(userData, TOKEN_FILE);
  let counts: Counts | null = null;
  let countsAt: number | null = null;
  let mine: Mine | null = null;
  let accountTried = false;

  const token = (): string | null => {
    try { const s = fs.readFileSync(tokenFile, 'utf8').trim(); return isToken(s) ? s : null; } catch { return null; }
  };
  const forget = () => { fs.rmSync(tokenFile, { force: true }); mine = null; };

  /** `call` with a JSON body, and the service's own error code kept apart, for a caller that says
   *  each refusal in its own words. A 401 means the service ended the session: it is dropped. */
  async function request(api: string, method: 'GET' | 'POST' | 'PUT' | 'DELETE', where: string, body?: unknown): Promise<unknown> {
    const tok = token();
    if (!tok) throw new Refused(t('Сначала войди через Discord'));
    const headers: Record<string, string> = { Authorization: `Bearer ${tok}`, 'X-D2PFX-Client': 'app' };
    if (body !== undefined) headers['Content-Type'] = 'application/json';
    let answer;
    try {
      answer = await direct(`${api}/${where}`, { method, headers, body: body === undefined ? undefined : JSON.stringify(body), timeoutMs: TIMEOUT_MS });
    } catch (err) {
      throw new Refused(err instanceof Error ? err.message : String(err));
    }
    if (answer.status === 401) {
      forget();
      throw new Refused(t('Вход истёк: войди через Discord ещё раз'), 401);
    }
    const v = jsonOf(answer.body);
    if (answer.status < 200 || answer.status >= 300) {
      const code = typeof asObject(v).error === 'string' ? asObject(v).error as string : '';
      throw new Refused(t('Сервис каталога ответил {0} {1}', answer.status, code), answer.status, code);
    }
    return v;
  }


  /** Who the session belongs to, as settings.account keeps it: the service's `/api/me`, with the
   *  picture as a data URI (Discord's CDN only), the author names the person confirmed and the
   *  public handle of their profile page. */
  async function fetchAccount(api: string): Promise<CloudAccount> {
    const me = asObject(await request(api, 'GET', 'api/me'));
    const picture = typeof me.avatar === 'string' ? me.avatar : '';
    const avatar = picture.startsWith('https://cdn.discordapp.com/') ? await pictureDataUri(picture) : null;
    const text = (k: string) => (typeof me[k] === 'string' ? (me[k] as string).slice(0, 32) : null);
    const handle = typeof me.handle === 'string' && isHandle(me.handle) ? me.handle : null;
    return {
      id: me.id == null ? '' : String(me.id),
      username: (typeof me.name === 'string' ? me.name : '').slice(0, 80),
      avatar,
      frame: text('frame'),
      label: text('label'),
      cloud: true,
      authors: names(me.authors, MAX_AUTHOR).slice(0, MAX_ACCOUNT_AUTHORS),
      handle,
    };
  }

  /**
   * Sign in through the service: the browser, then the loopback, then who signed in. The session
   * is kept only once the service has said who it belongs to.
   * @param open opens the address in the browser
   * @param at the loopback port and the wait, which a test sets
   */
  async function signIn(api: string, open: (url: string) => Promise<unknown>, at: { port?: number; timeoutMs?: number } = {}): Promise<CloudAccount> {
    const state = crypto.randomUUID().replaceAll('-', '');
    const pending = awaitToken(state, at);
    await open(loginUrl(api, state, at.port ?? PORT));
    const tok = await pending;
    if (!isToken(tok)) throw new Error(t('Сервис каталога выдал не тот токен'));
    fs.writeFileSync(tokenFile, tok);
    try {
      return await fetchAccount(api);
    } catch (err) {
      forget();
      throw err;
    }
  }

  /** Whether the settings' account is missing, or was written before the service named authors
   *  and a handle, while a session is kept: `fetchAccount` should be asked to fill it. True once
   *  per run, so a service that is down is not asked at every call. */
  function accountWanted(account: unknown): boolean {
    const stale = !account || typeof account !== 'object' || !('handle' in account);
    if (!stale || !token()) return false;
    const first = !accountTried;
    accountTried = true;
    return first;
  }

  /** End the session on the service too; it is forgotten here whatever the service says. */
  async function signOut(api: string | null): Promise<void> {
    if (api && token()) {
      try { await request(api, 'POST', 'auth/logout'); } catch (err) { log(`cloud sign-out: ${(err as Error).message}`); }
    }
    forget();
  }

  /** Everyone's numbers, at most once a minute; the last ones when the service cannot be had. */
  async function everyone(api: string): Promise<Counts> {
    const at = now();
    if (countsAt === null || at - countsAt >= COUNTS_TTL_MS) {
      countsAt = at;
      try {
        const answer = await direct(`${api}/api/counts`, { timeoutMs: TIMEOUT_MS });
        if (answer.status === 200) {
          const v = asObject(jsonOf(answer.body));
          counts = { likes: cleanCounts(v.likes), followers: cleanCounts(v.followers) };
        } else log(`cloud counts: HTTP ${answer.status}`);
      } catch (err) { log(`cloud counts: ${(err as Error).message}`); }
    }
    return counts ?? { likes: {}, followers: {} };
  }

  /** What the window draws: whether the service is on, who is signed in to it, their likes and
   *  follows, and everyone's numbers. */
  async function snapshot(api: string | null) {
    if (!api) return { enabled: false, signedIn: false, likes: [], follows: [], counts: { likes: {}, followers: {} } };
    const c = await everyone(api);
    if (token() && !mine) {
      try {
        const v = asObject(await request(api, 'GET', 'api/social'));
        mine = { likes: names(v.likes, MAX_MOD_KEY), follows: names(v.follows, MAX_AUTHOR) };
      } catch (err) { log(`cloud social: ${(err as Error).message}`); }
    }
    const m = mine ?? { likes: [], follows: [] };
    return { enabled: true, signedIn: !!token(), likes: m.likes, follows: m.follows, counts: c };
  }

  /** Like or unlike a mod, follow or unfollow an author. The answer is the count after it. */
  async function mark(api: string, kind: Kind, name: string, on: boolean) {
    const k = KINDS[kind];
    const clean = cleanName(name, k.max);
    if (!clean) throw new Error(t('Такое имя сервис не примет'));
    const v = asObject(await request(api, on ? 'PUT' : 'DELETE', `api/${k.path}${encodeURIComponent(clean)}`));
    const n = typeof v.count === 'number' && Number.isFinite(v.count) && v.count >= 0 ? v.count : 0;
    if (mine) {
      mine[k.mine] = mine[k.mine].filter((x) => x !== clean);
      if (on) mine[k.mine].push(clean);
    }
    if (counts) counts[k.counts][clean] = n;
    return { ok: true, on, count: n };
  }

  return {
    /** The service's origin: the test variable's (MM_CLOUD_API), else the signed config's; null while neither names one. */
    api: (): string | null => envBase(CLOUD_API_VAR, log) ?? configApi(),
    request, signIn, fetchAccount, accountWanted, signOut, snapshot, mark,
    /** Whether a session is kept. */
    signedIn: () => !!token(),
    /** The session token itself, for another service that signs in through the same account. */
    sessionToken: token,
  };
}

/** The client createSocial makes. */
export type Social = ReturnType<typeof createSocial>;
