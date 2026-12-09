#!/usr/bin/env node
/**
 * Installs a mod, switches it off and on, and removes it, by clicking through the real window.
 *
 * 2.6.5 and 2.6.6 shipped with Install dead. Splitting the IPC handlers left a call to a function
 * that no longer existed in that file, every test passed, and the Linux job started the app and
 * photographed a window that came up perfectly. Nothing ever pressed the button, so four releases
 * went out in an evening while nobody could install a mod. Issue #19.
 *
 * This presses it. It uses the sandbox game tree from tools/dev/sandbox.js and writes a fixture
 * catalog and a fixture archive straight into the app's own caches (catalog-cache/, downloads/),
 * so the run needs no network and no live catalog. The catalog changes by itself every day, and
 * a required check that goes red over a commit in somebody else's repository gets switched off
 * within a week. The cached catalog is data the app would have written after checking its
 * signature; nothing here weakens that check.
 *
 * test/fixtures/e2e holds that catalog: the upstream constants.json with its categories, hero
 * list and translations kept and its authors, notes and sources emptied, an empty guides.json,
 * and a mods.json in the real shape with every category empty except one hero mod.
 *
 * Launches of the app, with the disk checked after each:
 *   1. Open the fixture mod's card, press Install, wait for the installed state, then switch it
 *      off in My mods. On disk: exactly one new pakNN_dir.vpk.off in the language folder.
 *   2. A fresh start. The mod is still listed and still off; switch it on, press Remove, confirm.
 *      On disk: the language folder is byte for byte what it was before the first launch.
 *   3-4. The command line an update runs gets the ordinary window; the uninstaller's gets the
 *      removal window, with nothing destructive ticked.
 *   5-8. The removal window answered, the way a person leaving would: the mod installed again,
 *      then Cancel (the app stays, exit 3), then "keep everything" (exit 0, the mod stays), then
 *      everything ticked (exit 4, which tells the uninstaller to take the app data): the language
 *      folder and the game's own gameinfo files are byte for byte what they were before launch 1.
 *
 * With --upgrade <installer> the first launch is a different app: the release before this one,
 * installed by release.yml. It is given the mod and a favourite through its own window.api, not by
 * clicking, since its screens may not be this version's. Then <installer> is run with /S, the way
 * a person's update arrives, and the second launch onwards is the new version on the same data:
 * it has to report its new version and find the mod, its state and the favourite where they were.
 *
 * The app's log must not contain an unresolved name at any point, nor a call the IPC gate refused,
 * nor a write the sandbox jail stopped: every launch is held to sandbox/ (crates/mm-core/src/app/write_jail.rs).
 *
 * Usage:
 *   node tools/dev/e2e.mjs            # under `xvfb-run -a` on Linux, as is on macOS
 *   node tools/dev/e2e.mjs --keep     # leave the sandbox as the run left it
 *   node tools/dev/e2e.mjs --app <p>  # a packaged build: the installed exe, an unpacked AppImage's AppRun, or a Mac's .app
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import crypto from 'node:crypto';
import { spawn, spawnSync, execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const { mm } = require('./mm-cli.js');

/** The app's anti-cheat notice pak, and the entry that marks it as the app's: APP_PAK in
 * crates/mm-core/src/install/slot_zones.rs and MARKER in crates/mm-core/src/app/notice_text.rs
 * (test/e2e-fixture.test.js holds the two to them). */
export const NOTICE_PAK = 'pak64_dir.vpk';
export const MARKER = 'dota2modmanager/notice.json';
const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../..');

const SANDBOX = path.join(root, 'sandbox');
const USERDATA = path.join(SANDBOX, 'userdata');
const LANG_DIR = path.join(SANDBOX, 'steamapps', 'common', 'dota 2 beta', 'game', 'dota_russian');
const FIXTURES = path.join(root, 'test', 'fixtures', 'e2e');
const OUT = path.join(root, 'e2e-output');
// the app's note of which files in the language folder are its own, rewritten on every change
const OWNERSHIP = 'dota2modmanager.json';
// the plain-text note the app keeps beside its paks once it has any (installer_folder.rs, README_FILE);
// like the ownership note it is bookkeeping, not a mod, and it stays after the last mod goes
const README = 'dota2modmanager-readme.txt';
// --app <path>: a packaged build instead of this source tree's debug build (cargo build -p
// dota2-mod-manager). release.yml passes the installed exe and the unpacked AppImage from the
// draft release, so what gets clicked is what goes out.
const appAt = process.argv.indexOf('--app');
/** A macOS build is a folder: what runs, what a kill can name and what a single-instance socket
 * belongs to is the binary inside the bundle, so --app may name the .app itself. */
