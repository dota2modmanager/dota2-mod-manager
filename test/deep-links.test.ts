/* d2mm:// links (src/deep-links.ts): which argument is the link, what reaches the window, and the
 * .desktop file that lets Linux send one at all. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

import { desktopEntry, firstLink, handleDeepLink, installDesktopEntry, macOpened, modLinkUrl, parseModLink, presetFilePath } from '../src/deep-links.ts';

test('the link is found among the other arguments, and a missing command line is no link', () => {
  const argv = ['C:\\app\\Dota 2 Mod Manager.exe', '--allow-file-access', 'd2mm://preset/abc'];
  assert.equal(firstLink(argv), 'd2mm://preset/abc');
  assert.equal(firstLink(['app.exe', 'https://example.com']), undefined);
  assert.equal(firstLink(null), undefined);
});

test('a .d2mm opened from the file manager is found on the command line, as a path or a file URL', () => {
  // Windows passes the path; a Linux file manager hands %u, a path or a file:// URL
  assert.equal(firstLink(['C:\\app\\mm.exe', 'C:\\Users\\u\\Downloads\\My build.d2mm']), 'C:\\Users\\u\\Downloads\\My build.d2mm');
  // a file URL is read as the system running this reads one: built from a path of its own
  const local = path.resolve(os.tmpdir(), 'My build.D2MM');
  assert.equal(firstLink(['/opt/mm', pathToFileURL(local).href]), local);
  assert.equal(firstLink(['/opt/mm', '--flag=x.d2mm', 'https://x.com/a.d2mm']), undefined, 'a switch or a web address is no file');
  assert.equal(firstLink(['/Users/u/build.d2mm']), undefined, 'the program itself is never what was opened');
  assert.equal(presetFilePath('preset.zip'), null);
  assert.equal(presetFilePath(42), null);
});

function fakeWindow({ destroyed = false } = {}) {
  const log: unknown[][] = [];
  return {
    log,
    win: {
      isDestroyed: () => destroyed,
      show: () => log.push(['show']),
      focus: () => log.push(['focus']),
      webContents: { send: (...a: unknown[]) => log.push(['send', ...a]) },
    },
  };
}

test('a preset link is parked and the window comes forward with what arrived', () => {
  const w = fakeWindow();
  const asked: string[] = [];
  handleDeepLink('d2mm://preset/CODE', { importPresetLink: (c) => { asked.push(c); return { ok: true }; }, win: () => w.win });
  assert.deepEqual(asked, ['CODE'], 'the importer gets the code, not the scheme');
  assert.deepEqual(w.log, [['show'], ['focus'], ['send', 'preset-link', { ok: true }]]);
});

test('a .d2mm is parked by the file importer and the window hears it as a preset link would', () => {
  const w = fakeWindow();
  const files: string[] = [];
  const links: string[] = [];
  const deps = {
    importPresetLink: (c: string) => { links.push(c); return null; },
    importPresetFile: (f: string) => { files.push(f); return { ok: true, preset: { id: 'p1' } }; },
    win: () => w.win,
  };
  handleDeepLink('/Users/u/Downloads/build.d2mm', deps);
  assert.deepEqual(files, ['/Users/u/Downloads/build.d2mm']);
  assert.deepEqual(links, []);
  assert.deepEqual(w.log, [['show'], ['focus'], ['send', 'preset-link', { ok: true, preset: { id: 'p1' } }]]);
  // a refused file still reaches the window, which says why
  handleDeepLink('/Users/u/broken.d2mm', { ...deps, importPresetFile: () => ({ error: 'not a preset' }) });
  assert.deepEqual(w.log.at(-1), ['send', 'preset-link', { error: 'not a preset' }]);
});

test('on macOS what arrives before the window is up waits for it, and later arrivals go straight through', () => {
  let up = false;
  const taken: string[] = [];
  let prevented = 0;
  const e = { preventDefault: () => { prevented++; } };
  const o = macOpened({ ready: () => up, take: (w) => taken.push(w) });
  o.on(e, '/Users/u/build.d2mm');
  o.on(e, 'd2mm://preset/X');
  assert.deepEqual(taken, [], 'nothing to hand it to yet');
  assert.equal(prevented, 2, 'macOS is told the app took both');
  assert.deepEqual(o.drain(), ['/Users/u/build.d2mm', 'd2mm://preset/X']);
  assert.deepEqual(o.drain(), [], 'each is handed over once');
  up = true;
  o.on(e, '/Users/u/next.d2mm');
  assert.deepEqual(taken, ['/Users/u/next.d2mm']);
});

test('anything that is not a d2mm link is ignored, and a closed window is not touched', () => {
  const asked: string[] = [];
  const importPresetLink = (c: string) => { asked.push(c); return null; };
  handleDeepLink('https://dota2modmanager.com/', { importPresetLink, win: () => null });
  handleDeepLink(undefined, { importPresetLink, win: () => null });
  assert.deepEqual(asked, []);
  const gone = fakeWindow({ destroyed: true });
  handleDeepLink('d2mm://preset/X', { importPresetLink, win: () => gone.win });
  assert.deepEqual(gone.log, [], 'the preset is still parked, the window is not asked to show');
  assert.deepEqual(asked, ['X']);
});

test('a mod link names its category, the mod and the look, and survives the trip', () => {
  // a name with a slash, a space, Cyrillic and a quote: every part travels encoded
  const mod = { cat: 'heroes', name: 'Pudge / Мясник "Arcana"', style: 'Red' };
  const url = modLinkUrl(mod);
  assert.match(url, /^d2mm:\/\/mod\/heroes\/[^/]+\/Red$/);
  assert.deepEqual(parseModLink(url), mod);
  assert.equal(modLinkUrl({ cat: 'couriers', name: 'Golden Baby Roshan', style: null }), 'd2mm://mod/couriers/Golden%20Baby%20Roshan');
  assert.deepEqual(parseModLink('d2mm://mod/couriers/Golden%20Baby%20Roshan'), { cat: 'couriers', name: 'Golden Baby Roshan', style: null });
});

test('a mod link keeps its mod through what a browser or the shell does to it, and names nothing when broken', () => {
  const want = { cat: 'wards', name: 'Ward', style: null };
  assert.deepEqual(parseModLink('d2mm://mod/wards/Ward/'), want, 'a slash added at the end');
  assert.deepEqual(parseModLink('d2mm://mod/wards/Ward?from=site#x'), want, 'a query and a fragment');
  for (const bad of ['d2mm://mod/', 'd2mm://mod/wards', 'd2mm://mod/wards/%E0%A4%A', 'd2mm://mod/a/b/c/d', 'd2mm://mod/wards/%20', 'd2mm://preset/abc']) {
    assert.equal(parseModLink(bad), null, bad);
  }
});

test('a mod link goes to the window to open, and never reaches the preset importer', () => {
  const asked: string[] = [];
  const importPresetLink = (c: string) => { asked.push(c); return { ok: true }; };
  const w = fakeWindow();
  handleDeepLink('d2mm://mod/heroes/Arcana/Blue', { importPresetLink, win: () => w.win });
  assert.deepEqual(w.log, [['show'], ['focus'], ['send', 'mod-link', { cat: 'heroes', name: 'Arcana', style: 'Blue' }]]);
  // one that names nothing still arrives, so the window can say so instead of staying silent
  const broken = fakeWindow();
  handleDeepLink('d2mm://mod/heroes', { importPresetLink, win: () => broken.win });
  assert.deepEqual(broken.log, [['show'], ['focus'], ['send', 'mod-link', null]]);
  assert.deepEqual(asked, []);
});

function home(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-home-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

test('on Linux the desktop learns the program and its scheme, once', (t) => {
  const h = home(t);
  const refreshed: string[] = [];
  const opts = { platform: 'linux', exe: '/opt/My Apps/mm.AppImage', home: h, diag: () => {}, refresh: (d: string) => refreshed.push(d) };
  installDesktopEntry(opts);
  const file = path.join(h, '.local', 'share', 'applications', 'dota2-mod-manager.desktop');
  const text = fs.readFileSync(file, 'utf8');
  assert.match(text, /^Exec="\/opt\/My Apps\/mm\.AppImage" %u$/m, 'quoted, with the link passed through');
  assert.match(text, /^MimeType=x-scheme-handler\/d2mm;application\/x-d2mm;$/m);
  assert.match(text, /^StartupWMClass=dota2-mod-manager$/m, 'the running window is matched to the entry');
  installDesktopEntry(opts);
  assert.equal(refreshed.length, 1, 'an entry that already says the same is left alone');
  installDesktopEntry({ ...opts, exe: '/new/place.AppImage' });
  assert.equal(fs.readFileSync(file, 'utf8'), desktopEntry('/new/place.AppImage'), 'a moved AppImage is followed');
});

test('the icon the entry names is put where the desktop looks for it', (t) => {
  const h = home(t);
  const src = path.join(h, 'icon.png');
  fs.writeFileSync(src, 'first');
  const opts = { platform: 'linux', exe: '/x.AppImage', home: h, diag: () => {}, icon: src, refresh: () => {} };
  installDesktopEntry(opts);
  const file = path.join(h, '.local', 'share', 'icons', 'hicolor', '512x512', 'apps', 'dota2-mod-manager.png');
  assert.equal(fs.readFileSync(file, 'utf8'), 'first');
  fs.writeFileSync(src, 'second');
  installDesktopEntry(opts);
  assert.equal(fs.readFileSync(file, 'utf8'), 'second', 'a new release brings its new icon');
});

test('a missing icon still leaves the entry written', (t) => {
  const h = home(t);
  const said: string[] = [];
  installDesktopEntry({ platform: 'linux', exe: '/x.AppImage', home: h, diag: (m) => said.push(m), icon: path.join(h, 'none.png'), refresh: () => {} });
  assert.ok(fs.existsSync(path.join(h, '.local', 'share', 'applications', 'dota2-mod-manager.desktop')));
  assert.match(said[0], /^desktop icon skipped: /);
});

test('Windows and macOS are left to their installers', (t) => {
  const h = home(t);
  installDesktopEntry({ platform: 'win32', exe: 'x', home: h, diag: () => {} });
  assert.equal(fs.existsSync(path.join(h, '.local')), false);
});

test('a home that cannot be written to ends in a log line, not an error', (t) => {
  const h = home(t);
  const blocked = path.join(h, 'file');
  fs.writeFileSync(blocked, '');
  const said: string[] = [];
  assert.doesNotThrow(() => installDesktopEntry({ platform: 'linux', exe: 'x', home: blocked, diag: (m) => said.push(m) }));
  assert.match(said[0], /^desktop entry skipped: /);
});
