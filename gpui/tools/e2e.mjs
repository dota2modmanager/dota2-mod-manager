#!/usr/bin/env node
/**
 * Installs a mod, switches it off and on, and removes it, by clicking through the real window.
 *
 * 2.6.5 and 2.6.6 shipped with Install dead: every test passed, and the window came up perfectly.
 * Nothing ever pressed the button, so four releases went out in an evening while nobody could
 * install a mod. Issue #19. This presses it.
 *
 * The app under test is a program as it ships. Held to a sandbox (--write-jail), it takes a list of
 * steps and goes through them with the mouse's own events on what it has drawn
 * (gpui/app/src/hands.rs), so a button with a dialog over it, or one that does nothing, fails. The
 * sandbox is made here (lib/e2e-sandbox.mjs), so the run needs no game, no network and no live
 * catalog, and nothing from npm.
 *
 * Launches of the app, with the disk checked after each:
 *   1. Open the fixture mod's card, press Install, wait for the installed state, then switch it
 *      off in My mods. On disk: exactly one new pakNN_dir.vpk.off in the language folder.
 *   2. A fresh start. The mod is still listed and still off; switch it on, press Remove, confirm.
 *      On disk: the language folder is byte for byte what it was before the first launch.
 *   3-4. An update never gets the removal window: the command line an installer runs the old copy
 *      with ends at once, and a start after the update gets the ordinary window. The uninstaller's
 *      gets the removal window, with nothing destructive ticked.
 *   5-8. The removal window answered, the way a person leaving would: the mod installed again,
 *      then Cancel (the app stays, exit 3), then "keep everything" (exit 0, the mod stays), then
 *      everything ticked (exit 4, which tells the uninstaller to take the app data): the language
 *      folder and the game's own files are byte for byte what they were before launch 1.
 *
 * With --upgrade <installer> the first launch is a different app: the installed release before this
 * one, Electron or GPUI. It is given the mod and a favourite through its own channels. Then
 * <installer> is run with /S, the way an update arrives, and the second launch onwards is the new
 * version on the same data.
 *
 *   node gpui/tools/e2e.mjs --app <program> [--upgrade <setup.exe>] [--keep]
 *
 * On Linux under `xvfb-run -a`. The report, the logs and the pictures go to e2e-output/; --keep
 * leaves the sandbox (sandbox/gpui-e2e) as the run left it. Exit code 0 or 1.
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { MOD, ROOT, seed } from './lib/e2e-sandbox.mjs';
import { INSTALL, ORDINARY_WINDOW, REMOVAL_WINDOW, REMOVE, answering, electronSeeding, seeding } from './lib/e2e-steps.mjs';
import { isElectron, launch, launchElectron, readIfThere } from './lib/e2e-launch.mjs';

const SANDBOX = path.join(ROOT, 'sandbox', 'gpui-e2e');
const OUT = path.join(ROOT, 'e2e-output');
/** The app's notes in the language folder: they say what is the app's, and change on every write. */
const OWNERSHIP = 'dota2modmanager.json';
const README_FILE = 'dota2modmanager-readme.txt';
/** What the removal window answers with on exit (mm-core's uninstall.rs, installer.nsi). */
export const EXIT = { done: 0, cancelled: 3, wipeData: 4 };

/** Every file in a folder with its hash, so "unchanged" means unchanged. The app's notes are left out. */
export function snapshot(dir) {
  const out = {};
  let entries;
  try { entries = fs.readdirSync(dir, { withFileTypes: true }); } catch { return out; }
  for (const entry of entries) {
    if (!entry.isFile() || entry.name === OWNERSHIP || entry.name === README_FILE) continue;
    const data = readIfThere(path.join(dir, entry.name), null);
    if (data) out[entry.name] = crypto.createHash('sha256').update(data).digest('hex');
  }
  return out;
}

/** What changed between two snapshots. */
export function difference(before, after) {
  return {
    added: Object.keys(after).filter((n) => !(n in before)),
    removed: Object.keys(before).filter((n) => !(n in after)),
    changed: Object.keys(after).filter((n) => n in before && before[n] !== after[n]),
  };
}

