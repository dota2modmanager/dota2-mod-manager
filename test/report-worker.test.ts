// The problem-report worker (tools/ops/report-worker/worker.mjs), run against its own schema in a
// real SQLite standing in for D1 and a map standing in for R2.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { DatabaseSync } from 'node:sqlite';
import worker, { PINGS_FULL_AT, TRIM_AT, trim, readMeta, isZip, newId, plainId, webhookText, readPing, nightly, PER_ADDRESS_PER_DAY, MAX_BYTES } from '../tools/ops/report-worker/worker.mjs';

const schema = fs.readFileSync(path.join(import.meta.dirname, '../tools/ops/report-worker/schema.sql'), 'utf8');

/** D1's shape over node:sqlite: prepare → bind → first / run / all. */
function d1() {
  const db = new DatabaseSync(':memory:');
  db.exec(schema);
  return {
    raw: db,
    prepare(sql: string) {
      const stmt = db.prepare(sql);
      const bound = (args: unknown[]) => ({
        first: async () => stmt.get(...(args as never[])) ?? null,
        all: async () => ({ results: stmt.all(...(args as never[])) }),
        run: async () => ({ meta: { changes: Number(stmt.run(...(args as never[])).changes) } }),
      });
      return { bind: (...args: unknown[]) => bound(args), ...bound([]) };
    },
    async batch(stmts: { run: () => Promise<unknown> }[]) {
      for (const st of stmts) await st.run();
    },
  };
}

function r2() {
  const files = new Map<string, Uint8Array | string>();
  return {
    files,
    put: async (k: string, v: Uint8Array | string) => { files.set(k, v); },
    get: async (k: string) => {
      if (!files.has(k)) return null;
      const body = files.get(k)!;
      const bytes = typeof body === 'string' ? new TextEncoder().encode(body) : body;
      return { body, text: async () => new TextDecoder().decode(bytes), json: async () => JSON.parse(new TextDecoder().decode(bytes)) };
    },
    delete: async (k: string) => { files.delete(k); },
  };
}

const env = () => ({ DB: d1(), BUCKET: r2(), ADDR_SALT: 'salt', ADMIN_TOKEN: 'admin-token' });
const meta = (m: object) => Buffer.from(JSON.stringify(m)).toString('base64url');
const ZIP = new Uint8Array([0x50, 0x4b, 5, 6, ...new Array(18).fill(0)]);

function send(e: ReturnType<typeof env>, body: Uint8Array = ZIP, m: object = { version: '4.9.0', note: 'кнопка не жмётся', shots: 1 }, ip = '1.2.3.4') {
  return worker.fetch(new Request('https://report.test/report', {
    method: 'POST',
    headers: { 'X-Report-Meta': meta(m), 'CF-Connecting-IP': ip, 'Content-Type': 'application/zip' },
    body: body as BodyInit,
  }), e, {});
}

test('a report is kept: the zip in the bucket, its words in the index, a number and a secret back', async () => {
  const e = env();
  const res = await send(e);
  assert.equal(res.status, 200);
  const { id, secret } = await res.json();
  assert.match(id, /^[2-9A-HJKMNP-Z]{6}$/);
  assert.ok(secret.length >= 20);
  assert.ok(e.BUCKET.files.has(`reports/${id}.zip`));
  const row = e.DB.raw.prepare('SELECT * FROM reports WHERE id = ?').get(id) as Record<string, unknown>;
  assert.equal(row.note, 'кнопка не жмётся');
  assert.equal(row.version, '4.9.0');
  assert.equal(row.status, 'new');
  // neither the address nor the secret is stored as itself
  assert.notEqual(row.addr, '1.2.3.4');
  assert.notEqual(row.secret, secret);
});

test('what is not a zip, too big, or without a readable header is refused before it is stored', async () => {
  const e = env();
  assert.equal((await send(e, new Uint8Array([1, 2, 3, 4]))).status, 400);
  assert.equal((await send(e, new Uint8Array(MAX_BYTES + 5).fill(0x50))).status, 413);
  const bad = await worker.fetch(new Request('https://report.test/report', { method: 'POST', headers: { 'X-Report-Meta': 'not json' }, body: ZIP }), e, {});
  assert.equal(bad.status, 400);
  assert.equal(e.BUCKET.files.size, 0);
});

test('one address gets a few reports a day, another address still gets through', async () => {
  const e = env();
  for (let i = 0; i < PER_ADDRESS_PER_DAY; i++) assert.equal((await send(e)).status, 200);
  assert.equal((await send(e)).status, 429);
  assert.equal((await send(e, ZIP, { note: 'x' }, '5.6.7.8')).status, 200);
});

