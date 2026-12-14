// Knowing that Dota was patched is what decides whether the app repairs itself in time, and
// it has to be exact in both directions: a real patch must register, and the app's own edit
// to the signature list must not. Get the second one wrong and the app wakes itself up in a
// loop, writing into the game folder for no reason at all.
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { gameStamp, clientVersion, createPatchWatcher } from '../src/patch-watch.ts';
import * as patcher from '../src/patcher.ts';

const INF = (version: string | number) => [
  `ClientVersion=${version}`,
  `ServerVersion=${version}`,
  'ProductName=dota2_workshop',
  'appID=570',
  'VersionDate=Aug 05 2026',
].join('\r\n');

// The shape of the real file: a line per checked file, then the digest that closes the list.
// Our own line is appended after that digest, which is what stripSignatures keys on.
const SIGNATURES = [
  '...\\..\\..\\dota\\bin\\win64\\client.dll~SHA1:AAAA;CRC:1111',
  '...\\..\\..\\dota\\gameinfo.gi~SHA1:BBBB;CRC:2222',
  '...\\..\\..\\dota\\gameinfo_branchspecific.gi~SHA1:CCCC;CRC:3333',
  'DIGEST:7860EACFC03971A8B84EE97E4DD73DC7EFA7F691FFBB83ED1E8E6',
].join('\r\n');

function fakeGame(t: TestContext, { version = '6888', signatures = SIGNATURES } = {}) {
  // realpath, because os.tmpdir() on the Windows CI runner is an 8.3 short path
  // (C:\Users\RUNNER~1\...) and fs.watch aborts the process when the events it gets back
  // do not start with the directory it was given. See canonical() in src/patch-watch.ts.
  const root = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-patch-')));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  fs.mkdirSync(path.join(root, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(root, 'dota', 'steam.inf'), INF(version));
  // The bin folder is named per platform (bin/win64, bin/linuxsteamrt64), so it is taken from
  // the patcher rather than spelled out here: hardcoding the Windows one made these tests pass
  // on a developer's machine and fail on the Linux runner for two days without anyone reading
  // the log, because the file simply had nowhere to be written.
  const signaturesPath = patcher.paths(root).signatures;
  fs.mkdirSync(path.dirname(signaturesPath), { recursive: true });
  fs.writeFileSync(signaturesPath, signatures);
  return root;
}

const setInf = (game: string, version: string | number) => fs.writeFileSync(path.join(game, 'dota', 'steam.inf'), INF(version));
const setSignatures = (game: string, text: string) => fs.writeFileSync(patcher.paths(game).signatures, text);

test('the build on disk reads back as one comparable string', (t) => {
  const game = fakeGame(t);
  assert.equal(clientVersion(game), '6888');
  const first = gameStamp(game);
  assert.ok(first, 'a stamp is produced');
  assert.equal(gameStamp(game), first, 'reading twice gives the same answer');
});

test('a game patch moves the stamp', (t) => {
  const game = fakeGame(t);
  const before = gameStamp(game);
  setInf(game, '6889');
  assert.notEqual(gameStamp(game), before);
});

test('a rewritten signature list moves the stamp even at the same version', (t) => {
  const game = fakeGame(t);
  const before = gameStamp(game);
  setSignatures(game, `${SIGNATURES}\r\n...\\..\\..\\dota\\newfile.vpk~SHA1:CCCC;CRC:3333`);
  assert.notEqual(gameStamp(game), before);
});

test('the app patching the signature list does NOT look like a game patch', (t) => {
  const game = fakeGame(t);
  const before = gameStamp(game);
  // exactly what patcher.apply appends: a line for the file it just edited
  const ours = patcher.signatureLine(Buffer.from('pretend this is the patched gameinfo'));
  setSignatures(game, `${SIGNATURES}\r\n${ours}\r\n`);
  assert.equal(gameStamp(game), before, 'our own line is stripped before hashing');
});

test('no game, no stamp', () => {
  assert.equal(gameStamp(null), null);
  assert.equal(gameStamp(path.join(os.tmpdir(), 'd2mm-nothing-here')), null);
});

