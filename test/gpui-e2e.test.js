/* The pieces of the GPUI window's end-to-end run (gpui/tools/e2e.mjs) that can be checked without
 * a window. A broken fixture, or a step naming a button the window calls something else, would fail
 * the run for a reason that has nothing to do with the app, and a check that cries wolf gets
 * switched off. How a click is judged is tested where it happens: gpui/app/src/hands_steps.rs.
 */
const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { crc32 } = require('node:zlib');

const ROOT = path.resolve(__dirname, '..');
const APP = path.join(ROOT, 'gpui', 'app', 'src');
const run = () => import('../gpui/tools/e2e.mjs');
const box = () => import('../gpui/tools/lib/e2e-sandbox.mjs');
const lists = () => import('../gpui/tools/lib/e2e-steps.mjs');
const launches = () => import('../gpui/tools/lib/e2e-launch.mjs');

function inTemp(fn) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'gpui-e2e-'));
  const done = () => fs.rmSync(dir, { recursive: true, force: true });
  return Promise.resolve().then(() => fn(dir)).finally(done);
}

/** Every list of steps the run gives a window. */
async function allSteps() {
  const s = await lists();
  return {
    install: s.INSTALL, remove: s.REMOVE, ordinary: s.ORDINARY_WINDOW, removal: s.REMOVAL_WINDOW,
    seeding: s.seeding({ off: true, favorite: true }), cancel: s.answering({ cancel: true }),
    everything: s.answering({ mods: true, data: true, revert: true }),
  };
}

test('the fixture archive is a zip of one VPK, the same bytes every time', async () => {
  const { fixtureArchive } = await box();
  const zip = fixtureArchive();
  assert.ok(zip.equals(fixtureArchive()));
  assert.equal(zip.toString('latin1', 0, 4), 'PK\x03\x04');
  const name = zip.toString('utf8', 30, 30 + zip.readUInt16LE(26));
  assert.equal(name, 'pak01_dir.vpk');
  const vpk = zip.subarray(30 + name.length, 30 + name.length + zip.readUInt32LE(22));
  assert.equal(zip.readUInt32LE(14), crc32(vpk));
  assert.equal(vpk.readUInt32LE(0), 0x55aa1234, 'the VPK starts with its signature');
  // the end record points at the directory, and the directory at the start
  const end = zip.length - 22;
  assert.equal(zip.toString('latin1', zip.readUInt32LE(end + 16), zip.readUInt32LE(end + 16) + 4), 'PK\x01\x02');
  assert.equal(zip.readUInt32LE(zip.readUInt32LE(end + 16) + 42), 0);
});

test('a VPK holds each file under its path, with the data where the tree says', async () => {
  const { vpk } = await box();
  const buf = vpk({ 'a/b/one.txt': Buffer.from('first'), 'two.vsnd_c': Buffer.from('second') });
  let at = 28;
  const word = () => { const end = buf.indexOf(0, at); const s = buf.toString('utf8', at, end); at = end + 1; return s; };
  const data = 28 + buf.readUInt32LE(8);
  const found = {};
  for (let ext = word(); ext; ext = word()) {
    for (let dir = word(); dir; dir = word()) {
      for (let name = word(); name; name = word()) {
        const [offset, length] = [buf.readUInt32LE(at + 8), buf.readUInt32LE(at + 12)];
        const bytes = buf.subarray(data + offset, data + offset + length);
        assert.equal(buf.readUInt32LE(at), crc32(bytes));
        found[`${dir}/${name}.${ext}`] = bytes.toString();
        at += 18;
      }
    }
  }
  assert.deepEqual(found, { 'a/b/one.txt': 'first', ' /two.vsnd_c': 'second' });
  assert.equal(at, data);
});

test('a sandbox has the game, the account, the answered settings and the cached catalog', () => inTemp(async (dir) => {
  const { seed, MOD } = await box();
  const seeded = seed(path.join(dir, 'box'), '9.9.9');
  const read = (...parts) => fs.readFileSync(path.join(...parts), 'utf8');
  const settings = JSON.parse(read(seeded.userData, 'settings.json'));
  assert.equal(settings.dotaGamePath, seeded.game);
  assert.equal(settings.lastSeenVersion, '9.9.9', 'or what is new in it opens over the catalog');
  assert.match(read(seeded.dota, 'gameinfo.gi'), /Game_AudioLanguage\tdota_\*LANGUAGE\*/);
  assert.match(read(seeded.sandbox, 'config', 'loginusers.vdf'), /"MostRecent"\t\t"1"/);
  assert.ok(fs.existsSync(path.join(seeded.lang, 'pak01_dir.vpk')));
  const archive = fs.readFileSync(path.join(seeded.userData, 'downloads', MOD.categoryId, MOD.file));
  assert.equal(crypto.createHash('sha256').update(archive).digest('hex'), seeded.sha256);
  assert.equal(JSON.parse(read(seeded.userData, 'catalog-cache', 'mod-hashes.json'))[`${MOD.categoryId}/${MOD.file}`], seeded.sha256);
  assert.ok(Date.now() - JSON.parse(read(seeded.userData, 'catalog-cache', 'meta.json')).fetchedAt < 60000, 'fresh, so the live catalog does not replace it');
}));

