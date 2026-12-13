/* The hand-off to the catalog's upload API (src/creator-upload.ts): main's creator_upload.rs tests,
 * a submission through the real network layer to a worker on 127.0.0.1, and the release tool's
 * encrypted token (tools/uploader-token.mjs) read back with main's fixture. */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import http from 'node:http';
import type net from 'node:net';
import { execFileSync } from 'node:child_process';
import AdmZip from 'adm-zip';

import {
  decodeEmbeddedToken, embeddedUploadToken, history, moderatorNote, submitMod, unreachableSaid, uploadForm, withNotes, workerName, type Direct,
} from '../src/creator-upload.ts';
import { normalize, type UploadStyle } from '../src/creator.ts';
import { pakName } from '../src/creator-premod.ts';
import { direct } from '../src/net-direct.ts';
import { t } from '../src/i18n.ts';

const style = (label: string, vpk: number, preview: string, colors = ['#ddd4ff']): UploadStyle =>
  ({ label, colors, vpk: Buffer.alloc(16, vpk), preview: Buffer.from(preview) });
const draft = (over: Record<string, unknown> = {}) => normalize({
  id: 'x', name: 'Blue Glow', category: 'heroes', subcategory: '', hero: 'Anti-Mage', authorMode: 'new', author: 'me', authorUrl: '',
  extraMode: 'none', extraOrigin: 'existing', extraName: '', extraUrl: '', video: '', tags: { base: true }, replaces: null, styles: [], ...over,
});
const text = (b: Buffer) => b.toString('latin1');

test('the form has the site’s fields and flattens a hero’s hyphen', () => {
  const { body, type } = uploadForm(draft(), [style('', 1, 'RIFF....WEBP')]);
  const s = text(body);
  assert.match(type, /^multipart\/form-data; boundary=----d2mm/);
  for (const want of ['name="mode"\r\n\r\nnew\r\n', 'name="name"\r\n\r\nBlue Glow\r\n', 'name="category"\r\n\r\nheroes\r\n', 'name="hero"\r\n\r\nAnti-Mage\r\n',
    'name="authorName"\r\n\r\nme\r\n', 'name="tags"\r\n\r\n{"base":true}\r\n', 'name="modZip"; filename="Blue Glow.zip"', 'name="preview"; filename="Blue Glow.webp"']) {
    assert.ok(s.includes(want), want);
  }
  assert.ok(!s.includes('name="styled"'));
});

test('two styles are styled, and each carries its own zip', () => {
  const s = text(uploadForm(draft(), [style('Day', 1, 'a'), style('Night', 2, 'b')]).body);
  assert.ok(s.includes('name="styled"\r\n\r\n1\r\n'));
  assert.ok(s.includes('"label":"Night"'));
  assert.ok(s.includes('name="modZip2"; filename="Blue Glow Style 2.zip"'));
  assert.ok(s.includes('name="preview2"; filename="Blue Glow Style 2.webp"'));
});

test('an update takes the published name and only one style', () => {
  const d = draft({ name: 'Ignored', replaces: { category: 'heroes', name: 'Blue Glow' } });
  const s = text(uploadForm(d, [style('', 1, 'a')]).body);
  assert.ok(s.includes('name="mode"\r\n\r\nupdate\r\n'));
  assert.ok(s.includes('name="existingName"\r\n\r\nBlue Glow\r\n'));
  assert.ok(!s.includes('name="authorMode"'));
  assert.throws(() => uploadForm(d, [style('a', 1, 'a'), style('b', 2, 'b')]));
  assert.throws(() => uploadForm(draft(), []));
});

