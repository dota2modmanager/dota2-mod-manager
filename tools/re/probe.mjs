// Drive a running Dota from the command line: its console in, its console.log out.
//   node probe.mjs start              launch Dota (windowed 1920x1080, -dev -condebug -console) and wait for the menu
//   node probe.mjs cmd "<c>" ...      run console commands, print what they wrote to console.log
//   node probe.mjs look "<c>" <png>   run one command with the console left open and photograph it
//                                     (for output that never reaches console.log: help, find, cvar lists)
//   node probe.mjs key <name>         press a key (f6 opens the Panorama Debugger under -dev)
//   node probe.mjs click X Y          click inside the window (also rclick, hover, drag "X1,Y1,X2,Y2")
//   node probe.mjs shot <png>         photograph the window
//   node probe.mjs quit               close Dota
// Reuses the bench's PowerShell helpers from the repo (tools/mods/dota-bench).
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync, spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { bindOf, SCAN } from '../mods/dota-bench/scene.mjs';

const BENCH = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'mods', 'dota-bench');
const STEAM = process.env.STEAM || 'C:/Program Files (x86)/Steam/steam.exe';
const GAME = process.env.DOTA_GAME || 'C:/Program Files (x86)/Steam/steamapps/common/dota 2 beta/game';
const LOG = path.join(GAME, 'dota', 'console.log');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ps = (script, ...args) => execFileSync('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(BENCH, script), ...args], { encoding: 'utf8' }).trim();
const running = () => /dota2\.exe/i.test(execFileSync('tasklist', ['/FI', 'IMAGENAME eq dota2.exe'], { encoding: 'utf8' }));
const size = () => { try { return fs.statSync(LOG).size; } catch { return 0; } };
const tail = (from) => { try { const b = fs.readFileSync(LOG); return b.subarray(b.length < from ? 0 : from).toString('utf8'); } catch { return ''; } };
async function until(test, ms) { const end = Date.now() + ms; while (Date.now() < end) { if (test()) return true; await sleep(250); } return false; }

function consoleKey() {
  const root = path.join(path.dirname(STEAM), 'userdata');
  let best = null;
  for (const id of fs.readdirSync(root)) {
    const t = (() => { try { return fs.statSync(path.join(root, id, 'config', 'localconfig.vdf')).mtimeMs; } catch { return 0; } })();
    if (t && (!best || t > best.t)) best = { id, t };
  }
  let lst = '';
  try { lst = fs.readFileSync(path.join(root, best.id, '570', 'remote', 'cfg', 'dotakeys_personal.lst'), 'utf8'); } catch { /* defaults */ }
  return `0x${SCAN[bindOf(lst, 'Console') ?? '`'].toString(16)}`;
}

// The Console channel is ConsoleOnly by default: what commands print (convar values, find, help)
// stays off console.log. log_flags lifts that; then an echo of a fresh mark proves the console took
// the batch (under -dev an unknown command is not reported any more).
async function run(cmds, leave = false) {
  const mark = `d2mm_probe_${Date.now()}`, from = size();
  ps('console.ps1', '-Key', consoleKey(), ...(leave ? ['-Leave'] : []), 'log_flags Console -ConsoleOnly', `echo ${mark}`, ...cmds);
  const took = await until(() => tail(from).includes(mark), 5000);
  if (!took) { console.error('the console did not take the commands'); process.exitCode = 2; }
  // long output (API dumps) keeps coming for a while: wait until the log stops growing
  let last = -1; while (size() !== last) { last = size(); await sleep(1500); }
  return tail(from).split(/\r?\n/).filter((l) => l && !l.includes(mark)).join('\n');
}

const [what, ...rest] = process.argv.slice(2);
if (what === 'start') {
  if (!running()) {
    const from = size();
    spawn(STEAM, ['-applaunch', '570', '-windowed', '-noborder', '-w', '1920', '-h', '1080', '-dev', '-condebug', '-console', ...rest], { detached: true, stdio: 'ignore' }).unref();
    const ok = await until(() => /-> DOTA_GAME_UI_STATE_DASHBOARD/.test(tail(from)), 300000);
    console.log(ok ? 'menu' : 'no word of the menu in 5 min');
    await sleep(4000);
  } else console.log('already running');
} else if (what === 'cmd') {
  console.log(await run(rest));
} else if (what === 'look') {
  const [cmd, png] = rest;
  console.log(await run([cmd], true));
  await sleep(500);
  ps('shot.ps1', '-Out', png);
  ps('console.ps1', '-Key', consoleKey(), '-Leave');
  console.log(`picture: ${png}`);
} else if (what === 'key') {
  console.log(ps('input.ps1', 'key', rest[0]));
} else if (what === 'click' || what === 'rclick' || what === 'hover' || what === 'drag') {
  console.log(ps('input.ps1', what, ...rest));
} else if (what === 'shot') {
  console.log(ps('shot.ps1', '-Out', rest[0]));
} else if (what === 'quit') {
  await run(['quit']);
} else {
  console.log('usage: start | cmd <c>... | look <c> <png> | key <name> | shot <png> | quit');
}
