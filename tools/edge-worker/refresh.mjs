#!/usr/bin/env node
// The copies on cdn.dota2modmanager.com/live/, made from here instead of by the worker's own cron
// (copies.yml, once an hour). The cron is a Worker of ours like the others: on a day the account's
// limit is spent it does not run, and the copies would grow old exactly when they are needed.
import { createRequire } from 'node:module';
import { COPIES, refresh } from './worker.mjs';

const { createR2 } = createRequire(import.meta.url)('../r2-client.js');
const r2 = createR2();
if (!r2.configured) {
  console.error('no R2 credentials');
  process.exit(1);
}
const CDN = {
  put: (key, text, { httpMetadata: m }) => r2.put(key, Buffer.from(text), m.contentType, m.cacheControl),
};
// at time zero every copy is due
const done = await refresh({ CDN }, 0);
console.log(`copied: ${done.join(', ') || 'nothing'}`);
// one service being down is its own trouble and leaves the last copy; none at all is ours
if (!done.length) process.exitCode = 1;

// Twice a day, not every hour: a red run writes to the maintainers. A copy that nobody could renew
// for a day, or our own Workers past their limit, is something to look at.
if ([6, 18].includes(new Date().getUTCHours()) || process.argv.includes('--check')) {
  const wrong = [];
  for (const c of COPIES) {
    const r = await fetch(`https://cdn.dota2modmanager.com/live/${c.name}.bin`, { method: 'HEAD' });
    const age = (Date.now() - Date.parse(r.headers.get('last-modified') ?? '')) / 3_600_000;
    if (!r.ok || !(age < 24)) wrong.push(`${c.name}: ${r.ok ? `${Math.round(age)} hours old` : `HTTP ${r.status}`}`);
  }
  for (const host of ['report', 'edge']) {
    const r = await fetch(`https://${host}.dota2modmanager.com/`);
    if (r.status === 429 || r.status >= 500) wrong.push(`${host}.dota2modmanager.com: HTTP ${r.status} ${(await r.text()).slice(0, 60)}`);
  }
  for (const w of wrong) console.log(`::error::${w}`);
  if (wrong.length) process.exitCode = 1;
}
