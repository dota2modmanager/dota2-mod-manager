#!/usr/bin/env node
/**
 * The item builder's hero drawn by Dota's shaders (src/render3d-*.ts), checked on this machine's game:
 * which draws are left out and which shaders fail, first in the translation to GLSL, then in a real
 * WebGL; and how long a frame takes, with the game's compressed pictures or with them decoded.
 *
 *   npm run render3d-audit                          every hero in its stock items
 *   npm run render3d-audit -- --items               and every item the builder offers, tried on
 *   npm run render3d-audit -- --compile default,swiftshader
 *                                                   every program compiled by those renderers
 *   npm run render3d-audit -- --hero axe --bench swiftshader,default --plain
 *
 *   --game <dir>       the game folder (default: the one in the app's settings)
 *   --hero a,b         only these heroes (as the builder names them: axe, wisp)
 *   --items            every item tried on, not just the stock ones (about ten thousand looks)
 *   --jobs n           share the heroes out over n processes (default: half the cores)
 *   --compile r,s      renderers of tools/sim/profiles.json to compile every program with
 *   --bench r,s        renderers to draw the first hero with, --frames times (default 120) at
 *                      --size (default 418x464, the stage on the 1366x768 laptop screen)
 *   --plain            in the bench, a WebGL without S3TC, RGTC and BPTC: the host decodes them
 *   --out <dir>        where report.md, report.json and programs.json go (default: a new temporary folder)
 *
 * The frame time of the real window on a sim screen is the vulkan scenario's (tools/sim/scenarios/vulkan.js).
 * Read only for the game. Exit code 1 when a draw was left out or a program failed.
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '..');
const argv = process.argv.slice(2);
const arg = (name, fallback = null) => { const i = argv.indexOf(name); return i === -1 ? fallback : argv[i + 1]; };
const list = (name) => arg(name)?.split(',').map((s) => s.trim()).filter(Boolean) ?? [];

const settingsGame = () => {
  for (const d of [process.env.APPDATA, path.join(os.homedir(), '.config')].filter(Boolean)) {
    try { return JSON.parse(fs.readFileSync(path.join(d, 'Dota 2 Mod Manager', 'settings.json'), 'utf8')).dotaGamePath; } catch { /* next */ }
  }
  return null;
};
const game = arg('--game') || settingsGame();
if (!game || !fs.existsSync(path.join(game, 'dota', 'pak01_dir.vpk'))) {
  console.error('usage: npm run render3d-audit -- [--game "<...>/dota 2 beta/game"] [--hero a,b] [--items] [--jobs n] [--compile r,s] [--bench r,s] [--plain] [--out <dir>]');
  process.exit(2);
}
const out = path.resolve(arg('--out') || fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-render3d-audit-')));
fs.mkdirSync(out, { recursive: true });
const renderers = JSON.parse(fs.readFileSync(path.join(here, 'sim', 'profiles.json'), 'utf8')).renderers;
for (const r of [...list('--compile'), ...list('--bench')]) {
  if (!renderers[r]) { console.error(`no renderer "${r}"; there are ${Object.keys(renderers).join(', ')}`); process.exit(2); }
}

const run = (cmd, args) => new Promise((resolve) => {
  const child = spawn(cmd, args, { cwd: root, stdio: ['ignore', 'ignore', 'pipe'] });
  child.stderr.on('data', (d) => { if (cmd === process.execPath) process.stderr.write(d); });
  child.on('exit', resolve);
});
const electron = path.join(root, 'node_modules', '.bin', process.platform === 'win32' ? 'electron.cmd' : 'electron');
/** One Electron run of tools/render3d-audit/electron.mjs with a renderer's switches. */
async function gpu(kind, renderer, job) {
  const jobFile = path.join(out, `${kind}-${renderer}.job.json`), result = path.join(out, `${kind}-${renderer}.json`);
  fs.writeFileSync(jobFile, JSON.stringify(job));
  const args = [...renderers[renderer].args, ...(process.platform === 'linux' ? ['--no-sandbox'] : []), path.join(here, 'render3d-audit', 'electron.mjs'), kind, jobFile, result];
  await run(electron, args);
  return fs.existsSync(result) ? JSON.parse(fs.readFileSync(result, 'utf8')) : { error: 'Electron wrote nothing' };
}

// ---- the sweep, in shares ----
const jobs = Math.max(1, Number(arg('--jobs')) || Math.ceil(os.cpus().length / 2));
const started = Date.now();
process.stderr.write(`sweeping ${list('--hero').join(', ') || 'every hero'}${argv.includes('--items') ? ' with every item' : ''} in ${jobs} processes: `);
const shares = await Promise.all(Array.from({ length: jobs }, async (_, i) => {
  const file = path.join(out, `sweep-${i}.json`);
  const extra = [...(argv.includes('--items') ? ['--items'] : []), ...(arg('--hero') ? ['--hero', arg('--hero')] : [])];
  await run(process.execPath, ['--max-old-space-size=3000', path.join(here, 'render3d-audit', 'sweep.mjs'), game, String(i), String(jobs), file, ...extra]);
  return fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')) : { opens: 0, left: [], errors: [{ look: `share ${i}`, error: 'the process wrote nothing' }], formats: {}, programs: {} };
}));
process.stderr.write(`\n${((Date.now() - started) / 1000).toFixed(0)} s\n`);
const sweep = { opens: 0, left: [], errors: [], formats: {}, programs: {} };
for (const s of shares) {
  sweep.opens += s.opens;
  sweep.left.push(...s.left);
  sweep.errors.push(...s.errors);
  Object.assign(sweep.programs, s.programs);
  for (const [f, v] of Object.entries(s.formats)) sweep.formats[f] = { count: (sweep.formats[f]?.count ?? 0) + v.count, first: sweep.formats[f]?.first ?? v.first };
}
const programsFile = path.join(out, 'programs.json');
fs.writeFileSync(programsFile, JSON.stringify(sweep.programs));

// ---- the GPU half ----
const compiled = {};
for (const r of list('--compile')) compiled[r] = await gpu('compile', r, { programs: programsFile });
const [w, h] = (arg('--size') || '418x464').split('x').map(Number);
const benched = {};
const hero = list('--hero')[0] || 'axe';
for (const r of list('--bench')) benched[r] = await gpu('bench', r, { game, hero, frames: Number(arg('--frames')) || 120, width: w, height: h, plain: argv.includes('--plain') });

// ---- the report ----
const stats = (ms) => {
  const s = ms.slice(1).sort((a, b) => a - b);
  const at = (q) => +(s[Math.min(s.length - 1, Math.floor(q * s.length))] ?? 0).toFixed(1);
  return { first: +(ms[0] ?? 0).toFixed(1), median: at(0.5), p95: at(0.95) };
};
const byText = (rows, key) => Object.entries(rows.reduce((m, r) => ((m[r[key]] ??= []).push(r.look), m), {})).sort((a, b) => b[1].length - a[1].length);
const lines = [
  `# render 3d audit, ${new Date().toISOString().slice(0, 10)}`, '',
  `${sweep.opens} looks opened, ${Object.keys(sweep.programs).length} different programs, ${sweep.left.length} draws left out, ${sweep.errors.length} looks that failed whole.`, '',
  '## Pictures', '', ...Object.entries(sweep.formats).map(([f, v]) => `- ${f}: ${v.count} (first in ${v.first})`), '',
  '## Draws left out', '', ...(sweep.left.length ? byText(sweep.left, 'line').map(([t, looks]) => `- ${looks.length}x ${t}\n  e.g. ${looks.slice(0, 3).join('; ')}`) : ['none']), '',
  '## Looks that failed whole', '', ...(sweep.errors.length ? byText(sweep.errors, 'error').map(([t, looks]) => `- ${looks.length}x ${t}\n  e.g. ${looks.slice(0, 3).join('; ')}`) : ['none']), '',
];
for (const [r, c] of Object.entries(compiled)) {
  lines.push(`## Compiled by ${r}: ${c.about?.gpu ?? c.error ?? '?'}`, '');
  if (!c.about?.webgl2) lines.push('no WebGL 2 here', '');
  else lines.push(`${c.total - c.failed.length} of ${c.total} programs link`, ...c.failed.map((f) => `- ${f.id} (first in ${f.first}):\n  ${f.log.trim().split('\n').slice(0, 4).join('\n  ')}`), '');
}
for (const [r, b] of Object.entries(benched)) {
  lines.push(`## ${hero} drawn by ${r}${argv.includes('--plain') ? ', pictures decoded' : ''}: ${b.about?.gpu ?? b.error ?? '?'}`, '');
  if (b.frames) {
    const s = stats(b.frames);
    lines.push(`open ${b.openMs.toFixed(0)} ms; ${b.frames.length} frames at ${w}x${h}: first ${s.first} ms, median ${s.median} ms, p95 ${s.p95} ms`, ...b.log.map((l) => `- ${l}`), '');
  } else lines.push(`not drawn: ${JSON.stringify(b.status ?? b.error)} ${b.error ?? ''}`, '');
}
fs.writeFileSync(path.join(out, 'report.md'), lines.join('\n'));
fs.writeFileSync(path.join(out, 'report.json'), JSON.stringify({ ...sweep, programs: Object.keys(sweep.programs).length, compiled, benched }, null, 1));
console.log(lines.join('\n'));
console.log(`\n${path.join(out, 'report.md')}`);
const failed = sweep.left.length + sweep.errors.length + Object.values(compiled).reduce((n, c) => n + (c.failed?.length ?? 0), 0);
process.exit(failed ? 1 : 0);
