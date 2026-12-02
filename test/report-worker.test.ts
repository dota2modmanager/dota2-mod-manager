// The problem-report worker (tools/ops/report-worker/worker.mjs), run against its own schema in a
// real SQLite standing in for D1 and a map standing in for R2.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import worker, { readMeta, isZip, newId, plainId, webhookText, readPing, nightly, PER_ADDRESS_PER_DAY, MAX_BYTES } from '../tools/ops/report-worker/worker.mjs';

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
  const files = new Map<string, Uint8Array>();
  return {
    files,
    put: async (k: string, v: Uint8Array) => { files.set(k, v); },
    get: async (k: string) => (files.has(k) ? { body: files.get(k) } : null),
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
    body,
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
const pingOf = (o: object = {}) => ({ id: ID, version: '4.9.0', os: 'win32 x64', lang: 'ru', build: 'installer', beta: false, discord: true, mods: 3, own: 1, catalog: ['heroes/Spectre Arcana'], heroes: { axe: 2 }, usage: { 'mods:list': 4 }, ...o });
const sendPing = (e: ReturnType<typeof env>, body: object, ip = '1.2.3.4') => worker.fetch(new Request('https://report.test/ping', {
  method: 'POST', headers: { 'CF-Connecting-IP': ip, 'Content-Type': 'application/json' }, body: JSON.stringify(body),
}), e, {});

test('a ping keeps only its known fields, each checked: a path, a name or a stray key does not get in', () => {
  const p = readPing(pingOf({ os: 'win32 x64', usage: { 'mods:list': 2, 'C:/Users/misha': 1, 'x': 5 }, heroes: { 'Misha Linnik': 1, lina: 1 }, path: 'C:/Users', catalog: ['a', 'b'] }));
  assert.deepEqual(p?.usage, { 'mods:list': 2 });
  assert.deepEqual(p?.heroes, { lina: 1 });
  assert.deepEqual(p?.catalog, ['a']);
  assert.equal('path' in (p || {}), false);
  assert.equal(readPing({ ...pingOf(), id: 'not-an-id' }), null);
});

test('two pings from one install on one day are one row, its calls added up', async () => {
  const e = env();
  assert.equal((await sendPing(e, pingOf())).status, 200);
  assert.equal((await sendPing(e, pingOf({ usage: { 'mods:list': 1, 'diag:send': 1 }, mods: 5 }))).status, 200);
  const rows = e.DB.raw.prepare('SELECT * FROM pings').all() as Record<string, unknown>[];
  assert.equal(rows.length, 1);
  assert.deepEqual(JSON.parse(rows[0].usage as string), { 'mods:list': 5, 'diag:send': 1 });
  assert.equal(rows[0].mods, 5);
  assert.notEqual(rows[0].addr, '1.2.3.4');
  assert.equal((await sendPing(e, { junk: true })).status, 400);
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
  const put = e.DB.raw.prepare(`INSERT INTO pings (day, id, at, version, os, lang, build, beta, discord, country, mods, own, catalog, heroes, usage, addr)
    VALUES (?, ?, 0, ?, 'win32 x64', 'ru', 'installer', 0, ?, 'RU', 2, 0, '["heroes/A"]', '{"axe":1}', '{"mods:list":3}', 'h')`);
  put.run(at(day), 'a'.repeat(32), '4.9.0', 1);
  put.run(at(day), 'b'.repeat(32), '4.8.0', 0);
  put.run(at(day - 100 * 86400000), 'c'.repeat(32), '3.0.0', 0);
  await nightly(e, day + 86400000);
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
  await nightly(e, day + 86400000);
  const again = e.DB.raw.prepare("SELECT value FROM daily WHERE day = ? AND metric = 'users'").get(at(day)) as { value: number };
  assert.equal(again.value, 2);
});
