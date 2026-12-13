/* The event (src/event-api.ts, src/event-rewards.ts): main's event_gift, event_road, event_game and
 * event_rewards tests, the Worker stood in for, and a reward's archive fetched from a local host to
 * the manifest's own hash. */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import http from 'node:http';
import crypto from 'node:crypto';
import type net from 'node:net';

import { act, hit, redeem, road, state, type Direct } from '../src/event-api.ts';
import { createEventRewards, fetchReward, installReward, parse, type Reward } from '../src/event-rewards.ts';
import type { LibRecord } from '../src/types.ts';
import { downloadFile } from '../src/net-download.ts';

/** A stand-in Worker: every call kept, the answer picked by the call. */
function worker(answer: (url: string, body: string) => [number, unknown] | Error) {
  const calls: { url: string; method?: string; headers: Record<string, string>; body: string }[] = [];
  const fn: Direct = async (url, req = {}) => {
    const body = typeof req.body === 'string' ? req.body : '';
    calls.push({ url, method: req.method, headers: req.headers ?? {}, body });
    const a = answer(url, body);
    if (a instanceof Error) throw a;
    return { status: a[0], type: null, body: Buffer.from(typeof a[1] === 'string' ? a[1] : JSON.stringify(a[1])) };
  };
  return { fn, calls };
}

const KEY = 'ABCDEFGHJKLMNPQR';
const okIf = (_url: string, body: string): [number, unknown] => (JSON.parse(body).key === KEY ? [200, { ok: true, reward: 'gift' }] : [404, { error: 'not_found' }]);

test('a gift key is read through case, dashes, layout and look-alikes, and goes up as the app', async () => {
  const w = worker(okIf);
  for (const typed of ['abcd-efgh-jklm-npqr', KEY, 'фисв-уапр-олдь-тзйк', 'АВСD-ЕFGН-JКLM-NРQR']) {
    assert.deepEqual(await redeem(w.fn, 'https://api.test', 'sess', 'tok', typed), { ok: true, reward: 'gift' }, typed);
  }
  const h = w.calls[0].headers;
  assert.equal(h.Authorization, 'Bearer sess');
  assert.equal(h['X-App-Token'], 'tok');
  assert.equal(h['X-D2PFX-Client'], 'app');
  assert.ok(!('Origin' in h));
});

test('without a session or a build token, or with an empty or wrong key, nothing is asked', async () => {
  const w = worker(okIf);
  assert.deepEqual(await redeem(w.fn, 'x', null, 'tok', KEY), { error: 'signin' });
  assert.deepEqual(await redeem(w.fn, 'x', 'sess', null, KEY), { error: 'notoken' });
  assert.deepEqual(await redeem(w.fn, 'x', 's', 't', '  '), { error: 'empty' });
  assert.deepEqual(await redeem(w.fn, 'x', 's', 't', 'short'), { error: 'wrong' });
  assert.equal(w.calls.length, 0);
});

test('the Worker’s refusals of a key keep their meaning', async () => {
  const once = async (a: [number, unknown] | Error) => redeem(worker(() => a).fn, 'x', 's', 't', KEY);
  assert.deepEqual(await once([404, { error: 'not_found' }]), { error: 'wrong' });
  assert.deepEqual(await once([409, { error: 'already' }]), { error: 'already' });
  assert.deepEqual(await once([409, { error: 'taken' }]), { error: 'taken' });
  assert.deepEqual(await once([401, { error: 'unauthorized' }]), { error: 'signin' });
  assert.equal((await once([503, {}])).error, 'offline');
  assert.equal((await once(new Error('refused'))).error, 'offline');
});

