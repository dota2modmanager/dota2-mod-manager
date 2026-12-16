/* The catalog job finds an archive where the releases put it (tools/release-files.js). It asked the
 * old files tree for a month after the archives had moved, got 404 for 890 mods of 895 and stayed
 * green, so the app called those mods outdated right after an install. */
import test from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';

const { releaseFiles, sourcesMoved } = createRequire(import.meta.url)('../tools/release-files.js');

test('an archive is found by its name, its asset and its dotted name, the newest first', () => {
  const at = releaseFiles({ files: [
    { category: 'parts', name: 'Grey Play Button.zip', asset: 'Grey.Play.Button.zip', url: 'https://x/old', date: 1 },
    { category: 'parts', name: 'Grey Play Button.zip', asset: 'Grey.Play.Button.zip', url: 'https://x/new', date: 2 },
    { category: 'couriers', name: 'Baby.Roshan.zip', url: 'https://x/roshan', date: 1 },
    { category: 'couriers', name: 'Plain.zip', url: 'http://x/plain', date: 1 },
  ] });
  assert.equal(at('parts', 'Grey Play Button.zip'), 'https://x/new');
  assert.equal(at('Parts', 'Grey.Play.Button.zip'), 'https://x/new');
  assert.equal(at('couriers', 'Baby Roshan.zip'), 'https://x/roshan');
  assert.equal(at('couriers', 'Plain.zip'), null);
  assert.equal(at('wards', 'Grey Play Button.zip'), null);
});

test('a moved catalog fails the job, a few lost files do not', () => {
  assert.equal(sourcesMoved(890, 895), true);
  assert.equal(sourcesMoved(5, 895), false);
  assert.equal(sourcesMoved(3, 3), false);
});