export const untouched = (d) => !d.added.length && !d.removed.length && !d.changed.length;

/** What in the logs means the run failed even though every click landed. */
export function logProblems(text) {
  const lines = String(text || '').split('\n');
  return {
    escaped: lines.filter((l) => /write jail: .* is outside /.test(l)),
    panicked: lines.filter((l) => /panicked at /.test(l)),
    // an error of ours, or a channel or a request of the core's that nothing answers
    errors: lines.filter((l) => /\bERROR mm_(gpui|core|render)|No handler registered for|is not in the GPUI window yet/.test(l)),
  };
}

/**
 * The removal window answered, the way somebody leaving would: the mod installed again, then
 * Cancel (exit 3, nothing touched), then nothing ticked (exit 0, the mod stays), then everything
 * ticked (exit 4, the game back to what it was). The launches and the disk are handed in, so
 * test/gpui-e2e.test.js can hold the order and every verdict without a window.
 */
export async function answerRemoval({ start, check, windowSteps, paks, langChanges, gameChanges }) {
  const removal = (label, answers) => start(label, { steps: answering(answers), stays: true, args: ['--uninstall'], timeoutMs: 120000 });
  let ok = true;
  const again = await start('5-install-again', { steps: seeding(), env: { MM_GPUI_PAGE: `cat:${MOD.categoryId}` } });
  ok = check('on disk: the mod is back, switched on', windowSteps(again, 'installing it again') && paks().length === 1, JSON.stringify(paks())) && ok;

  const cancelled = await removal('6-uninstall-cancel', { cancel: true });
  ok = windowSteps(cancelled, 'the removal cancelled') && ok;
  ok = check('Cancel tells the uninstaller to stop (exit 3)', cancelled.exitCode === EXIT.cancelled, `exit ${cancelled.exitCode}`) && ok;
  ok = check('and touches nothing', paks().length === 1, JSON.stringify(paks())) && ok;

  const kept = await removal('7-uninstall-keep', {});
  ok = windowSteps(kept, 'the removal of the program alone') && ok;
  ok = check('nothing ticked: the uninstaller goes on and keeps the app data (exit 0)', kept.exitCode === EXIT.done, `exit ${kept.exitCode}`) && ok;
  ok = check('and the mod stays in the game', paks().length === 1, JSON.stringify(paks())) && ok;

  const all = await removal('8-uninstall-everything', { mods: true, data: true, revert: true });
  ok = windowSteps(all, 'the removal of everything') && ok;
  ok = check('everything ticked: the uninstaller is told to take the app data too (exit 4)', all.exitCode === EXIT.wipeData, `exit ${all.exitCode}`) && ok;
  const lang = langChanges();
  ok = check('on disk: the language folder is exactly as it was before the first launch', untouched(lang), JSON.stringify(lang)) && ok;
  const game = gameChanges();
  ok = check('and the game\'s own files are as the sandbox seeded them', untouched(game), JSON.stringify(game)) && ok;
  return ok;
}

/** What the new version has to show after an update: its own version, and the favourite the old one saved. */
export function checkUpdated({ check, reported, from, want, favorites }) {
  const a = check(`after the update the app is ${want}`, reported === want, `it says ${reported}, it was ${from}`);
  const b = check('the favourite saved before the update is still there', favorites.includes(`${MOD.categoryId}|${MOD.name}`), JSON.stringify(favorites));
  return a && b;
}

/** Where the app lies after an installer ran: its old place, or the one installer.nsi gives a first install. */
export function installedAt(app, localAppData, exists = fs.existsSync) {
  const usual = path.join(localAppData || '', 'Programs', 'dota2-mod-manager', 'Dota 2 Mod Manager.exe');
  return exists(app) ? app : usual;
}

/** Run an installer with /S, the way an update arrives; null when it finished cleanly. */
function runInstaller(setup) {
  const r = spawnSync(setup, ['/S'], { stdio: 'ignore', timeout: 600000, windowsHide: true });
  if (r.error) return `could not run ${setup}: ${r.error.message}`;
  return r.status === 0 ? null : `${setup} exited with ${r.status}`;
}

