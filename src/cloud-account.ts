/* The account's channels beyond likes and follows (main's owner_account.rs): the author names a
 * person claims, their public profile page and who may see what on it, the event badges (by hand,
 * with a proof, or the event's own), and the numbers (hours, installed mods) the profile shows when
 * its owner chooses. The account lives on the catalog's account service (src/cloud-social.ts); the
 * numbers on the report worker, under a key the service hands out.
 *
 * A refusal is the service's own error code, kept in `code` beside the words, the way the
 * community channels keep it.
 */
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { t } from './i18n.ts';
import { direct, jsonOf } from './net-direct.ts';
import { Refused, envBase, isHandle, type Social } from './cloud-social.ts';

/** The report worker the profile numbers go to. */
export const PROFILE_STATS_API = 'https://report.dota2modmanager.com';
const PROFILE_STATS_VAR = 'MM_PROFILE_STATS_URL';
const TIMEOUT_MS = 15_000;
const AVATAR_MAX = 256 * 1024;
/** The numbers are pushed at most this often unless the caller insists. */
const PUSH_EVERY_MS = 30 * 60 * 1000;
const DEVICE_FILE = 'profile-device';
const PUSHED_FILE = 'profile-stats-pushed';
/** The Halloween badge the pumpkin's key earns. */
export const PUMPKIN_EVENT = 'halloween-2026';

type Rec = Record<string, unknown>;
/** A value in an address as a form encodes it (a space is +), the way main writes them. */
const enc = (s: string) => new URLSearchParams({ v: s }).toString().slice(2);
const asObject = (v: unknown): Rec => (v && typeof v === 'object' && !Array.isArray(v) ? v as Rec : {});

/** An answer's body as the service sends it: JSON, and for a refusal its `error` code. */
export function readAnswer(status: number, body: Buffer): unknown {
  const v = jsonOf(body);
  if (status >= 200 && status < 300) return v;
  const code = typeof asObject(v).error === 'string' ? asObject(v).error as string : '';
  throw new Refused(t('Сервис каталога ответил {0} {1}', status, code), status, code);
}

async function call(url: string, init: Parameters<typeof direct>[1] = {}): Promise<unknown> {
  let answer;
  try { answer = await direct(url, { timeoutMs: TIMEOUT_MS, ...init }); } catch (err) { throw new Refused((err as Error).message); }
  return readAnswer(answer.status, answer.body);
}

/** The targets a moderator named (ids, authors, handles), the empty lists left out. */
function withTargets(body: Rec, targets: unknown): Rec {
  for (const key of ['ids', 'authors', 'handles']) {
    const list = asObject(targets)[key];
    if (Array.isArray(list) && list.length) body[key] = list;
  }
  return body;
}

const positiveWhole = (v: unknown) => (typeof v === 'number' && Number.isInteger(v) && v > 0 ? v : null);

/** What a grant sends: the event, the people, and a level only when there is one. */
export function grantBody(event: unknown, targets: unknown, tier: unknown): Rec {
  const body = withTargets({ event: String(event ?? '') }, targets);
  const t1 = positiveWhole(tier);
  if (t1) body.tier = t1;
  return body;
}

/** What a level sends: the computed badge, the level (0 takes it away) and the people. */
export function levelBody(badge: unknown, tier: unknown, targets: unknown): Rec {
  return withTargets({ badge: String(badge ?? ''), tier: positiveWhole(tier) ?? 0 }, targets);
}

/** A revoke names its person in the address. */
export function revokePath(event: unknown, target: unknown): string {
  let p = `api/badges/grant?event=${enc(String(event ?? ''))}`;
  for (const key of ['id', 'handle', 'author']) {
    const v = asObject(target)[key];
    if (typeof v === 'string') p += `&${key}=${enc(v)}`;
  }
  return p;
}

/** What the pumpkin claim sends: the event, the key this install spent, and its name. */
export const claimBody = (key: string, install: string) => ({ event: PUMPKIN_EVENT, key, install });

/** The services this file's channels are answered over. */
export interface AccountDeps {
  social: Social;
  userData: string;
  settings: { get(key: string): unknown };
  /** the profile page's numbers (src/usage-stats.ts) */
  usage: { snapshot(): { playedHours: number; installs: number } };
  now?: () => number;
  log?: (line: string) => void;
}