test('a patch that lands while the app is open is reported once', async (t) => {
  const game = fakeGame(t);
  const seen: { from: string | null; to: string; reason?: string }[] = [];
  /* The two writes below are one burst, and the debounce has to hold them together. At 20 ms it
     did not on a loaded Windows runner, where the second file's event can arrive later than that
     and makes a second report. 150 ms is still far below the real one; the wait is for the
     report itself, then long enough again that a second one would have shown. */
  const debounceMs = 150;
  const watcher = createPatchWatcher({
    getGamePath: () => game,
    onPatch: (evt) => seen.push(evt),
    debounceMs,
  });
  t.after(() => watcher.stop());
  watcher.start(gameStamp(game));

  const before = gameStamp(game);
  setInf(game, '6889');
  // a real patch rewrites many files, so the burst has to collapse into one report
  setSignatures(game, `${SIGNATURES}\r\n...\\..\\..\\dota\\other.vpk~SHA1:DDDD;CRC:4444`);
  for (const until = Date.now() + 5000; !seen.length && Date.now() < until;) await new Promise((r) => setTimeout(r, 25));
  await new Promise((r) => setTimeout(r, debounceMs * 3));

  assert.equal(seen.length, 1, 'one patch, one report');
  assert.equal(seen[0].from, before);
  assert.equal(seen[0].to, gameStamp(game));
});

test('touching nothing reports nothing', async (t) => {
  const game = fakeGame(t);
  const seen: { from: string | null; to: string; reason?: string }[] = [];
  const watcher = createPatchWatcher({ getGamePath: () => game, onPatch: (e) => seen.push(e), debounceMs: 20 });
  t.after(() => watcher.stop());
  watcher.start(gameStamp(game));

  // rewriting the same content is not a change, and neither is our own signature line
  setInf(game, '6888');
  setSignatures(game, `${SIGNATURES}\r\n${patcher.signatureLine(Buffer.from('x'))}`);
  await new Promise((r) => setTimeout(r, 200));
  assert.deepEqual(seen, []);
});

test('a repair that failed does not re-report the same patch', async (t) => {
  const game = fakeGame(t);
  let calls = 0;
  const watcher = createPatchWatcher({
    getGamePath: () => game,
    onPatch: () => { calls++; throw new Error('repair blew up'); },
    debounceMs: 20,
  });
  t.after(() => watcher.stop());
  watcher.start(gameStamp(game));

  setInf(game, '6889');
  await new Promise((r) => setTimeout(r, 200));
  watcher.check();
  assert.equal(calls, 1, 'retrying is the caller’s job, not the watcher’s');
});

/* Steam's check of the game's files puts Valve's branch file and signatures back at the same
   build, and the stamp cannot see it: the simulation's game session found the mods staying off
   for as long as the app stayed open (2026-09-24). */
const branchWith = (game: string, ours: boolean) => {
  const file = patcher.paths(game).branch;
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, `"GameInfo"\r\n{\r\n\tFileSystem\r\n\t{\r\n${ours ? `\t\tGame dota_mods // ${patcher.MARKER}\r\n` : ''}\t}\r\n}\r\n`, 'latin1');
  // as the patcher leaves it: our line in the list for a branch file that is ours, none otherwise
  const list = patcher.stripSignatures(fs.readFileSync(patcher.paths(game).signatures, 'latin1'));
  setSignatures(game, ours ? `${list.replace(/\s+$/, '')}\r\n${patcher.signatureLine(fs.readFileSync(file))}\r\n` : list);
};

test('Steam checking the files at the same build is reported once, while the app expects its search path', async (t) => {
  const game = fakeGame(t);
  branchWith(game, true);
  const seen: { from: string | null; to: string; reason?: string }[] = [];
  const watcher = createPatchWatcher({ getGamePath: () => game, onPatch: (e) => seen.push(e), expectsPatch: () => true, debounceMs: 20 });
  t.after(() => watcher.stop());
  watcher.start(gameStamp(game));

  branchWith(game, false);
  await new Promise((r) => setTimeout(r, 200));
  assert.equal(seen.length, 1, 'the file check is noticed');
  assert.equal(seen[0].reason, 'files-restored');
  assert.equal(seen[0].to, gameStamp(game), 'at the build that was already known');

  setInf(game, '6888'); // more events in the folder, nothing new
  await new Promise((r) => setTimeout(r, 200));
  watcher.check();
  assert.equal(seen.length, 1, 'reported once, not on every event while the repair runs');

  branchWith(game, true); // the repair put it back
  watcher.check();
  branchWith(game, false); // and another check took it out again
  watcher.check();
  assert.equal(seen.length, 2, 'a second file check is a second report');
});

