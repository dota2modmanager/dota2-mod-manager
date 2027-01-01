/**
 * Problem reports from the app: what the user wrote, the screenshots they pasted, and the support
 * report the app builds (diagnostics.rs), sent with one button instead of a
 * round of "send a screenshot" in Discord.
 *
 *   POST   /report              a zip (the app builds it) and a small header of what is in it;
 *                               answers the report's number and a secret only the sender keeps
 *   GET    /report/:id          the sender asks what became of it (needs the secret)
 *   DELETE /report/:id          the sender takes it back: the files go, the row keeps no words
 *   GET    /admin/reports       the list, newest first          (Authorization: Bearer ADMIN_TOKEN)
 *   GET    /admin/reports/:id   one report's zip
 *   POST   /admin/reports/:id   {status, fixed_in, signature}: what we did about it
 *
 *   POST   /ping                the app's daily usage statistics (telemetry.rs)
 *   GET    /stats               the public totals the site draws: users, versions, top functions,
 *                               mods and heroes, out of `daily`
 *   GET    /admin/stats         the same for one day, worked out of the raw pings on the spot
 *   PUT    /profile-stats       the numbers a signed-in catalog user's own app counted (hours in Dota
 *                               with mods on, catalog mods installed), when they chose to show them
 *                               (Authorization: Bearer statsKey, from the catalog account service)
 *   GET    /profile-stats/:id   anybody reads them; :id is the first 24 hex of sha256(statsKey)
 *   DELETE /profile-stats       the owner hides them again (Authorization: Bearer statsKey)
 *   (cron)                      folds yesterday's pings into `daily`, drops pings past RAW_DAYS,
 *                               and snapshots live external counters into `daily`
 *
 * Nothing is deleted on our side when a version ships: an old report is how a bug that comes back
 * gets recognised. A report is marked instead (status, fixed_in), and the list hides what is done.
 * The sender can always delete their own one, because a screenshot can carry a nickname or a chat.
 *
 * What stops abuse. There is no app token: anything a public binary carries, anybody can take out
 * of it. Instead a body has to be a zip and at most MAX_BYTES, an address gets PER_ADDRESS_PER_DAY
 * reports, and the whole service DAILY_CAP, past which it answers 429 until tomorrow.
 *
 * Addresses are never stored, only a keyed hash of them for the daily limit (as the pumpkin
 * worker does); the country comes from Cloudflare's request.cf.
 *
 * Profile statistics are a separate thing from the usage statistics above: one R2 object per
 * statsKey, named by a hash of it, tied to no install id and to nothing in D1. The body is tiny and
 * a key owns one object. The numbers are checked for plausibility against the previous write and
 * the clock (see putStats); a refused write keeps nothing.
 *
 * Storage: R2 (the zips, profile-stats/), D1 (schema.sql, the index). Secrets: ADDR_SALT, ADMIN_TOKEN,
 * DISCORD_WEBHOOK (optional: a line in a private channel for every new report). See README.md.
 */

export const MAX_BYTES = 12 * 1024 * 1024;
export const PER_ADDRESS_PER_DAY = 5;
export const DAILY_CAP = 400;
const DAY_MS = 86400000;
const MAX_META = 4096;
const MAX_NOTE = 300;
const ID_ALPHABET = '23456789ABCDEFGHJKMNPQRSTUVWXYZ';   // no 0/O, 1/I/L: it gets typed into Discord
const STATUSES = ['new', 'seen', 'fixed', 'wontfix', 'dup'];

const enc = new TextEncoder();
const b64url = (bytes) => btoa(String.fromCharCode(...bytes)).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const hex = (bytes) => [...bytes].map((b) => b.toString(16).padStart(2, '0')).join('');

