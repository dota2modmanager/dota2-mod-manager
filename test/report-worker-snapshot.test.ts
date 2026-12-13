// Nightly snapshot parsers and cron integration for tools/ops/report-worker/worker.mjs.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import {
  nightly,
  snapshot,
  parseGhReleases,
  parseGhRepo,
  parseDiscordInvite,
  parseModsDownloads,
  parseCloudCounts,
  parseCloudPresets,
} from '../tools/ops/report-worker/worker.mjs';

const schema = fs.readFileSync(path.join(import.meta.dirname, '../tools/ops/report-worker/schema.sql'), 'utf8');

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

const rowsMap = (db: DatabaseSync, day: string) => {
  const rows = db.prepare('SELECT metric, key, value FROM daily WHERE day = ?').all(day) as { metric: string; key: string; value: number }[];
  return Object.fromEntries(rows.map((r) => [`${r.metric}/${r.key}`, r.value]));
};

test('parseGhReleases sums asset downloads, caps at 30 releases, and skips drafts and bad entries', () => {
  const fixture = [
    { tag_name: 'v4.14.0', draft: false, assets: [{ download_count: 1200 }, { download_count: 345 }] },
    { tag_name: 'v4.14.0-beta.1', prerelease: true, assets: [{ download_count: 80 }, { download_count: 'bad' }, { download_count: -5 }] },
    { tag_name: 'v4.13.9', draft: true, assets: [{ download_count: 999 }] },
    { tag_name: 'v4.13.0', assets: [] },
    { tag_name: 'v4.14.0', assets: [{ download_count: 1 }] }, // duplicate tag ignored
    { tag_name: '', assets: [{ download_count: 50 }] },
    null,
  ];
  assert.deepEqual(parseGhReleases(fixture), [
    { metric: 'gh:downloads', key: 'v4.14.0', value: 1545 },
    { metric: 'gh:downloads', key: 'v4.14.0-beta.1', value: 80 },
    { metric: 'gh:downloads', key: 'v4.13.0', value: 0 },
  ]);

  const many = Array.from({ length: 35 }, (_, i) => ({ tag_name: `v1.0.${i}`, assets: [{ download_count: i }] }));
  const capped = parseGhReleases(many);
  assert.equal(capped.length, 30);
  assert.equal(capped[0].key, 'v1.0.0');
  assert.equal(capped[29].key, 'v1.0.29');

  for (const bad of [null, undefined, 'nope', 42, { message: 'API rate limit exceeded' }]) {
    assert.deepEqual(parseGhReleases(bad), []);
  }
});

test('parseGhRepo reads repo counters and prefers subscribers_count for watchers', () => {
  assert.deepEqual(parseGhRepo({
    stargazers_count: 412,
    forks_count: 37,
    subscribers_count: 19,
    watchers_count: 412,
    open_issues_count: 8,
  }), [
    { metric: 'gh:repo', key: 'stars', value: 412 },
    { metric: 'gh:repo', key: 'forks', value: 37 },
    { metric: 'gh:repo', key: 'watchers', value: 19 },
    { metric: 'gh:repo', key: 'openIssues', value: 8 },
  ]);

  // falls back to watchers_count when subscribers_count is absent
  assert.deepEqual(parseGhRepo({ stargazers_count: 10, watchers_count: 10 }), [
    { metric: 'gh:repo', key: 'stars', value: 10 },
    { metric: 'gh:repo', key: 'watchers', value: 10 },
  ]);

  for (const bad of [null, [], 'str', { stargazers_count: -1, forks_count: '5', open_issues_count: 1.5 }]) {
    assert.deepEqual(parseGhRepo(bad), []);
  }
});

