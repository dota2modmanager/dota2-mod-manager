/**
 * Problem reports from the app: what the user wrote, the screenshots they pasted, and the support
 * report the app builds (crates/mm-core/src/app/diagnostics.rs), sent with one button instead of a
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
 * Storage: R2 (the zips), D1 (schema.sql, the index). Secrets: ADDR_SALT, ADMIN_TOKEN,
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

export default {
  async fetch(req, env, ctx) {
    const url = new URL(req.url);
    const now = Date.now();
    const [, a, b, c] = url.pathname.split('/');
    try {
      if (req.method === 'POST' && url.pathname === '/report') return await submit(env, req, now, ctx);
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
};