async function hmac(secret, text) {
  const key = await crypto.subtle.importKey('raw', enc.encode(secret), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
  return new Uint8Array(await crypto.subtle.sign('HMAC', key, enc.encode(text)));
}
const sha256 = async (text) => hex(new Uint8Array(await crypto.subtle.digest('SHA-256', enc.encode(text))));

/** Constant-time comparison of two strings of the same alphabet. */
function same(a, b) {
  if (typeof a !== 'string' || typeof b !== 'string' || a.length !== b.length) return false;
  let d = 0;
  for (let i = 0; i < a.length; i++) d |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return d === 0;
}

/** A report's number: six characters nobody misreads, e.g. K7Q2MX. */
export function newId(random = (n) => crypto.getRandomValues(new Uint8Array(n))) {
  let out = '';
  while (out.length < 6) {
    for (const b of random(12)) {
      if (b >= ID_ALPHABET.length * Math.floor(256 / ID_ALPHABET.length)) continue;
      out += ID_ALPHABET[b % ID_ALPHABET.length];
      if (out.length === 6) break;
    }
  }
  return out;
}

/** A number as it is stored and compared: upper case, no '#', no spaces. */
export const plainId = (s) => String(s || '').toUpperCase().replace(/[^0-9A-Z]/g, '');
const validId = (s) => /^[2-9A-HJKMNP-Z]{6}$/.test(s);

const clip = (v, n) => (typeof v === 'string' ? v.slice(0, n) : null);
const word = (v, n) => (typeof v === 'string' && /^[\w.+-]{1,64}$/.test(v) ? v.slice(0, n) : null);

/** What the app says is in the zip, trusted for nothing but the list: every field cut to size,
 * anything else dropped. */
export function readMeta(header) {
  if (!header || header.length > MAX_META) return null;
  let raw;
  try {
    const bin = atob(header.replace(/-/g, '+').replace(/_/g, '/'));
    raw = JSON.parse(new TextDecoder().decode(Uint8Array.from(bin, (c) => c.charCodeAt(0))));
  } catch {
    return null;
  }
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
  const kind = raw.kind === 'crash' ? 'crash' : 'user';
  return {
    kind,
    version: word(raw.version, 32),
    os: clip(raw.os, 40),
    lang: word(raw.lang, 8),
    channel: word(raw.channel, 16),
    note: clip(raw.note, MAX_NOTE),
    discord: clip(raw.discord, 64),
    shots: Number.isInteger(raw.shots) && raw.shots >= 0 && raw.shots <= 10 ? raw.shots : 0,
    signature: word(raw.signature, 64),
  };
}

/** A zip starts with a local file header, or is the empty archive's end record. */
export const isZip = (bytes) => bytes.length >= 4 && bytes[0] === 0x50 && bytes[1] === 0x4b
  && ((bytes[2] === 3 && bytes[3] === 4) || (bytes[2] === 5 && bytes[3] === 6));

const addressOf = async (env, req) => b64url(await hmac(env.ADDR_SALT || 'unset', req.headers.get('CF-Connecting-IP') || 'unknown')).slice(0, 22);

const json = (status, body) => new Response(JSON.stringify(body), {
  status, headers: { 'Content-Type': 'application/json', 'Cache-Control': 'no-store' },
});

/** The line in the private channel: enough to know whether to open it now. */
export function webhookText(id, m) {
  const head = [m.kind === 'crash' ? 'crash' : 'report', `**#${id}**`, m.version && `v${m.version}`, m.os, m.lang].filter(Boolean).join(' · ');
  const who = m.discord ? `\nDiscord: ${m.discord}` : '';
  const shots = m.shots ? `\n${m.shots} screenshot(s)` : '';
  // the note is the user's own words: no pings, no links that unfurl
  const note = (m.note || '').replace(/@/g, '@​').replace(/https?:\/\//g, (s) => `<${s}`);
  return `${head}${who}${shots}\n> ${note.replace(/\n/g, '\n> ') || '(no words)'}`.slice(0, 1900);
}

export async function submit(env, req, now, ctx) {
  const meta = readMeta(req.headers.get('X-Report-Meta'));
  if (!meta) return json(400, { error: 'meta' });
  const declared = Number(req.headers.get('Content-Length') || 0);
  if (declared > MAX_BYTES) return json(413, { error: 'big' });

  const addr = await addressOf(env, req);
  const since = now - DAY_MS;
  const mine = await env.DB.prepare('SELECT COUNT(*) AS n FROM reports WHERE addr = ? AND at > ?').bind(addr, since).first();
  if ((mine?.n ?? 0) >= PER_ADDRESS_PER_DAY) return json(429, { error: 'enough' });
  const all = await env.DB.prepare('SELECT COUNT(*) AS n FROM reports WHERE at > ?').bind(since).first();
  if ((all?.n ?? 0) >= DAILY_CAP) return json(429, { error: 'busy' });

  const bytes = new Uint8Array(await req.arrayBuffer());
  if (bytes.length > MAX_BYTES) return json(413, { error: 'big' });
  if (!isZip(bytes)) return json(400, { error: 'zip' });

  const secret = b64url(crypto.getRandomValues(new Uint8Array(18)));
  const country = clip(req.cf?.country, 2);
  for (let i = 0; i < 4; i++) {
    const id = newId();
    const put = await env.DB.prepare(`INSERT OR IGNORE INTO reports
      (id, at, kind, version, os, lang, channel, country, note, discord, shots, size, signature, secret, addr, status)
      VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'new')`)
      .bind(id, now, meta.kind, meta.version, meta.os, meta.lang, meta.channel, country, meta.note, meta.discord,
        meta.shots, bytes.length, meta.signature, await sha256(secret), addr).run();
    if (!put.meta?.changes) continue;
    await env.BUCKET.put(`reports/${id}.zip`, bytes, { httpMetadata: { contentType: 'application/zip' } });
    if (env.DISCORD_WEBHOOK) {
      const send = fetch(env.DISCORD_WEBHOOK, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ content: webhookText(id, meta), allowed_mentions: { parse: [] } }),
      }).catch(() => {});
      ctx?.waitUntil?.(send);
    }
    return json(200, { id, secret });
  }
  return json(500, { error: 'busy' });
}

async function owned(env, req, id) {
  if (!validId(id)) return null;
  const row = await env.DB.prepare('SELECT * FROM reports WHERE id = ?').bind(id).first();
  if (!row) return null;
  return same(row.secret, await sha256(req.headers.get('X-Report-Secret') || '')) ? row : null;
}

export async function status(env, req, id) {
  const row = await owned(env, req, id);
  if (!row) return json(404, { error: 'unknown' });
  return json(200, { id, status: row.status, fixed_in: row.fixed_in ?? null });
}

