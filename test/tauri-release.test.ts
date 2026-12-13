// The feeds the Rust copies read (tools/tauri-release.mjs). latest.json is what an
// installed copy reads to find a new version. A wrong field in it is an app that silently stops
// updating.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import { tauriFeed, releaseUrl, SETUP, APPIMAGE, DEB, RPM } from '../tools/tauri-release.mjs';

test('latest.json carries each signed platform, pointing at its file on the release', () => {
  const feed = JSON.parse(tauriFeed({
    version: '3.9.0',
    notes: 'What changed',
    date: '2026-11-14T10:00:00.000Z',
    signatures: { [SETUP]: 'sig-windows\n', [APPIMAGE]: 'sig-linux', [DEB]: 'sig-deb', [RPM]: 'sig-rpm' },
    url: (file) => releaseUrl('3.9.0', file),
  }));
  assert.deepEqual(feed, {
    version: '3.9.0',
    notes: 'What changed',
    pub_date: '2026-11-14T10:00:00.000Z',
    platforms: {
      'windows-x86_64': { signature: 'sig-windows', url: `https://github.com/dota2modmanager/dota2-mod-manager/releases/download/v3.9.0/${SETUP}` },
      'linux-x86_64': { signature: 'sig-linux', url: `https://github.com/dota2modmanager/dota2-mod-manager/releases/download/v3.9.0/${APPIMAGE}` },
      // an installed .deb or .rpm finds its own package, not the AppImage the plugin falls back to
      'linux-x86_64-deb': { signature: 'sig-deb', url: `https://github.com/dota2modmanager/dota2-mod-manager/releases/download/v3.9.0/${DEB}` },
      'linux-x86_64-rpm': { signature: 'sig-rpm', url: `https://github.com/dota2modmanager/dota2-mod-manager/releases/download/v3.9.0/${RPM}` },
    },
  });
});

test('a feed with no signature at all is refused rather than published', () => {
  assert.throws(() => tauriFeed({ version: '3.9.0', signatures: {}, url: (f) => f }), /TAURI_SIGNING_PRIVATE_KEY/);
});

// A minisign key and signature in the shape `tauri signer` writes them: base64 of the text, whose
// second line is base64 again ("Ed" + key id + key; "ED" + key id + signature of BLAKE2b-512).
function minisign(file: Buffer, keyId = Buffer.from('0123456789abcdef', 'hex')) {
  const { publicKey, privateKey } = crypto.generateKeyPairSync('ed25519');
  const raw = publicKey.export({ format: 'der', type: 'spki' }).subarray(12);
  const pubkey = Buffer.from(`untrusted comment: minisign public key\n${Buffer.concat([Buffer.from('Ed'), keyId, raw]).toString('base64')}\n`).toString('base64');
  const sig = crypto.sign(null, crypto.createHash('blake2b512').update(file).digest(), privateKey);
  const trusted = 'timestamp:1\tfile:x';
  const global = crypto.sign(null, Buffer.concat([sig, Buffer.from(trusted)]), privateKey);
  const text = `untrusted comment: signature\n${Buffer.concat([Buffer.from('ED'), keyId, sig]).toString('base64')}\ntrusted comment: ${trusted}\n${global.toString('base64')}\n`;
  return { pubkey, sig: Buffer.from(text).toString('base64') };
}

test('a build signed with the Rust copies’ key passes, and any other is stopped', async () => {
  const { checkSignature } = await import('../tools/tauri-release.mjs');
  const file = Buffer.from('an installer');
  const { pubkey, sig } = minisign(file);
  assert.equal(checkSignature(pubkey, sig, file), null);
  assert.match(String(checkSignature(pubkey, sig, Buffer.from('another installer'))), /does not match the file/);
  // a key generated again by mistake: what every installed copy would refuse
  const other = minisign(file, Buffer.from('fedcba9876543210', 'hex'));
  assert.match(String(checkSignature(pubkey, other.sig, file)), /another key/);
  // the same key id but another key behind it
  assert.match(String(checkSignature(pubkey, minisign(file).sig, file)), /does not match the file/);
});

test('the release refuses a public key that is not minisign Ed25519', async () => {
  const { checkSignature } = await import('../tools/tauri-release.mjs');
  assert.match(String(checkSignature(Buffer.from('nonsense\nAAAA\n').toString('base64'), '', Buffer.alloc(0))), /not a minisign/);
});

test('the key here is the one the Rust copies were built with', async () => {
  const { PUBKEY } = await import('../tools/tauri-release.mjs');
  // main's src-tauri/tauri.conf.json plugins.updater.pubkey: key id EF0A61C43BAF254E
  assert.match(Buffer.from(PUBKEY, 'base64').toString('utf8'), /minisign public key: EF0A61C43BAF254E\n/);
});
