/* Quiet runner: run a command, print one line on success, only the failure on error.
   Saves tokens on the loops that run dozens of times a session (verify, npm test, cargo).

     node ai/q.mjs cargo clippy --workspace -- -D warnings
     node ai/q.mjs cargo test -p mm-core
     node ai/q.mjs --lines 120 cargo test     (more failure context)

   Success: "OK <cmd> (12.3s)". Failure: lines that look like errors (with a little context),
   then the tail of the output, capped. Full log is always saved: path printed on failure. */
import { spawn } from 'node:child_process';
import { writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const argv = process.argv.slice(2);
let max = 60;
if (argv[0] === '--lines') { max = Number(argv[1]) || 60; argv.splice(0, 2); }
if (!argv.length) { console.error('usage: node ai/q.mjs [--lines N] <command...>'); process.exit(64); }
const q = (a) => (/[\s"'&|<>^()]/.test(a) ? `"${a.replace(/\\/g, '\\\\').replace(/"/g, '\\"')}"` : a);
const cmd = argv.length === 1 ? argv[0] : argv.map(q).join(' ');
const t0 = Date.now();
let out = '';
const p = spawn(cmd, { shell: true, env: { ...process.env, FORCE_COLOR: '0', NO_COLOR: '1' } });
p.stdout.on('data', (d) => { out += d; });
p.stderr.on('data', (d) => { out += d; });
p.on('close', (code) => {
  const secs = ((Date.now() - t0) / 1000).toFixed(1);
  if (code === 0) { console.log(`OK ${cmd} (${secs}s)`); return; }
  const lines = out.replace(/\x1b\[[0-9;]*m/g, '').split(/\r?\n/);
  const bad = /(^not ok|✖|✗|\bFAIL|\bfail(ed|ure)?\b|\berror\b|error\[|panicked|assert|Expected|Received|warning: unused|TS\d{4}|^\s+at .*test)/i;
  const keep = new Set();
  lines.forEach((l, i) => { if (bad.test(l)) for (let k = Math.max(0, i - 2); k <= Math.min(lines.length - 1, i + 4); k++) keep.add(k); });
  const picked = [...keep].sort((a, b) => a - b).map((i) => lines[i]);
  const tail = lines.slice(-15);
  const body = [...new Set([...picked.slice(0, max), '--- tail ---', ...tail])].join('\n');
  const dir = mkdtempSync(join(tmpdir(), 'q-'));
  const log = join(dir, 'out.log');
  writeFileSync(log, out);
  console.log(`FAIL(${code}) ${cmd} (${secs}s), full log: ${log}\n${body}`);
  process.exit(code || 1);
});
