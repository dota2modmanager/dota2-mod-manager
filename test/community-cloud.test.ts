/* The community presets as published on the account service (src/community-presets.ts): main's
 * presets/community_presets.rs and owner_community.rs tests, in TypeScript. The window's own search
 * and sorts are test/community-presets.test.ts.
 */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { normalizeList, normalizeMine, createCommunityPresets, said } from '../src/community-presets.ts';
import { encodePresetLink } from '../src/preset-link.ts';
import http from 'node:http';
import type net from 'node:net';
import { registerAgainst } from './helpers/fake-electron.ts';
import { registerCommunityIpc } from '../src/ipc-community.ts';
import { Refused, createSocial } from '../src/cloud-social.ts';

function entry(id: string, name: string): Record<string, unknown> {
  const link = encodePresetLink({ name, author: '', mods: [{ categoryId: 'heroes', name: 'Some Mod' }, { categoryId: 'terrains', name: 'Flat' }] as never });
  return { id, name, about: 'two mods', code: link.code, author: 'Alice', created: 1_795_000_000, updated: 1_795_000_100, likes: 3, dislikes: 1 };
}

test('a preset is read out of its code, and a broken one is dropped', () => {
  const list = normalizeList({ presets: [
    entry('aaaaaaaaaaaa', 'Build'), { ...entry('bbbbbbbbbbbb', 'Broken'), code: 'not-a-code!' }, entry('aaaaaaaaaaaa', 'Twice'), entry('short', 'Bad id'),
    { id: 'cccccccccccc' },
  ], at: 1 });
  assert.equal(list.length, 1);
  const p = list[0];
  assert.deepEqual([p.id, p.name, p.author], ['aaaaaaaaaaaa', 'Build', 'Alice']);
  assert.deepEqual([p.likes, p.dislikes, p.created], [3, 1, 1_795_000_000]);
  assert.equal(p.mods.length, 2);
  assert.equal((p.mods[0] as { categoryId: string }).categoryId, 'heroes');
  assert.deepEqual(normalizeList({ error: 'x' }), []);
});

test('mine keeps only ids and real votes', () => {
  const m = normalizeMine({
    presets: ['aaaaaaaaaaaa', 'nope', 5],
    votes: { bbbbbbbbbbbb: 1, cccccccccccc: -1, dddddddddddd: 7, x: 1 },
    canPublish: true, moderator: 'yes',
  });
  assert.deepEqual(m.presets, ['aaaaaaaaaaaa']);
  assert.deepEqual(m.votes, { bbbbbbbbbbbb: 1, cccccccccccc: -1 });
  assert.deepEqual([m.canPublish, m.moderator], [true, false]);
});

test('the list kept on disk is read back, and follows votes and take-downs', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-community-'));
  fs.writeFileSync(path.join(dir, 'community-presets.json'), JSON.stringify({ presets: [entry('aaaaaaaaaaaa', 'One'), entry('bbbbbbbbbbbb', 'Two')] }));
  const c = createCommunityPresets({ userData: dir });
  assert.equal(c.list().length, 2);
  c.setMine(normalizeMine({ presets: ['aaaaaaaaaaaa'], votes: {} }));
  c.counted('bbbbbbbbbbbb', 9, 2);
  c.voted('bbbbbbbbbbbb', 1);
  assert.equal(c.get('bbbbbbbbbbbb')?.likes, 9);
  assert.equal(c.mine()?.votes.bbbbbbbbbbbb, 1);
  c.forget('aaaaaaaaaaaa');
  assert.equal(c.list().length, 1);
  assert.deepEqual(c.mine()?.presets, []);
  c.published('cccccccccccc');
  assert.deepEqual(c.mine()?.presets, ['cccccccccccc']);
});

test("the service's refusals are said for people", () => {
  const r = (code: string) => new Refused('general', 403, code);
  assert.match(said(r('account_too_new')), /Discord/);
  assert.notEqual(said(r('own_preset')), said(r('not_your_preset')));
  assert.equal(said(r('something_new')), 'general');
  assert.equal(said(new Refused('offline')), 'offline');
});

/* The channels over a fake account service. */

const TOKEN = 'tok_0123456789abcdefghijklmnopqrstuvwxyzABCD';