test('the preview that cannot be drawn is kept where the window looks for it, on every system', () => inTemp(async (dir) => {
  const { homeIn, seed } = await box();
  assert.equal(homeIn('box', 'win32').cache, homeIn('box', 'win32').env.LOCALAPPDATA);
  assert.equal(homeIn('box', 'darwin').cache, path.join(homeIn('box', 'darwin').env.HOME, 'Library', 'Caches'));
  assert.equal(homeIn('box', 'linux').cache, homeIn('box', 'linux').env.XDG_CACHE_HOME);
  const folder = 'dota2-mod-manager-gpui';
  assert.ok(fs.readFileSync(path.join(APP, 'data.rs'), 'utf8').includes(`base.join("${folder}")`), 'the window keeps its pictures elsewhere now');
  const { sandbox } = seed(path.join(dir, 'box'), '9.9.9');
  const kept = fs.readdirSync(path.join(homeIn(sandbox).cache, folder, 'previews'));
  assert.deepEqual(kept, [crypto.createHash('sha1').update('assets/previews/heroes/Brewmaster%20E2E%20Fixture.webp').digest('hex')]);
}));

test('the sandbox answers every question the app asks by itself at start', async () => {
  const { settingsFor } = await box();
  const answers = settingsFor('game', '1.0.0');
  const offers = fs.readFileSync(path.join(APP, 'start_offers.rs'), 'utf8');
  const asked = new Set([...offers.matchAll(/settings\["(\w+)"\]/g)].map((m) => m[1]));
  assert.ok(asked.size >= 3, 'start_offers.rs no longer reads its answers the way this test does');
  for (const key of asked) assert.ok(key in answers, `lib/e2e-sandbox.mjs does not answer ${key}`);
  assert.equal(answers.supportPrompt.state, 'done', 'the third start asks for support');
});