test('the road is read, its feed kept short and named; a broken one is an error, not a zero', async () => {
  const feed = [{ n: 'Ann', m: 'x'.repeat(300), c: 'heroes', t: 5 }, { n: 'No time', m: 'y' }, ...Array.from({ length: 60 }, (_, i) => ({ n: `p${i}`, m: 'm', t: i }))];
  const w = worker(() => [200, { downloads: 41.7, feed, startsAt: '2026-12-20', endsAt: '2027-01-10' }]);
  const r = await road(w.fn, 'https://api.test');
  assert.equal(w.calls[0].url, 'https://api.test/event/downloads');
  assert.equal(r.downloads, 41);
  const items = r.feed as { who: string; title: string; cat: string; at: number }[];
  assert.deepEqual(items[0], { who: 'Ann', title: 'x'.repeat(120), cat: 'heroes', at: 5 });
  assert.equal(items.length, 49, 'fifty looked at, the one without a time dropped');
  assert.equal(r.startsAt, '2026-12-20');
  assert.deepEqual(await road(worker(() => [200, { downloads: -1 }]).fn, 'x'), { error: 'broken' });
  assert.equal((await road(worker(() => [500, '']).fn, 'x')).error, 'offline');
});

test('a download goes up as the app with the session, and not without one', async () => {
  const w = worker(() => [200, { counted: true, downloads: 42 }]);
  assert.deepEqual(await hit(w.fn, 'https://api.test', 'sess', 'tok', ' heroes/Pudge Red '), { ok: true, counted: true, downloads: 42 });
  assert.equal(w.calls[0].url, 'https://api.test/event/download');
  assert.deepEqual(JSON.parse(w.calls[0].body), { modKey: 'heroes/Pudge Red' });
  assert.equal(w.calls[0].headers['X-App-Token'], 'tok');
  assert.deepEqual(await hit(w.fn, 'x', null, 'tok', 'k'), { error: 'signin' });
  assert.deepEqual(await hit(w.fn, 'x', 's', null, 'k'), { error: 'notoken' });
  assert.deepEqual(await hit(w.fn, 'x', 's', 't', ' '), { error: 'bad' });
  assert.equal(w.calls.length, 1);
  assert.deepEqual(await hit(worker(() => [429, {}]).fn, 'x', 's', 't', 'k'), { error: 'slow' });
});

test('the game’s state is read, with the session only when there is one', async () => {
  const w = worker(() => [200, { sides: [1, 2] }]);
  assert.deepEqual(await state(w.fn, 'https://api.test', null), { sides: [1, 2], ok: true });
  assert.ok(!('Authorization' in w.calls[0].headers));
  await state(w.fn, 'https://api.test', 'sess');
  assert.equal(w.calls[1].headers.Authorization, 'Bearer sess');
  assert.equal(w.calls[1].url, 'https://api.test/api/event/state');
  assert.deepEqual(await state(worker(() => [200, '[1]']).fn, 'x', null), { error: 'broken' });
});

test('a move goes up as the app, a refusal keeps its code, and a bad move is not sent', async () => {
  const w = worker((url) => (url.endsWith('/side') ? [200, { side: 'radiant' }] : [409, { error: 'side_chosen' }]));
  assert.deepEqual(await act(w.fn, 'https://api.test', 'sess', null, 'side', { side: 'radiant' }), { side: 'radiant', ok: true });
  assert.ok(!('X-App-Token' in w.calls[0].headers), 'a build without a token still moves');
  assert.deepEqual(await act(w.fn, 'https://api.test', 'sess', 'tok', 'vote', { item: 1 }), { error: 'side_chosen', status: 409 });
  const sent = w.calls.length;
  assert.deepEqual(await act(w.fn, 'x', 'sess', 'tok', 'cheat', {}), { error: 'bad' });
  assert.deepEqual(await act(w.fn, 'x', 'sess', 'tok', 'side', [1]), { error: 'bad' });
  assert.deepEqual(await act(w.fn, 'x', 'sess', 'tok', 'side', { pad: 'x'.repeat(3000) }), { error: 'bad' });
  assert.deepEqual(await act(w.fn, 'x', null, 'tok', 'side', {}), { error: 'signin' });
  assert.equal(w.calls.length, sent);
  assert.deepEqual(await act(worker(() => [429, {}]).fn, 'x', 's', 't', 'watch', {}), { error: 'slow' });
  assert.equal((await act(worker(() => [500, { error: 'Not A Code' }]).fn, 'x', 's', 't', 'watch', {})).error, 'offline');
});

const GOOD = 'https://cdn.dota2modmanager.com/events/winter/reward-one.zip';
const SHA = 'a'.repeat(64);

