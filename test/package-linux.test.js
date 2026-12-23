// What the Linux release files are made with (gpui/tools/package-linux.mjs): the .deb whole, since it
// is written without any Linux tool, and the parts of the .rpm and the AppImage that are text. The
// released 5.x copies install these files by name and start the program again at its old path.
const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const zlib = require('node:zlib');

const ROOT = path.join(__dirname, '..');
const read = (...parts) => fs.readFileSync(path.join(ROOT, ...parts), 'utf8');
const pkg = JSON.parse(read('package.json'));
const load = () => import('../gpui/tools/package-linux.mjs');
const DATE = new Date('2026-12-22T10:00:00Z');

/** The least of a Linux program that names libraries, and versions of their symbols. */
function program(needs, { machine = 62, weak = [] } = {}) {
  const base = 0x400000;
  const buf = Buffer.alloc(0x2000);
  buf.write('\x7fELF', 0, 'latin1');
  buf[4] = 2;
  buf[5] = 1;
  buf.writeUInt16LE(machine, 18);
  buf.writeBigUInt64LE(64n, 32);
  buf.writeUInt16LE(56, 54);
  buf.writeUInt16LE(2, 56);
  const segment = (at, type, offset, size) => {
    buf.writeUInt32LE(type, at);
    buf.writeBigUInt64LE(BigInt(offset), at + 8);
    buf.writeBigUInt64LE(BigInt(base + offset), at + 16);
    buf.writeBigUInt64LE(BigInt(size), at + 32);
  };
  segment(64, 1, 0, buf.length);
  segment(120, 2, 0x200, 0x400);
  let text = 0x1001;
  const name = (s) => {
    const at = text - 0x1000;
    text += buf.write(`${s}\0`, text, 'latin1');
    return at;
  };
  const tags = [];
  let need = 0x800;
  const versioned = Object.entries(needs).filter(([, versions]) => versions.length);
  for (const lib of Object.keys(needs)) tags.push([1, name(lib)]);
  versioned.forEach(([lib, versions], i) => {
    buf.writeUInt16LE(versions.length, need + 2);
    buf.writeUInt32LE(name(lib), need + 4);
    buf.writeUInt32LE(16, need + 8);
    versions.forEach((v, n) => {
      const aux = need + 16 + n * 16;
      buf.writeUInt16LE(weak.includes(v) ? 2 : 0, aux + 4);
      buf.writeUInt32LE(name(v), aux + 8);
      buf.writeUInt32LE(n + 1 < versions.length ? 16 : 0, aux + 12);
    });
    const size = 16 + versions.length * 16;
    buf.writeUInt32LE(i + 1 < versioned.length ? size : 0, need + 12);
    need += size;
  });
  tags.push([5, base + 0x1000]);
  if (versioned.length) tags.push([0x6ffffffe, base + 0x800], [0x6fffffff, versioned.length]);
  tags.forEach(([k, v], i) => {
    buf.writeBigUInt64LE(BigInt(k), 0x200 + i * 16);
    buf.writeBigUInt64LE(BigInt(v), 0x208 + i * 16);
  });
  return buf;
}

const NEEDS = { 'libxkbcommon-x11.so.0': [], 'libssl.so.3': ['OPENSSL_3.0.0'], 'libc.so.6': ['GLIBC_2.2.5', 'GLIBC_2.34'], 'libm.so.6': ['GLIBC_2.29'] };

/** An ar archive's members, read the way dpkg does. */
function members(buf) {
  assert.equal(buf.toString('latin1', 0, 8), '!<arch>\n');
  const out = [];
  for (let at = 8; at < buf.length;) {
    assert.equal(buf.toString('latin1', at + 58, at + 60), '`\n');
    const size = Number(buf.toString('latin1', at + 48, at + 58));
    out.push({ name: buf.toString('latin1', at, at + 16).trim(), bytes: buf.subarray(at + 60, at + 60 + size) });
    at += 60 + size + (size % 2);
  }
  return out;
}

/** A tar's entries by name, with every header's checksum checked. */
function entries(buf) {
  const out = new Map();
  const text = (at, n) => buf.toString('utf8', at, at + n).replace(/\0.*$/s, '');
  for (let at = 0; buf[at];) {
    const header = Buffer.from(buf.subarray(at, at + 512));
    header.fill(' ', 148, 156);
    assert.equal(parseInt(text(at + 148, 8), 8), header.reduce((a, b) => a + b, 0));
    const size = parseInt(text(at + 124, 12), 8);
    out.set(text(at, 100), {
      mode: parseInt(text(at + 100, 8), 8),
      type: text(at + 156, 1),
      owner: [parseInt(text(at + 108, 8), 8), parseInt(text(at + 116, 8), 8)],
      bytes: buf.subarray(at + 512, at + 512 + size),
    });
    at += 512 + Math.ceil(size / 512) * 512;
  }
  return out;
}