test('every name the steps use is one the window gives', async () => {
  const sources = [];
  const walk = (dir) => {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      if (e.isDirectory()) walk(path.join(dir, e.name));
      else if (e.name.endsWith('.rs') && !e.name.startsWith('hands')) sources.push(fs.readFileSync(path.join(dir, e.name), 'utf8'));
    }
  };
  walk(APP);
  const text = sources.join('\n');
  // the tabs and the questions are marked by the id they are drawn with
  const given = new Set([...text.matchAll(/Mark::new\((?:format!\()?"([\w-]+)/g), ...text.matchAll(/tab\(\s*"(t-\w+)"/g), ...text.matchAll(/=> "(opt\w+)"/g)].map((m) => m[1]));
  for (const [list, steps] of Object.entries(await allSteps())) {
    for (const step of steps.filter((s) => s.what && !s.what.endsWith('*'))) {
      assert.ok(given.has(step.what.split(':')[0]), `${list}: nothing in gpui/app/src is named ${step.what}`);
    }
  }
});

test('every step is one the hands know, and says what it is for', async () => {
  const rust = fs.readFileSync(path.join(APP, 'hands_steps.rs'), 'utf8');
  for (const [list, steps] of Object.entries(await allSteps())) {
    for (const s of steps) {
      assert.match(rust, new RegExp(`"${s.do}"[^\\n]* => Act::`), `${list}: ${s.do}`);
      assert.ok(s.name || s.do === 'picture', `${list}: a step without a name: ${JSON.stringify(s)}`);
      for (const k of Object.keys(s)) assert.ok(['do', 'name'].includes(k) || rust.includes(`"${k}"`), `${list}: the hands do not read "${k}"`);
    }
  }
});

test('a row of My mods is scrolled for, and Install is pressed in the smallest window', async () => {
  for (const [list, steps] of Object.entries(await allSteps())) {
    for (const step of steps.filter((s) => /^row/.test(s.what || '') && ['wait', 'set', 'click'].includes(s.do))) {
      assert.equal(step.seek, true, `${list}: "${step.name}" fails on a small screen`);
    }
  }
  const smallest = fs.readFileSync(path.join(APP, 'main.rs'), 'utf8').match(/window_min_size: Some\(size\(px\((\d+)\.\), px\((\d+)\.\)\)\)/);
  const e2e = fs.readFileSync(path.join(ROOT, 'gpui', 'tools', 'e2e.mjs'), 'utf8');
  assert.ok(e2e.includes(`size: [${smallest[1]}, ${smallest[2]}]`), 'the smallest window is another one now');
});

test('Install is clicked, and only the installed state after it passes', async () => {
  /* 2.6.5's window: everything drawn, the button lit up under the pointer, and nothing behind it.
     The click itself always lands there, so what has to fail is a step after it. */
  const { INSTALL } = await lists();
  const click = INSTALL.findIndex((s) => s.do === 'click' && s.what === 'mod-install');
  assert.ok(click > 0);
  const next = INSTALL[click + 1];
  assert.deepEqual([next.do, next.what, Boolean(next.soft || next.optional)], ['wait', 'mod-remove', false]);
});

test('the script for an Electron release compiles', async () => {
  const { electronSeeding } = await lists();
  const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;
  assert.doesNotThrow(() => new AsyncFunction(electronSeeding()));
});

test('a folder snapshot notices an added, a removed and a changed file, and not the app\'s notes', () => inTemp(async (dir) => {
  const { snapshot, difference, untouched } = await run();
  const put = (name, text) => fs.writeFileSync(path.join(dir, name), text);
  put('pak01_dir.vpk', 'valve');
  put('keep.txt', 'same');
  const before = snapshot(dir);
  assert.ok(untouched(difference(before, snapshot(dir))));
  put('pak01_dir.vpk', 'modded');
  put('pak10_dir.vpk.off', 'mod');
  fs.rmSync(path.join(dir, 'keep.txt'));
  // the names mm-core gives its two notes (installer_files.rs)
  const rust = fs.readFileSync(path.join(ROOT, 'gpui', 'crates', 'mm-core', 'src', 'install', 'installer_files.rs'), 'utf8');
  for (const key of ['OWNERSHIP_FILE', 'README_FILE']) put(new RegExp(`${key}: &str = "([^"]+)"`).exec(rust)[1], 'note');
  assert.deepEqual(difference(before, snapshot(dir)), { added: ['pak10_dir.vpk.off'], removed: ['keep.txt'], changed: ['pak01_dir.vpk'] });
}));

test('a run fails on a write out of the sandbox, a panic or an error of ours in the logs, and on nothing else', async () => {
  const { logProblems } = await run();
  const out = 'mods:install: write jail: D:/Steam/x.json is outside d:\\box';
  const panic = "thread 'main' panicked at gpui/app/src/main.rs:1:2:";
  const ours = '[2026-12-22T10:00:00Z ERROR mm_gpui::hands] hands: no steps';
  const dead = "No handler registered for 'mods:instal'";
  const found = logProblems([out, panic, ours, dead, '[2026-12-22T10:00:00Z ERROR gpui] vsync', '[x WARN  mm_gpui] catalog: offline'].join('\n'));
  assert.deepEqual(found, { escaped: [out], panicked: [panic], errors: [ours, dead] });
  assert.deepEqual(logProblems(null), { escaped: [], panicked: [], errors: [] });
});

test('the command line names files, and an update may move the app', async () => {
  const { pathAfter, installedAt } = await run();
  assert.equal(pathAfter(['--app', 'x'], '--app'), path.resolve('x'));
  assert.equal(pathAfter(['--app', 'x'], '--upgrade'), null);
  assert.throws(() => pathAfter(['--app', '--keep'], '--app'));
  assert.equal(installedAt('old.exe', 'L', () => true), 'old.exe');
  const usual = path.join('Programs', 'dota2-mod-manager', 'Dota 2 Mod Manager.exe');
  assert.equal(installedAt('old.exe', 'L', () => false), path.join('L', usual));
  // where installer.nsi puts a first install
  const nsi = fs.readFileSync(path.join(ROOT, 'gpui', 'installer', 'windows', 'installer.nsi'), 'utf8');
  assert.match(nsi, /StrCpy \$INSTDIR "\$LOCALAPPDATA\\Programs\\dota2-mod-manager"/);
});

test('an Electron release is told by its code beside it', async () => {
  const { isElectron } = await launches();
  const has = (file) => (f) => f === path.normalize(file);
  assert.equal(isElectron('/a/app', has('/a/resources/app.asar')), true);
  assert.equal(isElectron('/A.app/Contents/MacOS/app', has('/A.app/Contents/Resources/app.asar')), true);
  assert.equal(isElectron('/a/app', () => false), false);
});

test('the exit codes are the ones the removal window and the installer have', async () => {
  const { EXIT } = await run();
  const rust = fs.readFileSync(path.join(ROOT, 'gpui', 'crates', 'mm-core', 'src', 'install', 'uninstall.rs'), 'utf8');
  assert.match(rust, new RegExp(`UNINSTALL_CANCELLED: i32 = ${EXIT.cancelled};`));
  assert.match(rust, new RegExp(`UNINSTALL_WIPE_DATA: i32 = ${EXIT.wipeData};`));
});

/** A run of answerRemoval against stand-ins: the exit codes each launch gets, and what the disk shows after each. */
async function rehearse({ exits = {}, paksAfter = {}, lang, game } = {}) {
  const { answerRemoval } = await run();
  const none = { added: [], removed: [], changed: [] };
  const launched = [];
  const verdicts = new Map();
  let last = null;
  const ok = await answerRemoval({
    start: async (label, options) => {
      launched.push({ label, ...options });
      last = label;
      return { result: { steps: [{ name: 'x', ok: true }] }, exitCode: label in exits ? exits[label] : null };
    },
    check: (name, pass) => { verdicts.set(name, Boolean(pass)); return Boolean(pass); },
    windowSteps: (r) => Boolean(r.result),
    paks: () => (last in paksAfter ? paksAfter[last] : ['pak30_dir.vpk']),
    langChanges: () => lang || none,
    gameChanges: () => game || none,
  });
  return { ok, launched, verdicts };
}

const GOOD_EXITS = { '6-uninstall-cancel': 3, '7-uninstall-keep': 0, '8-uninstall-everything': 4 };

test('the removal window is answered three ways, in an order where each answer can be seen', async () => {
  const { ok, launched } = await rehearse({ exits: GOOD_EXITS, paksAfter: { '8-uninstall-everything': [] } });
  assert.equal(ok, true);
  assert.deepEqual(launched.map((l) => l.label), ['5-install-again', '6-uninstall-cancel', '7-uninstall-keep', '8-uninstall-everything']);
  // the three answers go to the removal window, which ends the app itself; the reinstall to the ordinary one
  assert.deepEqual(launched.map((l) => Boolean(l.args?.includes('--uninstall') && l.stays)), [false, true, true, true]);
  assert.deepEqual(launched.slice(1).map((l) => l.steps.at(-1).what), ['uninstallNo', 'uninstallYes', 'uninstallYes']);
  const ticked = (l) => l.steps.filter((s) => s.do === 'set').map((s) => s.on);
  assert.deepEqual(launched.slice(1).map(ticked), [[false, false, false], [false, false, false], [true, true, true]]);
});

test('every wrong answer from the removal window fails the run, and says which', async () => {
  const changed = (part) => ({ added: [], removed: [], changed: [], ...part });
  const cases = [
    [{ exits: { ...GOOD_EXITS, '6-uninstall-cancel': 0 } }, 'Cancel tells the uninstaller to stop (exit 3)'],
    [{ exits: GOOD_EXITS, paksAfter: { '6-uninstall-cancel': [] } }, 'and touches nothing'],
    [{ exits: { ...GOOD_EXITS, '7-uninstall-keep': 4 } }, 'nothing ticked: the uninstaller goes on and keeps the app data (exit 0)'],
    [{ exits: GOOD_EXITS, paksAfter: { '7-uninstall-keep': [] } }, 'and the mod stays in the game'],
    [{ exits: { ...GOOD_EXITS, '8-uninstall-everything': 0 } }, 'everything ticked: the uninstaller is told to take the app data too (exit 4)'],
    [{ exits: GOOD_EXITS, lang: changed({ added: ['pak30_dir.vpk'] }) }, 'on disk: the language folder is exactly as it was before the first launch'],
    [{ exits: GOOD_EXITS, game: changed({ changed: ['gameinfo.gi'] }) }, 'and the game\'s own files are as the sandbox seeded them'],
    [{ exits: GOOD_EXITS, paksAfter: { '5-install-again': [] } }, 'on disk: the mod is back, switched on'],
  ];
  for (const [given, failing] of cases) {
    const { ok, verdicts } = await rehearse(given);
    assert.equal(ok, false, failing);
    assert.equal(verdicts.get(failing), false, failing);
  }
});

test('after an update the new version has to say its version and keep the favourite', async () => {
  const { checkUpdated } = await run();
  const { MOD } = await box();
  const verdict = (reported, favorites) => {
    const seen = [];
    const ok = checkUpdated({ check: (n, p) => { seen.push(n); return Boolean(p); }, reported, from: '5.9.0', want: '6.0.0', favorites });
    return { ok, seen };
  };
  const fav = [`${MOD.categoryId}|${MOD.name}`];
  assert.equal(verdict('6.0.0', fav).ok, true);
  assert.equal(verdict('5.9.0', fav).ok, false, 'the old version still answering means the installer did not replace it');
  const lost = verdict('6.0.0', []);
  assert.equal(lost.ok, false, 'a favourite gone means the update lost settings');
  assert.equal(lost.seen.length, 2, 'both are reported even when the first fails');
});