export async function forget(env, req, id) {
  const row = await owned(env, req, id);
  if (!row) return json(404, { error: 'unknown' });
  await env.BUCKET.delete(`reports/${id}.zip`);
  // the row stays, without the person's words: the counts and the signature still tell a story
  await env.DB.prepare("UPDATE reports SET note = NULL, discord = NULL, size = 0, status = 'deleted' WHERE id = ?").bind(id).run();
  return json(200, { ok: true });
}

const admin = (env, req) => Boolean(env.ADMIN_TOKEN) && same(req.headers.get('Authorization') || '', `Bearer ${env.ADMIN_TOKEN}`);

export async function list(env, url) {
  const st = url.searchParams.get('status');
  const limit = Math.min(200, Math.max(1, Number(url.searchParams.get('limit')) || 50));
  const cols = 'id, at, kind, version, os, lang, channel, country, note, discord, shots, size, signature, status, fixed_in';
  const q = st && STATUSES.concat('deleted').includes(st)
    ? env.DB.prepare(`SELECT ${cols} FROM reports WHERE status = ? ORDER BY at DESC LIMIT ?`).bind(st, limit)
    : env.DB.prepare(`SELECT ${cols} FROM reports WHERE status != 'deleted' ORDER BY at DESC LIMIT ?`).bind(limit);
  return json(200, { reports: (await q.all()).results ?? [] });
}

export async function mark(env, req, id) {
  let b = {};
  try { b = await req.json(); } catch { /* empty */ }
  if (!validId(id)) return json(400, { error: 'id' });
  if (b.status != null && !STATUSES.includes(b.status)) return json(400, { error: 'status' });
  const r = await env.DB.prepare('UPDATE reports SET status = COALESCE(?, status), fixed_in = COALESCE(?, fixed_in), signature = COALESCE(?, signature) WHERE id = ?')
    .bind(b.status ?? null, word(b.fixed_in, 32), word(b.signature, 64), id).run();
  return json(r.meta?.changes ? 200 : 404, r.meta?.changes ? { ok: true } : { error: 'unknown' });
}

/* ---------- usage statistics ---------- */

export const RAW_DAYS = 7;
const MAX_PING = 32 * 1024;
/** A free D1 database stops taking writes at 500 MB. Pings stop short of it, so that a report still
 * fits, and the nightly job drops the oldest days until the raw rows are under TRIM_AT. */
export const PINGS_FULL_AT = 440_000_000;
export const TRIM_AT = 380_000_000;
/** Raw pings up to 2026-12-24 are in the first database (OLD_DB), which filled up; it goes once
 * its last day is this old. */
const OLD_RAW_DAYS = 90;
const TOP = 25;

/** Calls the window makes by itself at a start or on opening a page. They say nothing of what people
 * do, and with them most rows outgrow their page of the database and take a second one: on
 * 2027-01-01 a day took 70 MB, and the nightly trim left four days of the seven. */
export const AUTOMATIC = new Set([
  'app:notes', 'app:notesSeen', 'app:stars', 'app:version',
  'arcana:state', 'background:state', 'catalog:changed', 'catalog:downloadCounts',
  'catalog:load', 'catalog:patchImpact', 'config:state', 'cosmetics:heroFaces',
  'cosmetics:heroNames', 'cosmetics:heroPortraits', 'cosmetics:heroPortraitsByName', 'cosmetics:icons', 'cosmetics:worn',
  'crash:unseen', 'decor:state', 'event:rewardsManifest', 'event:road',
  'event:state', 'game:bisectState', 'grid:state', 'hud:state',
  'icons:pictures', 'map:state', 'match:state', 'menupanels:state',
  'mods:list', 'mods:masterState', 'mods:switchOffStaleTerrains', 'music:state',
  'patch:repairState', 'patch:state', 'people:get', 'portraits:state',
  'presence:view', 'presets:list', 'rank:pictures', 'rank:state',
  'settings:get', 'shuffle:state', 'social:state', 'support:state',
  'telemetry:preview', 'update:idleInstall', 'win:isMaximized',
]);

const dayOf = (ms) => new Date(ms).toISOString().slice(0, 10);
const int = (v, max) => (Number.isInteger(v) && v >= 0 ? Math.min(v, max) : 0);

/** A map of names to counts, the names checked by `re`, at most `n` of them and none of `not`. */
function counts(v, re, n, max, not) {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return {};
  const out = {};
  for (const [k, c] of Object.entries(v)) {
    if (Object.keys(out).length >= n) break;
    if (re.test(k) && !not?.has(k) && int(c, max) > 0) out[k] = int(c, max);
  }
  return out;
}

/** The ping as the app sends it, cut down to what this service keeps; null if it is not one. */
export function readPing(raw) {
  if (!raw || typeof raw !== 'object' || !/^[0-9a-f]{32}$/.test(raw.id || '')) return null;
  const catalog = Array.isArray(raw.catalog)
    ? [...new Set(raw.catalog.filter((k) => typeof k === 'string' && k.length <= 160 && !/[\u0000-\u001f]/.test(k)))].slice(0, 200)
    : [];
  return {
    id: raw.id,
    version: word(raw.version, 32),
    os: clip(raw.os, 40),
    lang: word(raw.lang, 8),
    build: raw.build === 'portable' ? 'portable' : 'installer',
    beta: raw.beta === true ? 1 : 0,
    discord: raw.discord === true ? 1 : 0,
    mods: int(raw.mods, 100000),
    own: int(raw.own, 100000),
    catalog,
    heroes: counts(raw.heroes, /^[a-z0-9_]{1,40}$/, 150, 1000),
    usage: counts(raw.usage, /^[a-z][A-Za-z0-9]{0,30}:[A-Za-z0-9]{1,40}$/, 300, 1000000, AUTOMATIC),
  };
}