test('only the sender, with the secret, reads its status or takes it back; the row keeps no words', async () => {
  const e = env();
  const { id, secret } = await (await send(e)).json();
  const ask = (method: string, s: string) => worker.fetch(new Request(`https://report.test/report/${id.toLowerCase()}`, { method, headers: { 'X-Report-Secret': s } }), e, {});
  assert.equal((await ask('GET', 'wrong')).status, 404);
  assert.equal((await ask('DELETE', 'wrong')).status, 404);
  assert.deepEqual(await (await ask('GET', secret)).json(), { id, status: 'new', fixed_in: null });
  assert.equal((await ask('DELETE', secret)).status, 200);
  assert.equal(e.BUCKET.files.size, 0);
  const row = e.DB.raw.prepare('SELECT note, status FROM reports WHERE id = ?').get(id) as Record<string, unknown>;
  assert.deepEqual({ ...row }, { note: null, status: 'deleted' });
});

test('the admin side needs the token; marking a report fixed keeps it in the list', async () => {
  const e = env();
  const { id } = await (await send(e)).json();
  const admin = (p: string, init: RequestInit = {}, token = 'admin-token') =>
    worker.fetch(new Request(`https://report.test/admin/reports${p}`, { ...init, headers: { Authorization: `Bearer ${token}`, ...(init.headers || {}) } }), e, {});
  assert.equal((await admin('', {}, 'nope')).status, 401);
  assert.equal((await admin(`/${id}`, { method: 'POST', body: JSON.stringify({ status: 'fixed', fixed_in: '4.9.1' }) })).status, 200);
  const { reports } = await (await admin('')).json();
  assert.equal(reports.length, 1);
  assert.equal(reports[0].fixed_in, '4.9.1');
  assert.equal(reports[0].secret, undefined);
  assert.equal(reports[0].addr, undefined);
  assert.equal((await admin(`/${id}`)).status, 200);
  assert.equal((await admin(`/${id}`, { method: 'POST', body: JSON.stringify({ status: 'gone' }) })).status, 400);
});

test('the header is cut to size and anything unknown is dropped', () => {
  const m = readMeta(meta({ note: 'a'.repeat(1000), version: '1.0; DROP', shots: 99, extra: 'x', kind: 'whatever' }));
  assert.equal(m?.note?.length, 300);
  assert.equal(m?.version, null);
  assert.equal(m?.shots, 0);
  assert.equal(m?.kind, 'user');
  assert.equal('extra' in (m || {}), false);
  assert.equal(readMeta('x'.repeat(5000)), null);
});

test('numbers are six unmistakable characters, read back whatever way they are typed', () => {
  for (let i = 0; i < 50; i++) assert.match(newId(), /^[2-9A-HJKMNP-Z]{6}$/);
  assert.equal(plainId('#k7q2mx '), 'K7Q2MX');
  assert.ok(isZip(ZIP));
  assert.ok(!isZip(new Uint8Array([0x50, 0x4b, 1, 2])));
});

test('the private channel line cannot ping anybody or unfurl a link the sender wrote', () => {
  const text = webhookText('K7Q2MX', { kind: 'user', version: '4.9.0', note: '@everyone look https://evil.example', discord: 'misha', shots: 2 } as never);
  assert.ok(!text.includes('@everyone'));
  assert.ok(text.includes('<https://evil.example'));
  assert.ok(text.includes('#K7Q2MX'));
});

const ID = '0123456789abcdef0123456789abcdef';
const pingOf = (o: object = {}) => ({ id: ID, version: '4.9.0', os: 'win32 x64', lang: 'ru', build: 'installer', beta: false, discord: true, mods: 3, own: 1, catalog: ['heroes/Spectre Arcana'], heroes: { axe: 2 }, usage: { 'mods:install': 4 }, ...o });
const sendPing = (e: ReturnType<typeof env>, body: object, ip = '1.2.3.4') => worker.fetch(new Request('https://report.test/ping', {
  method: 'POST', headers: { 'CF-Connecting-IP': ip, 'Content-Type': 'application/json' }, body: JSON.stringify(body),
}), e, {});