test('a manifest keeps only entries on the project’s own events host', () => {
  const entries = parse(JSON.stringify({ mods: [
    { id: 'a', name: { en: 'A', ru: 'А' }, kind: 'wards', slot: '5000', file: GOOD, preview: 'https://cdn.dota2modmanager.com/events/winter/a.webp', size: 3, sha256: SHA },
    { id: 'b', name: { en: 'B' }, kind: 'wards', file: 'https://cdn.dota2modmanager.com.evil/events/x.zip', size: 3, sha256: SHA },
    { id: 'c', name: { en: 'C' }, kind: 'wards', file: 'https://cdn.dota2modmanager.com/assets/x.zip', size: 3, sha256: SHA },
    { id: 'd', name: { en: 'D' }, kind: 'wards', file: 'https://evil@cdn.dota2modmanager.com/events/x.zip', size: 3, sha256: SHA },
    { id: 'e', name: { en: 'E' }, kind: 'wards', file: 'http://cdn.dota2modmanager.com/events/x.zip', size: 3, sha256: SHA },
    { id: 'f', name: { en: 'F' }, kind: 'wards', file: GOOD, size: 3 },
    { id: '../g', name: { en: 'G' }, kind: 'wards', file: GOOD, size: 3, sha256: SHA },
  ] }))!;
  assert.deepEqual(entries.map((e) => e.id), ['a']);
  assert.equal(entries[0].name.ru, 'А');
  assert.equal(entries[0].slot, '5000');
  const elsewhere = parse(JSON.stringify({ mods: [{ id: 'a', name: { en: 'A' }, kind: 'wards', file: GOOD, preview: 'https://elsewhere.example/a.webp', size: 3, sha256: SHA }] }))!;
  assert.equal(elsewhere[0].preview, null);
  assert.ok(!('slot' in elsewhere[0]));
  assert.equal(parse('not json'), null);
  assert.equal(parse('{}'), null);
});

test('the manifest is fetched once in ten minutes, served from disk offline, and the window gets no addresses', async () => {
  const userData = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-event-rewards-'));
  const body = { mods: [{ id: 'a', name: { en: 'A' }, kind: 'wards', file: GOOD, size: 3, sha256: SHA, hero: 'pudge' }] };
  let up = true;
  const w = worker(() => (up ? [200, body] : new Error('offline')));
  let clock = 0;
  const rewards = createEventRewards({ userData, direct: w.fn, now: () => clock });
  const [one, two] = await Promise.all([rewards.manifest(), rewards.manifest()]);
  assert.equal(one.length, 1);
  assert.equal(two.length, 1);
  assert.equal(w.calls.length, 1, 'calls at once fetch once');
  await rewards.manifest();
  assert.equal(w.calls.length, 1);
  assert.deepEqual(await rewards.list(), [{ id: 'a', name: { en: 'A' }, kind: 'wards', preview: null, size: 3, hero: 'pudge' }]);
  up = false;
  clock += 10 * 60 * 1000;
  const later = createEventRewards({ userData, direct: w.fn, now: () => clock });
  assert.equal((await later.manifest()).length, 1, 'the copy on disk, offline');
  const empty = createEventRewards({ userData: fs.mkdtempSync(path.join(os.tmpdir(), 'mm-event-none-')), direct: w.fn, now: () => clock });
  await assert.rejects(empty.manifest(), /сети|offline|network/i);
  const asked = w.calls.length;
  await assert.rejects(empty.manifest(), /сети|offline|network/i);
  assert.equal(w.calls.length, asked, 'a host that cannot be reached waits its turn too');
});

