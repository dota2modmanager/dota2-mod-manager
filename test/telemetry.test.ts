/* The anonymous usage statistics (src/telemetry.ts): main's app/telemetry.rs tests, and the daily
 * send against a fake report worker.
 */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import http from 'node:http';
import type net from 'node:net';

import {
  createTelemetry, createTelemetryService, payload, heroesOfSlot, rendererErrorKey, newId, validId, maySend, DAY_MS, ID_LIFE_MS, type Facts,
} from '../src/telemetry.ts';

const temp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'mm-telemetry-'));

test('a window error is counted by its place, and never by its words', () => {
  const key = rendererErrorKey("window.onerror: Uncaught TypeError: Cannot read properties of undefined (reading 'length') @ http://tauri.localhost/assets/GLTFLoader-Dd9_szmU.js:4073:5711");
  assert.equal(key, 'rerr:GLTFLoaderDd9szmU4073');
  assert.equal(rendererErrorKey('unhandledrejection: TypeError: C:\\Users\\misha\\mods failed'), 'rerr:TypeError');
  assert.equal(rendererErrorKey('scroll stuck (#330): {"pane":"ul"}'), 'rerr:scrollStuck');
  assert.equal(rendererErrorKey('something odd'), 'rerr:other');
  const long = `x @ http://tauri.localhost/assets/${'A'.repeat(80)}-abc.js:99:1`;
  for (const k of [key, rendererErrorKey(long), rendererErrorKey('@ /assets/.js:'), rendererErrorKey('TypeError')]) {
    assert.match(k, /^[a-z][A-Za-z0-9]{0,30}:[A-Za-z0-9]{1,40}$/, `the worker would refuse ${k}`);
  }
});

test('an install number lives a year, then a new one starts clean', () => {
  const d = temp();
  const t = createTelemetry({ userData: d, official: true });
  const first = t.id();
  assert.ok(!t.renewIfOld(1_000), "an old file's number starts its year now");
  t.count('mods:list');
  assert.ok(!t.renewIfOld(1_000 + ID_LIFE_MS - 1));
  assert.equal(t.id(), first);
  assert.ok(t.renewIfOld(1_000 + ID_LIFE_MS));
  assert.notEqual(t.id(), first);
  assert.deepEqual(t.usage(), {}, 'nothing carries over to the new number');
  assert.equal(createTelemetry({ userData: d, official: true }).id(), t.id(), 'and it is saved');
});

const facts = (records: Record<string, unknown>[]): Facts => ({
  version: '4.9.0', os: 'win32 x64', lang: 'ru', portable: false, beta: false, discord: true, records,
  modsData: { heroes: [{ name: 'Spectre Arcana' }] } as never,
});

test("a ping names catalog mods by their public key, and counts the user's own", () => {
  const p = payload(newId(), facts([
    { categoryId: 'heroes', name: 'Spectre Arcana' },
    { categoryId: 'heroes', name: 'my secret mod C:\\Users\\Misha' },
    { categoryId: 'heroes', name: 'switched off', enabled: false },
    { categoryId: 'cosmetic', name: 'x', slot: 'item:npc_dota_hero_axe:head' },
    { categoryId: 'cosmetic', name: 'y', slot: 'item:axe+lina:weapon' },
  ]), { 'mods:list': 3 });
  assert.deepEqual(p.catalog, ['heroes/Spectre Arcana']);
  assert.equal(p.own, 1);
  assert.equal(p.mods, 4);
  assert.deepEqual(p.heroes, { axe: 2, lina: 1 });
  assert.deepEqual(p.usage, { 'mods:list': 3 });
  assert.equal(p.discord, true);
  const text = JSON.stringify(p);
  assert.ok(!text.includes('secret') && !text.includes('Misha'), 'nothing the user named and nothing of their machine');
});

test('the ping has exactly these fields', () => {
  assert.deepEqual(Object.keys(payload('0123456789abcdef0123456789abcdef', facts([]), {})).sort(),
    ['beta', 'build', 'catalog', 'discord', 'heroes', 'id', 'lang', 'mods', 'os', 'own', 'usage', 'version']);
});