async function builtDeb(version = '6.0.0') {
  const { buildDeb } = await load();
  const exe = program(NEEDS);
  const file = buildDeb({ exe, version, pkg, date: DATE, licences: 'the crates' });
  const [mark, control, data] = members(file);
  return { exe, file, mark, control: entries(zlib.gunzipSync(control.bytes)), data: entries(zlib.gunzipSync(data.bytes)), names: members(file).map((m) => m.name) };
}

test('the libraries a program names are read, with the versions it cannot do without', async () => {
  const { elfNeeds } = await import('../gpui/tools/lib/programs.mjs');
  assert.deepEqual(elfNeeds(program(NEEDS)), NEEDS);
  assert.deepEqual(elfNeeds(program({ 'libc.so.6': ['GLIBC_2.34', 'GLIBC_2.39'] }, { weak: ['GLIBC_2.39'] })), { 'libc.so.6': ['GLIBC_2.34'] });
  assert.deepEqual(elfNeeds(program({})), {});
  assert.throws(() => elfNeeds(Buffer.from('MZ')), /not a 64-bit Linux program/);
  assert.throws(() => elfNeeds(program({}, { machine: 183 })), /another processor/);
});

test('a library no package is known for, or a newer glibc than Mint 21 has, stops the build', async () => {
  const { checkNeeds } = await load();
  checkNeeds(NEEDS);
  assert.throws(() => checkNeeds({ 'libgtk-3.so.0': [] }), /needs libgtk-3\.so\.0/);
  assert.throws(() => checkNeeds({ 'libc.so.6': ['GLIBC_2.4', 'GLIBC_2.39'] }), /needs glibc 2\.39/);
});

test('the packages ask for what the program names and what it opens later', async () => {
  const { debDepends, rpmRequires } = await load();
  assert.deepEqual(debDepends(NEEDS), ['ca-certificates', 'libc6 (>= 2.34)', 'libssl3t64 | libssl3', 'libvulkan1', 'libwayland-client0', 'libxkbcommon-x11-0', 'xdg-utils']);
  const requires = rpmRequires(NEEDS);
  for (const want of ['libc.so.6()(64bit)', 'libc.so.6(GLIBC_2.34)(64bit)', 'libssl.so.3(OPENSSL_3.0.0)(64bit)', 'libvulkan.so.1()(64bit)', 'xdg-utils']) assert.ok(requires.includes(want), want);
});

test('the .deb is the archive dpkg reads', async () => {
  const { names, mark, control, data, exe } = await builtDeb();
  assert.deepEqual(names, ['debian-binary', 'control.tar.gz', 'data.tar.gz']);
  assert.equal(mark.bytes.toString(), '2.0\n');
  for (const [name, entry] of [...control, ...data]) {
    assert.deepEqual(entry.owner, [0, 0], name);
    if (entry.type === '5') assert.equal(entry.mode, 0o755, name);
  }
  const app = data.get('./opt/Dota 2 Mod Manager/dota2-mod-manager');
  assert.equal(app.mode, 0o755);
  assert.ok(app.bytes.equals(exe));
  assert.equal(control.get('./postinst').mode, 0o755);
  assert.equal(control.get('./postrm').mode, 0o755);
  assert.equal(data.get('./usr/share/applications/dota2-mod-manager.desktop').mode, 0o644);
  // every folder comes before what lies in it, or dpkg has nowhere to put it
  const seen = new Set();
  for (const name of data.keys()) {
    const parent = name.replace(/[^/]+\/?$/, '');
    assert.ok(!parent || seen.has(parent), name);
    seen.add(name);
  }
  // and its checksums are over the files it carries
  for (const line of control.get('./md5sums').bytes.toString().trim().split('\n')) {
    const [sum, file] = line.split(/ {2}(.*)/);
    assert.equal(crypto.createHash('md5').update(data.get(`./${file}`).bytes).digest('hex'), sum, file);
  }
});

test('a real tar unpacks what we wrote', async (t) => {
  const { data, file } = await builtDeb();
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-deb-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.writeFileSync(path.join(dir, 'data.tar'), zlib.gunzipSync(members(file)[2].bytes));
  let listed;
  try {
    listed = execFileSync('tar', ['-tf', 'data.tar'], { cwd: dir, encoding: 'utf8' });
  } catch (e) {
    if (e.code === 'ENOENT') return t.skip('no tar here');
    throw e;
  }
  assert.deepEqual(listed.trim().split(/\r?\n/), [...data.keys()]);
});