test('parseDiscordInvite reads member and online counts and ignores malformed payloads', () => {
  assert.deepEqual(parseDiscordInvite({
    code: 'PBvG8D9MxT',
    approximate_member_count: 2345,
    approximate_presence_count: 412,
  }), [
    { metric: 'discord:members', key: 'total', value: 2345 },
    { metric: 'discord:members', key: 'online', value: 412 },
  ]);

  assert.deepEqual(parseDiscordInvite({ approximate_member_count: 100 }), [
    { metric: 'discord:members', key: 'total', value: 100 },
  ]);

  for (const bad of [null, [], { message: 'Unknown Invite', code: 10006 }, { approximate_member_count: -1 }]) {
    assert.deepEqual(parseDiscordInvite(bad), []);
  }
});

test('parseModsDownloads handles flat, wrapped, nested, per-mod object, and malformed shapes', () => {
  // flat id -> number
  assert.deepEqual(parseModsDownloads({ 'heroes/axe': 120, 'hud/dark': 45, 'bad/neg': -2, 'bad/str': 'x' }), [
    { metric: 'mods:downloads', key: 'total', value: 165 },
    { metric: 'mods:downloads', key: 'mods', value: 2 },
  ]);

  // wrapped with sibling metadata timestamp
  assert.deepEqual(parseModsDownloads({ updatedAt: 1_700_000_000, downloads: { a: 10, b: 20, c: 0 } }), [
    { metric: 'mods:downloads', key: 'total', value: 30 },
    { metric: 'mods:downloads', key: 'mods', value: 3 },
  ]);

  // category-nested maps
  assert.deepEqual(parseModsDownloads({ heroes: { axe: 10, lina: 25 }, map: { autumn: 5 } }), [
    { metric: 'mods:downloads', key: 'total', value: 40 },
    { metric: 'mods:downloads', key: 'mods', value: 3 },
  ]);

  // id -> object
  assert.deepEqual(parseModsDownloads({ a: { downloads: 12, name: 'A' }, b: { count: 8 } }), [
    { metric: 'mods:downloads', key: 'total', value: 20 },
    { metric: 'mods:downloads', key: 'mods', value: 2 },
  ]);

  // array of mod objects
  assert.deepEqual(parseModsDownloads([{ id: 'a', downloads: 7 }, { id: 'b', total: 3 }]), [
    { metric: 'mods:downloads', key: 'total', value: 10 },
    { metric: 'mods:downloads', key: 'mods', value: 2 },
  ]);

  for (const bad of [null, undefined, 'oops', 123, {}, [], { error: 'unavailable' }]) {
    assert.deepEqual(parseModsDownloads(bad), []);
  }
});

test('parseCloudCounts handles map, flat, snake_case, wrapped, and malformed shapes', () => {
  // map of id -> count
  assert.deepEqual(parseCloudCounts({
    likes: { 'heroes/axe': 15, 'hud/dark': 3, 'map/old': 0 },
    follows: { author1: 20, author2: 7 },
  }), [
    { metric: 'cloud:counts', key: 'likes', value: 18 },
    { metric: 'cloud:counts', key: 'likedMods', value: 2 },
    { metric: 'cloud:counts', key: 'follows', value: 27 },
  ]);

  // flat aggregated numbers
  assert.deepEqual(parseCloudCounts({ likes: 42, likedMods: 9, follows: 15 }), [
    { metric: 'cloud:counts', key: 'likes', value: 42 },
    { metric: 'cloud:counts', key: 'likedMods', value: 9 },
    { metric: 'cloud:counts', key: 'follows', value: 15 },
  ]);

  // snake_case wrapped
  assert.deepEqual(parseCloudCounts({ data: { likes: 10, liked_mods: 4, follows: 6 } }), [
    { metric: 'cloud:counts', key: 'likes', value: 10 },
    { metric: 'cloud:counts', key: 'likedMods', value: 4 },
    { metric: 'cloud:counts', key: 'follows', value: 6 },
  ]);

  // empty maps are valid zeroes
  assert.deepEqual(parseCloudCounts({ likes: {}, follows: {} }), [
    { metric: 'cloud:counts', key: 'likes', value: 0 },
    { metric: 'cloud:counts', key: 'likedMods', value: 0 },
    { metric: 'cloud:counts', key: 'follows', value: 0 },
  ]);

  for (const bad of [null, [], 'bad', { error: 'fail' }, { likes: { a: 'bad' }, follows: -1 }]) {
    assert.deepEqual(parseCloudCounts(bad), []);
  }
});

