/**
 * The services behind likes, community presets, download counts and the event are Workers on free
 * plans, and a free plan answers 100 000 requests a day for every copy of the app together. This
 * worker keeps the app off that limit in two ways.
 *
 *   (cron)              asks each public list once every few minutes and puts the answer into the
 *                       bucket behind cdn.dota2modmanager.com/live/. The app reads it there. Files
 *                       from a bucket are not Worker requests, so any number of people may read them.
 *   /<service>/<path>   passes a call on to that service. Some providers cut connections to
 *                       workers.dev; the app comes here only after it could not connect there.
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
  await env.CDN.put(`live/${c.name}.bin`, text, {
    httpMetadata: { contentType: 'application/json; charset=utf-8', cacheControl: `public, max-age=${c.every * 30}` },
  });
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

export default {
  fetch: (req) => pass(req),
  async scheduled(event, env) {
    await refresh(env, event.scheduledTime || Date.now());
  },
};