test('a ping keeps only its known fields, each checked: a path, a name or a stray key does not get in', () => {
  const p = readPing(pingOf({ os: 'win32 x64', usage: { 'mods:install': 2, 'mods:list': 9, 'C:/Users/misha': 1, 'x': 5 }, heroes: { 'Misha Linnik': 1, lina: 1 }, path: 'C:/Users', catalog: ['a', 'b'] }));
  assert.deepEqual(p?.usage, { 'mods:install': 2 });
  assert.deepEqual(p?.heroes, { lina: 1 });
  assert.deepEqual(p?.catalog, ['a']);
  assert.equal('path' in (p || {}), false);
  assert.equal(readPing({ ...pingOf(), id: 'not-an-id' }), null);
});

test('two pings from one install on one day are one row, its calls added up', async () => {
  const e = env();
  assert.equal((await sendPing(e, pingOf())).status, 200);
  assert.equal((await sendPing(e, pingOf({ usage: { 'mods:install': 1, 'diag:send': 1 }, mods: 5 }))).status, 200);
  const rows = e.DB.raw.prepare('SELECT * FROM pings').all() as Record<string, unknown>[];
  assert.equal(rows.length, 1);
  assert.deepEqual(JSON.parse(rows[0].usage as string), { 'mods:install': 5, 'diag:send': 1 });
  assert.equal(rows[0].mods, 5);
  assert.equal('addr' in rows[0], false, 'nothing about the address is kept with a ping');
  assert.equal((await sendPing(e, { junk: true })).status, 400);
});

// 2026-12-21: the database reached its 500 MB, every ping was answered 500, every install asked again
// each hour, and the retries spent the whole account's requests for the day.
test('a ping is answered 200 when it cannot be kept, so that no install asks again', async () => {
  const quiet = console.error;
  console.error = () => {};
  try {
    const broken = { ...env(), DB: { prepare() { throw new Error('D1_ERROR: Exceeded maximum DB size'); } } };
    const r = await sendPing(broken as never, pingOf());
    assert.equal(r.status, 200);
    assert.deepEqual(await r.json(), { ok: true, kept: false });
  } finally {
    console.error = quiet;
  }
  const e = env();
  const limited = { ...e, PINGS: { limit: async () => ({ success: false }) } };
  assert.equal((await (await sendPing(limited as never, pingOf())).json()).kept, false);
  const prepare = e.DB.prepare.bind(e.DB);
  const full = { ...e, DB: { ...e.DB, prepare: (sql: string) => ({ bind: (...a: unknown[]) => ({ ...prepare(sql).bind(...a), all: async () => ({ results: [], meta: { size_after: PINGS_FULL_AT + 1 } }) }) }) } };
  assert.equal((await (await sendPing(full as never, pingOf())).json()).kept, false);
  assert.equal((e.DB.raw.prepare('SELECT COUNT(*) AS n FROM pings').get() as { n: number }).n, 0);
});

test('a database near its limit loses its oldest raw days, never yesterday or today', async () => {
  const now = Date.UTC(2026, 11, 20, 1);
  const asked: string[] = [];
  const DB = { prepare: () => ({ bind: (day: string) => ({ run: async () => { asked.push(day); return { meta: { size_after: TRIM_AT + 1 } }; } }) }) };
  await trim({ DB } as never, now);
  assert.equal(asked[0], '2026-12-13');
  assert.equal(asked[asked.length - 1], '2026-12-18');
});

test('a nightly job that goes wrong says so in the private channel and still does the rest', async () => {
  const e = { ...env(), DISCORD_WEBHOOK: 'https://hook.test/x' };
  const prepare = e.DB.prepare.bind(e.DB);
  const DB = { ...e.DB, prepare: (sql: string) => { if (sql.startsWith('SELECT * FROM pings')) throw new Error('overloaded'); return prepare(sql); } };
  e.DB.raw.prepare("INSERT INTO pings (day, id, at) VALUES ('2020-01-01', 'a', 0)").run();
  const said: string[] = [];
  const quiet = console.error;
  console.error = () => {};
  try {
    await nightly({ ...e, DB } as never, Date.UTC(2026, 11, 2), {
      fetch: async (url: string, init?: { body?: string }) => { if (url.includes('hook.test')) said.push(String(init?.body)); return new Response('null'); },
    } as never);
  } finally {
    console.error = quiet;
  }
  assert.equal(said.length, 1);
  assert.match(said[0], /rollup: overloaded/);
  assert.equal((e.DB.raw.prepare('SELECT COUNT(*) AS n FROM pings').get() as { n: number }).n, 0);
});