test('the credits: nobody is Anonymous, a second credit by name or as a new link', () => {
  assert.ok(text(uploadForm(draft({ authorMode: 'skip' }), [style('', 1, 'a')]).body).includes('name="authorName"\r\n\r\nAnonymous\r\n'));
  const listed = text(uploadForm(draft({ extraMode: 'source', extraOrigin: 'existing', extraName: 'Old' }), [style('', 1, 'a')]).body);
  assert.ok(listed.includes('name="extraExistingName"\r\n\r\nOld\r\n'));
  const fresh = text(uploadForm(draft({ extraMode: 'author', extraOrigin: 'new', extraName: 'Ann', extraUrl: 'https://a.example', video: 'https://youtu.be/x' }), [style('', 1, 'a')]).body);
  assert.ok(fresh.includes('name="extraName"\r\n\r\nAnn\r\n') && fresh.includes('name="extraUrl"\r\n\r\nhttps://a.example\r\n'));
  assert.ok(fresh.includes('name="previewVideo"\r\n\r\nhttps://youtu.be/x\r\n'));
});

test('a hero with a trait keeps its name free of one', () => {
  assert.equal(workerName('Anti - Mage  Glow', 'Anti-Mage'), 'Anti Mage Glow');
  assert.equal(workerName("Keeper's Glow", 'Keeper of the Light'), "Keeper's Glow");
  assert.equal(workerName('Blue-Glow', 'Axe'), 'Blue-Glow');
});

/** A stand-in for src/net-direct.ts: every call kept, one answer (or a failure) for all of them. */
function fake(reply: { status: number; body: string } | Error) {
  const calls: { url: string; method?: string; headers?: Record<string, string>; timeoutMs?: number }[] = [];
  const fn: Direct = async (url, req = {}) => {
    calls.push({ url, method: req.method, headers: req.headers, timeoutMs: req.timeoutMs });
    if (reply instanceof Error) throw reply;
    return { status: reply.status, type: null, body: Buffer.from(reply.body) };
  };
  return { fn, calls };
}

test('a successful submission is a POST with the bearer, answered with the worker’s pull request', async () => {
  const f = fake({ status: 200, body: '{"id":"abc","prUrl":"https://github.com/x/y/pull/1"}' });
  assert.deepEqual(await submitMod(f.fn, draft(), [style('', 1, 'RIFF....WEBP')], 'd2pfx_x', 'https://api.test'), { id: 'abc', prUrl: 'https://github.com/x/y/pull/1' });
  assert.equal(f.calls.length, 1);
  assert.equal(f.calls[0].method, 'POST');
  assert.equal(f.calls[0].url, 'https://api.test/api/submit');
  assert.equal(f.calls[0].timeoutMs, 120_000);
  assert.equal(f.calls[0].headers!.Authorization, 'Bearer d2pfx_x');
  assert.match(f.calls[0].headers!['Content-Type'], /^multipart\/form-data; boundary=/);
});

test('a refusal reaches the author in the worker’s words, a bare failure by its status, no answer with what still works', async () => {
  const send = (f: ReturnType<typeof fake>) => submitMod(f.fn, draft(), [style('', 1, 'x')], 'd2pfx_x', 'https://api.test');
  await assert.rejects(send(fake({ status: 429, body: '{"error":"rate_limited","message":"Wait a bit"}' })), { message: 'Wait a bit' });
  await assert.rejects(send(fake({ status: 500, body: 'the worker fell over' })), { message: t('Загрузка не удалась: HTTP {0}', 500) });
  await assert.rejects(send(fake(new Error('timeout: global'))), (err: Error) => err.message === unreachableSaid('timeout: global') && err.message.includes('timeout: global'));
});

test('the moderator’s comment is the last one a person left', () => {
  const comments = [
    { user: { type: 'Bot' }, body: '<!-- vpk-inspector-report --> ## VPK Inspector' },
    { user: { type: 'User' }, body: '<!-- x -->кроме иконки есть еще файлы. залью сам' },
    { user: { type: 'Bot' }, body: '<!-- publish-preview-report --> ## Publish preview' },
  ];
  assert.equal(moderatorNote(comments), 'кроме иконки есть еще файлы. залью сам');
  assert.equal(moderatorNote([{ user: { type: 'Bot' }, body: 'report' }]), null);
  assert.equal([...moderatorNote([{ user: { type: 'User' }, body: 'a'.repeat(610) }])!].length, 601);
});

