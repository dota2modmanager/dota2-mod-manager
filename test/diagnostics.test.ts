/* The part of a support report that gets read.
 *
 * buildReport gathers; these two decide what it means and say it in words. A wrong verdict is
 * worse than no verdict - it sends whoever is helping down the wrong path - so the checks are
 * pinned here rather than eyeballed once when they were written.
 */
// first: the game folder built below must not meet this machine's own Steam
import './helpers/no-steam.ts';
import test from 'node:test';
import assert from 'node:assert';
import { buildReport, findProblems, renderSummary, renderDetailed, type Report } from '../src/diagnostics.ts';
import { redactHome, tailLog } from '../src/diagnostics-files.ts';
import type { StoredSettings } from '../src/settings.ts';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import AdmZip from 'adm-zip';
import * as net from '../src/net.ts';

// A report with nothing wrong with it, which each test then breaks in exactly one way.
const healthy = (): Report => ({
  generatedAt: '2026-08-09T12:00:00.000Z',
  app: { version: '2.0.0', platform: 'win32 10.0.26200 x64', node: '24.21.0', uiLang: 'ru' },
  settings: { langSuffix: 'russian', dotaGamePath: 'C:/dota/game' },
  dota: {
    path: 'C:/dota/game', pathValid: true,
    detectedLang: { suffix: 'russian', source: 'boot', uiLanguage: 'russian', audio: 'russian' },
    bootLanguages: { ui: 'russian', audio: 'russian' },
    steamLanguage: 'russian',
    langFolders: [{ suffix: 'russian', official: true, valveContent: true, modFiles: 14 }],
    activeVoiceInstalled: true,
    minifyDetected: false,
  },
  patchAndSchema: { patched: true, enabled: true, mods: 2, deployed: true, stale: false },
  mirrors: [{ host: 'raw.githubusercontent.com', fails: 0, standingDownFor: 0 }],
  library: { totalRecords: 14, enabled: 14, disabled: 0, packs: 0, withSchemaEdits: 0, presets: 1, fileOverlaps: 0, byCategory: { heroes: 11 } },
  catalogCache: { fetchedAt: null },
  caches: { downloadCacheBytes: 1024, iconCacheBytes: 0 },
  disk: { freeBytes: 40 * 1024 ** 3, totalBytes: 100 * 1024 ** 3 },
  installedMods: [],
  dotaRunning: false,
  windows: null, rendererErrors: null, updater: null, remoteConfig: null, toolchain: null, compiler: null, displays: null, gpu: null,
  problems: [],
});

test('a healthy install produces no verdicts at all', () => {
  assert.deepStrictEqual(findProblems(healthy()), []);
});

test('no game path is broken, not a note', () => {
  const r = healthy();
  r.dota.path = null;
  r.dota.pathValid = false;
  const p = findProblems(r);
  assert.strictEqual(p.length, 1);
  assert.strictEqual(p[0].level, 'broken');
  assert.match(p[0].what, /not found/i);
});

