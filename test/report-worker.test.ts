// The problem-report worker (tools/ops/report-worker/worker.mjs), run against its own schema in a
// real SQLite standing in for D1 and a map standing in for R2.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import worker, { readMeta, isZip, newId, plainId, webhookText, PER_ADDRESS_PER_DAY, MAX_BYTES } from '../tools/ops/report-worker/worker.mjs';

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
