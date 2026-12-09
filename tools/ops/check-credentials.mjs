#!/usr/bin/env node
/**
 * Asks the service each secret belongs to whether that secret still works, and when it stops.
 *
 * .github/credentials.json was typed by hand. On the day it was written five of its expiry dates
 * were "unknown", and a token expired anyway: the personal token the catalog bot pushed with ran
 * out on 2026-09-15. A date copied from a dashboard is out of date the next time somebody edits
 * the token, and a token can stop doing its job long before its date: the same afternoon, adding
 * Cache Purge to the site's Cloudflare token replaced the Pages permission the site deploys with.
 *
 * So radar.yml runs this every morning inside Actions, with the secrets in its environment. Each
 * check uses the secret itself on the cheapest call that proves what the workflows rely on: the
 * Cloudflare token can still reach Pages and purge the zone, the R2 key can still list the bucket,
 * the GitLab token is active and says when it expires, each Discord webhook still exists, the
 * search consoles accept their keys, the deploy key still opens this repository over SSH. The one
 * call that changes anything is a purge of an address nothing ever caches.
 *
 * It writes credentials-status.json (state, the expiry a service reports, and one sentence on what
 * failed) for tools/ops/radar.mjs. No secret, and no URL carrying one, is printed or written; details
 * pass through scrub() before they leave. Every secret .github/credentials.json lists has a check
 * here, so none can be added without one.
 *
 * Usage: node tools/ops/check-credentials.mjs   (with the secrets in the environment)
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import { googleAccessToken } from './google-auth.mjs';

const require = createRequire(import.meta.url);
const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../..');
/** The repository the deploy key has to open. GitHub names it in the SSH greeting. */
export const REPO = process.env.GITHUB_REPOSITORY || 'dota2modmanager/dota2-mod-manager';
const SITE = 'https://dota2modmanager.com';
const CF = 'https://api.cloudflare.com/client/v4';

/** The zone id lives in r2.yml, next to the purge that needs it, and is read from there. */
export function zoneIdFromWorkflow(text) {
  const source = text !== undefined ? text : fs.readFileSync(path.join(root, '.github', 'workflows', 'r2.yml'), 'utf8');
  const m = /CLOUDFLARE_ZONE_ID:\s*([0-9a-f]{32})\b/.exec(source);
  return m ? m[1] : null;
}

const day = (iso) => (iso ? String(iso).slice(0, 10) : undefined);
const ok = (detail, expires) => ({ state: 'ok', detail, ...(expires ? { expires: day(expires) } : {}) });
const failed = (detail) => ({ state: 'failed', detail });
const missing = (name) => ({ state: 'missing', detail: `${name} is not set in the repository's secrets` });

/** Replaces every secret value in a sentence, so an error that quotes a URL cannot leak one. */
export function scrub(text, secrets) {
  let out = String(text);
  for (const value of Object.values(secrets || {})) {
    if (typeof value === 'string' && value.length >= 8) out = out.split(value).join('***');
  }
  return out;
}

async function webhook(name, url, { http }) {
  if (!url) return missing(name);
  const res = await http(url);
  if (res.status === 200 && res.json && res.json.id) return ok('the webhook exists');
  return failed(`Discord answers HTTP ${res.status}: the webhook was deleted or the address is wrong`);
}

function githubAppJwt(appId, privateKeyPem, now = Math.floor(Date.now() / 1000)) {
  const header = Buffer.from(JSON.stringify({ alg: 'RS256', typ: 'JWT' })).toString('base64url');
  const payload = Buffer.from(JSON.stringify({ iat: now - 60, exp: now + 540, iss: String(appId).trim() })).toString('base64url');
  const signingInput = `${header}.${payload}`;
  const key = crypto.createPrivateKey(privateKeyPem);
  if (key.asymmetricKeyType !== 'rsa') {
    throw new Error(`expected an RSA private key, got ${key.asymmetricKeyType || 'unknown'}`);
  }
  const signature = crypto.sign('RSA-SHA256', Buffer.from(signingInput), key).toString('base64url');
  return `${signingInput}.${signature}`;
}