const parse = (t, empty) => { try { return JSON.parse(t) ?? empty; } catch { return empty; } };

/** An install's raw pings, gone: the app asks when its statistics are switched off or its number is
 * changed. The number is the only key, and only the install knows it. The daily totals already made
 * from them name no install and stay. The days are named, because the key is (day, id): by the
 * number alone every row would be read, and the reads of a day are limited too. */
export async function forgetPing(env, id, now = Date.now()) {
  if (!/^[0-9a-f]{32}$/.test(String(id || ''))) return json(400, { error: 'id' });
  const drop = async (db, days) => {
    const list = Array.from({ length: days + 2 }, (_, i) => dayOf(now - i * DAY_MS));
    const r = await db.prepare(`DELETE FROM pings WHERE id = ? AND day IN (${list.map(() => '?').join(',')})`).bind(id, ...list).run();
    return r.meta?.changes ?? 0;
  };
  let removed = await drop(env.DB, RAW_DAYS);
  if (env.OLD_DB) removed += await drop(env.OLD_DB, OLD_RAW_DAYS);
  return json(200, { ok: true, removed });
}

/** A ping that reads is always answered 200, kept or not. Every copy of the app asks again an hour
 * after any other answer: when the database filled up on 2026-12-21, twenty thousand installs
 * retrying turned 20 000 requests a day into 124 000, past the account's 100 000, and took the
 * reports and every other worker here down with them. A day of statistics is worth less. */
export async function ping(env, req, now) {
  const text = await req.text();
  if (text.length > MAX_PING) return json(413, { error: 'big' });
  const p = readPing(parse(text, null));
  if (!p) return json(400, { error: 'ping' });
  let kept = false;
  try {
    kept = await keepPing(env, req, p, now);
  } catch (err) {
    console.error('ping not kept:', String(err?.message ?? err));
  }
  return json(200, { ok: true, kept });
}

async function keepPing(env, req, p, now) {
  if (env.PINGS && !(await env.PINGS.limit({ key: await addressOf(env, req) })).success) return false;
  const day = dayOf(now);
  const old = await env.DB.prepare('SELECT usage FROM pings WHERE day = ? AND id = ?').bind(day, p.id).all();
  if ((old.meta?.size_after ?? 0) > PINGS_FULL_AT) return false;
  // a second ping the same day adds its calls to the first and brings the state up to date
  const usage = parse(old.results?.[0]?.usage, {});
  for (const [k, c] of Object.entries(p.usage)) usage[k] = (usage[k] || 0) + c;
  await env.DB.prepare(`INSERT OR REPLACE INTO pings
    (day, id, at, version, os, lang, build, beta, discord, country, mods, own, catalog, heroes, usage)
    VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`)
    .bind(day, p.id, now, p.version, p.os, p.lang, p.build, p.beta, p.discord, clip(req.cf?.country, 2),
      p.mods, p.own, JSON.stringify(p.catalog), JSON.stringify(p.heroes), JSON.stringify(usage)).run();
  return true;
}

/** One day's pings as counts per metric and key: what `daily` keeps once the pings are gone. */
export function fold(rows, out = {}) {
  const add = (metric, key, n = 1) => {
    if (key == null || key === '') return;
    const m = (out[metric] ||= {});
    m[key] = (m[key] || 0) + n;
  };
  for (const r of rows) {
    add('users', 'all');
    add('version', r.version);
    add('os', String(r.os || '').split(' ')[0]);
    add('lang', r.lang);
    add('build', r.build);
    add('country', r.country);
    if (r.discord) add('discord', 'signed-in');
    if (r.beta) add('beta', 'beta');
    add('mods', 'total', r.mods || 0);
    add('mods', 'own', r.own || 0);
    for (const k of parse(r.catalog, [])) add('catalog', k);
    for (const [k, n] of Object.entries(parse(r.heroes, {}))) { add('heroes', k, n); add('heroes-users', k); }
    for (const [k, n] of Object.entries(parse(r.usage, {}))) { add('usage', k, n); add('usage-users', k); }
  }
  return out;
}

const ROLLUP_PAGE = 4000;

export async function rollup(env, day) {
  // in pages: a whole day is tens of megabytes, and it grows with the number of people
  const folded = {};
  let count = 0;
  for (let after = ''; ;) {
    const { results = [] } = await env.DB.prepare('SELECT * FROM pings WHERE day = ? AND id > ? ORDER BY id LIMIT ?')
      .bind(day, after, ROLLUP_PAGE).all();
    fold(results, folded);
    count += results.length;
    if (results.length < ROLLUP_PAGE) break;
    after = results[results.length - 1].id;
  }
  // keep external snapshot metrics (all namespaced with ':') if rollup is re-run for a day
  const stmts = [env.DB.prepare("DELETE FROM daily WHERE day = ? AND metric NOT LIKE '%:%'").bind(day)];
  for (const [metric, keys] of Object.entries(folded)) {
    for (const [key, value] of Object.entries(keys)) {
      stmts.push(env.DB.prepare('INSERT INTO daily (day, metric, key, value) VALUES (?, ?, ?, ?)').bind(day, metric, key, value));
    }
  }
  await env.DB.batch(stmts);
  return count;
}