test('a reward’s archive is fetched to the manifest’s own hash once, and a wrong file is refused', async () => {
  const zip = Buffer.from('a reward archive');
  let served = zip;
  let asked = 0;
  const server = http.createServer((_req, res) => { asked++; res.writeHead(200, { 'Content-Length': served.length }).end(served); });
  await new Promise<void>((r) => server.listen(0, '127.0.0.1', r));
  try {
    const url = `http://127.0.0.1:${(server.address() as net.AddressInfo).port}/events/winter/reward-one.zip`;
    const downloadsDir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-event-fetch-'));
    const remembered: string[] = [];
    const inst = { downloadsDir, rememberDownload: (key: string) => { remembered.push(key); } };
    const entry: Reward = { id: 'reward-one', name: { en: 'Reward One' }, kind: 'wards', file: url, preview: null, size: zip.length, sha256: crypto.createHash('sha256').update(zip).digest('hex') };
    const events: unknown[] = [];
    const dest = await fetchReward(inst, entry, downloadFile, (e) => events.push(e));
    assert.ok(fs.readFileSync(dest).equals(zip));
    assert.deepEqual(remembered, ['wards/reward-one.zip']);
    await fetchReward(inst, entry, downloadFile, () => {});
    assert.equal(asked, 1, 'a cached copy that still hashes right is taken as is');
    served = Buffer.from('something else entirely');
    fs.rmSync(dest);
    await assert.rejects(fetchReward(inst, entry, downloadFile, () => {}), /повреждён|damaged|corrupt/i);
  } finally { server.close(); }
});

test('a reward installs as a catalog mod, marked for the shelf, and a second ask is answered from the library', async () => {
  const zip = Buffer.from('a reward archive');
  let asked = 0;
  const server = http.createServer((_req, res) => { asked++; res.writeHead(200, { 'Content-Length': zip.length }).end(zip); });
  await new Promise<void>((r) => server.listen(0, '127.0.0.1', r));
  try {
    const url = `http://127.0.0.1:${(server.address() as net.AddressInfo).port}/events/winter/reward-one.zip`;
    const rewards = createEventRewards({ userData: fs.mkdtempSync(path.join(os.tmpdir(), 'mm-reward-')), direct: async () => { throw new Error('seeded'); } });
    const preview = 'https://cdn.dota2modmanager.com/events/winter/reward-one.webp';
    rewards.seed([{ id: 'reward-one', name: { en: 'Reward One', ru: 'Награда' }, kind: 'wards', file: url, preview, size: zip.length, sha256: crypto.createHash('sha256').update(zip).digest('hex') }]);
    const records: LibRecord[] = [];
    const library = {
      findByKey: (c: string, n: string) => records.find((r) => r.categoryId === c && r.name === n) ?? null,
      list: () => records,
      update: (id: string, f: Partial<LibRecord>) => { const r = records.find((x) => x.id === id)!; Object.assign(r, f); return r; },
    };
    const installed: unknown[] = [];
    const deps = {
      rewards, library,
      installer: { downloadsDir: fs.mkdtempSync(path.join(os.tmpdir(), 'mm-reward-dl-')), rememberDownload: () => {}, requireGameFolder: () => 'game' },
      install: async (p: { categoryId: string; name: string; fileRef: string; preview?: string | null }) => {
        installed.push(p);
        const rec = { id: 'r1', name: p.name, categoryId: p.categoryId, fileRef: p.fileRef, preview: p.preview ?? null, styleLabel: null, files: [] } as LibRecord;
        records.push(rec);
        return { ok: true, record: rec };
      },
      download: downloadFile, progress: () => {},
    };
    const out = await installReward(deps, 'reward-one') as { record: LibRecord };
    assert.deepEqual(installed, [{ categoryId: 'wards', name: 'Reward One', fileRef: url, preview }], 'the catalog install, with the manifest’s name and preview');
    assert.equal(out.record.source, 'event:reward-one');
    assert.equal(asked, 1);
    assert.deepEqual(await installReward(deps, 'reward-one'), { error: (await import('../src/i18n.ts')).t('Уже установлено'), already: true });
    assert.equal(asked, 1, 'no second download');
    await assert.rejects(installReward(deps, 'nope'), /Награда не найдена|not found/i);
    const nowhere = { ...deps, library: { ...library, findByKey: () => null, list: () => [] }, installer: { ...deps.installer, requireGameFolder: () => { throw new Error('no game folder'); } } };
    await assert.rejects(installReward(nowhere, 'reward-one'), /no game folder/);
    assert.equal(asked, 1, 'a reward with nowhere to go costs no download');
  } finally { server.close(); }
});