test('an install that switches off takes its raw pings back by its number, and only its own', async () => {
  const e = env();
  const mine = pingOf();
  await sendPing(e, mine);
  await sendPing(e, pingOf({ id: 'b'.repeat(32) }));
  const forget = (id: string) => worker.fetch(new Request(`https://report.test/ping/${id}`, { method: 'DELETE' }), e, {});
  const r = await forget(String((mine as { id: string }).id));
  assert.equal(r.status, 200);
  assert.equal((await r.json()).removed, 1);
  const left = e.DB.raw.prepare('SELECT id FROM pings').all() as { id: string }[];
  assert.deepEqual(left.map((x) => x.id), ['b'.repeat(32)]);
  assert.equal((await forget('not-an-id')).status, 400);
});

test('the nightly job folds a day into counts, drops old pings, and /stats reads the counts', async () => {
  const e = env();
  const day = Date.UTC(2026, 11, 1, 12);
  const at = (ms: number) => new Date(ms).toISOString().slice(0, 10);
  const put = e.DB.raw.prepare(`INSERT INTO pings (day, id, at, version, os, lang, build, beta, discord, country, mods, own, catalog, heroes, usage)
    VALUES (?, ?, 0, ?, 'win32 x64', 'ru', 'installer', 0, ?, 'RU', 2, 0, '["heroes/A"]', '{"axe":1}', '{"mods:list":3}')`);
  put.run(at(day), 'a'.repeat(32), '4.9.0', 1);
  put.run(at(day), 'b'.repeat(32), '4.8.0', 0);
  put.run(at(day - 100 * 86400000), 'c'.repeat(32), '3.0.0', 0);
  const noNet = { fetch: async () => new Response('null', { status: 200 }) };
  await nightly(e, day + 86400000, noNet);
  const left = e.DB.raw.prepare('SELECT COUNT(*) AS n FROM pings').get() as { n: number };
  assert.equal(left.n, 2);
  const res = await worker.fetch(new Request('https://report.test/stats'), e, {});
  // /stats looks back from today; the test's "today" is in the past, so read the rows directly too
  const daily = e.DB.raw.prepare("SELECT metric, key, value FROM daily WHERE day = ? AND metric IN ('users','version','discord','usage-users')").all(at(day)) as { metric: string; key: string; value: number }[];
  const m = Object.fromEntries(daily.map((r) => [`${r.metric}/${r.key}`, r.value]));
  assert.equal(m['users/all'], 2);
  assert.equal(m['version/4.9.0'], 1);
  assert.equal(m['discord/signed-in'], 1);
  assert.equal(m['usage-users/mods:list'], 2);
  assert.equal(res.status, 200);
  // the nightly job can run twice without counting twice
  await nightly(e, day + 86400000, noNet);
  const again = e.DB.raw.prepare("SELECT value FROM daily WHERE day = ? AND metric = 'users'").get(at(day)) as { value: number };
  assert.equal(again.value, 2);
});

const KEY = 'k'.repeat(32);
const sha = (t: string) => createHash('sha256').update(t).digest('hex');
const T0 = 1_800_000_000_000;
const MIN = 60_000;
const HOUR = 3_600_000;
// the worker reads Date.now() once per request, so the clock is set around the call
const putStats = async (e: ReturnType<typeof env>, body: unknown, key = KEY, t = T0) => {
  const real = Date.now;
  Date.now = () => t;
  try {
    return await worker.fetch(new Request('https://report.test/profile-stats', {
      method: 'PUT', headers: { Authorization: `Bearer ${key}` }, body: typeof body === 'string' ? body : JSON.stringify(body),
    }), e, {});
  } finally {
    Date.now = real;
  }
};
const readStatsOf = (e: ReturnType<typeof env>, id: string) => worker.fetch(new Request(`https://report.test/profile-stats/${id}`), e, {});
const dev = (n: number) => String(n).repeat(16);

test('profile stats: written with the key, read by the sha256 id, public and cacheable', async () => {
  const e = env();
  const put = await putStats(e, { device: dev(1), hours: 12.34, installed: 7 });
  assert.equal(put.status, 200);
  const { ok, id } = await put.json();
  assert.equal(ok, true);
  assert.equal(id, sha(KEY).slice(0, 24));
  assert.ok(e.BUCKET.files.has(`profile-stats/${id}.json`));
  const res = await readStatsOf(e, id);
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('Cache-Control'), 'public, max-age=300');
  assert.equal(res.headers.get('Access-Control-Allow-Origin'), '*');
  const body = await res.json();
  assert.equal(body.hours, 12.3);
  assert.equal(body.installed, 7);
  assert.ok(body.at > 0);
});