test('the package replaces the released one: its name, its vendor, a beta before its release', async () => {
  const { control } = await builtDeb('6.0.0-beta.1');
  const text = control.get('./control').bytes.toString();
  const field = (name) => new RegExp(`^${name}: (.*)$`, 'm').exec(text)?.[1];
  assert.equal(field('Package'), 'dota-2-mod-manager');
  assert.equal(field('Version'), '6.0.0~beta.1');
  assert.equal(field('Architecture'), 'amd64');
  assert.equal(field('Maintainer'), 'TheFleece <hello@dota2modmanager.com>');
  assert.equal(field('Description'), 'Mods for Dota 2, without the file juggling');
  assert.ok(text.endsWith('\n') && !/\n\n/.test(text));
});

test('the scripts take over the command 5.x registered with update-alternatives', async () => {
  const { control } = await builtDeb();
  const postinst = control.get('./postinst').bytes.toString();
  assert.match(postinst, /update-alternatives --remove dota2-mod-manager '\/opt\/Dota 2 Mod Manager\/dota2-mod-manager'/);
  assert.match(postinst, /ln -sfn '\/opt\/Dota 2 Mod Manager\/dota2-mod-manager' \/usr\/bin\/dota2-mod-manager/);
  // an update runs the old postrm too, and it must leave the command alone
  assert.match(control.get('./postrm').bytes.toString(), /"\$1" = remove \] \|\| exit 0/);
});

test('the .rpm lists every file and makes its command after the old package is gone', async () => {
  const { rpmSpec, packageFiles } = await load();
  const files = packageFiles(program(NEEDS), 'rpm', 'the crates');
  const spec = rpmSpec({ files, needs: NEEDS, version: '6.0.0-beta.1', pkg: { ...pkg, description: '100% mods' }, stage: '/tmp/x' });
  assert.match(spec, /^Version: 6\.0\.0~beta\.1$/m);
  assert.match(spec, /^100%% mods$/m);
  assert.match(spec, /^Requires: libxkbcommon-x11\.so\.0\(\)\(64bit\)$/m);
  assert.ok(spec.includes('%attr(0755,root,root) "/opt/Dota 2 Mod Manager/dota2-mod-manager"'));
  assert.ok(spec.includes('%dir %attr(0755,root,root) "/opt/Dota 2 Mod Manager"'));
  for (const f of files) assert.ok(spec.includes(`"${f.path}"`), f.path);
  assert.ok(!spec.includes('"/usr/share"'), "the system's folders are not the package's");
  assert.ok(spec.indexOf('ln -sfn') > spec.indexOf('%posttrans'));
  assert.ok(!/^%post$/m.test(spec));
});

test('the menu entry carries the name the window goes by, and opens links and presets; the licences are inside', async () => {
  const { data } = await builtDeb();
  const { appDirFiles, APP_ID } = await load();
  // the AppImage writes the same entry for itself on its first start
  assert.equal(APP_ID, /const APP_ID: &str = "([^"]*)"/.exec(read('gpui', 'crates', 'mm-core', 'src', 'catalog', 'deep_links.rs'))[1]);
  const image = new Map(appDirFiles({ exe: program({}), version: '6.0.0', licences: 'the crates' }).map((f) => [f.path, f]));
  const installed = data.get(`./usr/share/applications/${APP_ID}.desktop`).bytes.toString();
  assert.match(installed, /^Exec="\/opt\/Dota 2 Mod Manager\/dota2-mod-manager" %u$/m);
  for (const text of [installed, image.get(`/${APP_ID}.desktop`).bytes.toString()]) {
    assert.match(text, new RegExp(`^StartupWMClass=${APP_ID}$`, 'm'));
    assert.match(text, new RegExp(`^Icon=${APP_ID}$`, 'm'));
    assert.match(text, /^MimeType=x-scheme-handler\/d2mm;application\/x-d2mm;$/m);
  }
  for (const file of [data.get('./opt/Dota 2 Mod Manager/THIRD-PARTY-LICENSES.txt'), image.get('/THIRD-PARTY-LICENSES.txt')]) assert.equal(file.bytes.toString(), 'the crates');
  assert.ok(image.has(`/${APP_ID}.png`) && image.has('/AppRun'));
  assert.match(data.get(`./usr/share/mime/packages/${APP_ID}.xml`).bytes.toString(), /type="application\/x-d2mm"[^]*pattern="\*\.d2mm"/);
});

