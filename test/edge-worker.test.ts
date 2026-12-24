// The copies of the public lists and the way round a blocked workers.dev (tools/edge-worker/worker.mjs).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { account, COPIES, due, pass, refresh, target } from '../tools/edge-worker/worker.mjs';

const GOOD: Record<string, unknown> = {
  counts: { likes: { 'heroes/A': 2 }, followers: {} },
  presets: { presets: [{ id: 'a' }] },
  authors: { authors: ['A'] },
  'badge-events': { events: [] },
  downloads: { 'heroes/A': 5 },
  road: { downloads: 7, feed: [] },
};
const nameOf = (url: string) => COPIES.find((c) => c.url === url)!.name;

function bucket() {
  const files = new Map<string, { text: string; meta: { httpMetadata: { cacheControl: string } } }>();
  return { files, put: async (k: string, text: string, meta: never) => { files.set(k, { text, meta }); } };
}

test('a good answer is copied; a refusal, an error body or an empty list leaves the last copy alone', async () => {
  const CDN = bucket();
  const all = await refresh({ CDN }, 0, (async (url: string) => Response.json(GOOD[nameOf(url)])) as never);
  assert.deepEqual(all.sort(), COPIES.map((c) => c.name).sort());
  const before = CDN.files.get('live/counts.bin')!.text;
  const bad = [
    () => Response.json({ error: 'internal_error' }, { status: 500 }),
    () => new Response('error code: 1027', { status: 429 }),
    () => Response.json({ error: 'internal_error' }),
    () => Response.json({ likes: {}, followers: {}, presets: [] }),
    () => new Response('<html>'),
  ];
  const err = console.error;
  console.error = () => {};
  try {
    for (const answer of bad) {
      const wrote = await refresh({ CDN }, 0, (async (url: string) => (nameOf(url) === 'road' ? Response.json(GOOD.road) : answer())) as never);
      assert.ok(!wrote.includes('counts') && !wrote.includes('presets'), String(wrote));
      assert.ok(wrote.includes('road'), 'one that fails does not hold the others');
    }
  } finally {
    console.error = err;
  }
  assert.equal(CDN.files.get('live/counts.bin')!.text, before);
});

test('the upstreams are asked a few hundred times a day, however many people read the copies', () => {
  const asked: Record<string, number> = {};
  for (let min = 0; min < 24 * 60; min += 2) for (const c of due(min * 60_000)) asked[c.name] = (asked[c.name] || 0) + 1;
  assert.equal(asked.counts, 144);
  assert.equal(asked.road, 720);
});

test('only the known calls of the four services are passed on', () => {
  const to = (p: string) => target(new URL(`https://edge.example${p}`));
  assert.equal(to('/account/api/likes?mod=a%2Fb'), 'https://d2pfx-api.hrdq.workers.dev/api/likes?mod=a%2Fb');
  assert.equal(to('/counter/hit'), 'https://d2pfx-counter.hrdqfck.workers.dev/hit');
  for (const p of ['/', '/account', '/account/auth/login', '/other/api/x', '/constructor/api/x', '/https://evil.example/', '/upload/../x']) {
    assert.equal(to(p), null, p);
  }
});

test('a call goes through with its session and its body, and nothing that names the sender', async () => {
  let seen: { url: string; init: RequestInit } | undefined;
  const up = (async (url: string, init: RequestInit) => { seen = { url, init }; return Response.json({ ok: true }, { status: 201, headers: { 'Set-Cookie': 'a=b' } }); }) as never;
  const req = (h: Record<string, string>) => new Request('https://edge.example/account/api/presets', {
    method: 'POST', body: '{}', headers: { Authorization: 'Bearer t', 'X-D2PFX-Client': 'app', 'CF-Connecting-IP': '1.2.3.4', Cookie: 'c=d', ...h },
  });
  const res = await pass(req({}), up);
  assert.equal(res.status, 201);
  assert.equal(res.headers.get('Set-Cookie'), null);
  const sent = seen!.init.headers as Headers;
  assert.equal(sent.get('Authorization'), 'Bearer t');
  assert.equal(sent.get('CF-Connecting-IP'), null);
  assert.equal(sent.get('Cookie'), null);
  assert.equal((await pass(req({ Origin: 'https://site.example' }), up)).status, 404);
});

const OLD = 'https://api.dota2modmanager.com';
const kept = (files: Record<string, string>) => ({ CDN: { get: async (k: string) => (k in files ? { body: files[k] } : null) } });

test('a copy before 6.3.1 signs in at the service itself and reads the presets from the bucket', async () => {
  const never = (async () => assert.fail('the service was asked')) as never;
  const login = await account(new Request(`${OLD}/auth/login?return=http%3A%2F%2F127.0.0.1%3A53174%2Fcallback%3Fstate%3Dx`), kept({}), never);
  assert.equal(login.status, 302);
  assert.equal(login.headers.get('location'), 'https://d2pfx-api.hrdq.workers.dev/auth/login?return=http%3A%2F%2F127.0.0.1%3A53174%2Fcallback%3Fstate%3Dx');
  const presets = await account(new Request(`${OLD}/api/presets`), kept({ 'live/presets.bin': '{"presets":[1]}' }), never);
  assert.deepEqual(await presets.json(), { presets: [1] });
});

test('what belongs to one person goes on to the service with the session', async () => {
  const seen: string[] = [];
  const service = (async (to: string, init: { method: string; headers: Headers }) => {
    seen.push(`${init.method} ${to} ${init.headers.get('authorization')}`);
    return Response.json({ ok: true });
  }) as never;
  const h = { Authorization: 'Bearer t' };
  await account(new Request(`${OLD}/api/social`, { headers: h }), kept({}), service);
  await account(new Request(`${OLD}/api/likes?mod=a%2Fb`, { method: 'PUT', headers: h }), kept({}), service);
  await account(new Request(`${OLD}/api/presets`, { method: 'POST', headers: h }), kept({ 'live/presets.bin': '{}' }), service);
  assert.deepEqual(seen, [
    'GET https://d2pfx-api.hrdq.workers.dev/api/social Bearer t',
    'PUT https://d2pfx-api.hrdq.workers.dev/api/likes?mod=a%2Fb Bearer t',
    'POST https://d2pfx-api.hrdq.workers.dev/api/presets Bearer t',
  ]);
});

test('no route puts a Worker in front of the counts and the authors', () => {
  const text = fs.readFileSync(new URL('../tools/edge-worker/wrangler.jsonc', import.meta.url), 'utf8');
  const routes = [...text.matchAll(/"pattern": "api\.dota2modmanager\.com(\/[^"]*)"/g)].map((m) => m[1]);
  const worker = (p: string) => routes.some((r) => (r.endsWith('*') ? p.startsWith(r.slice(0, -1)) : p === r));
  for (const p of ['/api/counts', '/api/authors']) assert.equal(worker(p), false, p);
  for (const p of ['/auth/login', '/auth/logout', '/api/me', '/api/social', '/api/likes?mod=a', '/api/follows?author=a', '/api/people?author=a',
    '/api/people/me', '/api/presets', '/api/presets/mine', '/api/badges/events', '/api/authors/mine', '/api/authors/claim?name=a']) assert.equal(worker(p), true, p);
});