test('a slot gives its heroes, and anything else gives none', () => {
  assert.deepEqual(heroesOfSlot('item:npc_dota_hero_axe+npc_dota_hero_lina:head'), ['axe', 'lina']);
  assert.deepEqual(heroesOfSlot('weapon'), []);
  assert.deepEqual(heroesOfSlot('item:Bad Name:head'), []);
});

test('ids are random hex, and a new identity drops the counts', () => {
  const d = temp();
  const t = createTelemetry({ userData: d, official: true });
  const first = t.id();
  assert.ok(validId(first));
  assert.notEqual(first, newId());
  t.count('mods:list');
  t.count('mods:list');
  assert.equal(t.usage()['mods:list'], 2);
  t.sent(0, {});
  assert.equal(createTelemetry({ userData: d, official: true }).id(), first, 'it outlives a restart');
  const second = t.newIdentity();
  assert.notEqual(first, second);
  assert.deepEqual(t.usage(), {});
  assert.ok(t.due(DAY_MS));
});

test('a sent ping takes away only what it carried', () => {
  const t = createTelemetry({ userData: temp(), official: true });
  t.count('a:b');
  const carried = t.usage();
  t.count('a:b');
  t.count('c:d');
  t.sent(1000, carried);
  assert.deepEqual(t.usage(), { 'a:b': 1, 'c:d': 1 });
  assert.ok(!t.due(1000 + DAY_MS - 1));
});

test('only a build CI made, or one pointed at a test service, may send', () => {
  const before = process.env.MM_TELEMETRY_URL;
  delete process.env.MM_TELEMETRY_URL;
  try {
    assert.equal(maySend(() => null), false, 'a build without the token sends nothing');
    assert.equal(maySend(() => 'x'.repeat(40)), true);
    process.env.MM_TELEMETRY_URL = 'http://127.0.0.1:1/ping';
    assert.equal(maySend(() => null), true);
  } finally {
    if (before === undefined) delete process.env.MM_TELEMETRY_URL; else process.env.MM_TELEMETRY_URL = before;
  }
});

test('the day’s ping goes once, counts only while switched on, and the switch off asks the service to forget', async () => {
  const asked: { line: string; body: string }[] = [];
  const server = http.createServer((req, res) => {
    let body = '';
    req.on('data', (c) => { body += c; });
    req.on('end', () => { asked.push({ line: `${req.method} ${req.url}`, body }); res.writeHead(200).end('{}'); });
  });
  await new Promise<void>((r) => server.listen(0, '127.0.0.1', r));
  const before = process.env.MM_TELEMETRY_URL;
  process.env.MM_TELEMETRY_URL = `http://127.0.0.1:${(server.address() as net.AddressInfo).port}/ping`;
  try {
    let switchedOn = true;
    let at = 5 * DAY_MS;
    const telemetry = createTelemetry({ userData: temp(), official: true, now: () => at });
    const svc = createTelemetryService({ telemetry, switchedOn: () => switchedOn, remoteOff: () => false, facts: () => facts([]), now: () => at });
    svc.count('mods:list');
    svc.countRendererError('TypeError: boom');
    await svc.sendIfDue();
    assert.equal(asked.length, 1);
    assert.deepEqual(JSON.parse(asked[0].body).usage, { 'mods:list': 1, 'rerr:TypeError': 1 });
    assert.deepEqual(telemetry.usage(), {}, 'what went is taken off');
    at += 1000;
    await svc.sendIfDue();
    assert.equal(asked.length, 1, 'once a day');

    switchedOn = false;
    svc.count('mods:list');
    assert.deepEqual(telemetry.usage(), {}, 'off counts nothing');
    const id = telemetry.id();
    svc.switched(false);
    await new Promise((r) => setTimeout(r, 100));
    assert.ok(asked.some((a) => a.line === `DELETE /ping/${id}`));
    assert.equal(svc.preview().on, false);
  } finally {
    server.close();
    if (before === undefined) delete process.env.MM_TELEMETRY_URL; else process.env.MM_TELEMETRY_URL = before;
  }
});
