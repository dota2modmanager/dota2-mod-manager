/**
 * Which pages a deploy took away, and dropping them from Cloudflare's cache (tools/purge.mjs).
 *
 * Run from site/: node --test test/
 */
import test from 'node:test';
import assert from 'node:assert/strict';
import { goneSince, purgeCache } from '../tools/purge.mjs';

function api({ ok = true, errors = [] } = {}) {
  const calls = [];
  const real = global.fetch;
  global.fetch = async (url, opts) => {
    calls.push({ url, body: JSON.parse(opts.body), auth: opts.headers.authorization });
    return {
      ok,
      status: ok ? 200 : 403,
      json: async () => ({ success: ok, errors }),
    };
  };
  return { calls, restore: () => { global.fetch = real; } };
}

const env = { CLOUDFLARE_ZONE_ID: 'zone123', CLOUDFLARE_PURGE_TOKEN: 'tok' };
const quiet = () => {};

test('a page the last deploy announced and this sitemap lacks is gone; the rest stay', () => {
  const ledger = { 'https://dota2modmanager.com/': 'a', 'https://dota2modmanager.com/mods/18-old/': 'b', 'https://dota2modmanager.com/heroes/pudge/': 'c' };
  const xml = '<urlset><url><loc>https://dota2modmanager.com/</loc></url><url><loc>https://dota2modmanager.com/heroes/pudge/</loc></url><url><loc>https://dota2modmanager.com/new/</loc></url></urlset>';
  assert.deepEqual(goneSince(ledger, xml), ['https://dota2modmanager.com/mods/18-old/']);
  assert.deepEqual(goneSince({}, xml), [], 'no ledger, nothing to purge');
});

test('nothing to purge asks nobody anything', async (t) => {
  const cf = api();
  t.after(cf.restore);
  assert.deepEqual(await purgeCache([], { env, log: quiet }), { purged: 0 });
  assert.equal(cf.calls.length, 0);
});

test('the replaced urls go to the zone, once each', async (t) => {
  const cf = api();
  t.after(cf.restore);
  const urls = ['https://dota2modmanager.com/a', 'https://dota2modmanager.com/b', 'https://dota2modmanager.com/a'];

  const out = await purgeCache(urls, { env, log: quiet });

  assert.equal(out.purged, 2, 'the repeat is not sent twice');
  assert.equal(cf.calls.length, 1);
  assert.match(cf.calls[0].url, /zones\/zone123\/purge_cache$/);
  assert.equal(cf.calls[0].auth, 'Bearer tok');
  assert.deepEqual(cf.calls[0].body.files, ['https://dota2modmanager.com/a', 'https://dota2modmanager.com/b']);
});

test('more than thirty go in batches, because that is the limit the API takes', async (t) => {
  const cf = api();
  t.after(cf.restore);
  const urls = Array.from({ length: 71 }, (_, i) => `https://dota2modmanager.com/${i}`);

  const out = await purgeCache(urls, { env, log: quiet });

  assert.equal(out.purged, 71);
  assert.deepEqual(cf.calls.map((c) => c.body.files.length), [30, 30, 11]);
});

test('no credentials says so and does not pretend it purged anything', async (t) => {
  const cf = api();
  t.after(cf.restore);
  const said = [];

  const out = await purgeCache(['https://dota2modmanager.com/a'], { env: {}, log: (m) => said.push(m) });

  assert.deepEqual(out, { purged: 0, skipped: 'no credentials' });
  assert.equal(cf.calls.length, 0);
  assert.match(said.join(' '), /CLOUDFLARE_ZONE_ID/);
});

test('a refused purge or network error is reported, not thrown', async (t) => {
  const cf = api({ ok: false, errors: [{ message: 'Actor is not authorized' }] });
  t.after(cf.restore);
  const said = [];

  const out = await purgeCache(['https://dota2modmanager.com/a'], { env, log: (m) => said.push(m) });

  assert.equal(out.purged, 0);
  assert.equal(out.failed, 1);
  assert.match(said.join(' '), /Actor is not authorized/);

  const real = global.fetch;
  global.fetch = async () => { throw new Error('getaddrinfo ENOTFOUND'); };
  t.after(() => { global.fetch = real; });
  const errSaid = [];

  const out2 = await purgeCache(['https://dota2modmanager.com/a'], { env, log: (m) => errSaid.push(m) });

  assert.equal(out2.purged, 0);
  assert.equal(out2.failed, 1);
  assert.match(errSaid.join(' '), /ENOTFOUND/);
});

test('the site token alone is enough', async (t) => {
  const cf = api();
  t.after(cf.restore);
  const out = await purgeCache(['https://dota2modmanager.com/a'], { env: { CLOUDFLARE_ZONE_ID: 'zone123', CLOUDFLARE_API_TOKEN: 'site-token' }, log: quiet });
  assert.equal(out.purged, 1);
  assert.equal(cf.calls[0].auth, 'Bearer site-token');
});