test('a rejection with no reason gets the moderator’s note once, and the rest are left alone', async () => {
  const cache = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'mm-notes-')), 'notes.json');
  const items = () => [
    { name: 'Armlet', status: 'rejected', url: 'https://github.com/h6rd/Dota2PornFxData/pull/736' },
    { name: 'Said', status: 'rejected', reason: 'Wrong category', url: 'https://github.com/h6rd/Dota2PornFxData/pull/7' },
    { name: 'Fine', status: 'accepted', url: 'https://github.com/h6rd/Dota2PornFxData/pull/8' },
    { name: 'Elsewhere', status: 'rejected', url: 'https://github.com/someone/else/pull/736' },
  ] as Record<string, unknown>[];
  const f = fake({ status: 200, body: '[{"user":{"type":"User"},"body":"залью сам"}]' });
  const out = await withNotes(f.fn, items(), cache);
  assert.equal(out[0].note, 'залью сам');
  assert.ok(!('note' in out[1]) && !('note' in out[2]) && !('note' in out[3]));
  assert.deepEqual(f.calls.map((c) => c.url), ['https://api.github.com/repos/h6rd/Dota2PornFxData/issues/736/comments?per_page=100']);
  const offline = fake(new Error('offline'));
  assert.equal((await withNotes(offline.fn, items(), cache))[0].note, 'залью сам', 'kept from the first load');
  assert.equal(offline.calls.length, 0);
});

test('the upload history is read with the bearer, and fails quietly', async () => {
  const f = fake({ status: 200, body: '{"items":[{"name":"Blue Glow","status":"accepted"}]}' });
  assert.deepEqual(await history(f.fn, 'd2pfx_x', 'https://api.test'), [{ name: 'Blue Glow', status: 'accepted' }]);
  assert.equal(f.calls[0].url, 'https://api.test/api/history');
  assert.equal(f.calls[0].method, undefined, 'a GET');
  assert.deepEqual(f.calls[0].headers, { Authorization: 'Bearer d2pfx_x' });
  assert.deepEqual(await history(fake({ status: 403, body: '{"error":"forbidden"}' }).fn, 'd2pfx_x', 'https://api.test'), []);
  assert.deepEqual(await history(fake(new Error('offline')).fn, 'd2pfx_x', 'https://api.test'), []);
  const none = fake({ status: 200, body: '{"items":[{"name":"x"}]}' });
  assert.deepEqual(await history(none.fn, '', 'https://api.test'), []);
  assert.equal(none.calls.length, 0, 'a build with no token asks nothing');
});

/** One worker on 127.0.0.1: the request as it read it, and its answer. */
async function workerOnce(status: number, reply: string) {
  let got: { headers: http.IncomingHttpHeaders; url: string; body: Buffer } | null = null;
  const server = http.createServer((req, res) => {
    const parts: Buffer[] = [];
    req.on('data', (c) => parts.push(c));
    req.on('end', () => {
      got = { headers: req.headers, url: req.url!, body: Buffer.concat(parts) };
      res.writeHead(status, { 'Content-Type': 'application/json' }).end(reply);
    });
  });
  await new Promise<void>((r) => server.listen(0, '127.0.0.1', r));
  return { api: `http://127.0.0.1:${(server.address() as net.AddressInfo).port}`, got: () => got!, close: () => server.close() };
}

/** The part of a multipart body under this field name: its bytes, without the part's headers. */
function part(body: Buffer, boundary: string, name: string): Buffer {
  const start = body.indexOf(`name="${name}"`);
  const from = body.indexOf('\r\n\r\n', start) + 4;
  return body.subarray(from, body.indexOf(`\r\n--${boundary}`, from));
}

