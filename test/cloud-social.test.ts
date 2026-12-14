/* Likes, follows and the session with the catalog's account service (src/cloud-social.ts), with the
 * service played by a server on a local port and the browser by a function that comes back to the
 * loopback page as the service would send it there. Main's catalog/social.rs tests, in TypeScript.
 */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import http from 'node:http';
import net from 'node:net';

import { createSocial, acceptBase, cleanName, cleanCounts, isHandle, loginUrl, MAX_AUTHOR, MAX_MOD_KEY } from '../src/cloud-social.ts';
import { signInError } from '../src/discord-loopback.ts';
import { normalize } from '../src/remote-config-format.ts';

const TOKEN = 'tok_0123456789abcdefghijklmnopqrstuvwxyzABCD';

const temp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'mm-social-'));

/** d2pfx-api for one session token, saying what it was asked. */
async function fakeService(token: string) {
  const asked: string[] = [];
  let likes = 0;
  const server = http.createServer((req, res) => {
    const line = `${req.method} ${req.url}`;
    asked.push(line);
    const authed = req.headers.authorization === `Bearer ${token}` && req.headers['x-d2pfx-client'] === 'app';
    const send = (status: number, body: unknown) => { res.writeHead(status, { 'content-type': 'application/json' }); res.end(JSON.stringify(body)); };
    if (line === 'GET /api/counts') return send(200, { likes: { 'heroes/Jugg/Bare': likes }, followers: { hrdq: 3 } });
    if (!authed) return send(401, { error: 'unauthorized' });
    if (line === 'GET /api/me') return send(200, { id: '123456789012345678', name: 'Bob', avatar: 'https://evil.example/x.png', frame: 'modmanager', label: 'Developer', authors: ['hrdq'], handle: 'abc0123xyz' });
    if (line === 'GET /api/social') return send(200, { likes: [], follows: ['hrdq'] });
    if (req.method === 'PUT' && req.url?.startsWith('/api/likes?mod=heroes%2FJugg%2FBare')) { likes++; return send(200, { ok: true, on: true, count: likes }); }
    if (line === 'POST /auth/logout') return send(200, { ok: true });
    return send(404, { error: 'not_found' });
  });
  await new Promise<void>((r) => server.listen(0, '127.0.0.1', r));
  const api = `http://127.0.0.1:${(server.address() as net.AddressInfo).port}`;
  return { api, asked, close: () => server.close() };
}

/** The browser: follows the login address back to the loopback page and posts what the page would. */
const browser = (answer: string) => async (url: string) => {
  const back = new URL(new URL(url).searchParams.get('return')!);
  const state = back.searchParams.get('state');
  void (async () => {
    for (let tries = 0; tries < 100; tries++) {
      try {
        await fetch(new URL('/token', back), { method: 'POST', body: `state=${state}&${answer}` });
        return;
      } catch { await new Promise((r) => setTimeout(r, 20)); }
    }
  })();
};

const freePort = async () => {
  const s = net.createServer();
  await new Promise<void>((r) => s.listen(0, '127.0.0.1', r));
  const port = (s.address() as net.AddressInfo).port;
  await new Promise((r) => s.close(r));
  return port;
};

test('the browser goes to the service and comes back to the loopback with the state', () => {
  assert.equal(loginUrl('https://api.example.dev', 'ab12', 53174),
    'https://api.example.dev/auth/login?return=http%3A%2F%2F127.0.0.1%3A53174%2Fcallback%3Fstate%3Dab12');
});

test('a test address is https or this machine', () => {
  assert.equal(acceptBase('https://api.example.dev'), 'https://api.example.dev');
  assert.equal(acceptBase('https://api.example.dev/'), 'https://api.example.dev');
  assert.equal(acceptBase('http://127.0.0.1:8799'), 'http://127.0.0.1:8799');
  assert.equal(acceptBase('http://localhost:8799/'), 'http://localhost:8799');
  assert.equal(acceptBase('http://[::1]:8799'), 'http://[::1]:8799');
  for (const bad of ['http://example.com', 'http://127.0.0.1.example.com', 'ftp://127.0.0.1', 'https://u:p@example.com', 'https://example.com/x?y=1', 'not a url']) {
    assert.equal(acceptBase(bad), null, bad);
  }
  assert.ok(isHandle('abc0123xyz'));
  assert.ok(!isHandle('ABC0123xyz') && !isHandle('abc'));
});