test('profile stats: two computers add hours and give the larger installed count; one computer overwrites itself', async () => {
  const e = env();
  await putStats(e, { device: dev(1), hours: 10, installed: 3 });
  const { id } = await (await putStats(e, { device: dev(2), hours: 5.25, installed: 9 }, KEY, T0 + 25 * HOUR)).json();
  assert.equal((await putStats(e, { device: dev(1), hours: 11, installed: 3 }, KEY, T0 + 26 * HOUR)).status, 200);
  const body = await (await readStatsOf(e, id)).json();
  assert.equal(body.hours, 16.3);
  assert.equal(body.installed, 9);
});

test('profile stats: a 6th computer drops the one that wrote longest ago', async () => {
  const e = env();
  let id = '';
  for (let i = 1; i <= 6; i++) {
    id = (await (await putStats(e, { device: dev(i), hours: 1, installed: i }, KEY, T0 + i * 25 * HOUR)).json()).id;
  }
  const stored = JSON.parse(e.BUCKET.files.get(`profile-stats/${id}.json`) as string);
  assert.deepEqual(Object.keys(stored.devices).sort(), [2, 3, 4, 5, 6].map(dev).sort());
  assert.equal((await (await readStatsOf(e, id)).json()).hours, 5);
});

test('profile stats: a bad key is 401, a bad body 400, a bad or unknown id 404', async () => {
  const e = env();
  const ok = { device: dev(1), hours: 1, installed: 1 };
  assert.equal((await putStats(e, ok, 'short')).status, 401);
  assert.equal((await putStats(e, ok, 'bad key!'.repeat(5))).status, 401);
  assert.equal((await worker.fetch(new Request('https://report.test/profile-stats', { method: 'PUT', body: '{}' }), e, {})).status, 401);
  for (const bad of ['nope', { ...ok, device: 'XYZ' }, { ...ok, hours: -1 }, { ...ok, hours: 100001 },
    { ...ok, hours: '5' }, { ...ok, installed: 1.5 }, { ...ok, installed: 100001 }]) {
    assert.equal((await putStats(e, bad)).status, 400, JSON.stringify(bad));
  }
  assert.equal((await putStats(e, { ...ok, pad: 'x'.repeat(1100) })).status, 413);
  assert.equal(e.BUCKET.files.size, 0);
  assert.equal((await readStatsOf(e, 'a'.repeat(23))).status, 404);
  assert.equal((await readStatsOf(e, 'A'.repeat(24))).status, 404);
  assert.equal((await readStatsOf(e, 'a'.repeat(24))).status, 404);
});

test('profile stats: DELETE removes the object only for the right key', async () => {
  const e = env();
  const { id } = await (await putStats(e, { device: dev(1), hours: 1, installed: 1 })).json();
  const del = (key: string) => worker.fetch(new Request('https://report.test/profile-stats', { method: 'DELETE', headers: { Authorization: `Bearer ${key}` } }), e, {});
  assert.equal((await del('x'.repeat(32))).status, 404);
  assert.equal((await readStatsOf(e, id)).status, 200);
  assert.equal((await del('short')).status, 401);
  assert.equal((await del(KEY)).status, 200);
  assert.equal((await readStatsOf(e, id)).status, 404);
  assert.equal((await del(KEY)).status, 404);
});

test('profile stats: the usage tables are not touched', async () => {
  const e = env();
  const { id } = await (await putStats(e, { device: dev(1), hours: 1, installed: 1 })).json();
  await readStatsOf(e, id);
  await worker.fetch(new Request('https://report.test/profile-stats', { method: 'DELETE', headers: { Authorization: `Bearer ${KEY}` } }), e, {});
  for (const t of ['pings', 'daily', 'reports']) {
    assert.equal((e.DB.raw.prepare(`SELECT COUNT(*) AS n FROM ${t}`).get() as { n: number }).n, 0, t);
  }
});

const statsId = sha(KEY).slice(0, 24);
const stored = (e: ReturnType<typeof env>) => e.BUCKET.files.get(`profile-stats/${statsId}.json`) as string;
const first = { device: dev(1), hours: 10, installed: 100 };
/** The write is refused with this status and error, and the stored object stays byte-identical. */
const refused = async (e: ReturnType<typeof env>, body: unknown, t: number, status: number, error: string, why?: string) => {
  const before = stored(e);
  const res = await putStats(e, body, KEY, t);
  assert.equal(res.status, status);
  const j = await res.json();
  assert.equal(j.error, error);
  if (why) assert.equal(j.why, why);
  assert.equal(stored(e), before, 'a refused write stores nothing');
};

