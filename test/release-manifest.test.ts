/* Where catalog archives come from (src/release-manifest.ts, sourceUrls in
 * src/installer-downloads.ts): the release the manifest names, then Hugging Face, then the old
 * files tree. Manifest text in the shape h6rd/Dota2PornFx publishes it. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { loadCachedManifest, manifestEntry, manifestSha256, parseManifest, rememberManifest } from '../src/release-manifest.ts';
import { fileUrl, sourceUrls } from '../src/installer-downloads.ts';

const SHA = 'a'.repeat(64);
const file = (f: Record<string, unknown>) => ({ category: 'couriers', sha256: SHA, size: 1, date: 1, ...f });
const manifest = (files: unknown[]) => JSON.stringify({ files });

function forget(t: TestContext) {
  rememberManifest(null);
  t.after(() => rememberManifest(null));
}

test('an entry named like its asset is found by the catalog\'s spaced name', () => {
  // as the live manifest had Chaos Baby Roshan: name and asset both dotted, so the exact lookup
  // missed, the dataset was asked for the spaced name and every address said 404 (main's #1013)
  const m = parseManifest(manifest([file({ name: 'Chaos.Baby.Roshan.Style.I.zip', asset: 'Chaos.Baby.Roshan.Style.I.zip',
    url: 'https://github.com/h6rd/Dota2PornFx/releases/download/couriers/Chaos.Baby.Roshan.Style.I.zip' })]));
  assert.equal(m.find('couriers', 'Chaos Baby Roshan Style I.zip')?.asset, 'Chaos.Baby.Roshan.Style.I.zip');
  assert.equal(m.find('COURIERS', 'Chaos.Baby.Roshan.Style.I.zip')?.name, 'Chaos.Baby.Roshan.Style.I.zip', 'the category in any case');
  assert.equal(m.find('heroes', 'Chaos Baby Roshan Style I.zip'), null);
});

test('a name repeated is the newest release, and entries that are not whole are skipped', () => {
  const m = parseManifest(manifest([
    file({ name: 'A B.zip', asset: 'A.B.zip', url: 'https://x/old', date: 5 }),
    file({ name: 'A B.zip', asset: 'A.B.zip', url: 'https://x/new', date: 9 }),
    file({ name: 'A B.zip', url: 'https://x/older', date: 1 }),
    file({ name: 'Plain.zip', url: 'http://not-https' }),
    file({ name: '', url: 'https://x/nameless' }),
    { name: 'No category.zip', url: 'https://x/c' },
    null,
  ]));
  assert.equal(m.find('couriers', 'A B.zip')?.url, 'https://x/new');
  assert.equal(m.find('couriers', 'A.B.zip')?.url, 'https://x/new', 'by its asset name too');
  assert.equal(m.find('couriers', 'Plain.zip'), null);
  assert.throws(() => parseManifest('{"nofiles":1}'), /no files/);
});

test('the release link comes first, then Hugging Face under the manifest\'s name, then the old tree', (t) => {
  forget(t);
  rememberManifest(parseManifest(manifest([file({ category: 'test-sources', name: 'A B.zip', asset: 'A.B.zip',
    url: 'https://github.com/h6rd/Dota2PornFx/releases/download/test-sources/A.B.zip' })])));
  assert.deepEqual(sourceUrls('test-sources', 'A%20B.zip'), [
    'https://github.com/h6rd/Dota2PornFx/releases/download/test-sources/A.B.zip',
    'https://huggingface.co/datasets/hrdq/Dota2PornFx/resolve/main/assets/files/test-sources/A%20B.zip',
    fileUrl('test-sources', 'A%20B.zip'),
  ]);
  const unmatched = sourceUrls('test-other', 'C D.zip');
  assert.match(unmatched[0], /^https:\/\/huggingface\.co\//, 'no manifest entry: the dataset before the old tree');
  assert.equal(unmatched.length, 2);
  assert.deepEqual(sourceUrls('x', 'https://example.org/m.zip'), ['https://example.org/m.zip'], 'an absolute fileRef is only itself');
  assert.equal(sourceUrls('x', '100%.zip')[0].endsWith('/x/100%25.zip'), true, 'a stray % is a character');
});

test('the manifest\'s hash counts only when it is a well-formed one', (t) => {
  forget(t);
  assert.equal(manifestSha256('couriers', 'A.zip'), null, 'no manifest: no hash');
  rememberManifest(parseManifest(manifest([file({ name: 'A.zip', url: 'https://x/a' }), file({ name: 'B.zip', url: 'https://x/b', sha256: 'nope' })])));
  assert.equal(manifestSha256('couriers', 'A.zip'), SHA);
  assert.equal(manifestSha256('couriers', 'B.zip'), null);
  assert.equal(manifestEntry('couriers', 'Z.zip'), null);
});

test('the cached manifest is read once, and a broken cache is no manifest', (t) => {
  forget(t);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-manifest-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const cache = path.join(dir, 'manifest.json');
  fs.writeFileSync(cache, 'not json');
  loadCachedManifest(cache);
  assert.equal(manifestEntry('couriers', 'A.zip'), null);
  fs.writeFileSync(cache, manifest([file({ name: 'A.zip', url: 'https://x/cached' })]));
  loadCachedManifest(cache);
  assert.equal(manifestEntry('couriers', 'A.zip')?.url, 'https://x/cached');
  fs.writeFileSync(cache, manifest([file({ name: 'A.zip', url: 'https://x/later' })]));
  loadCachedManifest(cache);
  assert.equal(manifestEntry('couriers', 'A.zip')?.url, 'https://x/cached', 'one in place is kept: a refresh replaces it');
});