/**
 * One check per secret. Each takes the environment and the ways out to the world (`http`, `r2`,
 * `ssh`, `google`), so the tests can stand in for every service.
 */
export const CHECKS = {
  async CLOUDFLARE_API_TOKEN(env, { http }) {
    const token = env.CLOUDFLARE_API_TOKEN;
    if (!token) return missing('CLOUDFLARE_API_TOKEN');
    const headers = { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json' };
    const verify = await http(`${CF}/user/tokens/verify`, { headers });
    const status = verify.json && verify.json.result && verify.json.result.status;
    if (verify.status !== 200 || !verify.json || !verify.json.success || status !== 'active') {
      return failed(`Cloudflare rejects the token (HTTP ${verify.status}${status ? `, status ${status}` : ''})`);
    }
    const problems = [];
    if (!env.CLOUDFLARE_ACCOUNT_ID) {
      problems.push('CLOUDFLARE_ACCOUNT_ID is not set, so Pages could not be checked');
    } else {
      const pages = await http(`${CF}/accounts/${env.CLOUDFLARE_ACCOUNT_ID}/pages/projects`, { headers });
      if (pages.status !== 200 || !pages.json || !pages.json.success) {
        problems.push(`it cannot reach Cloudflare Pages (HTTP ${pages.status}), so the site cannot be deployed; it needs Account, Cloudflare Pages, Edit`);
      }
    }
    const zone = env.CLOUDFLARE_ZONE_ID || zoneIdFromWorkflow();
    if (!zone) {
      problems.push('r2.yml has no zone id, so the cache purge could not be checked');
    } else {
      const purge = await http(`${CF}/zones/${zone}/purge_cache`, { method: 'POST', headers, body: JSON.stringify({ files: [`${SITE}/.well-known/radar-purge-probe`] }) });
      if (purge.status !== 200 || !purge.json || !purge.json.success) {
        problems.push(`it cannot purge the cache (HTTP ${purge.status}), so replaced mirror files stay stale; it needs Zone, Cache Purge, Purge on dota2modmanager.com`);
      }
    }
    if (problems.length) return failed(`the token is active, but ${problems.join('; and ')}`);
    return ok('active, reaches Pages and purges the zone', verify.json.result.expires_on);
  },

  async CLOUDFLARE_ACCOUNT_ID(env) {
    return env.CLOUDFLARE_ACCOUNT_ID ? ok('set; used by the Pages check above') : missing('CLOUDFLARE_ACCOUNT_ID');
  },

  async R2_ACCOUNT_ID(env, io) {
    return env.R2_ACCOUNT_ID ? io.r2() : missing('R2_ACCOUNT_ID');
  },

  async R2_ACCESS_KEY_ID(env, io) {
    return env.R2_ACCESS_KEY_ID ? io.r2() : missing('R2_ACCESS_KEY_ID');
  },

  async R2_SECRET_ACCESS_KEY(env, io) {
    return env.R2_SECRET_ACCESS_KEY ? io.r2() : missing('R2_SECRET_ACCESS_KEY');
  },

  async MIRROR_PUSH_URL(env, { http }) {
    if (!env.MIRROR_PUSH_URL) return missing('MIRROR_PUSH_URL');
    let token = '';
    try {
      token = decodeURIComponent(new URL(env.MIRROR_PUSH_URL).password);
    } catch {
      return failed('MIRROR_PUSH_URL is not a URL');
    }
    if (!token) return failed('MIRROR_PUSH_URL carries no token');
    const res = await http('https://gitlab.com/api/v4/personal_access_tokens/self', { headers: { 'PRIVATE-TOKEN': token } });
    if (res.status !== 200 || !res.json) return failed(`GitLab rejects the token (HTTP ${res.status})`);
    if (res.json.revoked || res.json.active === false) return failed('GitLab reports the token as revoked or no longer active');
    return ok('active', res.json.expires_at);
  },

  /* The minisign key the Tauri build's updates are signed with. Nothing can be asked of a service
     here: the key unlocks only with scrypt, and the question that matters, whether it is the key
     tauri.conf.json names, is asked by every release itself (tools/release/tauri-release.mjs
     checkSignature). This catches the secret gone, or pasted as something else. */
  async TAURI_SIGNING_PRIVATE_KEY(env) {
    if (!env.TAURI_SIGNING_PRIVATE_KEY) return missing('TAURI_SIGNING_PRIVATE_KEY');
    const lines = Buffer.from(env.TAURI_SIGNING_PRIVATE_KEY.trim(), 'base64').toString('utf8').split('\n');
    const key = Buffer.from(lines[1] || '', 'base64');
    if (!/^untrusted comment:/.test(lines[0] || '') || key.subarray(0, 2).toString() !== 'Ed' || key.length < 150) {
      return failed('TAURI_SIGNING_PRIVATE_KEY is not a minisign secret key as `tauri signer generate` writes it');
    }
    return ok('a minisign secret key; each release checks it is the one tauri.conf.json names');
  },

  /* Optional: a release built without it counts nothing and says so. The counter answers an empty
     batch of hits with 204 for the right token and 403 for any other, and an empty batch counts
     nothing, so this asks exactly the question without touching a number. */
  async STATS_APP_TOKEN(env, { http }) {
    if (!env.STATS_APP_TOKEN) return missing('STATS_APP_TOKEN');
    const res = await http('https://d2pfx-counter.hrdqfck.workers.dev/hit', {
      method: 'POST',
      headers: { 'Content-Type': 'text/plain;charset=UTF-8', 'X-Source': 'app', 'X-App-Token': env.STATS_APP_TOKEN },
      body: JSON.stringify({ hits: {} }),
    });
    if (res.status >= 200 && res.status < 300) return ok('the counter accepts the token');
    if (res.status === 401 || res.status === 403) return failed('the counter refuses the token: it was changed on the Worker');
    return failed(`the counter answers HTTP ${res.status}`);
  },

  /* Optional: a release built without it cannot upload, and the author's window says so;
     the app no longer asks an author to supply a token of their own. GET /api/status answers
     the caller's quota and is read-only, so this asks the cheapest question that proves the
     token: 200 for the right one, 401 or 403 for any other. */
  async UPLOADER_APP_TOKEN(env, { http }) {
    if (!env.UPLOADER_APP_TOKEN) return missing('UPLOADER_APP_TOKEN');
    const res = await http('https://uploader.hrdq.workers.dev/api/status', {
      headers: { Authorization: `Bearer ${env.UPLOADER_APP_TOKEN}` },
    });
    if (res.status >= 200 && res.status < 300) return ok('the upload worker accepts the token');
    if (res.status === 401 || res.status === 403) return failed('the upload worker refuses the token: it was changed on the Worker');
    return failed(`the upload worker answers HTTP ${res.status}`);
  },

  async DISCORD_WEBHOOK_URL(env, io) {
    return webhook('DISCORD_WEBHOOK_URL', env.DISCORD_WEBHOOK_URL, io);
  },

  async RADAR_DISCORD_WEBHOOK(env, io) {
    return webhook('RADAR_DISCORD_WEBHOOK', env.RADAR_DISCORD_WEBHOOK, io);
  },

  async BING_API_KEY(env, { http }) {
    if (!env.BING_API_KEY) return missing('BING_API_KEY');
    const res = await http(`https://ssl.bing.com/webmaster/api.svc/json/GetUserSites?apikey=${encodeURIComponent(env.BING_API_KEY)}`, { headers: { Accept: 'application/json' } });
    return res.status === 200 ? ok('Bing accepts the key') : failed(`Bing rejects the key (HTTP ${res.status})`);
  },

  async GOOGLE_SERVICE_ACCOUNT_JSON(env, { google }) {
    if (!env.GOOGLE_SERVICE_ACCOUNT_JSON) return missing('GOOGLE_SERVICE_ACCOUNT_JSON');
    try {
      await google(env.GOOGLE_SERVICE_ACCOUNT_JSON);
      return ok('Google issues an access token for it');
    } catch (err) {
      return failed(`Google refuses the key: ${err.message}`);
    }
  },

  async YANDEX_OAUTH_TOKEN(env, { http }) {
    if (!env.YANDEX_OAUTH_TOKEN) return missing('YANDEX_OAUTH_TOKEN');
    const res = await http('https://api.webmaster.yandex.net/v4/user', { headers: { Authorization: `OAuth ${env.YANDEX_OAUTH_TOKEN}` } });
    return res.status === 200 ? ok('Yandex accepts the token') : failed(`Yandex rejects the token (HTTP ${res.status})`);
  },

  /* Optional: without it virustotal.yml says so and skips, so "not set" is a decision waiting on
     whoever can create the key rather than something broken. The cheapest call that needs the key
     is the report on a file everybody has seen: the EICAR test string, which costs one of the free
     tier's 500 lookups a day. */
  async VIRUSTOTAL_API_KEY(env, { http }) {
    if (!env.VIRUSTOTAL_API_KEY) return missing('VIRUSTOTAL_API_KEY');
    const res = await http('https://www.virustotal.com/api/v3/files/44d88612fea8a8f36de82e1278abb02f', { headers: { 'x-apikey': env.VIRUSTOTAL_API_KEY } });
    if (res.status === 200) return ok('VirusTotal accepts the key');
    if (res.status === 401 || res.status === 403) return failed('VirusTotal rejects the key: it was revoked, or the secret holds something else');
    return failed(`VirusTotal answers HTTP ${res.status}`);
  },

  async FINGERPRINTS_DEPLOY_KEY(env, { ssh }) {
    if (!env.FINGERPRINTS_DEPLOY_KEY) return missing('FINGERPRINTS_DEPLOY_KEY');
    const said = await ssh(env.FINGERPRINTS_DEPLOY_KEY);
    if (String(said).includes(`Hi ${REPO}!`)) return ok('opens this repository over SSH');
    return failed('GitHub does not accept the key over SSH: it was removed from the repository, or the secret holds something else');
  },

  async MERGE_APP_PRIVATE_KEY(env, { http }) {
    if (!env.MERGE_APP_PRIVATE_KEY) return missing('MERGE_APP_PRIVATE_KEY');
    if (!env.MERGE_APP_ID || !String(env.MERGE_APP_ID).trim()) {
      return failed('MERGE_APP_ID is not set, so the GitHub App private key could not be verified');
    }
    let jwt;
    try {
      jwt = githubAppJwt(env.MERGE_APP_ID, env.MERGE_APP_PRIVATE_KEY);
    } catch (err) {
      return failed(`MERGE_APP_PRIVATE_KEY could not be parsed as an RSA PEM private key: ${err.message}`);
    }
    const res = await http('https://api.github.com/app', {
      headers: {
        Authorization: `Bearer ${jwt}`,
        Accept: 'application/vnd.github+json',
        'X-GitHub-Api-Version': '2022-11-28',
        'User-Agent': 'dota2-mod-manager-radar',
      },
    });
    if (res.status === 200 && res.json && res.json.slug) return ok(`GitHub accepts the key (${res.json.slug})`);
    if (res.status === 401) return failed('GitHub rejects the JWT (HTTP 401): the private key was deleted or does not match MERGE_APP_ID');
    return failed(`GitHub answers HTTP ${res.status}`);
  },

  async MERGE_APP_ID(env) {
    return env.MERGE_APP_ID ? ok('set; used by the merge app check above') : missing('MERGE_APP_ID');
  },
};

/* A request that never got an answer: no connection, no name, no reply in time. That says the
   service could not be reached from the runner and nothing about the secret, so it is not reported
   as a secret to replace. Yandex Webmaster stopped answering GitHub's runners on 2026-10-11 and the
   radar told the maintainer, red, every morning, to issue a new token that was never the problem. */
const UNANSWERED = /fetch failed|ECONNRESET|ECONNREFUSED|ETIMEDOUT|ENOTFOUND|EAI_AGAIN|UND_ERR_CONNECT_TIMEOUT|UND_ERR_SOCKET|timed? ?out|aborted/i;

/** Runs every named check. A check that throws is a failed secret, never a crashed run, unless
 * it threw because the service never answered: that is "unreachable". */
export async function checkAll(names, env, io) {
  const results = {};
  for (const name of names) {
    const check = CHECKS[name];
    if (!check) {
      results[name] = { state: 'unchecked', detail: 'no check exists for this secret yet' };
      continue;
    }
    try {
      results[name] = await check(env, io);
    } catch (err) {
      const why = `${err.message}${err.cause && err.cause.code ? ` (${err.cause.code})` : ''}`;
      results[name] = UNANSWERED.test(why)
        ? { state: 'unreachable', detail: `the service did not answer: ${why}` }
        : failed(`the check itself failed: ${why}`);
    }
    results[name].detail = scrub(results[name].detail, env);
  }
  return results;
}

// ---------------------------------------------------------------------------------------------

async function realHttp(url, { method = 'GET', headers = {}, body } = {}) {
  const res = await fetch(url, { method, headers, body });
  const text = method === 'HEAD' ? '' : await res.text();
  let json = null;
  try {
    json = text ? JSON.parse(text) : null;
  } catch {
    json = null;
  }
  return { status: res.status, json };
}

/**
 * Lists the bucket under one key. list() throws on anything but a 200, so resolving is the proof.
 * Its answer is a Map; the first version of this check asked for an array and, on its first real
 * run, reported three working R2 secrets as broken to the maintainer's phone.
 */
export async function checkR2(env, createR2 = require('../catalog/r2-client.js').createR2) {
  const r2 = createR2({ env });
  if (!r2.configured) return failed('the R2 key pair or account id is incomplete');
  try {
    await r2.list('index.json');
    return ok('lists the mirror bucket');
  } catch (err) {
    const code = (/\b([45]\d\d)\b/.exec(String(err.message)) || [])[1];
    return failed(`the R2 key can no longer list the bucket${code ? ` (HTTP ${code})` : ''}`);
  }
}

async function realSsh(privateKey) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'deploy-key-'));
  const keyFile = path.join(dir, 'key');
  try {
    fs.writeFileSync(keyFile, privateKey.endsWith('\n') ? privateKey : `${privateKey}\n`, { mode: 0o600 });
    try {
      execFileSync('ssh', ['-i', keyFile, '-o', 'IdentitiesOnly=yes', '-o', 'BatchMode=yes', '-o', 'StrictHostKeyChecking=accept-new', '-o', `UserKnownHostsFile=${path.join(dir, 'known_hosts')}`, '-T', 'git@github.com'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], timeout: 30000 });
      return '';
    } catch (err) {
      // GitHub greets a valid key and then closes with exit code 1, so the greeting is in stderr
      return `${err.stdout || ''}${err.stderr || ''}`;
    }
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

const invokedDirectly = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (invokedDirectly) {
  const registry = JSON.parse(fs.readFileSync(path.join(root, '.github', 'credentials.json'), 'utf8')).secrets;
  const names = Object.keys(registry);
  const env = Object.fromEntries(names.map((n) => [n, process.env[n] || '']));
  let r2Result = null;
  const io = {
    http: realHttp,
    google: (json) => googleAccessToken(json, 'https://www.googleapis.com/auth/webmasters.readonly'),
    ssh: realSsh,
    r2: () => {
      if (!r2Result) r2Result = checkR2(env);
      return r2Result;
    },
  };
  const results = await checkAll(names, env, io);
  fs.writeFileSync(path.join(root, 'credentials-status.json'), `${JSON.stringify({ checkedAt: new Date().toISOString(), results }, null, 2)}\n`);
  for (const [name, r] of Object.entries(results)) {
    console.log(`${r.state.padEnd(9)} ${name}${r.expires ? ` (expires ${r.expires})` : ''}: ${r.detail}`);
  }
  const bad = Object.entries(results).filter(([, r]) => r.state !== 'ok').map(([n]) => n);
  if (bad.length) console.log(`::warning::${bad.length} secret(s) need attention: ${bad.join(', ')}`);
}