test('publishing, voting and taking down go through the session, and the presets remember it', async () => {
  const asked: string[] = [];
  const bodies: Record<string, unknown> = {};
  const server = http.createServer((req, res) => {
    let raw = '';
    req.on('data', (c) => { raw += c; });
    req.on('end', () => {
      const line = `${req.method} ${req.url}`;
      asked.push(line);
      if (raw) bodies[line] = JSON.parse(raw);
      const send = (status: number, body: unknown) => { res.writeHead(status, { 'content-type': 'application/json' }); res.end(JSON.stringify(body)); };
      if (line === 'GET /api/presets') return send(200, { presets: [entry('bbbbbbbbbbbb', 'Theirs')] });
      if (req.headers.authorization !== `Bearer ${TOKEN}`) return send(401, { error: 'unauthorized' });
      if (line === 'GET /api/presets/mine') return send(200, { presets: [], votes: {}, canPublish: true });
      if (line === 'POST /api/presets') return send(200, { id: 'aaaaaaaaaaaa' });
      if (line === 'PUT /api/presets/bbbbbbbbbbbb/vote?value=1') return send(200, { vote: 1, likes: 4, dislikes: 1 });
      if (line === 'PUT /api/presets/aaaaaaaaaaaa/vote?value=1') return send(403, { error: 'own_preset' });
      if (line === 'DELETE /api/presets/aaaaaaaaaaaa') return send(200, { ok: true });
      return send(404, { error: 'not_found' });
    });
  });
  await new Promise<void>((r) => server.listen(0, '127.0.0.1', r));
  const api = `http://127.0.0.1:${(server.address() as net.AddressInfo).port}`;
  try {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-community-'));
    fs.writeFileSync(path.join(dir, 'cloud-session'), TOKEN);
    const presetsKept = [{ id: 'own-1', name: '  My build  ', updatedAt: 1, mods: [] } as Record<string, unknown>];
    const library = {
      listPresets: () => presetsKept,
      getPreset: (id: string) => presetsKept.find((p) => p.id === id) ?? null,
      updatePreset: (id: string, fields: Record<string, unknown>) => { const p = presetsKept.find((x) => x.id === id)!; Object.assign(p, fields); return p; },
    };
    const presets = { presetShareLink: async () => ({ ok: true, code: 'CODE', web: '', direct: '', count: 2, skipped: 1 }) };
    const ch = registerAgainst(() => registerCommunityIpc({
      social: createSocial({ userData: dir, configApi: () => api }), library, presets, diag: () => {}, settings: { get: () => null },
    } as never), { app: { getPath: () => dir } });

    const listed = await ch.get('community:list')!({}, true);
    assert.deepEqual([listed.enabled, listed.signedIn, listed.canPublish, listed.presets.length], [true, true, true, 1]);

    const published = await ch.get('community:publish')!({}, 'own-1', 'for fun');
    assert.deepEqual(published, { ok: true, id: 'aaaaaaaaaaaa', count: 2, skipped: 1 });
    assert.deepEqual(bodies['POST /api/presets'], { name: 'My build', about: 'for fun', code: 'CODE' });
    assert.equal((presetsKept[0].source as { published: string }).published, 'aaaaaaaaaaaa');

    assert.deepEqual(await ch.get('community:vote')!({}, 'bbbbbbbbbbbb', 1), { ok: true, vote: 1, likes: 4, dislikes: 1 });
    const again = await ch.get('community:list')!({}, false);
    assert.deepEqual([again.presets[0].vote, again.presets[0].likes], [1, 4], 'the vote shows before the next refresh');
    assert.deepEqual(await ch.get('community:vote')!({}, 'aaaaaaaaaaaa', 1), { error: said(new Refused('', 403, 'own_preset')) });

    assert.deepEqual(await ch.get('community:unpublish')!({}, 'aaaaaaaaaaaa'), { ok: true });
    assert.equal((presetsKept[0].source as { published?: string }).published, undefined);
    assert.deepEqual(await ch.get('community:take')!({}, 'zzzzzzzzzzzz'), { error: said(new Refused('', 404, 'no_such_preset')) });
  } finally { server.close(); }
});