test('names and counts are what the service writes', () => {
  assert.equal(cleanName('  heroes/Juggernaut/Bare  ', MAX_MOD_KEY), 'heroes/Juggernaut/Bare');
  assert.equal(cleanName('a\nb', MAX_AUTHOR), null);
  assert.equal(cleanName('й'.repeat(65), MAX_AUTHOR), null);
  assert.equal(cleanName('й'.repeat(64), MAX_AUTHOR)?.length, 64);
  assert.deepEqual(cleanCounts({ a: 2, b: -1, c: 'x' }), { a: 2 });
});

test('the signed config names the service by a bare https origin only', () => {
  const cloud = (v: unknown) => normalize({ cloud: v }).cloud;
  assert.deepEqual(cloud({ api: 'https://d2pfx-api.example.workers.dev/' }), { api: 'https://d2pfx-api.example.workers.dev' });
  for (const bad of [null, 'https://x.dev', { api: 'http://x.dev' }, { api: 'https://x.dev/path' }, { api: 'https://u@x.dev' }, { api: 'https://x.dev?q=1' }]) {
    assert.equal(cloud(bad), null, JSON.stringify(bad));
  }
  assert.equal(normalize([]).cloud, null);
});

test('without the service nothing is asked and nothing is on', async () => {
  const dir = temp();
  const s = createSocial({ userData: dir });
  assert.equal((await s.snapshot(null)).enabled, false);
  assert.ok(!s.signedIn());
  fs.writeFileSync(path.join(dir, 'cloud-session'), 'not a token');
  assert.ok(!s.signedIn(), 'a file that is not a token is no session');
  fs.writeFileSync(path.join(dir, 'cloud-session'), 'b'.repeat(43));
  assert.ok(s.signedIn());
  await s.signOut(null);
  assert.ok(!fs.existsSync(path.join(dir, 'cloud-session')));
});

test('signing in keeps the service session, and a like counts at once', async () => {
  const svc = await fakeService(TOKEN);
  const dir = temp();
  try {
    const s = createSocial({ userData: dir });
    const account = await s.signIn(svc.api, browser(`d2pfx_token=${TOKEN}`), { port: await freePort(), timeoutMs: 10_000 });
    assert.equal(account.id, '123456789012345678');
    assert.equal(account.username, 'Bob');
    assert.equal(account.label, 'Developer');
    assert.deepEqual(account.authors, ['hrdq']);
    assert.equal(account.handle, 'abc0123xyz');
    assert.equal(account.avatar, null, "a picture off Discord's CDN only");
    assert.ok(s.signedIn());

    let snap = await s.snapshot(svc.api);
    assert.deepEqual(snap.follows, ['hrdq']);
    assert.equal(snap.counts.followers.hrdq, 3);

    assert.equal((await s.mark(svc.api, 'like', 'heroes/Jugg/Bare', true)).count, 1);
    snap = await s.snapshot(svc.api);
    assert.deepEqual(snap.likes, ['heroes/Jugg/Bare']);
    assert.equal(snap.counts.likes['heroes/Jugg/Bare'], 1, 'the count after the like, not a minute later');

    await s.signOut(svc.api);
    assert.ok(!s.signedIn());
    assert.ok(svc.asked.includes('POST /auth/logout'));
  } finally { svc.close(); }
});

test('a refused sign-in says why and keeps nothing', async () => {
  const svc = await fakeService(TOKEN);
  const dir = temp();
  try {
    const s = createSocial({ userData: dir });
    await assert.rejects(s.signIn(svc.api, browser('d2pfx_auth=error&d2pfx_err=not_member'), { port: await freePort(), timeoutMs: 10_000 }),
      { message: signInError('not_member') });
    assert.ok(!s.signedIn());
  } finally { svc.close(); }
});

test('a session the service ended is dropped', async () => {
  const svc = await fakeService(TOKEN);
  const dir = temp();
  try {
    fs.writeFileSync(path.join(dir, 'cloud-session'), 'x'.repeat(43));
    const s = createSocial({ userData: dir });
    await assert.rejects(s.mark(svc.api, 'follow', 'hrdq', true));
    assert.ok(!s.signedIn());
  } finally { svc.close(); }
});
