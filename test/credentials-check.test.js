const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');

const load = () => import('../tools/ops/check-credentials.mjs');

test('MERGE_APP_PRIVATE_KEY signs an RS256 JWT that verifies with the public key and reports the app slug', async () => {
  const { CHECKS } = await load();
  const { publicKey, privateKey } = crypto.generateKeyPairSync('rsa', { modulusLength: 2048 });
  const pem = privateKey.export({ type: 'pkcs1', format: 'pem' }).toString();

  let seen = null;
  const before = Math.floor(Date.now() / 1000);
  const res = await CHECKS.MERGE_APP_PRIVATE_KEY(
    { MERGE_APP_ID: '123456', MERGE_APP_PRIVATE_KEY: pem },
    {
      http: async (url, opts) => {
        seen = { url, opts };
        return { status: 200, json: { id: 123456, slug: 'dota2modmanager-merge-bot' } };
      },
    },
  );
  const after = Math.floor(Date.now() / 1000);

  assert.equal(res.state, 'ok');
  assert.match(res.detail, /dota2modmanager-merge-bot/);
  assert.ok(seen, 'expected GET /app request');
  assert.equal(seen.url, 'https://api.github.com/app');
  assert.equal(seen.opts.headers.Accept, 'application/vnd.github+json');

  const auth = seen.opts.headers.Authorization || '';
  assert.ok(auth.startsWith('Bearer '), 'expected Bearer JWT');
  const token = auth.slice('Bearer '.length);
  const parts = token.split('.');
  assert.equal(parts.length, 3, 'JWT must have three base64url segments');

  const [h, p, s] = parts;
  const verified = crypto.verify('RSA-SHA256', Buffer.from(`${h}.${p}`), publicKey, Buffer.from(s, 'base64url'));
  assert.equal(verified, true, 'JWT signature must verify against the matching public key');

  const header = JSON.parse(Buffer.from(h, 'base64url').toString('utf8'));
  const payload = JSON.parse(Buffer.from(p, 'base64url').toString('utf8'));
  assert.deepEqual(header, { alg: 'RS256', typ: 'JWT' });
  assert.equal(payload.iss, '123456');
  assert.ok(payload.iat >= before - 60 && payload.iat <= after - 60, `unexpected iat ${payload.iat}`);
  assert.equal(payload.exp - payload.iat, 600);
});

test('MERGE_APP_PRIVATE_KEY fails clearly on HTTP 401', async () => {
  const { CHECKS } = await load();
  const { privateKey } = crypto.generateKeyPairSync('rsa', { modulusLength: 2048 });
  const pem = privateKey.export({ type: 'pkcs8', format: 'pem' }).toString();

  const res = await CHECKS.MERGE_APP_PRIVATE_KEY(
    { MERGE_APP_ID: '123456', MERGE_APP_PRIVATE_KEY: pem },
    { http: async () => ({ status: 401, json: { message: 'Bad credentials' } }) },
  );

  assert.equal(res.state, 'failed');
  assert.match(res.detail, /401/);
});

test('MERGE_APP_PRIVATE_KEY fails clearly when the PEM does not parse, without calling GitHub', async () => {
  const { CHECKS } = await load();
  let called = false;

  const res = await CHECKS.MERGE_APP_PRIVATE_KEY(
    { MERGE_APP_ID: '123456', MERGE_APP_PRIVATE_KEY: 'not a valid pem' },
    {
      http: async () => {
        called = true;
        return { status: 200, json: {} };
      },
    },
  );

  assert.equal(called, false);
  assert.equal(res.state, 'failed');
  assert.match(res.detail, /PEM|private key/i);
});

test('MERGE_APP_PRIVATE_KEY handles missing key or missing MERGE_APP_ID', async () => {
  const { CHECKS } = await load();
  const { privateKey } = crypto.generateKeyPairSync('rsa', { modulusLength: 2048 });
  const pem = privateKey.export({ type: 'pkcs1', format: 'pem' }).toString();

  const noKey = await CHECKS.MERGE_APP_PRIVATE_KEY(
    { MERGE_APP_ID: '123456', MERGE_APP_PRIVATE_KEY: '' },
    { http: async () => { throw new Error('should not call http'); } },
  );
  assert.equal(noKey.state, 'missing');

  const noId = await CHECKS.MERGE_APP_PRIVATE_KEY(
    { MERGE_APP_ID: '', MERGE_APP_PRIVATE_KEY: pem },
    { http: async () => { throw new Error('should not call http'); } },
  );
  assert.equal(noId.state, 'failed');
  assert.match(noId.detail, /MERGE_APP_ID/);
});

test('MERGE_APP_ID reports ok when set and missing when unset, and checkAll runs the pair', async () => {
  const { CHECKS, checkAll } = await load();
  const { privateKey } = crypto.generateKeyPairSync('rsa', { modulusLength: 2048 });
  const pem = privateKey.export({ type: 'pkcs1', format: 'pem' }).toString();

  assert.equal((await CHECKS.MERGE_APP_ID({ MERGE_APP_ID: '' })).state, 'missing');
  assert.equal((await CHECKS.MERGE_APP_ID({ MERGE_APP_ID: '123456' })).state, 'ok');

  const results = await checkAll(
    ['MERGE_APP_ID', 'MERGE_APP_PRIVATE_KEY'],
    { MERGE_APP_ID: '123456', MERGE_APP_PRIVATE_KEY: pem },
    { http: async () => ({ status: 200, json: { id: 123456, slug: 'dota2modmanager-merge-bot' } }) },
  );
  assert.equal(results.MERGE_APP_ID.state, 'ok');
  assert.equal(results.MERGE_APP_PRIVATE_KEY.state, 'ok');
  assert.ok(!results.MERGE_APP_PRIVATE_KEY.detail.includes('BEGIN RSA PRIVATE KEY'));
});
