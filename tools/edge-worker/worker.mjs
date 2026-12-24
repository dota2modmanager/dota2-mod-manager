/**
 * The services behind likes, community presets, download counts and the event are Workers on free
 * plans, and a free plan answers 100 000 requests a day for every copy of the app together. This
 * worker keeps the app off that limit in two ways.
 *
 *   (cron)              asks each public list once every few minutes and puts the answer into the
 *                       bucket behind cdn.dota2modmanager.com/live/. The app reads it there. Files
 *                       from a bucket are not Worker requests, so any number of people may read them.
 *                       The pages of the catalog's authors and their pictures go there too, a file
 *                       for each, some of them every run.
 *   /<service>/<path>   passes a call on to that service. Some providers cut connections to
 *                       workers.dev; the app comes here only after it could not connect there.
 *   api.dota2modmanager.com   the account service for copies of the app before 6.3.1, which know one
 *                       address for all of it (`cloud.api` in config/app.json). There the counts and
 *                       the authors are files of the bucket, with no Worker in front of them
 *                       (`routes` in wrangler.jsonc), and the rest is passed on.
 *
 * A list that cannot be had, or does not look like itself, leaves the last good copy in place.
 */

const ACCOUNT = 'https://d2pfx-api.hrdq.workers.dev';
const UPLOAD = 'https://uploader.hrdq.workers.dev';
const EVENT = 'https://d2pfx-event.u2777052587.workers.dev';
const COUNTER = 'https://d2pfx-counter.hrdqfck.workers.dev';

const obj = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);
const some = (v) => obj(v) && Object.keys(v).length > 0;

/**
 * What is copied. `.bin` because the CDN caches a file by its extension, and `.json` is not on its
 * list: under that name every read would go to the bucket. `every` is minutes between copies.
 */
export const COPIES = [
  { name: 'counts', url: `${ACCOUNT}/api/counts`, every: 10, ok: (v) => some(v.likes) && obj(v.followers) },
  { name: 'presets', url: `${ACCOUNT}/api/presets`, every: 10, ok: (v) => Array.isArray(v.presets) && v.presets.length > 0 },
  { name: 'authors', url: `${ACCOUNT}/api/authors`, every: 10, ok: some },
  { name: 'badge-events', url: `${ACCOUNT}/api/badges/events`, every: 10, ok: some },
  { name: 'downloads', url: `${COUNTER}/downloads.json`, every: 10, ok: some },
  { name: 'road', url: `${EVENT}/event/downloads`, every: 2, ok: (v) => Number.isFinite(v.downloads) },
];
/** The copies that lie under the service's own path as well, for api.dota2modmanager.com. */
const PLAIN = { counts: 'api/counts', authors: 'api/authors' };
/** Read there through this worker: the same path also takes a POST or a PUT. */
const READ = { '/api/presets': 'presets', '/api/badges/events': 'badge-events' };
const API_HOST = 'api.dota2modmanager.com';
const STEP_MIN = 2;
const COPY_TIMEOUT_MS = 15_000;
const MAX_COPY = 8 * 1024 * 1024;

/** The copies due in this run: each one's turn comes every `every` minutes. */
export const due = (now) => {
  const run = Math.floor(now / 60_000 / STEP_MIN);
  return COPIES.filter((c) => run % (c.every / STEP_MIN) === 0);
};

async function copy(env, c, fetchFn) {
  const res = await fetchFn(c.url, { headers: { 'User-Agent': 'd2mm-edge' }, signal: AbortSignal.timeout(COPY_TIMEOUT_MS) });
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  const text = await res.text();
  if (text.length > MAX_COPY) throw new Error('too big');
  const v = JSON.parse(text);
  if (!obj(v) || 'error' in v || !c.ok(v)) throw new Error('not the list it should be');
  const httpMetadata = { contentType: 'application/json; charset=utf-8', cacheControl: `public, max-age=${c.every * 30}` };
  await env.CDN.put(`live/${c.name}.bin`, text, { httpMetadata });
  if (PLAIN[c.name]) await env.CDN.put(PLAIN[c.name], text, { httpMetadata });
}

