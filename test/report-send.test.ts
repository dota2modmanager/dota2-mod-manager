/* "Report a problem" and the app's own crashes (src/report-send.ts, src/crash-log.ts): main's
 * owner_report.rs and app/crash_log.rs tests, and the sending against a fake report worker.
 */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import http from 'node:http';
import type net from 'node:net';
import AdmZip from 'adm-zip';

import { createReports, crashMeta, decodeShot, meta, refused, signature, ReportRefused, MAX_ZIP } from '../src/report-send.ts';
import { CRASH_FILE, countNew, markSeen, recordCrash, scrub, scrubNames, scrubPaths, unseen, unseenFull } from '../src/crash-log.ts';

const temp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'mm-report-'));
const header = (h: string) => JSON.parse(Buffer.from(h, 'base64url').toString('utf8'));

test('a pasted picture is read from a data URL, and anything else is dropped', () => {
  const png = Buffer.from([0x89, 0x50, 0x4e, 0x47, 1, 2]).toString('base64');
  assert.equal(decodeShot(`data:image/png;base64,${png}`)?.ext, 'png');
  assert.equal(decodeShot(Buffer.from([0xff, 0xd8, 0xff, 0]).toString('base64'))?.ext, 'jpg');
  assert.equal(decodeShot(Buffer.from('MZ\x90\x00').toString('base64')), null);
  assert.equal(decodeShot('not base64 at all !!'), null);
});

test('the header carries only its fields and the first words', () => {
  const v = header(meta('4.9.0', 'win32 x64', 'ru', 'ы'.repeat(1000), null, 2));
  assert.equal([...v.note].length, 300);
  assert.equal(v.shots, 2);
  assert.equal(v.discord, null);
  assert.deepEqual(Object.keys(v).sort(), ['discord', 'kind', 'lang', 'note', 'os', 'shots', 'version']);
  const c = header(crashMeta('4.9.0', 'linux x64', 'en', '[app crash] boom', 'abc'));
  assert.equal(c.kind, 'crash');
  assert.equal(c.signature, 'abc');
});

test('the same crash gets the same signature wherever it happened', () => {
  const a = signature("Cannot read properties of undefined\n    at load (src/x.ts:3)");
  assert.equal(a, signature('index out of range\n    at load (src/x.ts:3)'), 'the line of code is the crash, not its message');
  assert.notEqual(a, signature('boom\n    at other (src/y.ts:3)'));
  assert.equal(signature('no location'), signature('no location'));
  assert.equal(a.length, 16);
});

test("the service's refusals become words the window knows", () => {
  assert.equal(refused(429, Buffer.from('{"error":"enough"}')), 'enough');
  assert.equal(refused(429, Buffer.from('{"error":"busy"}')), 'busy');
  assert.equal(refused(413, Buffer.alloc(0)), 'big');
  assert.equal(refused(500, Buffer.from('oops')), 'HTTP 500');
});

test('a crash is kept, counted once and asked about once', () => {
  const d = temp();
  recordCrash(d, '4.1.0', 'main', 'boom', '2026-12-01T10:00:00Z');
  assert.equal(countNew(d), 1);
  assert.equal(countNew(d), 0, 'the statistics count a crash once');
  const u = unseen(d);
  assert.equal(u.length, 1);
  assert.equal(u[0].version, '4.1.0');
  assert.ok(!('counted' in u[0]), 'the window gets only what the user reads');
  markSeen(d);
  assert.deepEqual(unseen(d), []);
  recordCrash(d, '4.1.0', 'main', 'again');
  assert.equal(unseen(d).length, 1, 'a new crash is asked about again');
});

test('only the newest ten crashes stay, and a broken file reads as none', () => {
  const d = temp();
  for (let i = 0; i < 14; i++) recordCrash(d, '4.1.0', 'main', `crash ${i}`);
  const all = unseenFull(d);
  assert.equal(all.length, 10);
  assert.equal(all[0].text, 'crash 4');
  fs.writeFileSync(path.join(d, CRASH_FILE), '{not json');
  assert.deepEqual(unseenFull(d), []);
  recordCrash(d, '4.1.0', 'main', 'x');
  assert.equal(unseenFull(d).length, 1);
});

test('the home folder is taken out of the text, whatever its case', () => {
  const home = process.platform === 'win32' ? 'C:\\Users\\Misha' : '/home/misha';
  const out = scrub(`cannot open ${home}\\AppData\\x.vpk; ${home.toUpperCase()}`, home);
  assert.ok(!out.toLowerCase().includes(home.toLowerCase()), out);
  assert.equal(scrub('no paths here', home), 'no paths here');
});