/** Raw days past RAW_DAYS go, then the oldest ones while the database is still too big. Yesterday
 * and today always stay. */
export async function trim(env, now) {
  let size = 0;
  for (let keep = RAW_DAYS; keep >= 2; keep--) {
    const r = await env.DB.prepare('DELETE FROM pings WHERE day < ?').bind(dayOf(now - keep * DAY_MS)).run();
    size = r.meta?.size_after ?? 0;
    if (size <= TRIM_AT) break;
  }
  return size;
}

const SNAPSHOT_TIMEOUT_MS = 8000;
const SNAPSHOT_UA = 'd2mm-report-worker';
const GH_REPO = 'dota2modmanager/dota2-mod-manager';
const GH_RELEASES_URL = `https://api.github.com/repos/${GH_REPO}/releases?per_page=30`;
const GH_REPO_URL = `https://api.github.com/repos/${GH_REPO}`;
const DISCORD_INVITE_URL = 'https://discord.com/api/v10/invites/PBvG8D9MxT?with_counts=true';
const MODS_DOWNLOADS_URL = 'https://d2pfx-counter.hrdqfck.workers.dev/downloads.json';
const CLOUD_COUNTS_URL = 'https://d2pfx-api.hrdq.workers.dev/api/counts';
const CLOUD_PRESETS_URL = 'https://d2pfx-api.hrdq.workers.dev/api/presets';

const isObj = (v) => v != null && typeof v === 'object' && !Array.isArray(v);
const nonNegInt = (v) => (typeof v === 'number' && Number.isInteger(v) && v >= 0 ? v : null);

/** Pure parsers for the nightly snapshot sources: each returns `{metric, key, value}[]`, skipping bad input. */
export function parseGhReleases(data) {
  if (!Array.isArray(data)) return [];
  const rows = [];
  const seen = new Set();
  for (const rel of data) {
    if (rows.length >= 30) break;
    if (!isObj(rel) || rel.draft === true) continue;
    const tag = typeof rel.tag_name === 'string' ? rel.tag_name.trim() : '';
    if (!tag || seen.has(tag)) continue;
    seen.add(tag);
    let sum = 0;
    if (Array.isArray(rel.assets)) {
      for (const a of rel.assets) {
        const n = isObj(a) ? nonNegInt(a.download_count) : null;
        if (n !== null) sum += n;
      }
    }
    rows.push({ metric: 'gh:downloads', key: tag, value: sum });
  }
  return rows;
}

export function parseGhRepo(data) {
  if (!isObj(data)) return [];
  // GitHub's watchers_count is a legacy alias for stars; subscribers_count is the real watcher count.
  const fields = [
    ['stars', nonNegInt(data.stargazers_count)],
    ['forks', nonNegInt(data.forks_count)],
    ['watchers', nonNegInt(data.subscribers_count) ?? nonNegInt(data.watchers_count)],
    ['openIssues', nonNegInt(data.open_issues_count)],
  ];
  const rows = [];
  for (const [key, value] of fields) {
    if (value !== null) rows.push({ metric: 'gh:repo', key, value });
  }
  return rows;
}

export function parseDiscordInvite(data) {
  if (!isObj(data)) return [];
  const rows = [];
  const total = nonNegInt(data.approximate_member_count);
  const online = nonNegInt(data.approximate_presence_count);
  if (total !== null) rows.push({ metric: 'discord:members', key: 'total', value: total });
  if (online !== null) rows.push({ metric: 'discord:members', key: 'online', value: online });
  return rows;
}

export function parseModsDownloads(data) {
  if (data == null || typeof data !== 'object') return [];
  let target = data;
  if (isObj(data)) {
    const objKeys = Object.keys(data).filter((k) => data[k] != null && typeof data[k] === 'object');
    if (objKeys.length === 1 && ['downloads', 'counts', 'mods', 'data', 'items'].includes(objKeys[0])) {
      target = data[objKeys[0]];
    }
  }
  let total = 0;
  let mods = 0;
  const pickCount = (o) => nonNegInt(o.downloads) ?? nonNegInt(o.count) ?? nonNegInt(o.total) ?? nonNegInt(o.value);
  const walk = (node, depth) => {
    if (depth > 4 || node == null || typeof node !== 'object') return;
    if (Array.isArray(node)) {
      for (const item of node) {
        const n = nonNegInt(item) ?? (isObj(item) ? pickCount(item) : null);
        if (n !== null) { total += n; mods += 1; }
      }
      return;
    }
    for (const v of Object.values(node)) {
      const n = nonNegInt(v);
      if (n !== null) {
        total += n;
        mods += 1;
      } else if (isObj(v)) {
        const c = pickCount(v);
        if (c !== null) { total += c; mods += 1; }
        else walk(v, depth + 1);
      } else if (Array.isArray(v)) {
        walk(v, depth + 1);
      }
    }
  };
  walk(target, 0);
  if (mods === 0) return [];
  return [
    { metric: 'mods:downloads', key: 'total', value: total },
    { metric: 'mods:downloads', key: 'mods', value: mods },
  ];
}

