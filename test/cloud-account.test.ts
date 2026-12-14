/* The account's channels beyond likes and follows (src/cloud-account.ts): main's owner_account.rs
 * tests, and the channels run against a fake account service and report worker on local ports.
 */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import http from 'node:http';
import type net from 'node:net';

import { grantBody, levelBody, revokePath, readAnswer, claimBody, createAccount } from '../src/cloud-account.ts';
import { createSocial, Refused } from '../src/cloud-social.ts';

const TOKEN = 'tok_0123456789abcdefghijklmnopqrstuvwxyzABCD';
const temp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'mm-account-'));

test('a grant carries its targets, and a level only when there is one', () => {
  const who = { ids: [], handles: ['abc'], authors: ['A B'] };
  assert.deepEqual(grantBody('verified', who, null), { event: 'verified', handles: ['abc'], authors: ['A B'] });
  assert.equal(grantBody('x', who, 2).tier, 2);
  assert.equal(levelBody('reach', 0, who).tier, 0);
});

test('a revoke names its person in the address', () => {
  assert.equal(revokePath('verified', { handle: 'abc' }), 'api/badges/grant?event=verified&handle=abc');
  assert.ok(revokePath('verified', { author: 'A B' }).includes('&author=A+B'));
});

test("the service's refusal keeps its code", () => {
  assert.throws(() => readAnswer(403, Buffer.from('{"error":"not_a_moderator"}')), (e: unknown) => e instanceof Refused && e.status === 403 && e.code === 'not_a_moderator');
  assert.deepEqual(readAnswer(200, Buffer.from('{"ok":true}')), { ok: true });
  assert.throws(() => readAnswer(500, Buffer.from('oops')), (e: unknown) => e instanceof Refused && e.code === '');
});

test('the claim carries the event, the key and the install', () => {
  assert.deepEqual(claimBody('k1', 'abc'), { event: 'halloween-2026', key: 'k1', install: 'abc' });
});

/** One server playing both the account service and the report worker. */
async function fakeCloud({ show = true } = {}) {
  const asked: string[] = [];
  const bodies: Record<string, unknown> = {};
  let claims = 0;
  const server = http.createServer((req, res) => {
    let raw = '';
    req.on('data', (c) => { raw += c; });
    req.on('end', () => {
      const line = `${req.method} ${req.url}`;
      asked.push(line);
      if (raw) bodies[line] = JSON.parse(raw);
      const send = (status: number, body: unknown, type = 'application/json') => {
        res.writeHead(status, { 'content-type': type });
        res.end(Buffer.isBuffer(body) ? body : JSON.stringify(body));
      };
      const authed = req.headers.authorization === `Bearer ${TOKEN}`;
      if (line === 'GET /api/authors') return send(200, { authors: ['Harlord'] });
      if (line === 'GET /api/people/abc0123xyz') return send(200, { profile: { handle: 'abc0123xyz', avatar: '/api/people/abc0123xyz/avatar' } });
      if (line === 'GET /api/people/abc0123xyz/avatar') return send(200, Buffer.from('PNG!'), 'image/png');
      if (line === 'GET /api/people?author=Somebody+Else') return send(200, { profile: { handle: 'zzz0123xyz', avatar: 'https://evil.example/x.png' } });
      if (req.url?.startsWith('/profile-stats')) {
        if (req.headers.authorization !== 'Bearer statskey') return send(401, { error: 'unauthorized' });
        return send(200, { ok: true });
      }
      if (!authed) return send(401, { error: 'unauthorized' });
      if (line === 'GET /api/people/me') return send(200, { choice: { visibility: 'public', show: { stats: show } }, statsKey: 'statskey', statsId: '0123456789abcdef01234567' });
      if (line === 'POST /api/badges/claim') return ++claims === 1 ? send(409, { error: 'proof_used' }) : send(200, { ok: true });
      if (line === 'POST /api/authors/claim') return send(403, { error: 'name_taken' });
      return send(404, { error: 'not_found' });
    });
  });
  await new Promise<void>((r) => server.listen(0, '127.0.0.1', r));
  const base = `http://127.0.0.1:${(server.address() as net.AddressInfo).port}`;
  return { base, asked, bodies, close: () => server.close() };
}