test("paths anywhere and the user's own mods' names leave the text", () => {
  const t = 'cannot open D:\\Steam Library\\dota 2 beta\\game\\pak01_dir.vpk: denied\n'
    + 'copied "E:/mods/My Pudge.vpk", then \\\\nas\\share\\x; done\n'
    + 'linux /home/misha/.local/share/x.vpk\n'
    + 'kept: https://dota2modmanager.com/a/b and src/x.ts:3\n'
    + 'installed My Pudge and My Pudge Arcana';
  const out = scrubNames(scrubPaths(t), ['My Pudge', 'My Pudge Arcana']);
  for (const gone of ['Steam Library', 'pak01_dir', 'E:/mods', 'nas', 'misha', 'My Pudge']) assert.ok(!out.includes(gone), `${gone} stayed in:\n${out}`);
  assert.ok(out.includes('<path>: denied'), out);
  assert.ok(out.split(/\s+/).includes('https://dota2modmanager.com/a/b'), 'a link is not a path');
  assert.ok(out.includes('src/x.ts:3'), 'our source line stays');
  assert.ok(out.includes('installed <own mod> and <own mod>'), out);
});

/** A fake report worker: what it was sent, and what it answers. */
async function worker(answer: (req: http.IncomingMessage) => [number, unknown] = () => [200, { id: '123456', secret: 's3cret' }]) {
  const got: { method: string; url: string; headers: http.IncomingHttpHeaders; body: Buffer }[] = [];
  const server = http.createServer((req, res) => {
    const parts: Buffer[] = [];
    req.on('data', (c) => parts.push(c));
    req.on('end', () => {
      got.push({ method: req.method!, url: req.url!, headers: req.headers, body: Buffer.concat(parts) });
      const [status, body] = answer(req);
      res.writeHead(status, { 'Content-Type': 'application/json' }).end(JSON.stringify(body));
    });
  });
  await new Promise<void>((r) => server.listen(0, '127.0.0.1', r));
  const before = process.env.MM_REPORT_URL;
  process.env.MM_REPORT_URL = `http://127.0.0.1:${(server.address() as net.AddressInfo).port}`;
  return {
    got,
    close() { server.close(); if (before === undefined) delete process.env.MM_REPORT_URL; else process.env.MM_REPORT_URL = before; },
  };
}

function reportsIn(d: string, over: Partial<Parameters<typeof createReports>[0]> = {}) {
  const logFile = path.join(d, 'app.log');
  return createReports({
    userData: d, version: () => '4.9.0', lang: () => 'ru', off: () => false, accountName: () => 'misha',
    crashFacts: () => ({ version: '4.9.0', mods: 3 }), ownNames: () => ['My Pudge'], logFile: () => logFile, ...over,
  });
}

const refusal = async (p: Promise<unknown>) => {
  try { await p; } catch (err) { assert.ok(err instanceof ReportRefused); return err.message; }
  return 'sent';
};

test('a report goes with the words first, the report, and the pictures; its number is kept', async () => {
  const w = await worker();
  try {
    const d = temp();
    const reports = reportsIn(d);
    const png = `data:image/png;base64,${Buffer.from([0x89, 0x50, 0x4e, 0x47, 9]).toString('base64')}`;
    const r = await reports.send({ note: '  the arcana is gone\nsecond line ', shots: [png, 'junk'], discord: true }, async () => [['SUMMARY.txt', Buffer.from('ok')]]);
    assert.deepEqual(r, { ok: true, id: '123456' });
    const [sent] = w.got;
    assert.equal(sent.method, 'POST');
    assert.equal(sent.url, '/report');
    assert.equal(sent.headers['content-type'], 'application/zip');
    const h = header(String(sent.headers['x-report-meta']));
    assert.equal(h.discord, 'misha');
    assert.equal(h.shots, 1, 'what is not a picture is dropped');
    assert.equal(h.kind, 'user');
    const names = new AdmZip(sent.body).getEntries().map((e) => e.entryName);
    assert.deepEqual(names.sort(), ['NOTE.txt', 'SUMMARY.txt', 'screenshots/1.png']);
    assert.equal(new AdmZip(sent.body).readAsText('NOTE.txt'), 'the arcana is gone\nsecond line');
    const listed = JSON.parse(fs.readFileSync(path.join(d, 'reports-sent.json'), 'utf8'));
    assert.equal(listed[0].secret, 's3cret');
    assert.equal(listed[0].note, 'the arcana is gone');
  } finally { w.close(); }
});

