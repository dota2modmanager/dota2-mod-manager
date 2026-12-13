/* The usage dashboard's D1 read (tools/ops/stats): aggregates computed from cached rows, and the
 * cache's promise that a finished day is never read from D1 again (rows read are billed). */
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const load = () => import('../tools/ops/stats/aggregate.mjs');
const H = 3600000;
const T = (day, hour) => Date.parse(day + 'T00:00:00Z') + hour * H;
const row = (o) => ({ version: '1.0', os: 'win32 x64', lang: 'ru', country: 'RU', build: 'a', discord: 0, beta: 0, mods: 0, own: 0, usage: null, heroes: null, catalog: null, ...o });
const rows = [
  row({ day: '2026-12-06', id: 'a', at: T('2026-12-06', 10), mods: 10, discord: 1, usage: '{"x":2,"y":1}', heroes: '{"h":3}', catalog: '["m1","m2"]' }), // Sunday
  row({ day: '2026-12-07', id: 'a', at: T('2026-12-07', 10), mods: 20, discord: 1, own: 1, usage: '{"x":3}', catalog: '["m1"]', version: '1.1' }),
  row({ day: '2026-12-07', id: 'b', at: T('2026-12-07', 23), mods: 5, usage: '{"x":1}', heroes: '{"h":1,"g":2}', catalog: '["m1"]', version: '1.1' }),
];

test('aggregates match hand-computed answers', async () => {
  const { aggregate } = await load();
  const r = aggregate(rows);
  assert.deepEqual(r.dau, [
    { day: '2026-12-06', users: 1, discord: 1, beta: 0, mods: 10 },
    { day: '2026-12-07', users: 2, discord: 1, beta: 0, mods: 12.5 },
  ]);
  assert.deepEqual(r.first, [{ day: '2026-12-06', n: 1 }, { day: '2026-12-07', n: 1 }]);
  assert.deepEqual(r.cohort.sort((p, q) => (p.f + p.day).localeCompare(q.f + q.day)), [
    { f: '2026-12-06', day: '2026-12-06', n: 1 }, { f: '2026-12-06', day: '2026-12-07', n: 1 }, { f: '2026-12-07', day: '2026-12-07', n: 1 }]);
  assert.deepEqual(r.daysPerId, [{ n: 1, ids: 1 }, { n: 2, ids: 1 }]);
  assert.deepEqual(r.hour, [{ h: 10, n: 2 }, { h: 23, n: 1 }]);
  assert.deepEqual(r.heat.sort((p, q) => p.w - q.w || p.h - q.h), [{ w: 0, h: 10, n: 1 }, { w: 1, h: 10, n: 1 }, { w: 1, h: 23, n: 1 }]);
  assert.deepEqual(r.latest.map((x) => [x.id, x.day, x.version]).sort(), [['a', '2026-12-07', '1.1'], ['b', '2026-12-07', '1.1']]);
  assert.deepEqual([r.ownTotal, r.discordEver], [[{ n: 1 }], [{ n: 1 }]]);
  assert.deepEqual(r.usage, [{ k: 'x', calls: 6, users: 2 }, { k: 'y', calls: 1, users: 1 }]);
  assert.deepEqual(r.heroes, [{ k: 'h', picks: 4, users: 2 }, { k: 'g', picks: 2, users: 1 }]);
  assert.deepEqual(r.catalog, [{ k: 'm1', users: 2 }, { k: 'm2', users: 1 }]);
  assert.deepEqual(r.versionDay.sort((p, q) => (p.day + p.version).localeCompare(q.day + q.version)), [
    { day: '2026-12-06', version: '1.0', n: 1 }, { day: '2026-12-07', version: '1.1', n: 2 }]);
});

test('a finished cached day is not read again; unfinished days are', async () => {
  const { syncPings, loadRows } = await load();
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-stats-'));
  const asked = [];
  const query = async (sql) => { asked.push(sql); const d = /day = '([^']+)'/.exec(sql)[1]; return rows.filter((x) => x.day === d && /id > ''/.test(sql)); };
  try {
    // First run on 12-07 evening: 12-06 is complete only if read after it ended, so it is read as today's neighbour
    await syncPings({ dir, query, now: T('2026-12-07', 20), rawDays: 1 });
    assert.equal(loadRows(dir).length, 3);
    // Next run two days later: 12-06 was read on 12-07 (after its end) -> complete; 12-07 was read on 12-07 -> unfinished
    asked.length = 0;
    await syncPings({ dir, query, now: T('2026-12-09', 1), rawDays: 90 });
    const days = asked.map((s) => /day = '([^']+)'/.exec(s)[1]);
    assert.ok(!days.includes('2026-12-06'), 'complete day re-read');
    assert.ok(days.includes('2026-12-07') && days.includes('2026-12-09'));
    assert.equal(loadRows(dir).length, 3);
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});

test('refuses a big read without force', async () => {
  const { syncPings } = await load();
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-stats-'));
  try {
    await assert.rejects(syncPings({ dir, query: async () => [], estimate: async () => 400000 }), /--force/);
    await syncPings({ dir, query: async () => [], estimate: async () => 400000, force: true });
  } finally { fs.rmSync(dir, { recursive: true, force: true }); }
});
