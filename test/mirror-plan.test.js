/* What the release mirror decides to publish and clean up (tools/mirror-plan.js).
 * The preview-mirror decisions moved to gpui/crates/mm-ci/src/r2/tests.rs with `mm-ci r2-sync`.
 */
const test = require('node:test');
const assert = require('node:assert/strict');

// ---------- the release mirror ----------

test('a beta shares the folder with the release, and never its file names', () => {
  /* The manifests have names of their own; the binaries do not. A beta uploaded under the
     ordinary names would stand where the installer latest.yml describes, and every copy that
     cannot reach GitHub would fetch a build it was never offered and fail its checksum. */
  const { releasePlan } = require('../tools/mirror-plan.js');
  const beta = releasePlan('2.7.0-beta.1');

  assert.equal(beta.beta, true);
  assert.deepEqual(beta.uploads.map((u) => u.name), [
    'beta.yml',
    'beta-linux.yml',
    'Dota-2-Mod-Manager-Setup-beta.exe',
    'Dota-2-Mod-Manager-Portable-beta.exe',
    'Dota-2-Mod-Manager-beta.AppImage',
    'Dota-2-Mod-Manager-amd64-beta.deb',
    'Dota-2-Mod-Manager-x86_64-beta.rpm',
    'beta.json',
  ]);
  assert.equal(beta.uploads.filter((u) => u.retarget).length, 2, 'both feeds have to ask for the -beta copies');
  assert.equal(beta.uploads.find((u) => u.name === 'beta.json').json, 'beta', 'and the Rust copies\' feed too');
  assert.equal(beta.uploads.some((u) => u.name === 'latest.yml'), false, 'a beta never writes the release feed');
});

test('a release carries the beta feed too, and it costs two files rather than a second copy', () => {
  /* The bucket also holds the mod mirror and was at 8.77 GB of the free 10 GB, so the beta
     channel points at the release's own binaries instead of a duplicate set. */
  const { releasePlan } = require('../tools/mirror-plan.js');
  const out = releasePlan('2.7.0');
  const named = out.uploads.map((u) => `${u.asset} -> ${u.name}`);

  assert.equal(out.beta, false);
  assert.deepEqual(named, [
    'latest.yml -> latest.yml',
    'latest-linux.yml -> latest-linux.yml',
    'portable.yml -> portable.yml',
    'Dota-2-Mod-Manager-Setup.exe -> Dota-2-Mod-Manager-Setup.exe',
    'Dota-2-Mod-Manager-Portable.exe -> Dota-2-Mod-Manager-Portable.exe',
    'Dota-2-Mod-Manager.AppImage -> Dota-2-Mod-Manager.AppImage',
    'Dota-2-Mod-Manager-amd64.deb -> Dota-2-Mod-Manager-amd64.deb',
    'Dota-2-Mod-Manager-x86_64.rpm -> Dota-2-Mod-Manager-x86_64.rpm',
    'latest.yml -> beta.yml',
    'latest-linux.yml -> beta-linux.yml',
    'latest.json -> latest.json',
    'latest.json -> beta.json',
  ]);
  assert.equal(out.uploads.filter((u) => /\.(exe|AppImage|deb|rpm)$/.test(u.name)).length, 5, 'one copy of each binary, not two');
});

test('a Rust copy that cannot reach GitHub is sent to the mirror\'s own files, signatures untouched', () => {
  const { retargetJson } = require('../tools/mirror-plan.js');
  const feed = JSON.stringify({ version: '5.0.0', platforms: {
    'windows-x86_64': { signature: 'sig-w', url: 'https://github.com/dota2modmanager/dota2-mod-manager/releases/download/v5.0.0/Dota-2-Mod-Manager-Setup.exe' },
    'linux-x86_64-deb': { signature: 'sig-d', url: 'https://github.com/dota2modmanager/dota2-mod-manager/releases/download/v5.0.0/Dota-2-Mod-Manager-amd64.deb' },
  } });
  assert.deepEqual(JSON.parse(retargetJson(feed, 'release')).platforms, {
    'windows-x86_64': { signature: 'sig-w', url: 'https://cdn.dota2modmanager.com/updates/Dota-2-Mod-Manager-Setup.exe' },
    'linux-x86_64-deb': { signature: 'sig-d', url: 'https://cdn.dota2modmanager.com/updates/Dota-2-Mod-Manager-amd64.deb' },
  });
  assert.equal(JSON.parse(retargetJson(feed, 'beta')).platforms['windows-x86_64'].url, 'https://cdn.dota2modmanager.com/updates/Dota-2-Mod-Manager-Setup-beta.exe');
});

test("a beta's feed asks for the beta's own files, and the checksums are left alone", () => {
  const { retargetFeed } = require('../tools/mirror-plan.js');
  const yml = [
    'version: 2.7.0-beta.1',
    'files:',
    '  - url: Dota-2-Mod-Manager-Setup.exe',
    '    sha512: LONGHASH==',
    '    size: 98765432',
    'path: Dota-2-Mod-Manager-Setup.exe',
    'sha512: LONGHASH==',
    'releaseDate: 2026-09-20T00:00:00.000Z',
  ].join('\n');

  const out = retargetFeed(yml);
  assert.match(out, /url: Dota-2-Mod-Manager-Setup-beta\.exe/);
  assert.match(out, /path: Dota-2-Mod-Manager-Setup-beta\.exe/);
  assert.match(out, /sha512: LONGHASH==/, 'the bytes did not change, so neither does what describes them');
  assert.equal(retargetFeed(out), out, 'running it twice does not produce -beta-beta');
});

test('clearing out the last version: a beta touches only its own copies', () => {
  const { staleReleaseFiles } = require('../tools/mirror-plan.js');
  const there = [
    'updates/latest.yml', 'updates/beta.yml',
    'updates/Dota-2-Mod-Manager-Setup.exe', 'updates/Dota-2-Mod-Manager-Setup-beta.exe',
  ];

  assert.deepEqual(
    staleReleaseFiles(there, new Set(['updates/beta.yml', 'updates/Dota-2-Mod-Manager-Setup-beta.exe']), true),
    [], 'a beta leaves the release and its feed alone',
  );
  assert.deepEqual(
    staleReleaseFiles([...there, 'updates/Dota-2-Mod-Manager-Portable-beta.exe'], new Set(['updates/beta.yml']), true),
    ['updates/Dota-2-Mod-Manager-Setup-beta.exe', 'updates/Dota-2-Mod-Manager-Portable-beta.exe'],
    'and clears what the previous beta left',
  );
  assert.deepEqual(
    staleReleaseFiles(there, new Set(['updates/latest.yml', 'updates/beta.yml', 'updates/Dota-2-Mod-Manager-Setup.exe']), false),
    ['updates/Dota-2-Mod-Manager-Setup-beta.exe'],
    'a release frees the beta binaries, which is where the bucket gets its space back',
  );
});