/** One run of the cron: every copy that is due, each on its own. The names that were written. */
export async function refresh(env, now, fetchFn = fetch) {
  const list = due(now);
  const done = await Promise.allSettled(list.map((c) => copy(env, c, fetchFn)));
  return list.filter((c, i) => {
    if (done[i].status === 'rejected') console.error(`copy ${c.name}:`, String(done[i].reason?.message ?? done[i].reason));
    return done[i].status === 'fulfilled';
  }).map((c) => c.name);
}

// A run may make 50 calls outside Cloudflare's own services on a free plan, and a page is two.
const PEOPLE_AT_ONCE = 15;
const PEOPLE_EVERY_MIN = 10;
/** Which author's page is whose, by file: what has to go when a name or an account does. */
const PEOPLE = 'live/people.bin';
const HANDLE = /^[0-9a-z]{10}$/;
const AVATAR_MAX = 256 * 1024;

/** The file of an author's page. gpui's edge.rs `author_file` must come to the same name. */
export const authorFile = (name) =>
  `live/author/${[...new TextEncoder().encode(name.trim().replace(/[A-Z]/g, (c) => c.toLowerCase()))].map((b) => b.toString(16).padStart(2, '0')).join('')}.bin`;

const kept = async (env, key) => JSON.parse(await (await env.CDN.get(key))?.text() ?? 'null');

/** One author's page and picture. The handle it is under now; null when there is no such person. */
async function person(env, name, fetchFn) {
  const get = (url) => fetchFn(url, { headers: { 'User-Agent': 'd2mm-edge' }, signal: AbortSignal.timeout(COPY_TIMEOUT_MS) });
  const res = await get(`${ACCOUNT}/api/people?author=${encodeURIComponent(name)}`);
  if (res.status === 404) {
    const why = await res.json().catch(() => null);
    if (why?.error === 'no_such_person') return null;
  }
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  const text = await res.text();
  const handle = JSON.parse(text)?.profile?.handle;
  if (typeof handle !== 'string' || !HANDLE.test(handle)) throw new Error('not a page');
  const meta = (contentType) => ({ httpMetadata: { contentType, cacheControl: 'public, max-age=300' } });
  for (const key of [authorFile(name), `live/people/${handle}.bin`]) await env.CDN.put(key, text, meta('application/json; charset=utf-8'));
  // a picture that did not come leaves the last one
  const pic = await get(`${ACCOUNT}/api/people/${handle}/avatar`).catch(() => null);
  const type = pic?.headers.get('Content-Type') ?? '';
  if (pic?.ok && /^image\/[\w.+-]+$/.test(type)) {
    const body = await pic.arrayBuffer();
    if (body.byteLength && body.byteLength <= AVATAR_MAX) await env.CDN.put(`live/avatar/${handle}.bin`, body, meta(type));
  }
  return handle;
}

/** The pages whose turn it is. What belongs to a name or an account that is gone is deleted. */
export async function people(env, now, fetchFn = fetch) {
  const run = Math.floor(now / 60_000 / STEP_MIN);
  // between the lists' runs, so that one run does not make the calls of both
  if (run % (PEOPLE_EVERY_MIN / STEP_MIN) !== 2) return;
  const names = (await kept(env, 'live/authors.bin'))?.authors;
  if (!Array.isArray(names)) return;
  const was = await kept(env, PEOPLE) ?? {};
  const is = {};
  for (const name of names) if (was[authorFile(name)]) is[authorFile(name)] = was[authorFile(name)];
  const turn = Math.floor(now / 60_000 / PEOPLE_EVERY_MIN) % Math.max(1, Math.ceil(names.length / PEOPLE_AT_ONCE));
  await Promise.all(names.slice(turn * PEOPLE_AT_ONCE, (turn + 1) * PEOPLE_AT_ONCE).map(async (name) => {
    try {
      const handle = await person(env, name, fetchFn);
      if (handle) is[authorFile(name)] = handle;
      else delete is[authorFile(name)];
    } catch (err) {
      console.error('person:', String(err?.message ?? err));
    }
  }));
  const live = new Set(Object.values(is));
  const gone = Object.keys(was).filter((file) => !is[file]);
  for (const handle of new Set(Object.values(was))) if (!live.has(handle)) gone.push(`live/people/${handle}.bin`, `live/avatar/${handle}.bin`);
  if (gone.length) await env.CDN.delete(gone);
  // last: a run cut off before this deletes the same files again
  await env.CDN.put(PEOPLE, JSON.stringify(is), { httpMetadata: { contentType: 'application/json; charset=utf-8', cacheControl: 'public, max-age=300' } });
}

