/** What the site and the README's badge count as a download (src/lib/downloads.ts). */
import test from 'node:test';
import assert from 'node:assert/strict';
import { buildDownloads, downloadsBadge, isBuild } from '../src/lib/downloads.ts';

test('the program counts on all three systems, and the files around it do not', () => {
  const builds = ['Dota-2-Mod-Manager-Setup.exe', 'Dota-2-Mod-Manager-Portable.exe', 'Dota-2-Mod-Manager-Setup-1.0.1.exe',
    'Dota-2-Mod-Manager.AppImage', 'Dota-2-Mod-Manager-amd64.deb', 'Dota-2-Mod-Manager-x86_64.rpm', 'Dota-2-Mod-Manager-macOS-arm64.dmg'];
  const around = ['latest.yml', 'latest.json', 'portable.yml', 'Dota-2-Mod-Manager-Setup.exe.blockmap',
    'Dota-2-Mod-Manager-Setup.exe.sig', 'Dota-2-Mod-Manager.AppImage.sig', 'SHA256SUMS', 'SHA256SUMS.intoto.jsonl', 'dota2-mod-manager.cdx.json'];
  assert.deepEqual([...builds, ...around].filter(isBuild), builds);

  const releases = [
    { assets: [{ name: builds[0], download_count: 700 }, { name: 'latest.yml', download_count: 9000 }] },
    { assets: [{ name: builds[1], download_count: 20 }, { name: builds[3], download_count: 5 }] },
    {},
  ];
  assert.equal(buildDownloads(releases), 725);
});

test('the badge is short, and a build without GitHub does not show an old number as the count', () => {
  assert.equal(downloadsBadge(826315, true).message, '826K');
  assert.equal(downloadsBadge(1234567, true).message, '1.23M');
  assert.doesNotMatch(downloadsBadge(19227, false).message, /\d/);
  assert.equal(downloadsBadge(1, true).schemaVersion, 1);
});