function stand(base: string, { settings = {} as Record<string, unknown>, signedIn = true } = {}) {
  const dir = temp();
  if (signedIn) fs.writeFileSync(path.join(dir, 'cloud-session'), TOKEN);
  process.env.MM_PROFILE_STATS_URL = base;
  const social = createSocial({ userData: dir, configApi: () => base });
  const account = createAccount({
    social, userData: dir, settings: { get: (k) => settings[k] },
    usage: { snapshot: () => ({ playedHours: 12.345, installs: 7.4 }) },
  });
  return { dir, account };
}

test('a person by handle comes with their picture as a data URI; one off the service gets none', async () => {
  const cloud = await fakeCloud();
  try {
    const { account } = stand(cloud.base, { signedIn: false });
    const me = await account.handle('people:get', ['abc0123xyz']) as { profile: { avatar: string } };
    assert.equal(me.profile.avatar, `data:image/png;base64,${Buffer.from('PNG!').toString('base64')}`);
    const other = await account.handle('people:get', ['Somebody Else']) as { profile: { avatar: unknown } };
    assert.equal(other.profile.avatar, null);
    assert.deepEqual(await account.handle('authors:list', []), { authors: ['Harlord'] }, 'a public list needs no session');
  } finally { cloud.close(); }
});

test("a refusal says the service's code; without a session nothing is sent", async () => {
  const cloud = await fakeCloud();
  try {
    const signed = stand(cloud.base);
    assert.deepEqual(await signed.account.handle('authors:claim', ['Harlord']), { error: 'The catalog service answered 403 name_taken', code: 'name_taken' });
    const out = stand(cloud.base, { signedIn: false });
    const r = await out.account.handle('authors:mine', []) as { error: string; code: unknown };
    assert.equal(r.code, null);
    assert.ok(!cloud.asked.includes('GET /api/authors/mine'));
  } finally { cloud.close(); }
});

test('the pumpkin badge is asked once a run, and a proof already used is not asked again', async () => {
  const cloud = await fakeCloud();
  try {
    const none = stand(cloud.base);
    assert.deepEqual(await none.account.handle('badges:claimPumpkin', []), { skipped: true }, 'no key, nothing to claim');
    const { account } = stand(cloud.base, { settings: { bloodKey: 'K7QX-M2PA', pumpkinInstall: 'abc' } });
    assert.equal((await account.handle('badges:claimPumpkin', []) as { code: string }).code, 'proof_used');
    assert.deepEqual(await account.handle('badges:claimPumpkin', []), { skipped: true });
    assert.deepEqual(cloud.bodies['POST /api/badges/claim'], { event: 'halloween-2026', key: 'K7QX-M2PA', install: 'abc' });
    assert.equal(cloud.asked.filter((l) => l === 'POST /api/badges/claim').length, 1);
  } finally { cloud.close(); }
});

test('the numbers go up when shown, at most every half hour unless asked, and come down once when hidden', async () => {
  const shown = await fakeCloud();
  const hidden = await fakeCloud({ show: false });
  try {
    const { dir, account } = stand(shown.base);
    assert.equal((await account.handle('profile:syncStats', []) as { status: string }).status, 'pushed');
    const sent = shown.bodies['PUT /profile-stats'] as { device: string; hours: number; installed: number };
    assert.deepEqual([sent.hours, sent.installed], [12.3, 7]);
    assert.match(sent.device, /^[0-9a-f]{32}$/);
    assert.equal(fs.readFileSync(path.join(dir, 'profile-device'), 'utf8'), sent.device, 'one id per install, kept');
    assert.equal((await account.handle('profile:syncStats', []) as { status: string }).status, 'skipped');
    assert.equal((await account.handle('profile:syncStats', [true]) as { status: string }).status, 'pushed');

    // the same machine, the person now hides them
    process.env.MM_PROFILE_STATS_URL = hidden.base;
    const social = createSocial({ userData: dir, configApi: () => hidden.base });
    const later = createAccount({ social, userData: dir, settings: { get: () => null }, usage: { snapshot: () => ({ playedHours: 0, installs: 0 }) } });
    assert.equal((await later.handle('profile:syncStats', []) as { status: string }).status, 'removed');
    assert.ok(hidden.asked.includes('DELETE /profile-stats'));
    assert.equal((await later.handle('profile:syncStats', []) as { status: string }).status, 'skipped');
  } finally { shown.close(); hidden.close(); delete process.env.MM_PROFILE_STATS_URL; }
});

test('the numbers of a profile are read by its id, and anything else is nothing', async () => {
  const { account } = stand('http://127.0.0.1:1');
  assert.equal(await account.handle('profile:readStats', ['../../etc/passwd']), null);
  delete process.env.MM_PROFILE_STATS_URL;
});