/** The channels, each a function of its arguments; a refusal comes back as `{ error, code }`. */
export function createAccount({ social, userData, settings, usage, now = Date.now, log = () => {} }: AccountDeps) {
  let pumpkinSettled = false;
  let lastPush: number | null = null;

  const service = () => {
    const api = social.api();
    if (!api) throw new Refused(t('Аккаунт каталога пока выключен'));
    return api;
  };
  const statsBase = () => envBase(PROFILE_STATS_VAR, log) ?? PROFILE_STATS_API;

  /** A call that needs no session: the lists everybody may read. */
  const publicCall = (api: string, where: string) => call(`${api}/${where}`);

  /** `/api/people/<handle>/avatar` on the service as a data URI, when it is a picture of a sane size. */
  async function avatarOf(api: string, where: unknown): Promise<string | null> {
    const m = typeof where === 'string' ? /^\/api\/people\/([^/]+)\/avatar$/.exec(where) : null;
    if (!m || !isHandle(m[1])) return null;
    try {
      const a = await direct(`${api}${where}`, { timeoutMs: TIMEOUT_MS });
      const kind = (a.type ?? '').split(';')[0].trim().toLowerCase();
      const sub = kind.startsWith('image/') ? kind.slice(6) : '';
      if (a.status !== 200 || !a.body.length || a.body.length > AVATAR_MAX || !/^[a-z0-9.+-]+$/.test(sub)) return null;
      return `data:${kind};base64,${a.body.toString('base64')}`;
    } catch { return null; }
  }

  /** A person's public profile, by handle or by an author name; their picture comes along as a data URI. */
  async function person(api: string, who: string): Promise<unknown> {
    const byAuthor = () => publicCall(api, `api/people?author=${enc(who)}`);
    let v: unknown;
    if (isHandle(who)) {
      try { v = await publicCall(api, `api/people/${who}`); } catch (err) {
        if (err instanceof Refused && err.status === 404) v = await byAuthor(); else throw err;
      }
    } else v = await byAuthor();
    const p = asObject(v).profile;
    if (p && typeof p === 'object' && !Array.isArray(p)) (p as Rec).avatar = await avatarOf(api, (p as Rec).avatar);
    return v;
  }

  /** Ask the service for the Halloween badge this install's key earned. Quiet by design: no key, or
   *  an answer already had in this run, is `skipped`; a refusal that cannot change (the proof is used
   *  or rejected) is not asked again either. */
  async function claimPumpkin(api: string): Promise<unknown> {
    if (pumpkinSettled) return { skipped: true };
    const text = (k: string) => { const v = settings.get(k); return typeof v === 'string' && v ? v : null; };
    const key = text('bloodKey');
    const install = text('pumpkinInstall');
    if (!key || !install) return { skipped: true };
    try {
      const v = await social.request(api, 'POST', 'api/badges/claim', claimBody(key, install));
      pumpkinSettled = true;
      return v;
    } catch (err) {
      if (err instanceof Refused && (err.code === 'proof_used' || err.code === 'proof_rejected')) pumpkinSettled = true;
      throw err;
    }
  }

  /** The numbers store's answer for one id, or null when it has none. */
  async function readStats(id: string): Promise<unknown> {
    if (!/^[0-9a-f]{24}$/.test(id)) return null;
    let a;
    try { a = await direct(`${statsBase()}/profile-stats/${id}`, { timeoutMs: TIMEOUT_MS }); } catch (err) { throw new Refused((err as Error).message); }
    if (a.status !== 200) return null;
    const v = asObject(jsonOf(a.body));
    const n = (k: string) => (typeof v[k] === 'number' && Number.isFinite(v[k]) && (v[k] as number) >= 0 ? v[k] as number : null);
    const hours = n('hours');
    const installed = n('installed');
    return hours !== null && installed !== null ? { hours, installed, at: v.at ?? null } : null;
  }

  /** This install's id on the numbers store: random, made once, kept in userData. */
  function deviceId(): string {
    const file = path.join(userData, DEVICE_FILE);
    try {
      const id = fs.readFileSync(file, 'utf8').trim();
      if (/^[0-9a-f]{16,32}$/.test(id)) return id;
    } catch { /* made below */ }
    const id = crypto.randomUUID().replaceAll('-', '');
    try { fs.writeFileSync(file, id); } catch { /* a new one next time */ }
    return id;
  }

  const statsCall = (method: 'PUT' | 'DELETE', key: string, body?: unknown) => call(`${statsBase()}/profile-stats`, {
    method, headers: { Authorization: `Bearer ${key}`, ...(body === undefined ? {} : { 'Content-Type': 'application/json' }) },
    body: body === undefined ? undefined : JSON.stringify(body),
  });

  /** Put the numbers where the profile reads them, or take them down, as the person chose. */
  async function syncStats(api: string, force: boolean): Promise<unknown> {
    const me = asObject(await social.request(api, 'GET', 'api/people/me'));
    const choice = asObject(me.choice);
    const key = typeof me.statsKey === 'string' ? me.statsKey : '';
    const statsId = me.statsId ?? null;
    const shown = choice.visibility === 'public' && asObject(choice.show).stats === true;
    const pushedFile = path.join(userData, PUSHED_FILE);
    const skipped = { status: 'skipped', pushed: false, removed: false, skipped: true, statsId };
    if (shown && key) {
      if (!force && lastPush !== null && now() - lastPush < PUSH_EVERY_MS) return skipped;
      const snap = usage.snapshot();
      const number = (n: number) => (Number.isFinite(n) && n >= 0 ? n : 0);
      await statsCall('PUT', key, {
        device: deviceId(), hours: Math.round(number(snap.playedHours) * 10) / 10, installed: Math.round(number(snap.installs)),
      });
      lastPush = now();
      if (typeof statsId === 'string') { try { fs.writeFileSync(pushedFile, statsId); } catch { /* the next push writes it */ } }
      return { status: 'pushed', pushed: true, removed: false, skipped: false, statsId };
    }
    // not shown (any more): take down what was put up, once
    if (fs.existsSync(pushedFile)) {
      if (key) {
        try { await statsCall('DELETE', key); } catch (err) {
          // already gone is as good as deleted
          if (!(err instanceof Refused && err.status === 404)) throw err;
        }
      }
      fs.rmSync(pushedFile, { force: true });
      lastPush = null;
      return { status: 'removed', pushed: false, removed: true, skipped: false, statsId };
    }
    return skipped;
  }

  async function answer(channel: string, args: unknown[]): Promise<unknown> {
    const arg = (i: number) => args[i];
    const str = (i: number) => (arg(i) == null ? '' : String(arg(i)));
    if (channel === 'profile:readStats') return readStats(str(0));
    const api = service();
    const req = (method: 'GET' | 'POST' | 'PUT' | 'DELETE', where: string, body?: unknown) => social.request(api, method, where, body);
    switch (channel) {
      case 'authors:list': return publicCall(api, 'api/authors');
      case 'authors:mine': return req('GET', 'api/authors/mine');
      case 'authors:claim': return req('POST', 'api/authors/claim', { name: str(0) });
      case 'authors:unclaim': return req('DELETE', `api/authors/claim?name=${enc(str(0))}`);
      case 'authors:pending': return req('GET', 'api/authors/claims');
      case 'authors:decide': {
        const body: Rec = { name: str(0), approve: arg(1) === true };
        if (str(2).trim()) body.reason = str(2);
        return req('POST', 'api/authors/claims/decide', body);
      }
      case 'people:mine': return req('GET', 'api/people/me');
      case 'people:save': return req('PUT', 'api/people/me', arg(0) ?? null);
      case 'people:get': return person(api, str(0));
      case 'badges:events': return publicCall(api, 'api/badges/events');
      case 'badges:saveEvent': return req('PUT', 'api/badges/events', arg(0) ?? null);
      case 'badges:grant': return req('POST', 'api/badges/grant', grantBody(arg(0), arg(1), arg(2)));
      case 'badges:revoke': return req('DELETE', revokePath(arg(0), arg(1)));
      case 'badges:setLevel': return req('POST', 'api/badges/level', levelBody(arg(0), arg(1), arg(2)));
      case 'badges:claimPumpkin': return claimPumpkin(api);
      // an event's own badge: the service asks the event Worker what this account earned
      case 'badges:claimEvent': return req('POST', 'api/badges/claim', { event: str(0) });
      case 'profile:syncStats': return syncStats(api, !!arg(0));
      default: throw new Refused(`no handler for ${channel}`);
    }
  }

  return {
    /** One channel's answer; a refusal as `{ error, code }`. */
    async handle(channel: string, args: unknown[]): Promise<unknown> {
      try { return await answer(channel, args); } catch (err) {
        return { error: (err as Error).message, code: err instanceof Refused ? err.code : null };
      }
    },
  };
}