test('a report is refused before any upload: switched off, too short, too big', async () => {
  const w = await worker();
  try {
    const d = temp();
    const none = async (): Promise<[string, Buffer][]> => [];
    assert.equal(await refusal(reportsIn(d, { off: () => true }).send({ note: 'long enough' }, none)), 'off');
    assert.equal(await refusal(reportsIn(d).send({ note: ' ab ' }, none)), 'note');
    const noise = (await import('node:crypto')).randomBytes(MAX_ZIP + 1);
    assert.equal(await refusal(reportsIn(d).send({ note: 'big one' }, async () => [['x.bin', noise]])), 'big');
    assert.equal(header(String((await (async () => { await reportsIn(d, { accountName: () => 'x' }).send({ note: 'no name' }, none); return w.got.at(-1)!; })()).headers['x-report-meta'])).discord, null,
      'the Discord name goes only when ticked');
    assert.equal(w.got.length, 1);
  } finally { w.close(); }
});

test("the service's no and a dead network come back as the window's words", async () => {
  const w = await worker(() => [429, { error: 'busy' }]);
  try {
    assert.equal(await refusal(reportsIn(temp()).send({ note: 'hello' }, async () => [])), 'busy');
  } finally { w.close(); }
  process.env.MM_REPORT_URL = 'http://127.0.0.1:1';
  try {
    assert.equal(await refusal(reportsIn(temp()).send({ note: 'hello' }, async () => [])), 'offline');
  } finally { delete process.env.MM_REPORT_URL; }
});

test('the reports sent are listed newest first, asked about, and can be taken back', async () => {
  const w = await worker((req) => {
    if (req.method === 'GET') return req.headers['x-report-secret'] === 's2' ? [200, { status: 'fixed', fixed_in: '4.9.1' }] : [404, {}];
    if (req.method === 'DELETE') return req.url === '/report/000002' ? [204, {}] : [404, {}];
    return [500, {}];
  });
  try {
    const d = temp();
    fs.writeFileSync(path.join(d, 'reports-sent.json'), JSON.stringify([
      { id: '000001', secret: 's1', at: '2026-12-01T00:00:00Z', note: 'one', status: 'new' },
      { id: '000002', secret: 's2', at: '2026-12-02T00:00:00Z', note: 'two', status: 'new' },
    ]));
    const reports = reportsIn(d);
    const list = await reports.sent();
    assert.deepEqual(list.map((r) => r.id), ['000002', '000001']);
    assert.equal(list[0].status, 'fixed');
    assert.equal(list[0].fixedIn, '4.9.1');
    assert.ok(!('secret' in list[0]), 'the secret never goes to the window');
    assert.equal(JSON.parse(fs.readFileSync(path.join(d, 'reports-sent.json'), 'utf8'))[1].status, 'fixed', 'and it is kept');
    assert.deepEqual(await reports.forget('000002'), { ok: true });
    assert.equal(w.got.at(-1)!.headers['x-report-secret'], 's2');
    assert.deepEqual(await reports.forget('000001'), { ok: true }, 'gone there already counts');
    assert.deepEqual(await reports.sent(), []);
    assert.equal(await refusal(reports.forget('000009')), 'unknown');
  } finally { w.close(); }
});

test("a crash's short report carries the crashes, the facts and a clean log tail, then is not asked again", async () => {
  const w = await worker();
  try {
    const d = temp();
    const reports = reportsIn(d);
    assert.deepEqual(await reports.sendCrash(), { ok: false }, 'nothing to send');
    const lines = Array.from({ length: 60 }, (_, i) => `line ${i}`);
    lines.push('installed My Pudge from /home/misha/mods/x.vpk');
    fs.writeFileSync(path.join(d, 'app.log'), `${lines.join('\n')}\n`);
    recordCrash(d, '4.9.0', 'main', "TypeError: x is undefined\n    at load (src/x.ts:3)");
    const r = await reports.sendCrash();
    assert.deepEqual(r, { ok: true, id: '123456' });
    const zip = new AdmZip(w.got[0].body);
    assert.deepEqual(zip.getEntries().map((e) => e.entryName), ['CRASH.json', 'facts.json', 'log-tail.txt']);
    const tail = zip.readAsText('log-tail.txt');
    assert.equal(tail.split('\n').length, 50);
    assert.ok(tail.endsWith('installed <own mod> from <path>'), tail);
    const h = header(String(w.got[0].headers['x-report-meta']));
    assert.equal(h.kind, 'crash');
    assert.equal(h.note, '[app crash] TypeError: x is undefined');
    assert.equal(h.signature, signature("TypeError: x is undefined\n    at load (src/x.ts:3)"));
    assert.deepEqual(unseen(d), [], 'sent, so not asked about again');
    assert.equal(await refusal(reportsIn(d, { off: () => true }).sendCrash()), 'off');
  } finally { w.close(); }
});