test('parseCloudPresets counts array length, wrapped arrays, or total field', () => {
  assert.deepEqual(parseCloudPresets([{ id: 1 }, { id: 2 }, { id: 3 }]), [
    { metric: 'cloud:presets', key: 'total', value: 3 },
  ]);
  assert.deepEqual(parseCloudPresets([]), [{ metric: 'cloud:presets', key: 'total', value: 0 }]);
  assert.deepEqual(parseCloudPresets({ presets: [{ id: 1 }, { id: 2 }] }), [
    { metric: 'cloud:presets', key: 'total', value: 2 },
  ]);
  assert.deepEqual(parseCloudPresets({ total: 14 }), [{ metric: 'cloud:presets', key: 'total', value: 14 }]);

  for (const bad of [null, 'bad', 5, { error: 'down' }, { total: -3 }]) {
    assert.deepEqual(parseCloudPresets(bad), []);
  }
});

test('snapshot writes all sources to daily, sends GitHub headers/token only to GitHub, and replaces on re-run', async () => {
  const db = d1();
  const seen = new Map<string, Record<string, string>>();
  let stars = 100;
  const mockFetch = async (url: string, init?: RequestInit) => {
    seen.set(url, (init?.headers || {}) as Record<string, string>);
    assert.ok(init?.signal instanceof AbortSignal, `missing AbortSignal for ${url}`);
    if (url.includes('/releases')) {
      return new Response(JSON.stringify([{ tag_name: 'v4.14.0', assets: [{ download_count: 500 }] }]));
    }
    if (url.includes('api.github.com/repos/')) {
      return new Response(JSON.stringify({ stargazers_count: stars, forks_count: 12, subscribers_count: 7, open_issues_count: 3 }));
    }
    if (url.includes('discord.com/api/v10/invites/PBvG8D9MxT')) {
      return new Response(JSON.stringify({ approximate_member_count: 900, approximate_presence_count: 210 }));
    }
    if (url.includes('downloads.json')) {
      return new Response(JSON.stringify({ 'heroes/axe': 40, 'hud/dark': 10 }));
    }
    if (url.includes('/api/counts')) {
      return new Response(JSON.stringify({ likes: { 'heroes/axe': 5, 'hud/dark': 2 }, follows: { u1: 9 } }));
    }
    if (url.includes('/api/presets')) {
      return new Response(JSON.stringify([{ id: 'p1' }, { id: 'p2' }]));
    }
    return new Response('not found', { status: 404 });
  };

  const count = await snapshot({ DB: db, GITHUB_TOKEN: 'ghp_test_token' }, '2026-12-01', { fetch: mockFetch as typeof fetch });
  assert.equal(count, 13);
  assert.deepEqual(rowsMap(db.raw, '2026-12-01'), {
    'gh:downloads/v4.14.0': 500,
    'gh:repo/stars': 100,
    'gh:repo/forks': 12,
    'gh:repo/watchers': 7,
    'gh:repo/openIssues': 3,
    'discord:members/total': 900,
    'discord:members/online': 210,
    'mods:downloads/total': 50,
    'mods:downloads/mods': 2,
    'cloud:counts/likes': 7,
    'cloud:counts/likedMods': 2,
    'cloud:counts/follows': 9,
    'cloud:presets/total': 2,
  });

  // verify User-Agent and that GITHUB_TOKEN is only sent to GitHub
  for (const [url, headers] of seen) {
    assert.equal(headers['User-Agent'], 'd2mm-report-worker');
    if (url.startsWith('https://api.github.com/')) {
      assert.equal(headers.Authorization, 'Bearer ghp_test_token');
    } else {
      assert.equal(headers.Authorization, undefined);
    }
  }

  // INSERT OR REPLACE updates existing rows cleanly without token when unset
  stars = 105;
  seen.clear();
  await snapshot({ DB: db }, '2026-12-01', { fetch: mockFetch as typeof fetch });
  assert.equal(rowsMap(db.raw, '2026-12-01')['gh:repo/stars'], 105);
  assert.equal(seen.get('https://api.github.com/repos/dota2modmanager/dota2-mod-manager')?.Authorization, undefined);
});