function bundleBinary(at) {
  if (process.platform !== 'darwin' || !at.endsWith('.app')) return at;
  try {
    const [name] = fs.readdirSync(path.join(at, 'Contents', 'MacOS'));
    return name ? path.join(at, 'Contents', 'MacOS', name) : at;
  } catch { return at; }
}
const APP = appAt > 0 && process.argv[appAt + 1] ? bundleBinary(path.resolve(process.argv[appAt + 1])) : null;
// the [[bin]] name in src-tauri/Cargo.toml, which a cargo build writes as is: the bundle's
// mainBinaryName ("Dota 2 Mod Manager") renames the copy inside the .app and nothing else
const DEBUG_APP = path.join(root, 'target', 'debug', `dota2-mod-manager${process.platform === 'win32' ? '.exe' : ''}`);
const BIN = APP || DEBUG_APP;
// --upgrade <setup.exe>: --app is the release before this one, and this installer replaces it
// between the first launch and the second (release.yml, "Update the last release")
const upgradeAt = process.argv.indexOf('--upgrade');
const UPGRADE = upgradeAt > 0 && process.argv[upgradeAt + 1] ? path.resolve(process.argv[upgradeAt + 1]) : null;
/** What the removal window answers with on exit (crates/mm-core/src/owner/owner_uninstall.rs). */
export const EXIT = { done: 0, cancelled: 3, wipeData: 4 };

export const MOD = { categoryId: 'heroes', hero: 'Brewmaster', name: 'Brewmaster E2E Fixture', file: 'Brewmaster E2E Fixture.zip' };