test('a submission through the real network layer carries one VPK per zip, byte for byte', async () => {
  const w = await workerOnce(200, '{"id":"local1","prUrl":"https://github.com/x/y/pull/9"}');
  try {
    const vpk = Buffer.from(Array.from({ length: 200_004 }, (_, i) => i & 0xff));
    const styles: UploadStyle[] = [
      { label: 'Day', colors: ['#ddd4ff'], vpk, preview: Buffer.from('RIFF0000WEBP') },
      { label: 'Night', colors: ['#ff8f8f', '#8fd3ff'], vpk, preview: Buffer.from('RIFF1111WEBP') },
    ];
    assert.deepEqual(await submitMod(direct, draft(), styles, 'd2pfx_local', w.api), { id: 'local1', prUrl: 'https://github.com/x/y/pull/9' });
    const { headers, url, body } = w.got();
    assert.equal(url, '/api/submit');
    assert.equal(headers.authorization, 'Bearer d2pfx_local');
    const boundary = /boundary=(\S+)/.exec(String(headers['content-type']))![1];
    assert.ok(body.subarray(-boundary.length - 6).equals(Buffer.from(`--${boundary}--\r\n`)));
    assert.equal(part(body, boundary, 'styled').toString(), '1');
    assert.deepEqual(JSON.parse(part(body, boundary, 'styles').toString())[1], { label: 'Night', colors: ['#ff8f8f', '#8fd3ff'] });
    assert.equal(part(body, boundary, 'preview2').toString(), 'RIFF1111WEBP');
    for (const [field, inside] of [['modZip', pakName('Blue Glow')], ['modZip2', pakName('Blue Glow Style 2')]]) {
      const zip = new AdmZip(part(body, boundary, field));
      assert.deepEqual(zip.getEntries().map((e) => e.entryName), [inside], `${field} holds exactly one file`);
      assert.ok(zip.getEntry(inside)!.getData().equals(vpk), `${field} carries the VPK byte for byte`);
    }
  } finally { w.close(); }
});

test('a refusal through the real network layer keeps the worker’s words', async () => {
  const w = await workerOnce(401, '{"error":"unauthorized","message":"Bad token"}');
  try {
    await assert.rejects(submitMod(direct, draft(), [style('', 1, 'x')], 'nope', w.api), { message: 'Bad token' });
  } finally { w.close(); }
});

const TOKEN = 'd2pfx_test_0123456789abcdef';
const FIXTURE = path.join(import.meta.dirname, 'fixtures', 'uploader-token.bin');

test('the token main’s release tool wrote reads back here, and a changed byte is refused', () => {
  const raw = fs.readFileSync(FIXTURE);
  assert.equal(decodeEmbeddedToken(raw), TOKEN);
  assert.equal(decodeEmbeddedToken(Buffer.from('not a token')), null);
  const tampered = Buffer.from(raw);
  tampered[tampered.length - 1] ^= 1;
  assert.equal(decodeEmbeddedToken(tampered), null);
  assert.equal(embeddedUploadToken(path.join(os.tmpdir(), 'no-such-dir', 'uploader-token.bin')), null, 'a build without the file has no token');
  assert.equal(embeddedUploadToken(FIXTURE), TOKEN);
});

test('this build’s release tool writes a token that reads back, holds no readable copy, and is removed without the secret', () => {
  const out = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'mm-upload-token-')), 'uploader-token.bin');
  const tool = path.join(import.meta.dirname, '..', 'tools', 'uploader-token.mjs');
  const run = (token: string) => execFileSync(process.execPath, [tool, '--out', out], { env: { ...process.env, UPLOADER_APP_TOKEN: token }, stdio: 'pipe' });
  run(TOKEN);
  const raw = fs.readFileSync(out);
  assert.ok(!raw.toString('utf8').includes(TOKEN), 'the token is not readable with strings');
  assert.equal(decodeEmbeddedToken(raw), TOKEN);
  run('');
  assert.ok(!fs.existsSync(out));
});
