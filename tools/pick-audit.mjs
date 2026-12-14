#!/usr/bin/env node
/**
 * Every pick the item builder offers, built as the app builds it and checked for what the game will
 * draw. Read only for the game: the paks are written into a folder of the audit's own.
 *
 *   npm run pick-audit
 *   npm run pick-audit -- --hero earthshaker,axe --mode files
 *   npm run pick-audit -- --item 34379 --keep --out <dir>
 *
 *   --game <dir>     the game folder (default: the one in the app's settings)
 *   --bases <dir>    hero-base-fixes/src (default: a checkout beside this repository)
 *   --hero a,b       only these heroes (as the builder names them: earthshaker, wisp)
 *   --item 1,2       only these items (an arcana of a combination goes in anyway)
 *   --mode m         files, table or both (default both): see tools/pick-audit/build.mjs
 *   --no-combos      without the arcanas built with each item over their base
 *   --out <dir>      where report.md and report.json go (default: a new temporary folder)
 *   --keep           keep every build's paks in <out>/paks, for a look in a viewer
 *   --limit n        the first n picks only, for a quick run
 *   --jobs n         share the picks out over n processes (each holds the item table: about a GB)
 *
 * For each pick: the model at its stock path is its own, or an arcana base's that is the same part;
 * every model in the pak names materials, meshes and files a pak has; and without the table, the
 * material set of its style and the arcana level's body group are in its files. The report ranks
 * the kinds of failure by how many picks they break and how badly.
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync, spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const argv = process.argv.slice(2);
const arg = (name) => { const i = argv.indexOf(name); return i === -1 ? null : argv[i + 1]; };
const list = (name) => arg(name)?.split(',').map((s) => s.trim().toLowerCase()).filter(Boolean) ?? null;

const settingsGame = () => {
  for (const d of [process.env.APPDATA, path.join(os.homedir(), '.config')].filter(Boolean)) {
    try { return JSON.parse(fs.readFileSync(path.join(d, 'Dota 2 Mod Manager', 'settings.json'), 'utf8')).dotaGamePath; } catch { /* next */ }
  }
  return null;
};
const game = arg('--game') || settingsGame();
const bases = arg('--bases') || [path.join(root, '..', 'hero-base-fixes', 'src'), path.join(root, '..', '..', 'hero-base-fixes', 'src')].find((d) => fs.existsSync(d));
const modes = { files: ['files'], table: ['table'], both: ['files', 'table'] }[arg('--mode') || 'both'];
if (!game || !fs.existsSync(path.join(game, 'dota', 'pak01_dir.vpk')) || !bases || !modes) {
  console.error('usage: npm run pick-audit -- [--game "<...>/dota 2 beta/game"] [--bases <...>/hero-base-fixes/src] [--hero a,b] [--item 1,2] [--mode files|table|both] [--no-combos] [--out <dir>] [--keep] [--limit n] [--jobs n]');
  process.exit(2);
}
const out = path.resolve(arg('--out') || fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-pick-audit-')));
// the one rule that matters: nothing of this goes into the game's folder
if (`${out}${path.sep}`.startsWith(`${path.resolve(game)}${path.sep}`) || `${out}${path.sep}`.startsWith(`${path.resolve(game, '..')}${path.sep}`)) {
  console.error(`refused: ${out} is inside the game's folder`);
  process.exit(2);
}
const paks = path.join(out, 'paks');

const { readGameSchema } = await import('../src/schema-items.ts');
const { itemSlots } = await import('../src/item-builder.ts');
const { ARCANA_BASES } = await import('../src/arcana-bases.ts');
const { findItem, itemFields } = await import('../src/schema.ts');
const { compiledAssetPath } = await import('../src/item-builder-assets.ts');
const { openVpkIndex, sharedVpkIndex } = await import('../src/vpk.ts');
const { auditPicks } = await import('./pick-audit/picks.mjs');
const { createAuditBuild, folderBases } = await import('./pick-audit/build.mjs');
const { auditBuild, createAuditContext } = await import('./pick-audit/audit.mjs');
const { json, markdown, rankKinds } = await import('./pick-audit/report.mjs');

const { text, stamp } = readGameSchema(game);
const slots = itemSlots(text);
const store = folderBases(bases);
const heroes = list('--hero');
const items = list('--item');
const stockPath = (id) => { const i = findItem(text, id); const m = i && itemFields(text, i).get('model_player'); return m ? compiledAssetPath(m) : null; };
let picks = auditPicks(slots, {
  bases: ARCANA_BASES, basePaths: store.paths, stockPath, combos: !argv.includes('--no-combos'),
  hero: (h) => !heroes || heroes.includes(h), item: (id) => !items || items.includes(id),
});
if (arg('--limit')) picks = picks.slice(0, Number(arg('--limit')));
const names = new Map(slots.flatMap((s) => s.options.map((o) => [o.id, { name: o.name, styles: o.styles }])));
for (const p of picks) {
  const style = Number(/style-(\d+)/.exec(p.focus.effectId || '')?.[1] || 0);
  Object.assign(p, { name: names.get(p.focus.itemId)?.name, style });
}

// --shard k/n: every n-th pick from the k-th, for a child of --jobs, which writes its results to --raw
const shard = /^(\d+)\/(\d+)$/.exec(arg('--shard') || '');
if (shard) picks = picks.filter((_, i) => i % Number(shard[2]) === Number(shard[1]));
const jobs = Math.max(1, Number(arg('--jobs')) || 1);
const started = Date.now();
const progress = (done, broken) => {
  const s = (Date.now() - started) / 1000;
  process.stderr.write(`\r${done}/${picks.length} picks, ${broken} with a failure, ${Math.round(s)} s, ~${Math.round((s / done) * (picks.length - done))} s left   `);
};

/** Each pick built and checked here; `report` hears after every pick. */
function auditHere(report) {
  const corePak = path.join(game, 'core', 'pak01_dir.vpk');
  const ctx = createAuditContext({ text, game: sharedVpkIndex(path.join(game, 'dota', 'pak01_dir.vpk')), core: fs.existsSync(corePak) ? openVpkIndex(corePak) : null });
  const builder = createAuditBuild({ game, text, bases: store, dir: shard ? path.join(paks, shard[1]) : paks, keep: argv.includes('--keep') });
  const found = [];
  for (const pick of picks) {
    let built = null;
    let bad = false;
    try {
      built = builder.build(pick.records, modes, pick.key);
    } catch (err) {
      for (const mode of modes) found.push({ key: pick.key, mode, findings: [{ kind: 'build-error', path: '', detail: String(err?.message || err) }] });
      bad = true;
    }
    for (const mode of built ? modes : []) {
      let findings;
      try { findings = auditBuild(ctx, pick, built, mode); } catch (err) { findings = [{ kind: 'audit-error', path: '', detail: String(err?.stack || err).split('\n').slice(0, 2).join(' ') }]; }
      if (findings.length) { found.push({ key: pick.key, mode, findings }); bad = true; }
    }
    report(bad);
  }
  return found;
}

/** The picks shared out over `jobs` children of this script, their results put together. */
async function auditInChildren() {
  const rest = argv.filter((a, i) => !['--jobs', '--out'].includes(a) && !['--jobs', '--out'].includes(argv[i - 1]));
  let done = 0, broken = 0;
  const runs = Array.from({ length: jobs }, (_, k) => new Promise((resolve, reject) => {
    const raw = path.join(out, `shard-${k}.json`);
    const child = spawn(process.execPath, [fileURLToPath(import.meta.url), ...rest, '--out', out, '--shard', `${k}/${jobs}`, '--raw', raw], { stdio: ['ignore', 'pipe', 'inherit'] });
    child.stdout.setEncoding('utf8').on('data', (chunk) => {
      for (const line of chunk.split('\n')) if (line === '+' || line === '!') { done++; if (line === '!') broken++; if (done % 100 === 0) progress(done, broken); }
    });
    child.on('exit', (code) => (code === 0 ? resolve(JSON.parse(fs.readFileSync(raw, 'utf8'))) : reject(new Error(`shard ${k} exited ${code}`))));
  }));
  const found = (await Promise.all(runs)).flat();
  for (let k = 0; k < jobs; k++) fs.rmSync(path.join(out, `shard-${k}.json`), { force: true });
  return found;
}

fs.mkdirSync(out, { recursive: true });
let broken = 0, done = 0;
const found = jobs > 1 && !shard ? await auditInChildren()
  : auditHere((bad) => { done++; if (bad) broken++; if (shard) process.stdout.write(bad ? '!\n' : '+\n'); else if (done % 50 === 0 || done === picks.length) progress(done, broken); });
if (shard) {
  fs.writeFileSync(arg('--raw'), JSON.stringify(found));
  process.exit(0);
}
process.stderr.write('\n');
if (!argv.includes('--keep')) fs.rmSync(paks, { recursive: true, force: true });
const byKey = new Map(picks.map((p) => [p.key, p]));
const results = found.map((r) => ({ ...r, pick: byKey.get(r.key) }));
broken = new Set(found.map((r) => r.key)).size;

const git = (dir) => { try { return execFileSync('git', ['-C', dir, 'rev-parse', '--short', 'HEAD'], { encoding: 'utf8' }).trim(); } catch { return '?'; } };
const combos = picks.filter((p) => p.combo).length;
const facts = [
  // the date, and what was built from: the game's table, this code and the bases
  `${new Date().toISOString().slice(0, 10)}, items_game ${stamp}, app ${git(root)}, bases ${git(bases)} (${bases})`,
  `${picks.length} picks built (${picks.length - combos} alone or with their persona, ${combos} with an arcana over its base), modes: ${modes.join(', ')}`,
  `${broken} picks with at least one failure; ${Math.round((Date.now() - started) / 1000)} s`,
];
const ranked = rankKinds(results);
fs.writeFileSync(path.join(out, 'report.md'), markdown(ranked, { title: 'Item builder pick audit', facts }));
fs.writeFileSync(path.join(out, 'report.json'), JSON.stringify(json(ranked, facts), null, 1));
for (const f of facts) console.log(f);
for (const k of ranked) console.log(`  ${String(k.picks.size).padStart(6)}  ${k.kind.padEnd(20)} weight ${k.weight}, ${k.heroes.size} heroes, ${k.causes.size} causes`);
console.log(`report: ${path.join(out, 'report.md')}`);
