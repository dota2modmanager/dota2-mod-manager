// The copies of the public lists and the way round a blocked workers.dev (tools/edge-worker/worker.mjs).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { COPIES, due, pass, refresh, target } from '../tools/edge-worker/worker.mjs';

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
