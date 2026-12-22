// The Arch package (tools/gen-aur.js) is made from the release's AppImage, and says what that program
// needs: the same libraries the .deb is made with, by Arch's names.
const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const { execFileSync, spawnSync } = require('node:child_process');

const { pkgbuild, srcinfo, readManifest, depends } = require('../tools/gen-aur.js');
const { DEBIAN, desktopEntry } = require('../gpui/tools/package-linux.mjs');
const { updateYml } = require('../gpui/tools/lib/release.mjs');

const V = { version: '6.0.0', sha512: 'ab'.repeat(64) };
const quoted = (text) => [...text.matchAll(/'([^']+)'/g)].map((m) => m[1]);

test('every library the .deb knows has a package on Arch', () => {
  assert.doesNotThrow(() => depends(Object.keys(DEBIAN)));
  assert.throws(() => depends(['libnew.so.1']), /no Arch package is known for libnew\.so\.1/);
  for (const name of ['glibc', 'openssl', 'libxkbcommon-x11', 'vulkan-icd-loader', 'wayland']) assert.ok(depends().includes(name), name);
});

test('nothing of Electron is asked for, and both files ask for the same', () => {
  const build = pkgbuild(V);
  const info = srcinfo(V);
  assert.doesNotMatch(build + info, /gtk3|'nss'|libsecret|chrome-sandbox/);
  assert.deepEqual([...info.matchAll(/^\tdepends = (.+)$/gm)].map((m) => m[1]), depends());
  assert.deepEqual(quoted(/^depends=\((.*)\)$/m.exec(build)[1]), depends());
  assert.deepEqual(quoted(/^optdepends=\(([^)]*)\)$/m.exec(build)[1]), [...info.matchAll(/^\toptdepends = (.+)$/gm)].map((m) => m[1]));
});

test('the digest is the one the updater checks, out of our own update file', () => {
  const bytes = Buffer.from('an AppImage');
  const yml = updateYml({ version: '6.0.0', files: [{ file: 'Dota-2-Mod-Manager.AppImage', bytes }, { file: 'x.deb', bytes: Buffer.from('another') }], date: new Date() });
  assert.deepEqual(readManifest(yml), { version: '6.0.0', sha512: crypto.createHash('sha512').update(bytes).digest('hex') });
  assert.throws(() => readManifest('nothing'), /not the shape/);
});

test('an Electron release is refused: it needs other packages', () => {
  const yml = 'version: 5.1.0\nfiles:\n  - url: Dota-2-Mod-Manager.AppImage\n    sha512: YWI=\n    size: 5\n    blockMapSize: 3\npath: Dota-2-Mod-Manager.AppImage\nsha512: YWI=\n';
  assert.throws(() => readManifest(yml), /Electron build/);
});

test('the PKGBUILD is a script bash can read, and rewrites the menu entry the AppImage carries', (t) => {
  if (spawnSync('bash', ['--version']).status !== 0) return t.skip('no bash here');
  execFileSync('bash', ['-n'], { input: pkgbuild(V) });
  const seds = [...pkgbuild(V).matchAll(/sed -i -E (\S.*) squashfs-root\/\*\.desktop/g)].map((m) => m[1]);
  assert.equal(seds.length, 2);
  const out = execFileSync('bash', ['-c', `_appname=dota2-mod-manager; sed -E -e ${seds.join(' -e ')}`], { input: desktopEntry('AppRun'), encoding: 'utf8' });
  assert.match(out, /^Exec=\/usr\/bin\/dota2-mod-manager %u$/m);
  assert.match(out, /^Icon=dota2-mod-manager$/m);
});
