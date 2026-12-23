// What the Windows release files are made with (gpui/tools/package-win.mjs), and the names the
// installer script shares with the rest of the project. The copies people have read latest.yml and
// look for the registry keys by name: one letter off and they stop updating, or Windows lists the
// app twice.
const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.join(__dirname, '..');
const read = (...parts) => fs.readFileSync(path.join(ROOT, ...parts), 'utf8');
const pkg = JSON.parse(read('package.json'));
const script = read('gpui', 'installer', 'windows', 'installer.nsi');
const define = (name) => new RegExp(`^!define ${name} "([^"]*)"$`, 'm').exec(script)?.[1];
const load = () => import('../gpui/tools/package-win.mjs');

/** The least of a PE32+ file: one section, an import table and a delay-load table. */
function program({ imports = [], delayed = [], machine = 0x8664 }) {
  const buf = Buffer.alloc(0x1000);
  buf.write('MZ', 0, 'latin1');
  buf.writeUInt32LE(0x80, 0x3c);
  buf.write('PE\0\0', 0x80, 'latin1');
  buf.writeUInt16LE(machine, 0x84);
  buf.writeUInt16LE(1, 0x86); // sections
  buf.writeUInt16LE(0xf0, 0x94); // size of the optional header
  const opt = 0x98;
  buf.writeUInt16LE(0x20b, opt);
  buf.writeUInt32LE(16, opt + 108);
  // the section: at 0x200 in the file, at 0x5000 in memory
  const section = opt + 0xf0;
  buf.writeUInt32LE(0xe00, section + 8);
  buf.writeUInt32LE(0x5000, section + 12);
  buf.writeUInt32LE(0xe00, section + 16);
  buf.writeUInt32LE(0x200, section + 20);
  let text = 0x800;
  const table = (index, names, at, entry, nameAt) => {
    if (!names.length) return;
    buf.writeUInt32LE(at - 0x200 + 0x5000, opt + 112 + index * 8);
    names.forEach((name, i) => {
      buf.writeUInt32LE(text - 0x200 + 0x5000, at + i * entry + nameAt);
      text += buf.write(`${name}\0`, text, 'latin1');
    });
  };
  table(1, imports, 0x200, 20, 12);
  table(13, delayed, 0x400, 32, 4);
  return buf;
}

test('every DLL an exe names is read, the delay-loaded ones too', async () => {
  const { importedDlls } = await load();
  assert.deepEqual(importedDlls(program({ imports: ['KERNEL32.dll', 'VCRUNTIME140.dll'], delayed: ['d3d11.dll'] })), ['KERNEL32.dll', 'VCRUNTIME140.dll', 'd3d11.dll']);
  assert.deepEqual(importedDlls(program({})), []);
});

test('something that is not a 64-bit exe is refused by name, not read as having no imports', async () => {
  const { importedDlls } = await load();
  assert.throws(() => importedDlls(Buffer.from('#!/bin/sh')), /not a 64-bit Windows program/);
  assert.throws(() => importedDlls(program({ machine: 0xaa64 })), /another processor/);
});

test('a DLL that a clean Windows does not have is named', async () => {
  const { missingInWindows } = await load();
  assert.deepEqual(
    missingInWindows(['KERNEL32.dll', 'VCRUNTIME140.dll', 'api-ms-win-crt-heap-l1-1-0.dll', 'MSVCP140.dll', 'libunwind.dll', 'icuuc.dll', 'libc++.dll']),
    ['VCRUNTIME140.dll', 'MSVCP140.dll', 'libunwind.dll', 'libc++.dll'],
  );
});

test('the version Windows shows has four numbers, a beta included', async () => {
  const { fourNumbers } = await load();
  assert.equal(fourNumbers('6.0.0'), '6.0.0.0');
  assert.equal(fourNumbers('6.1.2-beta.3'), '6.1.2.0');
  assert.throws(() => fourNumbers('6.0'), /bad version/);
});