/** What may be passed on, and to whom. Anything else is a 404: this is no open proxy. */
const GATES = {
  account: { to: ACCOUNT, path: /^\/(api\/|auth\/logout$)/ },
  upload: { to: UPLOAD, path: /^\/api\// },
  event: { to: EVENT, path: /^\/(api\/event\/|api\/gift\/|event\/)/ },
  counter: { to: COUNTER, path: /^\/(hit|downloads\.json)$/ },
};
const METHODS = new Set(['GET', 'POST', 'PUT', 'DELETE']);
const HEADERS = ['Authorization', 'Content-Type', 'X-D2PFX-Client', 'X-App-Token', 'X-Source'];

/** The address a call is for, or null. */
export function target(url) {
  const m = /^\/([a-z]+)(\/.*)$/.exec(url.pathname);
  const gate = m && Object.hasOwn(GATES, m[1]) ? GATES[m[1]] : null;
  return gate && gate.path.test(m[2]) ? gate.to + m[2] + url.search : null;
}

const say = (status, error) => Response.json({ error }, { status, headers: { 'Cache-Control': 'no-store' } });

export async function pass(req, fetchFn = fetch) {
  const to = target(new URL(req.url));
  // the app sends no Origin; a web page always does, and has no business here
  if (!to || req.headers.has('Origin')) return say(404, 'nothing_here');
  if (!METHODS.has(req.method)) return say(405, 'method');
  const headers = new Headers();
  for (const h of HEADERS) {
    const v = req.headers.get(h);
    if (v !== null) headers.set(h, v);
  }
  try {
    const res = await fetchFn(to, {
      method: req.method,
      headers,
      body: req.method === 'POST' || req.method === 'PUT' ? req.body : undefined,
      redirect: 'manual',
    });
    const out = new Headers({ 'Cache-Control': 'no-store' });
    for (const h of ['Content-Type', 'Retry-After']) {
      const v = res.headers.get(h);
      if (v !== null) out.set(h, v);
    }
    return new Response(res.body, { status: res.status, headers: out });
  } catch (err) {
    console.error('pass:', String(err?.message ?? err));
    return say(502, 'unreachable');
  }
}

/** A call of a copy before 6.3.1 to the account service. */
export async function account(req, env, fetchFn = fetch) {
  const url = new URL(req.url);
  if (req.method === 'GET') {
    // the browser goes on to the service itself: Discord sends it back there, with the cookie set there
    if (url.pathname === '/auth/login') return Response.redirect(`${ACCOUNT}/auth/login${url.search}`, 302);
    const kept = Object.hasOwn(READ, url.pathname) ? await env.CDN.get(`live/${READ[url.pathname]}.bin`) : null;
    if (kept) {
      return new Response(kept.body, { headers: { 'Content-Type': 'application/json; charset=utf-8', 'Cache-Control': 'no-store' } });
    }
  }
  url.pathname = `/account${url.pathname}`;
  return pass(new Request(url, req), fetchFn);
}

export default {
  fetch: (req, env) => (new URL(req.url).hostname === API_HOST ? account(req, env) : pass(req)),
  async scheduled(event, env) {
    const now = event.scheduledTime || Date.now();
    await refresh(env, now);
    await people(env, now);
  },
};