/** The value after a flag of the command line, as a path. */
export function pathAfter(argv, flag) {
  const at = argv.indexOf(flag);
  const value = at < 0 ? null : argv[at + 1];
  if (at >= 0 && (!value || value.startsWith('--'))) throw new Error(`${flag} names no file`);
  return value ? path.resolve(value) : null;
}

async function main(argv) {
  let app = pathAfter(argv, '--app');
  const upgrade = pathAfter(argv, '--upgrade');
  if (!app) throw new Error('usage: node gpui/tools/e2e.mjs --app <program> [--upgrade <setup.exe>] [--keep]');
  const version = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8')).version;
  const began = Date.now();
  const report = { app, launches: {}, steps: [] };
  const check = (name, ok, detail = '', ms = undefined) => {
    report.steps.push({ name, ok: Boolean(ok), detail: ok ? '' : detail, ms });
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${!ok && detail ? `: ${detail}` : ''}`);
    return Boolean(ok);
  };
  const windowSteps = (launched, label) => {
    const { result, error, timedOut, exitCode } = launched;
    // steps that reported nothing checked nothing, and a run of nothing is not a pass
    if (!result?.steps?.length) return check(`${label}: the window went through its steps`, false, error || (timedOut ? 'the window never finished' : `it reported none, exit ${exitCode}`));
    let ok = true;
    for (const s of result.steps) ok = check(s.name, s.ok, s.detail, s.ms) && ok;
    if (result.done === false) ok = check(`${label}: the window got to its last step`, false, error || `it stopped after "${result.steps.at(-1).name}", exit ${exitCode}`);
    return ok;
  };

  fs.rmSync(OUT, { recursive: true, force: true });
  fs.mkdirSync(OUT, { recursive: true });
  console.log(`the app under test: ${app}`);
  const places = seed(SANDBOX, version);
  console.log(`fixture archive ${places.bytes} bytes, sha256 ${places.sha256.slice(0, 12)}`);
  const before = snapshot(places.lang);
  const gameBefore = snapshot(places.dota);
  const langChanges = () => difference(before, snapshot(places.lang));
  const start = async (label, options) => {
    const launched = await launch({ app, places, out: OUT, label, ...options });
    report.launches[label] = launched.seconds;
    return launched;
  };
  const settings = () => JSON.parse(readIfThere(path.join(places.userData, 'settings.json')) || '{}');
  const claims = () => {
    try { return JSON.parse(readIfThere(path.join(places.lang, OWNERSHIP))).files || []; } catch { return ['(no ownership note)']; }
  };

  const catalog = { MM_GPUI_PAGE: `cat:${MOD.categoryId}` };
  let first;
  // the smallest window the app allows: what does not fit is to be reachable by the wheel
  if (!upgrade) first = await start('1-install', { steps: INSTALL, size: [900, 560], env: catalog });
  else if (isElectron(app)) first = await launchElectron({ app, places, out: OUT, label: '1-seed-old-version', script: electronSeeding() });
  else first = await start('1-seed-old-version', { steps: seeding({ off: true, favorite: true }), env: catalog });
  if (upgrade) report.from = first.result?.version || null;

  let passed = windowSteps(first, 'first launch')
    && check('the app installed into the sandbox language folder, dota_russian', settings().langSuffix === 'russian', `it chose dota_${settings().langSuffix}`);
  if (passed) {
    const d = langChanges();
    const pak = d.added.length === 1 && /^pak\d+_dir\.vpk\.off$/i.test(d.added[0]) ? d.added[0] : null;
    passed = check('on disk: one new pak, renamed .off, and none of the files already there touched', pak && !d.removed.length && !d.changed.length, JSON.stringify(d))
      // after an update the note is the old release's own bookkeeping; the second launch checks it
      && (Boolean(upgrade) || check('the ownership note claims that pak and nothing else', JSON.stringify(claims()) === JSON.stringify([pak.replace(/\.off$/i, '')]), JSON.stringify(claims())));
  }
  if (passed && upgrade) {
    const why = runInstaller(upgrade);
    passed = check(`the installer updates ${report.from || 'the last release'} in place, asking nothing`, !why, why || '');
    app = installedAt(app, process.env.LOCALAPPDATA);
    report.updated = app;
  }
  if (passed) {
    const second = await start('2-remove', { steps: REMOVE, env: { MM_GPUI_PAGE: 'mymods' } });
    const updated = !upgrade || checkUpdated({ check, reported: second.result?.version, from: report.from, want: version, favorites: settings().favorites || [] });
    passed = windowSteps(second, 'second launch')
      && check('on disk: the language folder is exactly as it was before', untouched(langChanges()), JSON.stringify(langChanges()))
      && check('the ownership note claims nothing any more', claims().length === 0, JSON.stringify(claims()))
      && updated;
  }

  /* The removal window, which nothing else here reaches. Last, because it must not disturb the run
     above it, and because by now the language folder is back to what it was: if merely opening this
     window touches the game, that shows. */
  if (passed) {
    // the command line electron-builder's installer runs the old copy with, flags and all
    const old = await start('3-replaced', { args: ['--uninstall', '/S', '/KEEP_APP_DATA', '--updated'], timeoutMs: 30000 });
    passed = check('the old copy, run by an update, ends at once and asks nothing', old.exitCode === 0 && !old.timedOut, old.error || `exit ${old.exitCode}`) && passed;
    passed = windowSteps(await start('3-update', { steps: ORDINARY_WINDOW, args: ['--updated'] }), 'an update') && passed;
    passed = windowSteps(await start('4-uninstall', { steps: REMOVAL_WINDOW, args: ['--uninstall'] }), 'the removal window') && passed;
    passed = check('opening the removal window changed nothing in the game folder', untouched(langChanges()), JSON.stringify(langChanges())) && passed;
    passed = await answerRemoval({
      start, check, windowSteps, langChanges,
      paks: () => langChanges().added.filter((n) => /^pak\d+_dir\.vpk$/i.test(n)),
      gameChanges: () => difference(gameBefore, snapshot(places.dota)),
    }) && passed;
  }

  // the core's own log, and what each launch said on its way
  const logs = [path.join(places.userData, 'logs', 'tauri.log'), ...fs.readdirSync(OUT).filter((f) => f.endsWith('.log')).sort().map((f) => path.join(OUT, f))];
  const text = logs.map((f) => `==== ${path.basename(f)}\n${readIfThere(f) ?? '(none)'}`).join('\n');
  const { escaped, panicked, errors } = logProblems(text);
  const crashes = readIfThere(path.join(places.userData, 'crashes.json'));
  passed = check('the app tried to write nowhere outside the sandbox', !escaped.length, escaped.slice(0, 3).join(' / ')) && passed;
  passed = check('nothing in it panicked', !panicked.length && !crashes, [...panicked.slice(0, 3), crashes || ''].join(' / ').slice(0, 1000)) && passed;
  passed = check('the logs have no error of the app\'s in them', !errors.length, errors.slice(0, 3).join(' / ')) && passed;
  fs.writeFileSync(path.join(OUT, 'app.log'), text);

  report.passed = passed;
  report.seconds = Math.round((Date.now() - began) / 1000);
  fs.writeFileSync(path.join(OUT, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
  if (!argv.includes('--keep')) fs.rmSync(SANDBOX, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
  console.log(passed
    ? `end-to-end: a mod was installed, switched off and on, and removed through the window${upgrade ? `, across an update from ${report.from}` : ''}, and the removal window opens only for a removal and does what it is told (${report.seconds} s)`
    : 'end-to-end: FAILED, see e2e-output/');
  return passed;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main(process.argv.slice(2)).then((ok) => { process.exitCode = ok ? 0 : 1; }, (e) => {
    console.error(e.message);
    process.exitCode = 1;
  });
}