function sumCountMap(obj) {
  const keys = Object.keys(obj);
  let sum = 0;
  let positive = 0;
  let valid = 0;
  for (const v of Object.values(obj)) {
    const n = nonNegInt(v) ?? (isObj(v) ? (nonNegInt(v.count) ?? nonNegInt(v.likes) ?? nonNegInt(v.follows) ?? nonNegInt(v.total)) : null);
    if (n !== null) {
      sum += n;
      valid += 1;
      if (n > 0) positive += 1;
    }
  }
  if (keys.length > 0 && valid === 0) return null;
  return { sum, positive };
}

export function parseCloudCounts(data) {
  if (!isObj(data)) return [];
  let obj = data;
  if (data.likes === undefined && data.follows === undefined && data.followers === undefined && data.likedMods === undefined && data.liked_mods === undefined) {
    if (isObj(data.counts)) obj = data.counts;
    else if (isObj(data.data)) obj = data.data;
  }
  const rows = [];
  const explicitLiked = nonNegInt(obj.likedMods) ?? nonNegInt(obj.liked_mods);
  const directLikes = nonNegInt(obj.likes);
  if (directLikes !== null) {
    rows.push({ metric: 'cloud:counts', key: 'likes', value: directLikes });
    if (explicitLiked !== null) rows.push({ metric: 'cloud:counts', key: 'likedMods', value: explicitLiked });
  } else if (isObj(obj.likes)) {
    const m = sumCountMap(obj.likes);
    if (m) {
      rows.push({ metric: 'cloud:counts', key: 'likes', value: m.sum });
      rows.push({ metric: 'cloud:counts', key: 'likedMods', value: explicitLiked ?? m.positive });
    }
  } else if (explicitLiked !== null) {
    rows.push({ metric: 'cloud:counts', key: 'likedMods', value: explicitLiked });
  }
  // the API names them followers: who follows whom, per author
  const follows = obj.follows ?? obj.followers;
  const directFollows = nonNegInt(follows);
  if (directFollows !== null) {
    rows.push({ metric: 'cloud:counts', key: 'follows', value: directFollows });
  } else if (isObj(follows)) {
    const m = sumCountMap(follows);
    if (m) rows.push({ metric: 'cloud:counts', key: 'follows', value: m.sum });
  }
  return rows;
}

export function parseCloudPresets(data) {
  if (Array.isArray(data)) return [{ metric: 'cloud:presets', key: 'total', value: data.length }];
  if (!isObj(data)) return [];
  for (const k of ['presets', 'items', 'data']) {
    if (Array.isArray(data[k])) return [{ metric: 'cloud:presets', key: 'total', value: data[k].length }];
  }
  const total = nonNegInt(data.total);
  return total !== null ? [{ metric: 'cloud:presets', key: 'total', value: total }] : [];
}

async function fetchJson(url, headers, fetchFn, timeoutMs) {
  const ac = new AbortController();
  const timer = setTimeout(() => ac.abort(new Error('timeout')), timeoutMs);
  try {
    const res = await fetchFn(url, { headers, signal: ac.signal });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    return await res.json();
  } finally {
    clearTimeout(timer);
  }
}

/** Snapshots live external counters into `daily`. Each source fails independently; never throws. */
export async function snapshot(env, day, { fetch: fetchFn = globalThis.fetch, timeoutMs = SNAPSHOT_TIMEOUT_MS } = {}) {
  const ghHeaders = { 'User-Agent': SNAPSHOT_UA, Accept: 'application/vnd.github+json' };
  if (env?.GITHUB_TOKEN) ghHeaders.Authorization = `Bearer ${env.GITHUB_TOKEN}`;
  const plainHeaders = { 'User-Agent': SNAPSHOT_UA };
  const sources = [
    ['gh:downloads', GH_RELEASES_URL, ghHeaders, parseGhReleases],
    ['gh:repo', GH_REPO_URL, ghHeaders, parseGhRepo],
    ['discord:members', DISCORD_INVITE_URL, plainHeaders, parseDiscordInvite],
    ['mods:downloads', MODS_DOWNLOADS_URL, plainHeaders, parseModsDownloads],
    ['cloud:counts', CLOUD_COUNTS_URL, plainHeaders, parseCloudCounts],
    ['cloud:presets', CLOUD_PRESETS_URL, plainHeaders, parseCloudPresets],
  ];
  const settled = await Promise.all(sources.map(async ([name, url, headers, parseFn]) => {
    try {
      const data = await fetchJson(url, headers, fetchFn, timeoutMs);
      return parseFn(data);
    } catch (err) {
      console.error(`snapshot ${name}:`, err);
      return [];
    }
  }));
  const rows = settled.flat();
  if (!rows.length) return 0;
  try {
    const stmts = rows.map((r) =>
      env.DB.prepare('INSERT OR REPLACE INTO daily (day, metric, key, value) VALUES (?, ?, ?, ?)')
        .bind(day, r.metric, r.key, r.value));
    await env.DB.batch(stmts);
    return rows.length;
  } catch (err) {
    console.error('snapshot write:', err);
    return 0;
  }
}