test('snapshot isolates source failures, HTTP errors, bad JSON, and timeouts without throwing', async () => {
  const db = d1();
  const logged: unknown[] = [];
  const origError = console.error;
  console.error = (...args: unknown[]) => { logged.push(args); };
  try {
    const mockFetch = (url: string, init?: RequestInit) => {
      if (url.includes('/releases')) return Promise.reject(new Error('network down'));
      if (url.includes('api.github.com/repos/')) return Promise.resolve(new Response('rate limit', { status: 403 }));
      if (new URL(url).hostname === 'discord.com') return Promise.resolve(new Response('not json{', { status: 200 }));
      if (url.includes('downloads.json')) {
        // hangs until aborted by timeout
        return new Promise<Response>((_, reject) => {
          init?.signal?.addEventListener('abort', () => reject(init.signal?.reason || new Error('aborted')));
        });
      }
      if (url.includes('/api/counts')) return Promise.resolve(new Response(JSON.stringify({ likes: 3, likedMods: 1, follows: 4 })));
      if (url.includes('/api/presets')) return Promise.resolve(new Response(JSON.stringify([{ id: 'p1' }])));
      return Promise.resolve(new Response('[]'));
    };

    const written = await snapshot({ DB: db }, '2026-12-02', { fetch: mockFetch as typeof fetch, timeoutMs: 150 });
    assert.equal(written, 4);
    assert.deepEqual(rowsMap(db.raw, '2026-12-02'), {
      'cloud:counts/likes': 3,
      'cloud:counts/likedMods': 1,
      'cloud:counts/follows': 4,
      'cloud:presets/total': 1,
    });
    const labels = logged.map((a) => String((a as unknown[])[0])).filter((s) => s.startsWith('snapshot '));
    assert.deepEqual(labels.sort(), [
      'snapshot discord:members:',
      'snapshot gh:downloads:',
      'snapshot gh:repo:',
      'snapshot mods:downloads:',
    ]);
  } finally {
    console.error = origError;
  }
});

test('nightly runs snapshot after rollup and re-running rollup keeps earlier snapshot rows', async () => {
  const db = d1();
  const dayMs = Date.UTC(2026, 11, 1, 12);
  const day = '2026-12-01';
  db.raw.prepare(`INSERT INTO pings (day, id, at, version, os, lang, build, beta, discord, country, mods, own, catalog, heroes, usage, addr)
    VALUES (?, ?, 0, '4.14.0', 'win32 x64', 'ru', 'installer', 0, 1, 'RU', 2, 0, '[]', '{}', '{}', 'h')`).run(day, 'a'.repeat(32));

  const okFetch = async (url: string) => {
    if (url.includes('/api/presets')) return new Response(JSON.stringify([{ id: 1 }, { id: 2 }]));
    return new Response('{}');
  };
  await nightly({ DB: db }, dayMs + 86_400_000, { fetch: okFetch });
  assert.equal(rowsMap(db.raw, day)['users/all'], 1);
  assert.equal(rowsMap(db.raw, day)['cloud:presets/total'], 2);

  // second nightly where the external source fails still keeps the earlier snapshot row and accurate fold
  const origError = console.error;
  console.error = () => {};
  try {
    await nightly({ DB: db }, dayMs + 86_400_000, { fetch: async () => new Response('err', { status: 503 }) });
  } finally {
    console.error = origError;
  }
  assert.equal(rowsMap(db.raw, day)['users/all'], 1);
  assert.equal(rowsMap(db.raw, day)['cloud:presets/total'], 2);
});