test('profile stats: +0.5 h after 40 minutes is accepted', async () => {
  const e = env();
  await putStats(e, first);
  assert.equal((await putStats(e, { ...first, hours: 10.5 }, KEY, T0 + 40 * MIN)).status, 200);
  assert.equal(JSON.parse(stored(e)).devices[dev(1)].hours, 10.5);
});

test('profile stats: hours going down is refused, a drop within 0.05 is not', async () => {
  const e = env();
  await putStats(e, first);
  await refused(e, { ...first, hours: 9.9 }, T0 + 10 * MIN, 422, 'implausible', 'hours_down');
  assert.equal((await putStats(e, { ...first, hours: 9.96 }, KEY, T0 + 10 * MIN)).status, 200);
});

test('profile stats: hours growing faster than the clock is refused', async () => {
  const e = env();
  await putStats(e, first);
  // 10 minutes elapsed allow 10 * 1.1 + 5 = 16 minutes of growth
  await refused(e, { ...first, hours: 10.3 }, T0 + 10 * MIN, 422, 'implausible', 'hours_fast');
  assert.equal((await putStats(e, { ...first, hours: 10.25 }, KEY, T0 + 10 * MIN)).status, 200);
});

test('profile stats: installed growing too fast is refused, falling is free', async () => {
  const e = env();
  await putStats(e, first);
  // one hour allows 300 + 50
  await refused(e, { ...first, hours: 10.5, installed: 451 }, T0 + HOUR, 422, 'implausible', 'installed_fast');
  assert.equal((await putStats(e, { ...first, hours: 10.5, installed: 450 }, KEY, T0 + HOUR)).status, 200);
  assert.equal((await putStats(e, { ...first, hours: 10.6, installed: 0 }, KEY, T0 + 2 * HOUR)).status, 200);
});

test('profile stats: a first-seen device starts at no more than 1000 hours and 3000 mods', async () => {
  const e = env();
  for (const [body, why] of [[{ device: dev(1), hours: 1000.5, installed: 1 }, 'hours_first'], [{ device: dev(1), hours: 1, installed: 3001 }, 'installed_first']] as const) {
    const res = await putStats(e, body);
    assert.equal(res.status, 422);
    assert.deepEqual(await res.json(), { error: 'implausible', why });
    assert.equal(e.BUCKET.files.size, 0);
  }
  assert.equal((await putStats(e, { device: dev(1), hours: 1000, installed: 3000 })).status, 200);
});

test('profile stats: a second new device within 24 hours is refused', async () => {
  const e = env();
  await putStats(e, first);
  await refused(e, { device: dev(2), hours: 1, installed: 1 }, T0 + 23 * HOUR, 422, 'implausible', 'device_fast');
  assert.equal((await putStats(e, { device: dev(2), hours: 1, installed: 1 }, KEY, T0 + 24 * HOUR)).status, 200);
  const s = JSON.parse(stored(e));
  assert.equal(s.devices[dev(1)].since, T0);
  assert.equal(s.devices[dev(2)].since, T0 + 24 * HOUR);
});

test('profile stats: an old object without `since` uses `at`; `since` stays on update; the public shape is unchanged', async () => {
  const e = env();
  e.BUCKET.files.set(`profile-stats/${statsId}.json`, JSON.stringify({ devices: { [dev(1)]: { hours: 5, installed: 5, at: T0 } } }));
  await refused(e, { device: dev(2), hours: 1, installed: 1 }, T0 + 23 * HOUR, 422, 'implausible', 'device_fast');
  assert.equal((await putStats(e, { device: dev(1), hours: 5.5, installed: 5 }, KEY, T0 + HOUR)).status, 200);
  assert.equal(JSON.parse(stored(e)).devices[dev(1)].since, T0);
  assert.deepEqual(Object.keys(await (await readStatsOf(e, statsId)).json()).sort(), ['at', 'hours', 'installed']);
});

test('profile stats: a second write within a minute is 429, whichever device wrote last', async () => {
  const e = env();
  await putStats(e, first);
  await refused(e, { ...first, hours: 10.01 }, T0 + 59_999, 429, 'slow_down');
  await refused(e, { device: dev(2), hours: 1, installed: 1 }, T0 + 30_000, 429, 'slow_down');
  assert.equal((await putStats(e, { ...first, hours: 10.01 }, KEY, T0 + MIN)).status, 200);
});
