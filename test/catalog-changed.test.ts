/* The catalog's change check (Catalog.changedUpstream, main's Catalog::changed_upstream): while the
 * window is open it asks GitHub every ten minutes whether mods.json is still the one the cache
 * came from, with If-None-Match, so an unchanged catalog costs a 304 and not a download.
 */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { Catalog, ETAG_FILE, type Probe } from '../src/catalog.ts';

function cached(t: { after: (fn: () => void) => void }, probe: Probe | null, stamp?: string) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'catalog-changed-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const cat = new Catalog(dir, { probe });
  for (const f of ['mods.json', 'constants.json', 'guides.json']) fs.writeFileSync(cat.cachePath(f), '{}');
  if (stamp !== undefined) fs.writeFileSync(cat.cachePath(ETAG_FILE), stamp);
  return cat;
}

function asked() {
  const calls: Record<string, string>[] = [];
  const answers: { status: number; etag?: string | null }[] = [];
  const probe: Probe = async (url, headers) => {
    assert.match(url, /^https:\/\/raw\.githubusercontent\.com\/.+\/assets\/data\/mods\.json$/, 'GitHub itself, never a mirror');
    calls.push(headers);
    const a = answers.shift();
    if (!a) throw new Error('offline');
    return a;
  };
  return { probe, calls, answers };
}

test('no cache at all is a change: there is nothing to keep', async (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'catalog-changed-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const n = asked();
  assert.equal(await new Catalog(dir, { probe: n.probe }).changedUpstream(), true);
  assert.equal(n.calls.length, 0);
});

test('a 304 to the kept ETag is no change, and a new ETag is one', async (t) => {
  const n = asked();
  const cat = cached(t, n.probe, '"abc"\n');
  n.answers.push({ status: 304 }, { status: 200, etag: '"def"' }, { status: 200, etag: '"abc"' });
  assert.equal(await cat.changedUpstream(), false);
  assert.deepEqual(n.calls[0], { 'If-None-Match': '"abc"' });
  assert.equal(await cat.changedUpstream(), true);
  assert.equal(await cat.changedUpstream(), false, 'a 200 with the same ETag is the same file');
});

test('a cache from before the stamp takes today\'s file as its own and says unchanged', async (t) => {
  const n = asked();
  const cat = cached(t, n.probe);
  n.answers.push({ status: 200, etag: '"today"' });
  assert.equal(await cat.changedUpstream(), false);
  assert.deepEqual(n.calls[0], {}, 'nothing held to ask about yet');
  assert.equal(fs.readFileSync(cat.cachePath(ETAG_FILE), 'utf8'), '"today"');
});

test('GitHub out of reach or answering oddly is an error, not a change', async (t) => {
  const n = asked();
  const cat = cached(t, n.probe, '"abc"');
  await assert.rejects(cat.changedUpstream(), /offline/);
  n.answers.push({ status: 503 });
  await assert.rejects(cat.changedUpstream(), /HTTP 503/);
});

test('a stamp that cannot be had is taken away rather than kept stale', async (t) => {
  const n = asked();
  const cat = cached(t, n.probe, '"old"');
  n.answers.push({ status: 200, etag: null });
  await cat.rememberEtag();
  assert.equal(fs.existsSync(cat.cachePath(ETAG_FILE)), false);
});

test('without a probe the check never reaches the network and says unchanged', async (t) => {
  assert.equal(await cached(t, null, '"abc"').changedUpstream(), false);
});
