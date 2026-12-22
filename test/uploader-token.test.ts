/* The release tool that puts the upload token into a build (tools/uploader-token.mjs), read back the way
 * creator_upload.rs reads it. That the app reads a file the tool wrote is tested there, on
 * gpui/crates/mm-core/tests/fixtures/uploader-token.bin. */
import test from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

const ROOT = path.resolve(import.meta.dirname, '..');
const TOKEN = 'd2pfx_test_0123456789abcdef';

/** The file's layout: magic, IV, authentication tag, ciphertext. */
function open(raw: Buffer): string {
  assert.equal(raw.subarray(0, 8).toString(), 'D2MMUP01');
  const key = crypto.createHash('sha256').update(['d2pfx-uploader-token', 'v1', 'dota2-mod-manager'].join('\0')).digest();
  const cipher = crypto.createDecipheriv('aes-256-gcm', key, raw.subarray(8, 20), { authTagLength: 16 });
  cipher.setAuthTag(raw.subarray(20, 36));
  return Buffer.concat([cipher.update(raw.subarray(36)), cipher.final()]).toString();
}

test('the token it writes reads back, has no readable copy, and is removed without the secret', (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-upload-token-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const out = path.join(dir, 'uploader-token.bin');
  const run = (token: string) => execFileSync(process.execPath, [path.join(ROOT, 'tools', 'uploader-token.mjs'), '--out', out],
    { env: { ...process.env, UPLOADER_APP_TOKEN: token }, encoding: 'utf8' });

  assert.ok(!run(TOKEN).includes(TOKEN), 'the token is printed into the build log');
  const raw = fs.readFileSync(out);
  assert.ok(!raw.toString('latin1').includes(TOKEN), 'the token is readable with strings');
  assert.equal(open(raw), TOKEN);
  run('');
  assert.ok(!fs.existsSync(out));
});

test('the file the app\'s own test reads is one this layout opens', () => {
  assert.equal(open(fs.readFileSync(path.join(ROOT, 'gpui', 'crates', 'mm-core', 'tests', 'fixtures', 'uploader-token.bin'))), TOKEN);
});
