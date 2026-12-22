#!/usr/bin/env node
/*
 * The Windows files of a release, out of one built mm-gpui.exe:
 *
 *   Dota-2-Mod-Manager-Setup.exe     gpui/installer/windows/installer.nsi around the exe
 *   Dota-2-Mod-Manager-Portable.exe  the exe itself: a copy with no uninstall.exe beside it is a portable one
 *   portable.yml                     what a portable copy checks its update against
 *   latest.yml                       what electron-updater in the installed 5.x copies reads
 *
 * The names are the ones electron-builder gave them, because the installed copies ask for them.
 *
 * Usage: node gpui/tools/package-win.mjs --exe <mm-gpui.exe> [--version x.y.z] [--out dist] [--makensis <path>]
 */
import { execFileSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import portableManifest from '../../tools/portable-manifest.js';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SCRIPT = path.join(ROOT, 'gpui', 'installer', 'windows', 'installer.nsi');
export const SETUP = 'Dota-2-Mod-Manager-Setup.exe';

/**
 * What Windows 10 has in System32 since build 15063, the oldest one installer.nsi lets in (ICU came
 * with it). A list of what is allowed, not of what is not: a DLL
 * nobody thought of is the one that stops the app on somebody else's machine with no window at all.
 */
const IN_WINDOWS = new Set([
  'advapi32', 'avrt', 'bcrypt', 'bcryptprimitives', 'cfgmgr32', 'combase', 'comctl32', 'comdlg32', 'crypt32',
  'cryptbase', 'd2d1', 'd3d11', 'd3d12', 'd3dcompiler_47', 'dbghelp', 'dcomp', 'dnsapi', 'dwmapi', 'dwrite', 'dxgi',
  'gdi32', 'gdiplus', 'hid', 'icuin', 'icuuc', 'imm32', 'iphlpapi', 'kernel32', 'kernelbase', 'mf', 'mfplat', 'mfreadwrite', 'mmdevapi',
  'msimg32', 'msvcrt', 'ncrypt', 'netapi32', 'normaliz', 'ntdll', 'ole32', 'oleacc', 'oleaut32', 'opengl32', 'pdh', 'powrprof',
  'propsys', 'psapi', 'rpcrt4', 'rstrtmgr', 'secur32', 'setupapi', 'shcore', 'shell32', 'shlwapi', 'sspicli', 'ucrtbase',
  'uiautomationcore', 'urlmon', 'user32', 'userenv', 'usp10', 'uxtheme', 'version', 'windowscodecs', 'winhttp', 'wininet',
  'winmm', 'winspool.drv', 'wintrust', 'ws2_32', 'wtsapi32', 'xinput1_4',
]);

/** The DLLs a 64-bit exe asks Windows for, delay-loaded ones included, in the order it names them. */
export function importedDlls(buf) {
  const bad = (why) => new Error(`not a 64-bit Windows program: ${why}`);
  if (buf.length < 64 || buf.toString('latin1', 0, 2) !== 'MZ') throw bad('no MZ header');
  const pe = buf.readUInt32LE(0x3c);
  if (pe + 24 > buf.length || buf.toString('latin1', pe, pe + 4) !== 'PE\0\0') throw bad('no PE header');
  if (buf.readUInt16LE(pe + 4) !== 0x8664) throw bad('built for another processor');
  const opt = pe + 24;
  if (buf.readUInt16LE(opt) !== 0x20b) throw bad('not PE32+');
  const sections = opt + buf.readUInt16LE(pe + 20);
  const count = buf.readUInt16LE(pe + 6);
  const offset = (rva) => {
    for (let i = 0; i < count; i++) {
      const s = sections + i * 40;
      const start = buf.readUInt32LE(s + 12);
      const size = Math.max(buf.readUInt32LE(s + 8), buf.readUInt32LE(s + 16));
      if (rva >= start && rva < start + size) return rva - start + buf.readUInt32LE(s + 20);
    }
    throw bad('an address outside every section');
  };
  const directories = buf.readUInt32LE(opt + 108);
  const names = [];
  const read = (index, entry, nameAt) => {
    const rva = index < directories ? buf.readUInt32LE(opt + 112 + index * 8) : 0;
    if (!rva) return;
    for (let at = offset(rva); ; at += entry) {
      const name = buf.readUInt32LE(at + nameAt);
      if (!name) return;
      const from = offset(name);
      names.push(buf.toString('latin1', from, buf.indexOf(0, from)));
    }
  };
  read(1, 20, 12); // the import table
  read(13, 32, 4); // the delay-load one
  return names;
}

/** The names that a clean Windows 10 does not have. */
export function missingInWindows(names) {
  return names.filter((name) => {
    const low = name.toLowerCase();
    if (/^(api|ext)-ms-win-/.test(low)) return false;
    return !IN_WINDOWS.has(low.replace(/\.dll$/, ''));
  });
}

/** VIProductVersion takes four numbers and nothing else: 6.0.0-beta.1 is 6.0.0.0. */
export function fourNumbers(version) {
  const m = /^(\d+)\.(\d+)\.(\d+)(?:-[0-9A-Za-z.-]+)?$/.exec(version);
  if (!m) throw new Error(`bad version "${version}": x.y.z or x.y.z-beta.n`);
  return `${m[1]}.${m[2]}.${m[3]}.0`;
}

/** A value inside a double-quoted NSIS string. */
export const nsisText = (text) => String(text).replace(/[\r\n]+/g, ' ').replace(/\$/g, '$$$$').replace(/"/g, '$\\"');

/**
 * latest.yml as electron-builder writes it. `path` and the outer `sha512` repeat the first file:
 * older electron-updaters read those. electron-updater refuses a file without its sha512 and a
 * version that is not semver, and compares the size with what it downloaded.
 */
export function latestYml({ version, file, bytes, date }) {
  const sha512 = crypto.createHash('sha512').update(bytes).digest('base64');
  return [
    `version: ${version}`,
    'files:',
    `  - url: ${file}`,
    `    sha512: ${sha512}`,
    `    size: ${bytes.length}`,
    `path: ${file}`,
    `sha512: ${sha512}`,
    `releaseDate: '${date.toISOString()}'`,
    '',
  ].join('\n');
}

/** The -D switches installer.nsi reads. */
export function nsisDefines({ version, exe, exeBytes, out, root, pkg }) {
  const defines = {
    VERSION: version,
    VERSION4: fourNumbers(version),
    ESTIMATED_KB: Math.ceil(exeBytes / 1024),
    // paths makensis opens itself, taken as they are
    APP_SOURCE: exe,
    OUT_FILE: out,
    ROOT: root,
    // text that ends up inside the script's strings
    PUBLISHER: nsisText(pkg.author),
    HOMEPAGE: nsisText(pkg.homepage),
    DESCRIPTION: nsisText(pkg.description),
  };
  return Object.entries(defines).map(([name, value]) => `-D${name}=${value}`);
}

function findMakensis(named) {
  const dirs = [...(process.env.PATH || '').split(path.delimiter), 'C:\\Program Files (x86)\\NSIS'].filter(Boolean);
  const places = named ? [named] : dirs.flatMap((dir) => [path.join(dir, 'makensis.exe'), path.join(dir, 'makensis')]);
  const found = places.find((p) => fs.existsSync(p) && fs.statSync(p).isFile());
  if (!found) throw new Error(named ? `no makensis at ${named}` : 'makensis is not in PATH nor in C:\\Program Files (x86)\\NSIS: install NSIS 3 or name it with --makensis');
  return found;
}

function main() {
  const { values } = parseArgs({
    options: { exe: { type: 'string' }, version: { type: 'string' }, out: { type: 'string', default: 'dist' }, makensis: { type: 'string' } },
  });
  if (!values.exe) throw new Error('usage: node gpui/tools/package-win.mjs --exe <mm-gpui.exe> [--version x.y.z] [--out dist] [--makensis <path>]');
  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8'));
  const version = (values.version || pkg.version).replace(/^v/, '');
  fourNumbers(version);
  const exe = path.resolve(values.exe);
  const out = path.resolve(values.out);
  const bytes = fs.readFileSync(exe);

  const missing = missingInWindows(importedDlls(bytes));
  if (missing.length) {
    throw new Error(`${path.basename(exe)} needs ${missing.join(', ')}, which a clean Windows 10 does not have: the app would not start there.\n`
      + 'Link the C runtime in (RUSTFLAGS=-C target-feature=+crt-static). If the DLL does come with Windows 10, add it to IN_WINDOWS in gpui/tools/package-win.mjs.');
  }

  const makensis = findMakensis(values.makensis);
  fs.mkdirSync(out, { recursive: true });
  const setup = path.join(out, SETUP);
  // a failed compile must not leave an earlier run's installer to be published as this one
  fs.rmSync(setup, { force: true });
  // -WX: a warning of makensis is a variable nobody sets or a function nobody calls, so a mistake
  execFileSync(makensis, ['-V3', '-WX', '-INPUTCHARSET', 'UTF8', ...nsisDefines({ version, exe, exeBytes: bytes.length, out: setup, root: ROOT, pkg }), SCRIPT], { stdio: 'inherit' });

  fs.copyFileSync(exe, path.join(out, portableManifest.FILE));
  portableManifest.build(out, version);
  fs.writeFileSync(path.join(out, 'latest.yml'), latestYml({ version, file: SETUP, bytes: fs.readFileSync(setup), date: new Date() }));
  for (const name of [SETUP, portableManifest.FILE, 'portable.yml', 'latest.yml']) console.log(path.join(out, name), fs.statSync(path.join(out, name)).size);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    main();
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