/** A zip holding one pak01_dir.vpk with one small file in it: the shape most catalog mods have. */
export function fixtureArchive() {
  const AdmZip = require('adm-zip');
  // packed by the app's own writer (mm-cli vpk-build), from a folder holding the one file
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-e2e-fixture-'));
  let vpk;
  try {
    fs.mkdirSync(path.join(dir, 'files', 'materials', 'e2e'), { recursive: true });
    fs.writeFileSync(path.join(dir, 'files', 'materials', 'e2e', 'fixture_marker.txt'), 'dota2-mod-manager end-to-end fixture\n');
    mm('vpk-build', path.join(dir, 'pak01_dir.vpk'), path.join(dir, 'files'));
    vpk = fs.readFileSync(path.join(dir, 'pak01_dir.vpk'));
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
  const zip = new AdmZip();
  zip.addFile('pak01_dir.vpk', vpk);
  // a fixed date, so the same fixture is the same bytes on every run and every machine
  zip.getEntries()[0].header.time = new Date(2026, 0, 1);
  return zip.toBuffer();
}

/** Writes the fixture catalog and the fixture archive where the app looks for its caches. */
export function seedCaches({ userData = USERDATA, fixtures = FIXTURES, now = Date.now() } = {}) {
  const cache = path.join(userData, 'catalog-cache');
  fs.mkdirSync(cache, { recursive: true });
  for (const name of ['mods.json', 'constants.json', 'guides.json']) {
    fs.copyFileSync(path.join(fixtures, name), path.join(cache, name));
  }
  const archive = fixtureArchive();
  const sha256 = crypto.createHash('sha256').update(archive).digest('hex');
  fs.writeFileSync(path.join(cache, 'mod-hashes.json'), JSON.stringify({ [`${MOD.categoryId}/${MOD.file}`]: sha256 }));
  // fresh, so the catalog view does not go and replace the fixture with the live catalog
  fs.writeFileSync(path.join(cache, 'meta.json'), JSON.stringify({ fetchedAt: now }));
  const downloads = path.join(userData, 'downloads', MOD.categoryId);
  fs.mkdirSync(downloads, { recursive: true });
  fs.writeFileSync(path.join(downloads, MOD.file), archive);
  return { sha256, bytes: archive.length };
}

/**
 * Every file in a folder with its hash, so "unchanged" means unchanged. The ownership note is
 * left out: it carries a timestamp, so it differs after every write, and its contents get their
 * own check.
 */
export function snapshot(dir) {
  let entries;
  try { entries = fs.readdirSync(dir, { withFileTypes: true }); } catch { return {}; }
  const out = {};
  for (const entry of entries.sort((a, b) => a.name.localeCompare(b.name))) {
    if (entry.name === OWNERSHIP || entry.name === README || !entry.isFile()) continue;
    // read once, no stat before it: a check and then a read is two looks at a file that can change between them
    const data = readIfThere(path.join(dir, entry.name), null);
    if (data) out[entry.name] = crypto.createHash('sha256').update(data).digest('hex');
  }
  return out;
}

/** A file's contents, or null when it is not there. One read instead of an existence check and a read. */
function readIfThere(file, encoding = 'utf8') {
  try { return fs.readFileSync(file, encoding); } catch { return null; }
}

/* The one pak the app writes that is not a mod: the game's anti-cheat notice in plain words
 * (crates/mm-core/src/app/notice_text.rs). The app keeps it whenever the game has text for it to rewrite. The sandbox
 * tools/dev/sandbox.js seeds from a real game has that text and the one CI builds has none, so the pak
 * comes and goes with the machine rather than with the mod, and every disk check here failed on a
 * developer's machine from the day it arrived (2026-09-26) while CI stayed green. It is set aside
 * from the comparisons, and from the ownership note, once it has shown it is the app's own: its
 * index carries the marker entry. */
export function setNoticeAside(d, isMarked = () => mm('vpk-entries', path.join(LANG_DIR, NOTICE_PAK)).some(([p]) => p === MARKER)) {
  const touched = [...d.added, ...d.changed].includes(NOTICE_PAK);
  if (touched && !isMarked()) return d; // somebody else's pak64: it stays in, and the check says so
  const other = (list) => list.filter((n) => n !== NOTICE_PAK);
  return { added: other(d.added), removed: d.removed, changed: other(d.changed) };
}

/**
 * What in the app's log means the run failed even though every click landed: a name that does not
 * resolve (2.6.5, Install dead), and a call the IPC gate refused (crates/mm-core/src/owner/channel_args.rs) - a check
 * stricter than the window is a button that stopped working.
 */
export function logProblems(text) {
  const lines = String(text || '').split('\n');
  return {
    unresolved: lines.filter((l) => /unhandledrejection|is not defined|is not a function/.test(l)),
    refused: lines.filter((l) => /ipc: refused|permission refused/.test(l)),
    escaped: lines.filter((l) => /write jail: refused/.test(l)),
    jailed: lines.some((l) => /write jail: writes held to/.test(l)),
  };
}

/** What changed between two snapshots. */
export function difference(before, after) {
  return {
    added: Object.keys(after).filter((n) => !(n in before)),
    removed: Object.keys(before).filter((n) => !(n in after)),
    changed: Object.keys(after).filter((n) => n in before && before[n] !== after[n]),
  };
}

const HELPERS = `
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const until = async (fn, ms) => { const end = Date.now() + ms; for (;;) { const v = fn(); if (v) return v; if (Date.now() > end) return null; await sleep(250); } };
  const out = { steps: [] };
  const step = (name, ok, detail) => { out.steps.push({ name, ok: Boolean(ok), detail: ok ? '' : String(detail || '') }); return Boolean(ok); };
  const toasts = () => [...document.querySelectorAll('#toasts .toast')].map((t) => t.textContent.trim()).join(' | ');
  const row = () => [...document.querySelectorAll('.lib-row')].find((r) => r.textContent.includes(NAME)) || null;
  // a player cannot click past a dialog, and a script that does ends up pressing its buttons
  const dialogs = () => [...document.querySelectorAll('.confirm-overlay, .lang-pick-overlay')].map((d) => d.textContent.replace(/\\s+/g, ' ').trim().slice(0, 120));
`;

/** Runs in the window on the first launch, with the catalog open on heroes. */
export const EVAL_INSTALL = `
  const NAME = ${JSON.stringify(MOD.name)};
  ${HELPERS}
  await sleep(1000);
  if (!step('no dialog stands in front of the catalog', !dialogs().length, dialogs().join(' | '))) return out;
  // Heroes opens on a grid of heroes (renderer/views/hero-grid.ts): the mod is behind its hero
  const tile = await until(() => document.querySelector('.hero-tile[data-hero=' + JSON.stringify(${JSON.stringify(MOD.hero)}) + ']'), 20000);
  if (!step('its hero is on the heroes grid', tile, 'tiles on screen: ' + document.querySelectorAll('.hero-tile').length)) return out;
  tile.click();
  const card = await until(() => [...document.querySelectorAll('.grid .card')].find((c) => c.textContent.includes(NAME)), 20000);
  if (!step('the fixture mod is in the catalog', card, 'cards on screen: ' + document.querySelectorAll('.grid .card').length)) return out;
  card.click();
  const install = await until(() => document.getElementById('installBtn'), 10000);
  if (!step('its card opens with an Install button', install, toasts())) return out;
  install.click();
  const installed = await until(() => document.getElementById('uninstallBtn'), 90000);
  if (!step('Install finishes and the card shows the installed state', installed, toasts() || 'no error toast; the button never changed')) return out;
  document.getElementById('modalCloseBtn')?.click();
  await sleep(400);
  document.querySelector('[data-view="library"]')?.click();
  const listed = await until(row, 15000);
  if (!step('My mods lists it, switched on', listed && !listed.classList.contains('disabled'), listed ? 'listed but switched off' : 'not listed')) return out;
  listed.querySelector('.toggle[data-id]').click();
  const off = await until(() => { const r = row(); return r && r.classList.contains('disabled') ? r : null; }, 30000);
  step('switching it off takes effect', off, toasts());
  return out;
`;

/** Runs in the window on the second launch, with My mods open. */
export const EVAL_REMOVE = `
  const NAME = ${JSON.stringify(MOD.name)};
  ${HELPERS}
  const listed = await until(row, 20000);
  if (!step('after a restart My mods still lists it, switched off', listed && listed.classList.contains('disabled'), listed ? 'listed but switched on' : 'not listed')) return out;
  // The fixture's preview is a file no host has, so the row's picture fails, and it has to fail
  // into the row's own small box. Issue #243: a picture that failed was swapped for a placeholder
  // that took the whole row, and the name was left a column a word wide.
  await until(() => !listed.querySelector('img[src*="Brewmaster"]'), 8000);
  const thumbBox = listed.querySelector('.lib-thumb, .noimg');
  const info = listed.querySelector('.lib-info');
  const tw = thumbBox ? thumbBox.getBoundingClientRect().width : -1;
  const iw = info ? info.getBoundingClientRect().width : -1;
  step('a picture that does not load leaves the row its shape', tw > 0 && tw <= 100 && iw >= 200, 'picture ' + Math.round(tw) + 'px wide, name ' + Math.round(iw) + 'px');
  if (!step('no dialog stands in front of My mods', !dialogs().length, dialogs().join(' | '))) return out;
  listed.querySelector('.toggle[data-id]').click();
  const on = await until(() => { const r = row(); return r && !r.classList.contains('disabled') ? r : null; }, 30000);
  if (!step('switching it back on takes effect', on, toasts())) return out;
  on.querySelector('[data-del]').click();
  const confirm = await until(() => [...document.querySelectorAll('.confirm-overlay')].find((d) => d.textContent.includes(NAME)), 5000);
  if (!step('Remove asks for confirmation, naming the mod', confirm, dialogs().join(' | ') || 'no dialog opened')) return out;
  confirm.querySelector('[data-c="yes"]').click();
  const gone = await until(() => (row() ? null : true), 30000);
  step('confirming removes it from My mods', gone, toasts());
  // A slot of the game's looks has its own search. Each letter used to repaint the slot through a
  // "reading the schema" note, which took the box away: a player could type one letter at a time.
  document.querySelector('[data-view="items"]')?.click();
  const slot = await until(() => document.querySelector('[data-cat="cosmetic:hud_skin"]'), 15000);
  if (step('the Items screen lists the HUD slot', slot, 'no cosmetic:hud_skin in the rail')) {
    slot.click();
    // the Items hub has a #cosSearch of its own: on a slow runner the hub's box was found, typed
    // into, and then replaced by the slot's screen, which read as the bug this step guards against.
    // #cosGrid is only on the slot's screen.
    const box = await until(() => document.getElementById('cosGrid') && document.getElementById('cosSearch'), 30000);
    if (step('the HUD slot has its search box', box, 'no #cosSearch')) {
      // If the box loses its focus while letters go in, the failure says who took the box off
      // the page and where the focus went, so a repaint that comes back names its caller.
      const seen = [];
      const holds = (n) => n && n.nodeType === 1 && (n.id === 'cosSearch' || (n.querySelector && n.querySelector('#cosSearch')));
      const note = (how, n) => { if (holds(n) && seen.length < 3) seen.push(how + ' at ' + (new Error().stack || '').split('\\n').slice(2, 9).map((l) => l.trim()).join(' < ')); };
      const patches = [[Node.prototype, 'removeChild', (n) => n], [Node.prototype, 'replaceChild', (_, old) => old],
        [Element.prototype, 'remove', function () { return this; }], [Element.prototype, 'replaceChildren', function () { return this.firstElementChild && this; }]];
      const kept = patches.map(([proto, name, which]) => {
        const orig = proto[name];
        proto[name] = function (...args) { note(name, which.apply(this, args)); return orig.apply(this, args); };
        return () => { proto[name] = orig; };
      });
      const lost = (e) => { if (e.target && e.target.id === 'cosSearch') seen.push('focusout to ' + ((e.relatedTarget && (e.relatedTarget.id || e.relatedTarget.tagName)) || 'nothing') + (e.target.isConnected ? '' : ', box gone')); };
      document.addEventListener('focusout', lost, true);
      const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
      const rounds = 3; // a repaint on a later letter or a second search is as much the bug as on the first
      let bad = '';
      for (let round = 0; round < rounds && !bad; round++) {
        if (round) {
          const now = document.getElementById('cosSearch');
          setValue.call(now, '');
          now.dispatchEvent(new Event('input', { bubbles: true }));
          await sleep(400);
        }
        // A person clicks the box once they see it. The script focuses it the moment it exists,
        // and on Linux that first focus() right after the slot's screen came up did not always
        // take (2026-11-19: every letter typed, focus on <body>, nothing had removed the box).
        // So it focuses until the box has it, and only a box that never takes it is a failure.
        const target = await until(() => {
          const t = document.getElementById('cosSearch');
          if (t) t.focus();
          return t && document.activeElement === t ? t : null;
        }, 5000);
        if (!target) {
          const t = document.getElementById('cosSearch');
          const hid = t && t.closest('[hidden]');
          const r = t ? t.getBoundingClientRect() : { width: 0, height: 0 };
          bad = 'round ' + (round + 1) + ': the box never took the focus: window focused ' + document.hasFocus() + ', visibility ' + document.visibilityState
            + ', inside hidden ' + (hid ? (hid.dataset.pane || hid.id || hid.tagName) : 'none') + ', box ' + Math.round(r.width) + 'x' + Math.round(r.height)
            + ', active ' + (document.activeElement && (document.activeElement.id || document.activeElement.tagName));
          break;
        }
        for (const ch of 'the') {
          const now = document.getElementById('cosSearch');
          setValue.call(now, now.value + ch);
          now.dispatchEvent(new Event('input', { bubbles: true }));
          await sleep(400);
        }
        const after = document.getElementById('cosSearch');
        if (!(after && after.value === 'the' && document.activeElement === after)) {
          bad = 'round ' + (round + 1) + ' of ' + rounds + ': value ' + JSON.stringify(after && after.value) + ', focus on ' + (document.activeElement && (document.activeElement.id || document.activeElement.tagName)) + (seen.length ? '; ' + seen.join(' | ') : '');
        }
      }
      document.removeEventListener('focusout', lost, true);
      kept.forEach((undo) => undo());
      step('typing in a slot search keeps the box and every letter', !bad, bad);
    }
  }
  out.version = await window.api.update.version();
  return out;
`;

/**
 * Gives the app the fixture mod, and optionally a favourite, through window.api rather than the
 * screens: the app may be the release before this one, whose screens this file cannot assume, but
 * whose channels it can. The catalog the cards would come from is the same fixture either way.
 */
export function evalSeed({ off = false, favorite = false } = {}) {
  return `
  ${HELPERS}
  await sleep(1000);
  const r = await window.api.mods.install({ categoryId: ${JSON.stringify(MOD.categoryId)}, name: ${JSON.stringify(MOD.name)}, styleLabel: null, fileRef: ${JSON.stringify(MOD.file)} });
  if (!step('the app installs the fixture mod through its own channels', r && r.ok && r.record, JSON.stringify(r).slice(0, 300))) return out;
  if (${off}) {
    const s = await window.api.mods.setEnabled(r.record.id, false);
    step('and switches it off', s && s.ok, JSON.stringify(s).slice(0, 300));
  }
  if (${favorite}) {
    const key = ${JSON.stringify(`${MOD.categoryId}|${MOD.name}`)};
    const saved = await window.api.settings.set('favorites', [key]);
    step('a favourite is saved', (saved && saved.favorites || []).includes(key), JSON.stringify(saved && saved.favorites));
  }
  out.version = await window.api.update.version();
  return out;
`;
}

/**
 * Answers the removal window the way a person would: ticks what is asked for, and presses the
 * button. The window then does the work and the app exits with the answer for the uninstaller, so
 * the result is read from the exit code and the disk, not from anything this script returns.
 */
export function evalUninstall({ mods = false, data = false, revert = false, cancel = false } = {}) {
  return `
  ${HELPERS}
  await sleep(800);
  const box = (id) => document.getElementById(id);
  const tick = (id, v) => { const b = box(id); if (b && b.checked !== v) b.click(); };
  tick('optMods', ${mods});
  tick('optData', ${data});
  tick('optRevert', ${revert});
  step('the removal window took the answers', box('optMods') && box('optMods').checked === ${mods} && box('optData') && box('optData').checked === ${data},
    'mods ' + (box('optMods') && box('optMods').checked) + ', data ' + (box('optData') && box('optData').checked));
  setTimeout(() => box(${cancel ? "'cancelBtn'" : "'okBtn'"}).click(), 100);
  return out;
`;
}

/* Runs in the removal window, which is a different window with a different page script.
 *
 * The window is opened by the uninstaller, so nothing a player does reaches it and no other
 * check here comes near it. It opened once where it should not have - in the middle of an
 * update, with the destructive boxes ticked, for everybody who updated to 2.6.1 - and what
 * made that frightening rather than merely wrong was the ticks. So this reads the boxes. */
export const EVAL_UNINSTALL_WINDOW = `
  ${HELPERS}
  await sleep(500);
  const opts = [...document.querySelectorAll('.uninstall-opt input[type=checkbox]')];
  if (!step('the removal window is up, with its questions', opts.length >= 2, 'checkboxes on screen: ' + opts.length)) return out;
  const box = (id) => document.getElementById(id);
  step('deleting the mods is not ticked for the person', box('optMods') && !box('optMods').checked, box('optMods') ? 'it was ticked' : 'the question is missing');
  step('deleting the app data is not ticked for the person', box('optData') && !box('optData').checked, box('optData') ? 'it was ticked' : 'the question is missing');
  if (box('optRevert')) step('putting the game back is ticked, because nothing else can do it later', box('optRevert').checked, 'it was not ticked');
  // the numbers come from the main process reading the real library and the real folder,
  // so a window that draws but is told nothing shows up here rather than looking fine
  const notes = [...document.querySelectorAll('.uninstall-opt small, .uninstall-opt-size, #total')].map((n) => n.textContent).join(' | ');
  step('it says how much it is talking about', /[0-9]/.test(notes), notes || '(no notes drawn)');
  return out;
`;

/* Runs in whatever window an update's command line brings up, which must be the ordinary one. */
export const EVAL_NOT_THE_REMOVAL_WINDOW = `
  ${HELPERS}
  await sleep(500);
  const removal = document.querySelectorAll('.uninstall-opt').length;
  step('an update does not get the removal window', removal === 0, 'the removal window came up with ' + removal + ' questions');
  step('it gets the ordinary window', Boolean(document.querySelector('[data-view]')), 'neither window is on screen');
  return out;
`;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/* The app's own process, and whatever is left of it.
 *
 * A Mac app can outlive the pid a launch hands back, and one copy left running is what
 * tauri-plugin-single-instance catches the next launch with: the second app passes its command
 * line to the first and exits 0 before it draws anything (src-tauri/src/command_line.rs), which
 * this script would read as a launch that finished. So on macOS the binary is also swept by
 * name, held to the user data this run gave it so an app somebody else started is left alone. */
function stop(child) {
  if (process.platform === 'win32') {
    if (child.exitCode === null) {
      try { execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore' }); } catch { /* already gone */ }
    }
    return;
  }
  // only while it runs: once it exited, its group id may already belong to somebody else
  if (child.exitCode === null && child.signalCode === null) {
    try { process.kill(-child.pid, 'SIGKILL'); } catch { try { child.kill('SIGKILL'); } catch { /* already gone */ } }
  }
  if (process.platform === 'darwin') {
    const quoted = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    try {
      spawnSync('pkill', ['-f', `^${quoted(BIN)} .*--user-data-dir=${quoted(USERDATA)}( |$)`], { stdio: 'ignore' });
    } catch { /* no pkill on this machine */ }
  }
}

/** Waits until a pid is gone, so the next launch cannot meet the copy this one killed. */
async function gone(pid, ms) {
  const end = Date.now() + ms;
  for (;;) {
    try { process.kill(pid, 0); } catch { return; }
    if (Date.now() > end) return;
    await sleep(200);
  }
}

/** One launch of the app with the screenshot harness, returning what the window script returned. */
async function launch(label, env, timeoutMs = 180000, extraArgs = []) {
  const shot = path.join(OUT, `${label}.png`);
  for (const f of [shot, `${shot}.eval.json`, `${shot}.err.txt`]) fs.rmSync(f, { force: true });
  const log = fs.openSync(path.join(OUT, `${label}.app.log`), 'w');
  // held to the sandbox: a write anywhere else is refused and fails the run (crates/mm-core/src/app/write_jail.rs)
  const args = [`--user-data-dir=${USERDATA}`, `--write-jail=${SANDBOX}`, ...extraArgs];
  if (process.platform === 'linux') args.push('--no-sandbox');
  const child = spawn(BIN, args, {
    cwd: root,
    env: { ...process.env, MM_SHOT: shot, ...env },
    stdio: ['ignore', log, log],
    detached: process.platform !== 'win32',
  });
  // a path that is not there fails at once, not after three minutes of waiting for a window
  let startError = null;
  child.on('error', (e) => { startError = e; });
  // an app that exits on its own (the removal window, answered) ends the wait, with its code
  let exitCode = null;
  child.on('exit', (code) => { exitCode = code; });
  const deadline = Date.now() + timeoutMs;
  // the Tauri build answers in <shot>.eval.json and takes no picture (src-tauri/src/harness.rs)
  const answered = () => fs.existsSync(shot) || fs.existsSync(`${shot}.err.txt`) || fs.existsSync(`${shot}.eval.json`);
  while (Date.now() < deadline && !startError && exitCode === null && !answered()) await sleep(1000);
  await sleep(1500);
  stop(child);
  // Windows lets go of the files a moment after taskkill returns; elsewhere the pid is watched,
  // because a process that still holds the app's data is what the next launch would trip over
  if (process.platform === 'win32') await sleep(2500);
  else await gone(child.pid, 10000);
  fs.closeSync(log);
  const evaluated = readIfThere(`${shot}.eval.json`);
  return {
    result: evaluated ? JSON.parse(evaluated) : null,
    error: startError ? `could not start ${BIN}: ${startError.message}` : readIfThere(`${shot}.err.txt`),
    timedOut: Date.now() >= deadline,
    exitCode,
  };
}

const untouched = (d) => !d.added.length && !d.removed.length && !d.changed.length;

/**
 * The removal window answered, the way somebody leaving would: the mod installed again, then
 * Cancel (exit 3, nothing touched), then nothing ticked (exit 0, the mod stays), then everything
 * ticked (exit 4, the language folder and the game's own files back to what they were before the
 * first launch). The launches and the disk are handed in, so test/e2e-fixture.test.js can hold
 * the order and every verdict without a window.
 */
export async function answerRemoval({ launch, check, windowSteps, paks, langChanges, gameChanges }) {
  let ok = true;
  const again = await launch('5-install-again', { MM_EVAL: evalSeed() });
  ok = check('on disk: the mod is back, switched on', windowSteps(again, 'installing it again') && paks().length === 1, JSON.stringify(paks())) && ok;

  const cancelled = await launch('6-uninstall-cancel', { MM_EVAL: evalUninstall({ cancel: true }) }, 120000, ['--uninstall']);
  ok = check('Cancel tells the uninstaller to stop (exit 3)', cancelled.exitCode === EXIT.cancelled, `exit ${cancelled.exitCode}`) && ok;
  ok = check('and touches nothing', paks().length === 1, JSON.stringify(paks())) && ok;

  const kept = await launch('7-uninstall-keep', { MM_EVAL: evalUninstall({}) }, 120000, ['--uninstall']);
  ok = check('nothing ticked: the uninstaller goes on and keeps the app data (exit 0)', kept.exitCode === EXIT.done, `exit ${kept.exitCode}`) && ok;
  ok = check('and the mod stays in the game', paks().length === 1, JSON.stringify(paks())) && ok;

  const all = await launch('8-uninstall-everything', { MM_EVAL: evalUninstall({ mods: true, data: true, revert: true }) }, 120000, ['--uninstall']);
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

/** Run an installer with /S, the way an update arrives, and say whether it finished cleanly. */
function runInstaller(setup) {
  const r = spawnSync(setup, ['/S'], { stdio: 'ignore', timeout: 600000, windowsHide: true });
  return r.error ? `could not run ${setup}: ${r.error.message}` : r.status === 0 ? null : `${setup} exited with ${r.status}`;
}

const invokedDirectly = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (invokedDirectly) {
  if (UPGRADE && !APP) throw new Error('--upgrade replaces an installed app: name it with --app');
  // a checkout runs the page Vite built (an installed app carries its own)
  if (!fs.existsSync(BIN)) throw new Error(`${BIN} is not built: npm run build:app`);
  const keep = process.argv.includes('--keep');
  const node = process.execPath;
  const report = { steps: [] };
  const check = (name, ok, detail = '') => {
    report.steps.push({ name, ok: Boolean(ok), detail: ok ? '' : detail });
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${!ok && detail ? `: ${detail}` : ''}`);
    return Boolean(ok);
  };
  const windowSteps = (launched, label) => {
    if (!launched.result) return check(`${label}: the window script ran`, false, launched.error || (launched.timedOut ? 'the window never finished' : 'no result was written'));
    // a script that reported nothing checked nothing, and a run of nothing is not a pass
    if (!launched.result.steps?.length) return check(`${label}: the window script reported its steps`, false, 'it reported none');
    let ok = true;
    for (const s of launched.result.steps) ok = check(s.name, s.ok, s.detail) && ok;
    return ok;
  };

  fs.rmSync(OUT, { recursive: true, force: true });
  fs.mkdirSync(OUT, { recursive: true });
  report.app = APP || 'this source tree';
  console.log(`the app under test: ${report.app}`);
  // seed adds to whatever game tree and userdata are already there, and a pak or a manifest left
  // by an earlier run would put mods in My mods that this run never installed
  fs.rmSync(USERDATA, { recursive: true, force: true });
  fs.rmSync(path.join(SANDBOX, 'steamapps'), { recursive: true, force: true });
  execFileSync(node, ['tools/dev/sandbox.js', 'seed', '--no-mods'], { cwd: root, stdio: 'inherit' });
  const seeded = seedCaches();
  console.log(`fixture archive ${seeded.bytes} bytes, sha256 ${seeded.sha256.slice(0, 12)}`);
  const before = snapshot(LANG_DIR);
  // the game's own folder, where the search-path patch writes gameinfo: a removal that puts the
  // game back has to leave it as the sandbox seeded it
  const GAME_DOTA = path.join(path.dirname(LANG_DIR), 'dota');
  const gameBefore = snapshot(GAME_DOTA);

  const langChosen = () => {
    try { return JSON.parse(fs.readFileSync(path.join(USERDATA, 'settings.json'), 'utf8')).langSuffix; } catch { return null; }
  };
  const claims = () => {
    try { return (JSON.parse(fs.readFileSync(path.join(LANG_DIR, OWNERSHIP), 'utf8')).files || []).filter((f) => f !== NOTICE_PAK); } catch { return ['(no ownership note)']; }
  };

  let passed = false;
  const first = UPGRADE
    ? await launch('1-seed-old-version', { MM_EVAL: evalSeed({ off: true, favorite: true }) })
    : await launch('1-install', { MM_CAT: MOD.categoryId, MM_EVAL: EVAL_INSTALL });
  if (UPGRADE) report.from = first.result?.version || null;
  if (windowSteps(first, 'first launch')
    && check('the app installed into the sandbox language folder, dota_russian', langChosen() === 'russian',
      `it chose dota_${langChosen()}: a -language in Steam launch options outside the sandbox decides that`)) {
    const d = setNoticeAside(difference(before, snapshot(LANG_DIR)));
    const pak = d.added.length === 1 && /^pak\d+_dir\.vpk\.off$/i.test(d.added[0]) ? d.added[0] : null;
    if (check('on disk: one new pak, renamed .off, and none of the files already there touched', pak && !d.removed.length && !d.changed.length, JSON.stringify(d))
      // the note is the release before this one's own bookkeeping when it seeded the mod (2.10.0
      // writes it only from its screens), so after an update it is the new version's to keep: the
      // second launch checks it claims nothing once the mod is gone
      && (UPGRADE || check('the ownership note claims that pak and nothing else', JSON.stringify(claims()) === JSON.stringify([pak.replace(/\.off$/i, '')]), JSON.stringify(claims())))
      && (!UPGRADE || ((why) => check(`the installer updates ${report.from || 'the last release'} in place, asking nothing`, !why, why || ''))(runInstaller(UPGRADE)))) {
      const second = await launch('2-remove', { MM_VIEW: 'library', MM_EVAL: EVAL_REMOVE });
      let updated = true;
      if (UPGRADE) {
        let favorites = [];
        try { favorites = JSON.parse(fs.readFileSync(path.join(USERDATA, 'settings.json'), 'utf8')).favorites || []; } catch { /* checked next */ }
        updated = checkUpdated({ check, reported: second.result?.version, from: report.from,
          want: JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8')).version, favorites });
      }
      if (windowSteps(second, 'second launch')) {
        const back = setNoticeAside(difference(before, snapshot(LANG_DIR)));
        passed = check('on disk: the language folder is exactly as it was before', !back.added.length && !back.removed.length && !back.changed.length, JSON.stringify(back))
          && check('the ownership note claims nothing any more', claims().length === 0, JSON.stringify(claims()));
      }
      if (!updated) passed = false;
    }
  }

  /* The removal window, which nothing else here reaches.
     Last, because it must not disturb the run above it, and because by now the language folder
     is back to what it was: if merely opening this window touches the game, that shows. */
  if (passed) {
    // the command line an Electron copy's updater runs when it replaces a version, flags and all
    const update = await launch('3-update', { MM_EVAL: EVAL_NOT_THE_REMOVAL_WINDOW }, 180000,
      ['--uninstall', '/S', '/KEEP_APP_DATA', '--updated']);
    passed = windowSteps(update, 'an update') && passed;

    const removal = await launch('4-uninstall', { MM_EVAL: EVAL_UNINSTALL_WINDOW }, 180000, ['--uninstall']);
    passed = windowSteps(removal, 'the removal window') && passed;

    const after = setNoticeAside(difference(before, snapshot(LANG_DIR)));
    passed = check('opening the removal window changed nothing in the game folder',
      !after.added.length && !after.removed.length && !after.changed.length, JSON.stringify(after)) && passed;

    passed = await answerRemoval({
      launch, check, windowSteps,
      paks: () => setNoticeAside(difference(before, snapshot(LANG_DIR))).added.filter((n) => /^pak\d+_dir\.vpk$/i.test(n)),
      langChanges: () => setNoticeAside(difference(before, snapshot(LANG_DIR))),
      gameChanges: () => difference(gameBefore, snapshot(GAME_DOTA)),
    }) && passed;
  }

  const appLog = path.join(USERDATA, 'logs', 'tauri.log');
  const logText = readIfThere(appLog);
  const { unresolved, refused, escaped, jailed } = logProblems(logText);
  passed = check('every launch was held to the sandbox', jailed, 'the app log never said "write jail: writes held to"') && passed;
  passed = check('the app tried to write nowhere outside the sandbox', !escaped.length, escaped.slice(0, 3).join(' / ')) && passed;
  passed = check('the app log has no unresolved name in it', !unresolved.length, unresolved.slice(0, 3).join(' / ')) && passed;
  passed = check('the IPC gate refused none of the window\'s calls', !refused.length, refused.slice(0, 3).join(' / ')) && passed;
  if (logText !== null) fs.writeFileSync(path.join(OUT, 'app.log'), logText);

  report.passed = passed;
  fs.writeFileSync(path.join(OUT, 'report.json'), `${JSON.stringify(report, null, 2)}\n`);
  if (!keep) execFileSync(node, ['tools/dev/sandbox.js', 'reset'], { cwd: root, stdio: 'ignore' });
  console.log(passed ? `end-to-end: a mod was installed, switched off and on, and removed through the window${UPGRADE ? `, across an update from ${report.from}` : ''}, and the removal window opens only for a removal and does what it is told` : 'end-to-end: FAILED, see e2e-output/');
  process.exitCode = passed ? 0 : 1;
}