export async function nightly(env, now, opts) {
  const day = dayOf(now - DAY_MS);
  // each on its own: a day that cannot be folded must not keep the old rows, or the database fills
  const wrong = [];
  const step = async (name, run) => {
    try {
      await run();
    } catch (err) {
      console.error(`nightly ${name}:`, String(err?.message ?? err));
      wrong.push(`${name}: ${String(err?.message ?? err).slice(0, 200)}`);
    }
  };
  await step('rollup', () => rollup(env, day));
  await step('trim', async () => {
    const size = await trim(env, now);
    if (size > TRIM_AT) wrong.push(`the database is ${Math.round(size / 1e6)} MB of 500 with two days of pings in it`);
  });
  if (env.OLD_DB) {
    await step('old', () => env.OLD_DB.prepare('DELETE FROM pings WHERE day < ?').bind(dayOf(now - OLD_RAW_DAYS * DAY_MS)).run());
  }
  await snapshot(env, day, opts);
  await step('stats', () => keepStats(env, now));
  // the database filled up on 2026-12-21 and nobody knew for three days
  if (wrong.length && env.DISCORD_WEBHOOK) {
    await (opts?.fetch ?? fetch)(env.DISCORD_WEBHOOK, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ content: `report worker, nightly job:\n${wrong.join('\n')}`.slice(0, 1900), allowed_mentions: { parse: [] } }),
    }).catch(() => {});
  }
}

const STATS_FILE = 'stats.json';

/** The public totals as a file: working them out reads a month of `daily`, sixty thousand rows. */
async function keepStats(env, now) {
  const text = JSON.stringify(await stats(env, now));
  await env.BUCKET.put(STATS_FILE, text, { httpMetadata: { contentType: 'application/json' } });
  return text;
}

const top = (m, n = TOP) => Object.entries(m || {}).sort((a, b) => b[1] - a[1]).slice(0, n);

/** The public totals: the last 30 days of users, and the latest day's split and tops. */
export async function stats(env, now) {
  const since = dayOf(now - 30 * DAY_MS);
  const { results = [] } = await env.DB.prepare('SELECT day, metric, key, value FROM daily WHERE day >= ? ORDER BY day').bind(since).all();
  const byDay = {};
  for (const r of results) ((byDay[r.day] ||= {})[r.metric] ||= {})[r.key] = r.value;
  const days = Object.keys(byDay).sort();
  const last = byDay[days[days.length - 1]] || {};
  return {
    days: days.map((d) => ({ day: d, users: byDay[d].users?.all || 0 })),
    day: days[days.length - 1] || null,
    users: last.users?.all || 0,
    versions: top(last.version, 15),
    os: top(last.os, 5),
    langs: top(last.lang, 10),
    builds: top(last.build, 2),
    discord: last.discord?.['signed-in'] || 0,
    usage: top(last['usage-users']),
    catalog: top(last.catalog),
    heroes: top(last['heroes-users']),
  };
}

const STATS_KEY = /^[A-Za-z0-9_-]{32,64}$/;
const MAX_STATS_BODY = 1024;
const MAX_DEVICES = 5;
const MAX_STAT = 100000;
// Plausibility: a modified app could send anything, so a write is checked against the last one.
const MIN_GAP_MS = 60_000; // two writes for one object closer than this (any device): 429
const INSTALL_PER_HOUR = 300; // most catalog mods one device can add per hour elapsed
const FIRST_HOURS = 1000; // most hours a device we have not seen may start with
const FIRST_INSTALLED = 3000; // most installed mods a device we have not seen may start with
const NEW_DEVICE_GAP_MS = 24 * 3_600_000; // a new device may join an object at most this often

const bearer = (req) => (req.headers.get('Authorization') || '').replace(/^Bearer /, '');
const statsId = async (key) => (await sha256(key)).slice(0, 24);

/** One computer's numbers, or null. */
export function readStats(raw) {
  const p = parse(raw, null);
  if (!p || typeof p !== 'object' || Array.isArray(p)) return null;
  const { device, hours, installed } = p;
  if (typeof device !== 'string' || !/^[0-9a-f]{16,32}$/.test(device)) return null;
  if (typeof hours !== 'number' || !Number.isFinite(hours) || hours < 0 || hours > MAX_STAT) return null;
  if (!Number.isInteger(installed) || installed < 0 || installed > MAX_STAT) return null;
  return { device, hours, installed };
}