test('latest.yml has every field electron-updater reads, over the bytes of the installer', async () => {
  const { latestYml, SETUP } = await load();
  const bytes = Buffer.from('pretend this is an installer');
  const sha512 = crypto.createHash('sha512').update(bytes).digest('base64');
  assert.equal(latestYml({ version: '6.0.0', file: SETUP, bytes, date: new Date('2026-12-22T10:00:00Z') }), `version: 6.0.0
files:
  - url: Dota-2-Mod-Manager-Setup.exe
    sha512: ${sha512}
    size: ${bytes.length}
path: Dota-2-Mod-Manager-Setup.exe
sha512: ${sha512}
releaseDate: '2026-12-22T10:00:00.000Z'
`);
});

test('text cannot end an NSIS string or name a variable in it', async () => {
  const { nsisText } = await load();
  assert.equal(nsisText('a "b" for $5\nand more'), 'a $\\"b$\\" for $$5 and more');
});

test('the script is given every define it uses and does not set itself', async () => {
  const { nsisDefines } = await load();
  const given = nsisDefines({ version: '6.0.0', exe: 'a.exe', exeBytes: 2049, out: 'b.exe', root: '.', pkg, licences: 'c.txt' }).map((d) => d.slice(2, d.indexOf('=')));
  for (const name of given) assert.ok(script.includes(`\${${name}}`), `installer.nsi does not use ${name}`);
  const own = new Set([...script.matchAll(/^!define (\w+)/gm)].map((m) => m[1]));
  // LogicLib's and NSIS's own words are the mixed-case ones; ours are capitals
  const ours = new Set([...script.matchAll(/\$\{([A-Z][A-Z0-9_]+)\}/g)].map((m) => m[1]));
  const provided = new Set([...own, ...given, 'LANG_ENGLISH', 'LANG_RUSSIAN', 'NSIS_MAX_STRLEN', 'UN', 'FLAG', 'VAR', 'DO', 'NAME']);
  assert.deepEqual([...ours].filter((name) => !provided.has(name)), []);
});

test("the registry keys are electron-builder's, so Windows lists one program", () => {
  // what the 5.x installers registered: the uuid v5 of the appId in electron-builder's own namespace
  const hash = crypto.createHash('sha1').update(Buffer.from('50e065bc313411e69bab38c9862bdaf3', 'hex')).update('com.thefleece.dota2modmanager').digest();
  hash[6] = (hash[6] & 0x0f) | 0x50;
  hash[8] = (hash[8] & 0x3f) | 0x80;
  const guid = hash.toString('hex', 0, 16).replace(/^(.{8})(.{4})(.{4})(.{4})(.{12})$/, '$1-$2-$3-$4-$5');
  assert.equal(define('APP_GUID'), guid);
  assert.equal(define('APP_ID'), 'com.thefleece.dota2modmanager');
  assert.equal(define('PRODUCT'), 'Dota 2 Mod Manager');
  assert.equal(define('APP_EXE'), `${pkg.productName}.exe`);
  assert.equal(define('PROG_ID'), 'Dota 2 Mod Manager preset');
});

test('the script and mm-core agree on the uninstaller and the sign-in line', () => {
  const core = (...parts) => read('gpui', 'crates', 'mm-core', 'src', 'app', ...parts);
  const constant = (text, name) => new RegExp(`pub const ${name}: &str = "([^"]*)"`).exec(text)?.[1];
  assert.equal(define('UNINSTALLER'), constant(core('portable_update.rs'), 'UNINSTALLER'));
  assert.equal(define('LOGIN_ITEM_NAME'), constant(core('tray.rs'), 'LOGIN_ITEM_NAME'));
  assert.equal(define('BACKGROUND_ARG'), constant(core('tray.rs'), 'BACKGROUND_ARG'));
});

test('the release files keep the names the installed copies ask for', async () => {
  const { SETUP } = await load();
  assert.equal(SETUP, 'Dota-2-Mod-Manager-Setup.exe');
  assert.equal(require('../tools/portable-manifest.js').FILE, 'Dota-2-Mod-Manager-Portable.exe');
});
