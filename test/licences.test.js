// THIRD-PARTY-LICENSES.txt (gpui/tools/licences.mjs): every crate in the program is there with its terms.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const load = () => import('../gpui/tools/licences.mjs');

/** A crate as cargo metadata gives it, in a folder of its own holding `files`. */
function crate(t, name, license, files = {}, more = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-licence-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  for (const [file, text] of Object.entries(files)) fs.writeFileSync(path.join(dir, file), text);
  return { name, version: '1.0.0', license, source: 'registry', authors: [], manifest_path: path.join(dir, 'Cargo.toml'), ...more };
}

test('a crate comes with every text it carries, and a shared one is printed once', async (t) => {
  const { licencesText } = await load();
  const text = licencesText([
    crate(t, 'one', 'MIT', { 'LICENSE-MIT': 'shared terms\r\n', NOTICE: 'made by one', 'license.rs': 'fn main() {}' }),
    crate(t, 'two', 'MIT', { 'COPYING.md': 'shared terms' }),
    crate(t, 'three', 'Custom', { 'terms.txt': 'odd terms' }, { license_file: 'terms.txt' }),
  ]);
  assert.equal(text.split('shared terms').length, 2);
  assert.match(text, /one 1\.0\.0 \(MIT\).*\n {2}two 1\.0\.0 \(MIT\).*\n=+\n\nshared terms/);
  assert.match(text, /made by one/);
  assert.match(text, /odd terms/);
});

test('a crate with no text gets the standard one of a licence it may be taken under', async (t) => {
  const { licencesText } = await load();
  assert.match(licencesText([crate(t, 'either', 'MIT/Apache-2.0')]), /Apache License\n +Version 2\.0/);
  const mit = licencesText([crate(t, 'mine', 'MIT', {}, { authors: ['Ann <ann@example.com>', 'Bo'] })]);
  assert.match(mit, /Copyright \(c\) Ann, Bo\n\nPermission is hereby granted/);
});

test('a crate whose terms are not known stops the packing, and our own crates are not listed', async (t) => {
  const { licencesText } = await load();
  assert.throws(() => licencesText([crate(t, 'odd', 'MIT AND Zlib')]), /odd 1\.0\.0 \(MIT AND Zlib\) carries no licence text/);
  assert.doesNotMatch(licencesText([crate(t, 'mm-core', 'GPL-3.0-or-later', {}, { source: null })]), /mm-core/);
});