test('an icon lies in the folder of its own size', async () => {
  const { data } = await builtDeb();
  const icons = [...data].filter(([name]) => name.endsWith('.png'));
  assert.ok(icons.some(([name]) => name.includes('/48x48/')) && icons.some(([name]) => name.includes('/512x512/')));
  for (const [name, { bytes }] of icons) assert.ok(name.includes(`/${bytes.readUInt32BE(16)}x${bytes.readUInt32BE(20)}/`), name);
});

test('AppRun ends at once for an update made on quit, and otherwise hands its arguments over', async (t) => {
  const { APP_RUN } = await load();
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-apprun-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.mkdirSync(path.join(dir, 'usr', 'bin'), { recursive: true });
  fs.mkdirSync(path.join(dir, 'usr', 'lib', 'libb.so.1'), { recursive: true });
  // The program here is a script, and on Linux the loader's own variable would stop the `sh` that runs
  // it before its first line. Under another name it reaches the script, which answers for the loader.
  const asked = 'LD_TRACE_LOADED_OBJECTS=1 "$program"';
  assert.ok(APP_RUN.includes(asked));
  fs.writeFileSync(path.join(dir, 'AppRun'), APP_RUN.replace(asked, 'TRACED=1 "$program"'), { mode: 0o755 });
  fs.writeFileSync(path.join(dir, 'usr', 'bin', 'dota2-mod-manager'), `#!/bin/sh
if [ -n "$TRACED" ]; then
  printf '\\tlibc.so.6 => /lib/libc.so.6 (0x0)\\n\\tliba.so.1 => not found\\n'
  case "$LD_LIBRARY_PATH" in *libb*) ;; *) printf '\\tlibb.so.1 => not found\\n' ;; esac
  exit 0
fi
printf '%s|' "$#" "$@" "\${LD_LIBRARY_PATH##*/}" "\${APPIMAGE_SILENT_INSTALL-none}"
`, { mode: 0o755 });
  const start = (env) => execFileSync('sh', ['AppRun', 'd2mm://preset/a b', 'c'], { cwd: dir, encoding: 'utf8', env: { ...process.env, LD_LIBRARY_PATH: '', APPIMAGE_SILENT_INSTALL: 'true', ...env } });
  try {
    assert.equal(start({}), '2|d2mm://preset/a b|c|libb.so.1|none|');
  } catch (e) {
    if (e.code === 'ENOENT') return t.skip('no sh here');
    throw e;
  }
  assert.equal(start({ APPIMAGE_EXIT_AFTER_INSTALL: 'true' }), '');
});

test('latest-linux.yml names all three files, the AppImage first', async () => {
  const { APPIMAGE, DEB, RPM } = await load();
  const { updateYml } = await import('../gpui/tools/lib/release.mjs');
  const files = [APPIMAGE, DEB, RPM].map((file) => ({ file, bytes: Buffer.from(file) }));
  const yml = updateYml({ version: '6.0.0', files, date: DATE });
  const sha = (file) => crypto.createHash('sha512').update(file).digest('base64');
  assert.equal(yml, `version: 6.0.0
files:
${[APPIMAGE, DEB, RPM].map((f) => `  - url: ${f}\n    sha512: ${sha(f)}\n    size: ${f.length}\n`).join('')}path: ${APPIMAGE}
sha512: ${sha(APPIMAGE)}
releaseDate: '2026-12-22T10:00:00.000Z'
`);
});

test('the release files keep the names the installed copies ask for', async () => {
  const { APPIMAGE, DEB, RPM } = await load();
  assert.deepEqual([APPIMAGE, DEB, RPM], ['Dota-2-Mod-Manager.AppImage', 'Dota-2-Mod-Manager-amd64.deb', 'Dota-2-Mod-Manager-x86_64.rpm']);
  const rust = await import('../tools/tauri-release.mjs');
  assert.deepEqual([APPIMAGE, DEB, RPM], [rust.APPIMAGE, rust.DEB, rust.RPM]);
});

test("ldd's answer is read, without what it did not find", async () => {
  const { lddPaths } = await load();
  assert.deepEqual(lddPaths('\tlinux-vdso.so.1 (0x1)\n\tlibssl.so.3 => /lib/x/libssl.so.3 (0x2)\n\tliba.so => not found\n\t/lib64/ld-linux-x86-64.so.2 (0x3)\n'), { 'libssl.so.3': '/lib/x/libssl.so.3' });
});
