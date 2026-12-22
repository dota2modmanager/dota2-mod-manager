/* How a Mac copy learns of a new version (src/updater-mac.ts): GitHub's newest release, or the
 * mirror's feed when GitHub fails, and nothing else. createUpdater drives it as it drives
 * electron-updater, so the round, the mirror and the error memory are tested in updater.test.ts. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { releasePageUpdater, tagVersion, feedVersion, RELEASE_API } from '../src/updater-mac.ts';
import { createUpdater, MIRROR, type UpdateNews } from '../src/updater.ts';

/** A fetch that answers each address from a table, and remembers what it was asked. */
function server(answers: Record<string, { status: number; body: string }>) {
  const asked: string[] = [];
  const get = async (url: string) => {
    asked.push(url);
    const a = answers[url] ?? { status: 404, body: 'Not Found' };
    return { ok: a.status >= 200 && a.status < 300, status: a.status, text: async () => a.body };
  };
  return { get, asked };
}

const settle = () => new Promise((resolve) => setImmediate(resolve));

test('the version is read from a release tag or a feed, and anything else names none', () => {
  assert.equal(tagVersion('{"tag_name":"v5.1.0"}'), '5.1.0');
  assert.equal(tagVersion('{"tag_name":"5.0.1"}'), '5.0.1');
  assert.equal(tagVersion('{"tag_name":"nightly"}'), null);
  assert.equal(tagVersion('<html>'), null);
  assert.equal(feedVersion("version: 5.1.0\nfiles:\n  - url: x.exe\n"), '5.1.0');
  assert.equal(feedVersion("version: '5.2.0-beta.1'\n"), '5.2.0-beta.1');
  assert.equal(feedVersion('files: []\n'), null);
});

test('a newer release on GitHub is news; the same or an older one is not', async () => {
  for (const [tag, news] of [['v5.1.0', true], ['v5.0.0', false], ['v4.15.2', false]] as const) {
    const { get, asked } = server({ [RELEASE_API]: { status: 200, body: JSON.stringify({ tag_name: tag }) } });
    const sent: UpdateNews[] = [];
    createUpdater({ autoUpdater: releasePageUpdater({ current: '5.0.0', get }), manual: true, send: (n) => { sent.push(n); }, every: () => {} }).start();
    await settle();
    assert.deepEqual(asked, [RELEASE_API]);
    assert.deepEqual(sent, news ? [{ type: 'download', version: tag.slice(1) }] : [], tag);
  }
});

test('when GitHub fails the mirror\'s latest.yml answers, and the failure is remembered', async () => {
  const { get, asked } = server({ [RELEASE_API]: { status: 503, body: '' }, [`${MIRROR}latest.yml`]: { status: 200, body: 'version: 5.1.0\n' } });
  const sent: UpdateNews[] = [];
  const u = createUpdater({ autoUpdater: releasePageUpdater({ current: '5.0.0', get }), manual: true, send: (n) => { sent.push(n); }, every: () => {} });
  u.start();
  await settle();
  await settle();
  assert.deepEqual(asked, [RELEASE_API, `${MIRROR}latest.yml`]);
  assert.deepEqual(sent, [{ type: 'download', version: '5.1.0' }]);
  assert.match(String(u.lastError()), /503/);
});

test('it never installs: a Mac copy is sent to the release page', () => {
  const { get } = server({});
  assert.throws(() => releasePageUpdater({ current: '5.0.0', get }).quitAndInstall(), /release page/);
});
