/* config/app.json and config/presets.json, which every installed copy fetches from main.
 *
 * That each is signed by the pinned key is held in gpui/crates/mm-core/tests/published_config.rs. Here
 * is what a signature made and checked on one machine cannot see.
 *
 * To re-sign after an edit: CATALOG_KEY=<path to the private key> cargo run --manifest-path gpui/Cargo.toml -p mm-ci -- sign-catalog config/app.json
 * The private key is not in this repository and must never be.
 */
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.resolve(__dirname, '..');
const read = (rel) => fs.readFileSync(path.join(ROOT, rel));

test('the signed files have no carriage returns, or the signature is over bytes nobody downloads', () => {
  /* app.json was signed on a Windows machine at 1014 bytes and served from the repository at 999: git
     stores LF and checks out CRLF, and the signature verified on that machine and nowhere else. */
  for (const f of ['config/app.json', 'config/presets.json']) {
    assert.ok(read(`${f}.sig`).length > 80, `${f}.sig is empty`);
    assert.ok(!read(f).includes(0x0d), `${f} has CRLF line endings`);
  }
});

test('every notice in config/app.json says when it stops showing', () => {
  // without a date a notice lasts until somebody remembers to take it out, and one outlived its week by a fortnight
  const open = (JSON.parse(read('config/app.json')).notices || []).filter((n) => !/^\d{4}-\d{2}-\d{2}$/.test(n.until || '')).map((n) => n.id);
  assert.deepEqual(open, [], `notices with no until date: ${open.join(', ')}`);
});

test('every ready-made preset has both languages and names its mods', () => {
  const { version, presets } = JSON.parse(read('config/presets.json'));
  assert.equal(version, 1);
  const bad = presets.filter((p) => !(/^[a-z0-9-]+$/.test(p.id) && p.ru && p.en && p.about?.ru && p.about?.en && p.mods?.length
    && p.mods.every((m) => m.category && m.name)));
  assert.deepEqual(bad.map((p) => p.id), []);
});

test('the signature is fetched from beside the file, not from somewhere else', () => {
  // at another address it is a signature an attacker can leave in place while changing the data
  const rust = read('gpui/crates/mm-core/src/catalog/remote_config.rs').toString();
  assert.match(rust, /CONFIG_URL: &str = "https:\/\/raw\.githubusercontent\.com\/dota2modmanager\/dota2-mod-manager\/main\/config\/app\.json"/);
  assert.match(rust, /fetch_text\(&format!\("\{CONFIG_URL\}\.sig"\)/);
});

test('the private half is not in the repository', () => {
  // a key committed by accident is worse than no key: it looks like protection and is not
  const found = [];
  for (const dir of ['', 'config', 'tools', 'build', 'gpui']) {
    for (const name of fs.readdirSync(path.join(ROOT, dir))) {
      if (/\.(pem|key)$/.test(name) && read(path.join(dir, name)).includes('PRIVATE KEY')) found.push(path.join(dir, name));
    }
  }
  assert.deepEqual(found, []);
});
