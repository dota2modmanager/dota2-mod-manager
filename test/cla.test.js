'use strict';
/* tools/ops/cla.mjs decides whether a pull request may merge and whose comment counts as a
   signature. A wrong answer either blocks every outside contributor or lets unsigned code in,
   and the second one only shows up when a takedown notice is needed. */
const test = require('node:test');
const assert = require('node:assert');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

const load = () => import(pathToFileURL(path.join(__dirname, '..', 'tools', 'ops', 'cla.mjs')).href);

const commit = (login, id, name = login) => ({ author: login ? { login, id } : null, commit: { author: { name } } });

test('a signature is the sentence and nothing else', async () => {
  const { isSignature, SENTENCE } = await load();
  assert.ok(isSignature(SENTENCE));
  assert.ok(isSignature(`  ${SENTENCE}\n`));
  assert.ok(!isSignature(`${SENTENCE}, but not for my old code`));
  assert.ok(!isSignature('I agree'));
  assert.ok(!isSignature(undefined));
});

test('every commit author has to sign, matched by account id rather than by name', async () => {
  const { unsigned } = await load();
  const signed = [{ name: 'old-name', id: 2 }];
  assert.deepEqual(unsigned([commit('renamed', 2), commit('TheFleece', 1), commit('dependabot[bot]', 3)], signed), []);
  assert.deepEqual(unsigned([commit('someone', 4), commit('someone', 4)], signed), ['@someone']);
});

test('a commit with no GitHub account behind its email blocks the merge and says why', async () => {
  const { unsigned } = await load();
  const missing = unsigned([commit(null, 0, 'Jane')], []);
  assert.equal(missing.length, 1);
  assert.match(missing[0], /^Jane \(no GitHub account/);
});

test('the workflows that can write never run on a pull request event', () => {
  const fs = require('node:fs');
  const dir = path.join(__dirname, '..', '.github', 'workflows');
  for (const f of ['cla-sign.yml', 'cla-remind.yml']) {
    const text = fs.readFileSync(path.join(dir, f), 'utf8');
    assert.ok(!/\n {2}pull_request(_target)?:/.test(text), `${f} runs on a pull request with a token that can write`);
    assert.ok(!/ref: \$\{\{ github\.event\.(pull_request|workflow_run)\.head/.test(text), `${f} checks out the pull request`);
  }
  assert.ok(!/contents: write|pull-requests: write/.test(fs.readFileSync(path.join(dir, 'cla.yml'), 'utf8')),
    'the check on the pull request has a token that can write');
});
