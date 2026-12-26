/* The sentences in the READMEs that are generated from the repository.
 *
 * "`package.json` lists exactly four" stayed in both READMEs for five days after eslint became the
 * fifth dependency. The sentence is now written by `mm-ci doc-facts`, and this fails the moment
 * the README and the repository disagree. Unit tests for rendering and CRLF handling live in
 * gpui/crates/mm-ci/src/repo_docs/tests.rs.
 */
const test = require('node:test');
const assert = require('node:assert/strict');
const { execFileSync } = require('child_process');
const fs = require('fs');
const path = require('path');

const { findMmCi, mmCiPath, BUILD_HINT } = require('../tools/lib/mm-ci.mjs');

const ROOT = path.resolve(__dirname, '..');
const noMmCi = findMmCi() ? false : `mm-ci is not built, ${BUILD_HINT}`;

test('every facts block in the READMEs says what the repository says', { skip: noMmCi }, () => {
  const out = execFileSync(mmCiPath(), ['doc-facts', '--check'], {
    cwd: ROOT, encoding: 'utf8', stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true,
  });
  assert.equal(out.trim(), 'facts blocks are current');
});

test('the dependency sentence is a generated block in both languages', () => {
  const en = fs.readFileSync(path.join(ROOT, 'README.md'), 'utf8');
  const ru = fs.readFileSync(path.join(ROOT, 'README.ru.md'), 'utf8');
  assert.match(en, /<!-- facts:deps-en -->/);
  assert.match(ru, /<!-- facts:deps-ru -->/);
  assert.doesNotMatch(en, /exactly four/, 'the typed sentence is back');
  assert.doesNotMatch(ru, /ровно четыре/, 'the typed sentence is back');
});
