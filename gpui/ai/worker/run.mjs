#!/usr/bin/env node
/* Runs a task with a headless coding agent in a git worktree of its own, then prints what it did.
   The main session writes the task and reviews the diff; the worker never pushes.

     node ai/worker/run.mjs run <name> [--base BRANCH] [--timeout MIN]
     node ai/worker/run.mjs clean <name> [--branch]

   Task:    ai/worker/tasks/<name>.md (copy TASK_TEMPLATE.md). Rules sent first: ai/worker/RULES.md.
   Agent:   MM_WORKER_CMD, a shell command that reads the prompt on stdin and works in the current
            folder. Example with Claude Code in print mode:
              MM_WORKER_CMD='claude -p --permission-mode acceptEdits'
            Any agent with a headless mode fits. Give it a sandbox without network if it has one:
            the worker needs no push, no downloads and no secrets.
   Result:  a branch worker/<name> with its commits, tasks/<name>.out.md (its report),
            tasks/<name>.log (its output), one line in tasks/usage.tsv. */
import { spawn, execFileSync } from 'node:child_process';
import { readFileSync, existsSync, createWriteStream, appendFileSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

const HERE = import.meta.dirname;
const ROOT = resolve(HERE, '../../..');
const TASKS = join(HERE, 'tasks');
const argv = process.argv.slice(2);
const flag = (name, dflt) => { const i = argv.indexOf(name); if (i < 0) return dflt; const v = argv[i + 1]; argv.splice(i, 2); return v; };
const has = (name) => { const i = argv.indexOf(name); if (i < 0) return false; argv.splice(i, 1); return true; };
const base = flag('--base', 'feat/gpui-port');
const timeoutMin = Number(flag('--timeout', 90));
const git = (args, cwd = ROOT) => execFileSync('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
const [cmd, name] = argv;
const dir = name && join(tmpdir(), 'mm-worker', name);
const branch = name && `worker/${name}`;

if (cmd === 'clean' && name) {
  try { git(['worktree', 'remove', '--force', dir]); } catch (e) { console.error(String(e.stderr || e)); }
  git(['worktree', 'prune']);
  if (has('--branch')) { try { git(['branch', '-D', branch]); } catch { /* none */ } }
  console.log(`cleaned ${dir}`);
} else if (cmd === 'run' && name) {
  const task = join(TASKS, `${name}.md`);
  if (!existsSync(task)) { console.error(`No ${task}`); process.exit(1); }
  if (!process.env.MM_WORKER_CMD) { console.error('Set MM_WORKER_CMD to the agent command (see the header of run.mjs).'); process.exit(1); }
  if (!existsSync(join(dir, '.git'))) {
    git(['worktree', 'prune']);
    git(['fetch', '-q', 'origin', base]);
    let exists = true;
    try { git(['rev-parse', '--verify', '-q', branch]); } catch { exists = false; }
    // --no-track: parallel runs otherwise fight over the lock on .git/config
    git(['worktree', 'add', '-q', ...(exists ? [dir, branch] : ['--no-track', '-b', branch, dir, `origin/${base}`])]);
  }
  const out = join(TASKS, `${name}.out.md`);
  const prompt = [
    readFileSync(join(HERE, 'RULES.md'), 'utf8'), '---', readFileSync(task, 'utf8'), '---',
    `You work in ${dir.replace(/\\/g, '/')} on branch ${branch}.`,
    'Nobody answers questions: decide, and note doubts in the report.',
    `When done: commit on ${branch} (never push), then write the report to ${out.replace(/\\/g, '/')}.`,
    'If you cannot finish, still write the report: what is done and what blocks.',
  ].join('\n\n');
  mkdirSync(TASKS, { recursive: true });
  const log = createWriteStream(join(TASKS, `${name}.log`));
  const t0 = Date.now();
  console.error(`[worker] ${name} in ${dir} (${branch})`);
  const child = spawn(process.env.MM_WORKER_CMD, { cwd: dir, shell: true, stdio: ['pipe', 'pipe', 'pipe'] });
  child.stdin.end(prompt);
  child.stdout.pipe(log, { end: false });
  child.stderr.pipe(log, { end: false });
  const kill = setTimeout(() => { console.error('[worker] timeout, stopping'); child.kill(); }, timeoutMin * 60000);
  child.on('exit', (code) => {
    clearTimeout(kill);
    log.end();
    const mins = ((Date.now() - t0) / 60000).toFixed(1);
    let commits = ''; let stat = '';
    try { commits = git(['log', '--oneline', `origin/${base}..HEAD`], dir); } catch { /* none */ }
    try { stat = git(['diff', '--stat', `origin/${base}...HEAD`], dir).split('\n').pop(); } catch { /* none */ }
    appendFileSync(join(TASKS, 'usage.tsv'), [new Date().toISOString(), name, code, mins].join('\t') + '\n');
    console.log(`[worker] ${name}: exit ${code}, ${mins} min`);
    console.log(`commits:\n${commits || '(none)'}\ndiff: ${stat || '(none)'}`);
    console.log(existsSync(out) ? `report:\n${readFileSync(out, 'utf8')}` : 'NO REPORT: read tasks/<name>.log');
    process.exit(code ?? 0);
  });
} else {
  console.error('usage: run.mjs run <name> [--base BRANCH] [--timeout MIN] | run.mjs clean <name> [--branch]');
  process.exit(1);
}
