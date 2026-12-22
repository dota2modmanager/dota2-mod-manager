// The list of what the released program is made of (gpui/tools/sbom.mjs): what is linked into it is in,
// what only builds it is not, and a crate says which systems it is on.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const load = () => import('../gpui/tools/sbom.mjs');
const PKG = { name: 'dota2-mod-manager', version: '6.0.0', description: 'mods', license: 'GPL-3.0-or-later', homepage: 'https://example.com' };
const CRATES_IO = 'registry+https://github.com/rust-lang/crates.io-index';

/** `cargo metadata` over `graph`: { 'name version': [['dependency version', kind], ...] }. */
function metadata(graph, { macros = [], own = ['mm-gpui 0.1.0', 'mm-core 0.1.0'], licence = 'MIT/Apache-2.0' } = {}) {
  const ids = Object.keys(graph);
  return {
    packages: ids.map((id) => {
      const [name, version] = id.split(' ');
      return {
        id, name, version, license: licence, repository: null, source: own.includes(id) ? null : CRATES_IO,
        targets: [{ kind: [macros.includes(id) ? 'proc-macro' : 'lib'] }, { kind: ['custom-build'] }],
      };
    }),
    workspace_members: own,
    resolve: { nodes: ids.map((id) => ({ id, deps: graph[id].map(([pkg, ...kinds]) => ({ pkg, dep_kinds: kinds.map((kind) => ({ kind, target: null })) })) })) },
  };
}

const LINUX = metadata({
  'mm-gpui 0.1.0': [['mm-core 0.1.0', null], ['embed 3.0.0', 'build'], ['both 1.0.0', 'build', null], ['derive 1.0.0', null]],
  'mm-core 0.1.0': [['url 2.0.0', null], ['checks 1.0.0', 'dev']],
  'embed 3.0.0': [['toml 1.0.0', null]],
  'both 1.0.0': [],
  'derive 1.0.0': [['syn 2.0.0', null]],
  'url 2.0.0': [],
  'checks 1.0.0': [],
  'toml 1.0.0': [],
  'syn 2.0.0': [],
}, { macros: ['derive 1.0.0'] });
const WINDOWS = metadata({ 'mm-gpui 0.1.0': [['windows 0.62.0', null], ['url 1.0.0', null]], 'windows 0.62.0': [], 'url 1.0.0': [] });

const LOCK = [
  'version = 4', '',
  '[[package]]', 'name = "url"', 'version = "2.0.0"', `source = "${CRATES_IO}"`, 'checksum = "aa22"', 'dependencies = [', ' "both",', ']', '',
  '[[package]]', 'name = "url"', 'version = "1.0.0"', `source = "${CRATES_IO}"`, 'checksum = "aa11"', '',
  '[[package]]', 'name = "mm-core"', 'version = "0.1.0"', '',
].join('\r\n');

const build = async () => {
  const { sbom, lockChecksums } = await load();
  return sbom({ perTarget: [['linux', LINUX], ['windows', WINDOWS]], sums: lockChecksums(LOCK), pkg: PKG, date: new Date('2026-12-22T10:00:00Z') });
};

test('what is linked in is listed, and what only builds the program is not', async () => {
  const names = (await build()).components.map((c) => c['bom-ref']);
  // embed and toml run in the build, checks in the tests, derive and syn inside the compiler
  assert.deepEqual(names, ['both@1.0.0', 'mm-core@0.1.0', 'url@1.0.0', 'url@2.0.0', 'windows@0.62.0']);
});

test('a crate says which systems it is on, and carries the checksum the lock pins', async () => {
  const doc = await build();
  const by = Object.fromEntries(doc.components.map((c) => [c['bom-ref'], c]));
  assert.deepEqual(by['windows@0.62.0'].properties, [{ name: 'd2mm:target', value: 'windows' }]);
  assert.deepEqual(by['url@2.0.0'].hashes, [{ alg: 'SHA-256', content: 'aa22' }]);
  assert.deepEqual(by['url@1.0.0'].hashes, [{ alg: 'SHA-256', content: 'aa11' }], 'another version of the same crate has its own');
  assert.equal(by['url@2.0.0'].purl, 'pkg:cargo/url@2.0.0');
  assert.equal(by['mm-core@0.1.0'].purl, undefined, 'a crate of ours is not on crates.io');
  assert.deepEqual(by['url@2.0.0'].licenses, [{ expression: 'MIT OR Apache-2.0' }], '"/" is not an SPDX expression');
});

test('the document is one the attest action takes, about the released version', async () => {
  const doc = await build();
  assert.equal(doc.bomFormat, 'CycloneDX');
  assert.equal(doc.specVersion, '1.5');
  assert.match(doc.serialNumber, /^urn:uuid:[0-9a-f-]{36}$/);
  assert.equal(doc.metadata.component['bom-ref'], 'dota2-mod-manager@6.0.0');
  const refs = new Set([doc.metadata.component['bom-ref'], ...doc.components.map((c) => c['bom-ref'])]);
  assert.deepEqual(doc.dependencies.map((d) => d.ref).sort(), [...refs].sort());
  for (const d of doc.dependencies) for (const on of d.dependsOn) assert.ok(refs.has(on), `${d.ref} depends on ${on}, which is not listed`);
  const app = doc.dependencies.find((d) => d.ref === 'dota2-mod-manager@6.0.0');
  assert.deepEqual(app.dependsOn, ['both@1.0.0', 'mm-core@0.1.0', 'url@1.0.0', 'windows@0.62.0'], 'both systems count');
});

test('it asks about every system the release builds for', async () => {
  const { TARGETS } = await load();
  assert.deepEqual(TARGETS, ['x86_64-pc-windows-msvc', 'x86_64-unknown-linux-gnu', 'aarch64-apple-darwin', 'x86_64-apple-darwin']);
  const release = fs.readFileSync(path.join(__dirname, '..', '.github', 'workflows', 'release.yml'), 'utf8');
  assert.match(release, /run: node gpui\/tools\/sbom\.mjs --out release\/dota2-mod-manager\.cdx\.json/);
});