test('the app\'s own paks found missing at the last start are a note, once', () => {
  const r = healthy();
  r.settings.ownPaksMissing = { at: '2026-12-09T10:00:00.000Z', names: ['Map', 'Music'] };
  const said = findProblems(r).filter((p) => p.what.includes('own pak'));
  assert.equal(said.length, 1);
  assert.equal(said[0].level, 'note');
  assert.match(said[0].what, /^2 of the app's own pak\(s\) were missing from dota_/);
  assert.match(said[0].detail, /Map, Music \(2026-12-09T10:00:00.000Z\)/);
});

test('installing into a folder the game does not mount is broken', () => {
  const r = healthy();
  r.dota.detectedLang = { suffix: 'english', source: 'boot', uiLanguage: 'english', audio: 'english' };
  const p = findProblems(r).filter((x) => x.level === 'broken');
  assert.strictEqual(p.length, 1);
  assert.match(p[0].detail, /dota_english/);
  assert.match(p[0].detail, /dota_russian/);
});

test('with the item table off, an unpatched game is how it should be', () => {
  const r = healthy();
  r.patchAndSchema = { ...r.patchAndSchema, patched: false, enabled: false };
  assert.ok(!findProblems(r).some((x) => /not patched/i.test(x.what)));
});

test('an unpatched game is broken', () => {
  const r = healthy();
  r.patchAndSchema = { ...r.patchAndSchema, patched: false };
  assert.ok(findProblems(r).some((x) => x.level === 'broken' && /not patched/i.test(x.what)));
});

test('item-table edits the game does not have yet are a note', () => {
  const pending = (patch: object) => {
    const r = healthy();
    r.patchAndSchema = { ...r.patchAndSchema, ...patch };
    return findProblems(r).filter((x) => /Item-table/.test(x.what));
  };
  assert.deepEqual(pending({}), [], 'the table is in the game and current');
  assert.equal(pending({ deployed: false })[0]?.level, 'note', 'never written');
  assert.equal(pending({ stale: true }).length, 1, 'written for an older set of mods');
  assert.deepEqual(pending({ deployed: false, mods: 0 }), [], 'no mod needs it');
  assert.deepEqual(pending({ deployed: false, enabled: false }), [], 'the user turned item-table edits off');
});

test('mods left in another language folder are a note, not a failure', () => {
  const r = healthy();
  r.dota.langFolders.push({ suffix: 'english', official: false, valveContent: false, modFiles: 3 });
  const p = findProblems(r);
  assert.strictEqual(p.length, 1);
  assert.strictEqual(p[0].level, 'note');
  assert.match(p[0].what, /dota_english/);
});

test('mirrors that really failed this session are reported, in the shape net.ts keeps them', async (t) => {
  /* The check read `failures` while net.ts has always kept `fails`, so from 2026-08-09 no report
     ever said the mirrors were down, and the test above passed on a fixture that spelled it the
     same wrong way. This one takes the list from the module that keeps it. */
  net.resetHealth();
  net.setMirrors([{ host: 'one.invalid', map: () => 'http://127.0.0.1:9/a' }, { host: 'two.invalid', map: () => 'http://127.0.0.1:9/b' }]);
  t.after(() => { net.setMirrors(null); net.resetHealth(); });
  await assert.rejects(() => net.fetchText('https://raw.githubusercontent.com/x/y/main/z.json'));

  const report = { ...healthy(), mirrors: net.mirrorHealth() };
  assert.ok(report.mirrors.length >= 2 && report.mirrors.every((m) => m.fails > 0), 'the mirrors did not record their failures');
  assert.ok(findProblems(report).some((x) => x.level === 'broken' && /every download mirror/i.test(x.what)));
});

test('all mirrors down is broken; some down is a note', () => {
  const all = healthy();
  all.mirrors = [{ host: 'a', fails: 3, standingDownFor: 0 }, { host: 'b', fails: 5, standingDownFor: 0 }];
  assert.ok(findProblems(all).some((x) => x.level === 'broken' && /every download mirror/i.test(x.what)));

  const some = healthy();
  some.mirrors = [{ host: 'a', fails: 3, standingDownFor: 0 }, { host: 'b', fails: 0, standingDownFor: 0 }];
  const p = findProblems(some);
  assert.strictEqual(p.length, 1);
  assert.strictEqual(p[0].level, 'note');
});

test('a nearly full drive is broken', () => {
  const r = healthy();
  r.disk = { freeBytes: 900 * 1024 ** 2, totalBytes: 100 * 1024 ** 3 };
  assert.ok(findProblems(r).some((x) => x.level === 'broken' && /free/i.test(x.what)));
});

test('the summary leads with the verdict and never prints JSON', () => {
  const ok = healthy();
  ok.problems = findProblems(ok);
  const clean = renderSummary(ok);
  assert.match(clean, /NOTHING LOOKS WRONG/);
  assert.ok(!clean.includes('{'), 'the short report is for a human, not a parser');

  const bad = healthy();
  bad.patchAndSchema = { ...bad.patchAndSchema, patched: false };
  bad.problems = findProblems(bad);
  const text = renderSummary(bad);
  assert.match(text, /BROKEN \(1\)/);
  assert.ok(text.indexOf('BROKEN') < text.indexOf('THE BASICS'), 'what is wrong comes first');
});

test('the detailed report carries every section and the mod list', () => {
  const r = healthy();
  r.installedMods = [{ i: 1, slot: 10, name: 'Gopo Pudge', categoryId: 'heroes', enabled: true, kind: 'mod', files: 1 }];
  r.problems = findProblems(r);
  const md = renderDetailed(r, { 'app.log': 'hello' });
  for (const heading of ['Verdicts', 'App and system', 'Settings', 'Dota', 'Library', 'Installed mods', 'Files in this archive']) {
    assert.ok(md.includes(`## ${heading}`), `missing section: ${heading}`);
  }
  assert.match(md, /Gopo Pudge/);
  assert.match(md, /app\.log/);
});


test('diagnostic report does not expose the account name', () => {
  const account = 'SECRET_ACCOUNT';
  const home = path.join(os.tmpdir(), account);
  const game = path.join(home, 'Dota 2 Mod Manager');

  const { report, files } = buildReport({
    settings: { all: () => ({ langSuffix: 'english', uiLang: 'en', dotaGamePath: game }) as StoredSettings },
    library: { list: () => [], listPresets: () => [] },
    installer: { coverage: () => new Set(), downloadCacheSize: () => 0, slotNumber: () => 1 },
    schemaService: { state: () => ({}) },
    catalog: { cacheInfo: () => ({ fetchedAt: null }) },
    app: { version: 'test', userDataDir: game },
    home,
  });

  const zip = new AdmZip();
  zip.addFile('report.json', Buffer.from(JSON.stringify(report)));
  zip.addFile('REPORT.md', Buffer.from(renderDetailed(report, files)));

  for (const [name, content] of Object.entries(files)) {
    zip.addFile(name, Buffer.from(content));
  }

  for (const entry of zip.getEntries()) {
    assert.ok(!entry.getData().toString().includes(account), `${entry.entryName} exposes account name`);
  }
});

/*
 * What the main process gathers has to reach the file.
 *
 * diagnostics-gather.ts collects an `extra` object and buildReport copies it into the report one
 * field at a time. The display list was added to the first on 2026-09-04, for the complaint that
 * a list "stops scrolling partway", and never to the second: no report ever carried it. The
 * graphics card, added on 2026-09-15, was dropped the same way, which is how the displays turned
 * up - by exporting a real report and finding neither in it. Every test above hands a finished
 * report to the renderers, so none of them could see a field that was gathered and then lost.
 *
 * Read as text on both sides, because building the gatherer needs Electron and the point is only
 * that the two lists of names agree.
 */
test('every field the main process gathers for the report is copied into it', () => {
  const read = (rel: string) => fs.readFileSync(path.join(import.meta.dirname, '..', rel), 'utf8');
  const gatherer = read('src/diagnostics-gather.ts');
  const builder = read('src/diagnostics.ts');

  const at = gatherer.indexOf('extra: {');
  assert.ok(at > 0, 'diagnostics-gather.ts no longer passes an extra object; this test stopped reading');
  const open = gatherer.indexOf('{', at);
  let depth = 0;
  let end = open;
  for (let i = open; i < gatherer.length; i++) {
    if (gatherer[i] === '{') depth++;
    else if (gatherer[i] === '}') { depth -= 1; if (!depth) { end = i; break; } }
  }
  const body = gatherer.slice(open + 1, end).replace(/\/\*[\s\S]*?\*\//g, ' ').replace(/\/\/[^\n]*/g, ' ');
  const keys = [];
  depth = 0;
  let cur = '';
  for (const ch of body) {
    if ('{[('.includes(ch)) depth++;
    if ('}])'.includes(ch)) depth--;
    if (ch === ',' && depth === 0) { keys.push(cur); cur = ''; continue; }
    cur += ch;
  }
  keys.push(cur);
  const names = keys.map((k) => (/^\s*([A-Za-z_$][\w$]*)\s*:/.exec(k) || [])[1]).filter(Boolean);
  assert.ok(names.length >= 6, `expected the extra fields, found ${names.join(', ')}`);

  const dropped = names.filter((n) => !new RegExp(`extra\\.${n}\\b`).test(builder));
  assert.deepStrictEqual(dropped, [], `gathered and never copied into the report: ${dropped.join(', ')}`);
});

test('the detailed report shows the screens and the graphics card when it has them', () => {
  const r = healthy();
  r.displays = [{ id: 1, primary: true, size: { width: 1366, height: 768 }, workArea: { width: 1366, height: 728 }, scaleFactor: 1.25 }];
  r.gpu = { featureStatus: { gpu_compositing: 'enabled' }, devices: [{ active: true, vendorId: 4318, driverVersion: '31.0.15' }] };
  r.problems = findProblems(r);
  const md = renderDetailed(r, {});
  assert.ok(md.includes('## Displays'), 'the display section is missing');
  assert.ok(md.includes('## Graphics card'), 'the graphics section is missing');
  assert.match(md, /1366/);
  assert.match(md, /gpu_compositing/);
});

test('a mod name with a pipe cannot break the table it is printed in', () => {
  const r = healthy();
  r.installedMods = [{ i: 1, slot: 10, name: 'a | b', categoryId: 'heroes', enabled: true, kind: 'mod', files: 1 }];
  r.problems = [];
  const row = renderDetailed(r, {}).split('\n').find((l) => l.includes('a /'));
  assert.ok(row, 'the pipe should have been replaced');
  assert.strictEqual(row.split('|').length, 7, 'six columns plus the closing bar');
});

test('with a game, the report carries the mod folder, the files the patch edits, and the game\'s own logs', () => {
  /* When mods mount but do nothing, the answer is almost always in gameinfo or boot.vcfg, and
     describing them second-hand never once was enough. Nothing tested that they reach the zip. */
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-diag-'));
  try {
    const game = path.join(root, 'game');
    const put = (rel: string, body: string | Buffer) => {
      const f = path.join(game, ...rel.split('/'));
      fs.mkdirSync(path.dirname(f), { recursive: true });
      fs.writeFileSync(f, body);
    };
    put('dota/pak01_dir.vpk', 'the game\'s own archive');
    put('dota/readme.txt', 'not a pak');
    put('dota/gameinfo.gi', '"GameInfo" { patched }');
    put('dota/gameinfo_branchspecific.gi', '"GameInfo" { branch }');
    put('dota/cfg/boot.vcfg', 'language russian');
    put('dota/console.log', Buffer.concat([Buffer.alloc(300 * 1024, 'x'), Buffer.from('the last line Dota wrote')]));
    put('dota_russian/pak30_dir.vpk', 'a mod');
    const logFile = path.join(root, 'app.log');
    fs.writeFileSync(logFile, 'the app said this');

    const { files } = buildReport({
      settings: { all: () => ({ langSuffix: 'russian', uiLang: 'en', dotaGamePath: game }) as StoredSettings },
      library: { list: () => [], listPresets: () => [] },
      installer: { coverage: () => new Set(), downloadCacheSize: () => 0, slotNumber: () => 1 },
      schemaService: { state: () => ({}) },
      catalog: { cacheInfo: () => ({ fetchedAt: null }) },
      app: { version: 'test', userDataDir: root, logFile },
      home: root,
    });

    assert.match(files['mod-folder-listing.txt'], /pak30_dir\.vpk/);
    assert.match(files['dota-pak-listing.txt'], /pak01_dir\.vpk/);
    assert.match(files['dota-pak-listing.txt'], /gameinfo\.gi/);
    assert.doesNotMatch(files['dota-pak-listing.txt'], /readme\.txt/, 'the game folder listing keeps to paks and gameinfo');
    assert.equal(files['dota/gameinfo.gi'], '"GameInfo" { patched }');
    assert.equal(files['dota/gameinfo_branchspecific.gi'], '"GameInfo" { branch }');
    assert.equal(files['dota/boot.vcfg'], 'language russian');
    assert.ok(files['dota/console.log'].endsWith('the last line Dota wrote'));
    assert.equal(files['dota/console.log'].length, 256 * 1024, 'a long console log is cut to its end');
    assert.equal(files['app.log'], 'the app said this');
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('a path inside home is written without the user\'s name, and one outside it is left alone', () => {
  const home = path.join(os.tmpdir(), 'SomeUser');
  const inside = path.join(home, 'Games', 'Steam');
  const hidden = redactHome(inside, home);
  assert.ok(!String(hidden).includes('SomeUser'), String(hidden));
  assert.ok(String(hidden).endsWith(path.join('Games', 'Steam')));
  const outside = path.join(os.tmpdir(), 'SomeUserElse', 'Steam');
  assert.equal(redactHome(outside, home), outside, 'a folder that only starts with the same letters is not home');
  assert.equal(redactHome(null, home), null);
});

test('the tail of a log is its last bytes, and a log that cannot be read is null', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-tail-'));
  try {
    const log = path.join(dir, 'app.log');
    fs.writeFileSync(log, 'first line\nlast line');
    assert.equal(tailLog(log, 9), 'last line');
    assert.equal(tailLog(log, 1000), 'first line\nlast line');
    assert.equal(tailLog(path.join(dir, 'missing.log'), 10), null);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