export async function putStats(env, req, now) {
  const key = bearer(req);
  if (!STATS_KEY.test(key)) return json(401, { error: 'who' });
  // a declared size past the limit is refused before the body is read
  if (Number(req.headers.get('Content-Length')) > MAX_STATS_BODY) return json(413, { error: 'big' });
  const text = await req.text();
  if (enc.encode(text).length > MAX_STATS_BODY) return json(413, { error: 'big' });
  const s = readStats(text);
  if (!s) return json(400, { error: 'stats' });
  const id = await statsId(key);
  const name = `profile-stats/${id}.json`;
  const old = await env.BUCKET.get(name);
  const devices = parse(old ? await old.text() : null, {}).devices || {};
  const list = Object.values(devices);
  if (list.some((d) => now - (Number(d.at) || 0) < MIN_GAP_MS)) return json(429, { error: 'slow_down' });
  const refuse = (why) => json(422, { error: 'implausible', why });
  const prev = devices[s.device];
  if (prev) {
    const elapsed = now - (Number(prev.at) || 0);
    if (s.hours < prev.hours - 0.05) return refuse('hours_down');
    if ((s.hours - prev.hours) * 3_600_000 > elapsed * 1.1 + 5 * 60_000) return refuse('hours_fast');
    if (s.installed - prev.installed > INSTALL_PER_HOUR * (elapsed / 3_600_000) + 50) return refuse('installed_fast');
  } else {
    if (s.hours > FIRST_HOURS) return refuse('hours_first');
    if (s.installed > FIRST_INSTALLED) return refuse('installed_first');
    const newest = list.reduce((n, d) => Math.max(n, Number(d.since ?? d.at) || 0), 0);
    if (list.length && now - newest < NEW_DEVICE_GAP_MS) return refuse('device_fast');
  }
  devices[s.device] = { hours: s.hours, installed: s.installed, at: now, since: prev ? (prev.since ?? prev.at) : now };
  const keep = Object.entries(devices).sort((a, b) => (b[1].at || 0) - (a[1].at || 0)).slice(0, MAX_DEVICES);
  await env.BUCKET.put(name, JSON.stringify({ devices: Object.fromEntries(keep) }), { httpMetadata: { contentType: 'application/json' } });
  return json(200, { ok: true, id });
}

export async function readStatsPublic(env, id) {
  if (!/^[0-9a-f]{24}$/.test(String(id || ''))) return json(404, { error: 'unknown' });
  const obj = await env.BUCKET.get(`profile-stats/${id}.json`);
  if (!obj) return json(404, { error: 'unknown' });
  const list = Object.values(parse(await obj.text(), {}).devices || {});
  const body = {
    hours: Math.round(list.reduce((n, d) => n + (Number(d.hours) || 0), 0) * 10) / 10,
    installed: list.reduce((n, d) => Math.max(n, Number(d.installed) || 0), 0),
    at: list.reduce((n, d) => Math.max(n, Number(d.at) || 0), 0),
  };
  return new Response(JSON.stringify(body), {
    headers: { 'Content-Type': 'application/json', 'Cache-Control': 'public, max-age=300', 'Access-Control-Allow-Origin': '*' },
  });
}

export async function forgetStats(env, req) {
  const key = bearer(req);
  if (!STATS_KEY.test(key)) return json(401, { error: 'who' });
  const name = `profile-stats/${await statsId(key)}.json`;
  if (!(await env.BUCKET.get(name))) return json(404, { error: 'unknown' });
  await env.BUCKET.delete(name);
  return json(200, { ok: true });
}

export default {
  async fetch(req, env, ctx) {
    const url = new URL(req.url);
    const now = Date.now();
    const [, a, b, c] = url.pathname.split('/');
    try {
      if (req.method === 'POST' && url.pathname === '/report') return await submit(env, req, now, ctx);
      if (req.method === 'POST' && url.pathname === '/ping') return await ping(env, req, now);
      if (req.method === 'DELETE' && a === 'ping' && b && !c) return await forgetPing(env, b, now);
      if (a === 'profile-stats' && !c) {
        if (req.method === 'PUT' && !b) return await putStats(env, req, now);
        if (req.method === 'DELETE' && !b) return await forgetStats(env, req);
        if (req.method === 'GET' && b) return await readStatsPublic(env, b);
      }
      if (req.method === 'GET' && url.pathname === '/stats') {
        const made = await env.BUCKET.get(STATS_FILE);
        const text = made ? await made.text() : await keepStats(env, now);
        return new Response(text, { headers: { 'Content-Type': 'application/json', 'Cache-Control': 'public, max-age=3600', 'Access-Control-Allow-Origin': '*' } });
      }
      if (req.method === 'GET' && url.pathname === '/admin/stats') {
        if (!admin(env, req)) return json(401, { error: 'who' });
        const day = url.searchParams.get('day') || dayOf(now);
        const { results = [] } = await env.DB.prepare('SELECT * FROM pings WHERE day = ?').bind(day).all();
        return json(200, { day, pings: results.length, folded: fold(results) });
      }
      if (a === 'report' && b && !c) {
        if (req.method === 'GET') return await status(env, req, plainId(b));
        if (req.method === 'DELETE') return await forget(env, req, plainId(b));
      }
      if (a === 'admin' && b === 'reports') {
        if (!admin(env, req)) return json(401, { error: 'who' });
        if (req.method === 'GET' && !c) return await list(env, url);
        if (req.method === 'GET' && c) {
          const obj = await env.BUCKET.get(`reports/${plainId(c)}.zip`);
          return obj ? new Response(obj.body, { headers: { 'Content-Type': 'application/zip' } }) : json(404, { error: 'unknown' });
        }
        if (req.method === 'POST' && c) return await mark(env, req, plainId(c));
      }
      if (req.method === 'GET' && url.pathname === '/') return new Response('Reports go here. Nothing to see.\n', { headers: { 'Content-Type': 'text/plain' } });
      return json(404, { error: 'nothing here' });
    } catch (err) {
      console.error(err);
      return json(500, { error: 'broken' });
    }
  },

  async scheduled(event, env) {
    await nightly(env, event.scheduledTime || Date.now());
  },
};
