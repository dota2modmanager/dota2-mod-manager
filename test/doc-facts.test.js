/* The sentences in the READMEs that are generated from the repository.
 *
 * "`package.json` lists exactly four" stayed in both READMEs for five days after eslint became the
 * fifth dependency. The sentence is now written by tools/gen-doc-facts.js, and this fails the moment
 * the README and the repository disagree.
 */
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('fs');
const path = require('path');

const ROOT = path.resolve(__dirname, '..');
const { render, apply, FILES } = require('../tools/gen-doc-facts.js');
const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8'));

test('every facts block in the READMEs says what the repository says', () => {
  const facts = render(pkg);
  for (const rel of FILES) {
    const text = fs.readFileSync(path.join(ROOT, rel), 'utf8').replace(/\r\n/g, '\n');
    assert.equal(apply(text, facts), text, `${rel} is out of date: run node tools/gen-doc-facts.js`);
  }
});

test('the dependency sentence is a generated block in both languages', () => {
  const en = fs.readFileSync(path.join(ROOT, 'README.md'), 'utf8');
  const ru = fs.readFileSync(path.join(ROOT, 'README.ru.md'), 'utf8');
  assert.match(en, /<!-- facts:deps-en -->/);
  assert.match(ru, /<!-- facts:deps-ru -->/);
  assert.doesNotMatch(en, /exactly four/, 'the typed sentence is back');
  assert.doesNotMatch(ru, /ровно четыре/, 'the typed sentence is back');
});

test('the sentence follows package.json, not the other way round', () => {
  const three = render({ dependencies: { 'adm-zip': '1' }, devDependencies: { typescript: '1', eslint: '1' } });
  assert.ok(three['deps-en'].startsWith('`package.json` lists three: `adm-zip`, `eslint` and `typescript`.'), three['deps-en']);
  assert.match(three['deps-ru'], /их три: `adm-zip`, `eslint` и `typescript`\./);
  assert.match(render({ devDependencies: { eslint: '1' } })['deps-en'], /lists one: `eslint`\./);
});

test('a README checked out on Windows is still read, not skipped', () => {
  /* On a Windows checkout every newline is CRLF. The block pattern was written against \n, so it
     matched nothing there, apply() returned the file unchanged, and --check reported every block
     current however stale it was. The Windows CI job is where that would have hidden. */
  const facts = render(pkg);
  const stale = '# x\r\n<!-- facts:deps-en -->\r\nold words\r\n<!-- /facts:deps-en -->\r\nmore\r\n';
  const out = apply(stale, facts);
  assert.notEqual(out, stale, 'a CRLF block was not recognised');
  assert.ok(out.includes(`<!-- facts:deps-en -->\r\n${facts['deps-en']}\r\n<!-- /facts:deps-en -->`), 'the block was not rewritten with the file\'s own line endings');
  const current = apply(out, facts);
  assert.equal(apply(current, facts), current, 'rewriting a current block changed it again');
});