test('a gameinfo.gi that lands after the repair is reported once, and the rebuilt patch quiets it', async (t) => {
  // Steam writes a patch's files one by one. The repair the new build number starts can run
  // before gameinfo.gi arrives and rebuild the search path from the old one - the stamp then
  // already matches, and only the search path itself tells that it is behind.
  const game = fakeGame(t);
  const searchPaths = (key: string) => `"GameInfo"\r\n{\r\n\tFileSystem\r\n\t{\r\n\t\tSearchPaths\r\n\t\t{\r\n\t\t\t${key}\tdota_*LANGUAGE*\r\n\t\t\tGame\t\t\t\tdota\r\n\t\t\tMod\t\t\t\t\tdota\r\n\t\t}\r\n\t}\r\n}\r\n`;
  const gameinfo = patcher.paths(game).gameinfo;
  fs.writeFileSync(gameinfo, searchPaths('Game_Language\t'));
  branchWith(game, false);
  const backupDir = path.join(game, '..', path.basename(game) + '-backups');
  t.after(() => fs.rmSync(backupDir, { recursive: true, force: true }));
  patcher.apply({ gamePath: game, folder: patcher.FOLDER, backupDir });

  const seen: { from: string | null; to: string; reason?: string }[] = [];
  const watcher = createPatchWatcher({ getGamePath: () => game, onPatch: (e) => seen.push(e), expectsPatch: () => true, debounceMs: 20 });
  t.after(() => watcher.stop());
  watcher.start(gameStamp(game));

  fs.writeFileSync(gameinfo, searchPaths('Game_AudioLanguage'));
  await new Promise((r) => setTimeout(r, 200));
  assert.equal(seen.length, 1, 'the new gameinfo.gi is noticed without a new build number');
  assert.equal(seen[0].reason, 'search-path-outdated');
  watcher.check();
  assert.equal(seen.length, 1, 'once, not on every look while the repair runs');

  patcher.apply({ gamePath: game, folder: patcher.FOLDER, backupDir });
  watcher.check();
  assert.equal(seen.length, 1, 'the rebuilt patch is current, so there is nothing more to say');
});

test('a signature list that loses our line at the same build is reported once, and again after it returns and goes', (t) => {
  // An update or Steam's check puts Valve's list back and leaves the patched branch file: the
  // client then fails its check of that file before going online (main's #991).
  const game = fakeGame(t);
  fs.writeFileSync(patcher.paths(game).gameinfo, '"GameInfo"\r\n{\r\n\tFileSystem\r\n\t{\r\n\t\tSearchPaths\r\n\t\t{\r\n\t\t\tGame_AudioLanguage\tdota_*LANGUAGE*\r\n\t\t\tGame\t\t\t\tdota\r\n\t\t\tMod\t\t\t\t\tdota\r\n\t\t}\r\n\t}\r\n}\r\n');
  branchWith(game, false);
  const backupDir = path.join(game, '..', path.basename(game) + '-backups');
  t.after(() => fs.rmSync(backupDir, { recursive: true, force: true }));
  patcher.apply({ gamePath: game, folder: patcher.FOLDER, backupDir });
  const loseTheLine = () => setSignatures(game, patcher.stripSignatures(fs.readFileSync(patcher.paths(game).signatures, 'latin1')));

  const seen: { from: string | null; to: string; reason?: string }[] = [];
  const watcher = createPatchWatcher({ getGamePath: () => game, onPatch: (e) => seen.push(e), expectsPatch: () => true });
  t.after(() => watcher.stop());
  watcher.start(gameStamp(game));
  watcher.check();
  assert.equal(seen.length, 0, 'a signed patch is nothing to report');

  loseTheLine();
  watcher.check();
  assert.deepEqual(seen.map((e) => e.reason), ['signature-missing']);
  assert.equal(seen[0].to, gameStamp(game), 'the stamp did not move: our line is not part of it');
  watcher.check();
  assert.equal(seen.length, 1, 'once, not on every look');

  const back = patcher.resign({ gamePath: game, folder: patcher.FOLDER, backupDir });
  assert.equal(back.signed, true);
  watcher.check();
  loseTheLine();
  watcher.check();
  assert.equal(seen.length, 2, 'lost again is told again');
});

test('with safe mode on, a branch file without our search path is how it should be', async (t) => {
  const game = fakeGame(t);
  branchWith(game, false);
  const seen: { from: string | null; to: string; reason?: string }[] = [];
  const watcher = createPatchWatcher({ getGamePath: () => game, onPatch: (e) => seen.push(e), expectsPatch: () => false, debounceMs: 20 });
  t.after(() => watcher.stop());
  watcher.start(gameStamp(game));
  setInf(game, '6888');
  await new Promise((r) => setTimeout(r, 200));
  watcher.check();
  assert.deepEqual(seen, []);
});
