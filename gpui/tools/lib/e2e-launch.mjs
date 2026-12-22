// One launch of the app for the end-to-end run, held to the sandbox: with steps for its own hands,
// or, for a release that is still Electron, a script for its window. And a picture of the window,
// where the machine has something to take one with.
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { homeIn } from './e2e-sandbox.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** A file's contents, or null when it is not there. */
export function readIfThere(file, encoding = 'utf8') {
  try { return fs.readFileSync(file, encoding); } catch { return null; }
}

const jsonIfThere = (file) => {
  try { return JSON.parse(readIfThere(file)); } catch { return null; }
};

/** Whether the program is a release of the Electron app: its code lies beside it. */
export function isElectron(app, exists = fs.existsSync) {
  const dir = path.dirname(app);
  return [path.join(dir, 'resources', 'app.asar'), path.join(dir, '..', 'Resources', 'app.asar')].some((f) => exists(f));
}

function stop(child) {
  if (child.exitCode !== null) return;
  try {
    if (process.platform === 'win32') execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { stdio: 'ignore' });
    else process.kill(-child.pid, 'SIGKILL');
  } catch {
    try { child.kill('SIGKILL'); } catch { /* already gone */ }
  }
}

// PrintWindow with PW_RENDERFULLCONTENT: the window alone, drawn by Direct3D, though others cover it
const PRINT_WINDOW = `
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -Namespace E2E -Name Win -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, int[] r);
[DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
'@
[void][E2E.Win]::SetProcessDPIAware()
$h = (Get-Process -Id $env:E2E_PID).MainWindowHandle
$r = New-Object 'int[]' 4
if ($h -eq 0 -or -not [E2E.Win]::GetWindowRect($h, $r)) { exit 1 }
$b = New-Object Drawing.Bitmap ($r[2] - $r[0]), ($r[3] - $r[1])
$g = [Drawing.Graphics]::FromImage($b)
$dc = $g.GetHdc()
[void][E2E.Win]::PrintWindow($h, $dc, 2)
$g.ReleaseHdc($dc)
$b.Save($env:E2E_PICTURE)
`;

/** A picture of the app's window, or null: having nothing to take it with fails nothing. */
export function takePicture(pid, file, platform = process.platform) {
  const title = 'Dota 2 Mod Manager';
  const run = (command, args, env = {}) => {
    const r = spawnSync(command, args, { stdio: 'ignore', timeout: 15000, windowsHide: true, env: { ...process.env, ...env } });
    return !r.error && r.status === 0;
  };
  if (platform === 'win32') {
    const script = Buffer.from(PRINT_WINDOW, 'utf16le').toString('base64');
    return run('powershell', ['-NoProfile', '-NonInteractive', '-EncodedCommand', script], { E2E_PID: String(pid), E2E_PICTURE: file }) ? file : null;
  }
  // the whole screen, so only where nobody's own windows are on it
  if (platform === 'darwin') return process.env.CI && run('screencapture', ['-x', file]) ? file : null;
  if (run('import', ['-window', title, file])) return file;
  const xwd = file.replace(/\.png$/, '.xwd');
  return run('xwd', ['-name', title, '-out', xwd]) ? xwd : null;
}

/** What the app is started with, so that nothing of it lands outside the sandbox. */
export function surroundings({ sandbox, userData }, steps, extra = {}) {
  return { ...process.env, ...homeIn(sandbox).env, MM_GPUI_USER_DATA: userData, ...(steps && { MM_GPUI_HANDS: steps }), ...extra };
}

/**
 * One launch: `steps` for the window's hands, `stays` when the last of them ends the app by itself,
 * `size` for the window whatever the screen, no steps for a start that is to end on its own. Comes back once the app is gone, with what its
 * hands said, or with why they said nothing.
 */
export async function launch({ app, places, out, label, steps = null, stays = false, size = undefined, args = [], env = {}, timeoutMs = 180000 }) {
  const file = path.join(places.sandbox, 'hands', `${label}.json`);
  const log = fs.openSync(path.join(out, `${label}.log`), 'w');
  if (steps) {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, JSON.stringify({ ms: timeoutMs, stays, size, steps }));
  }
  const began = Date.now();
  let gone = null;
  let ended;
  const end = new Promise((r) => { ended = r; });
  const child = spawn(app, [`--write-jail=${places.sandbox}`, ...args], {
    cwd: places.sandbox,
    env: surroundings(places, steps && file, env),
    stdio: ['ignore', log, log],
    detached: process.platform !== 'win32',
  });
  // a path that is not there fails at once, not after three minutes of waiting for a window
  child.on('error', (e) => { gone ??= { error: `could not start ${app}: ${e.message}`, exitCode: null }; ended(); });
  child.on('exit', (code, signal) => { gone ??= { error: signal && `ended by ${signal}`, exitCode: code }; ended(); });
  // the app stops its hands by itself at timeoutMs, and a window that hangs a little after
  const deadline = Date.now() + timeoutMs + 30000;
  let pictures = 0;
  while (!gone && Date.now() < deadline) {
    await Promise.race([end, sleep(100)]);
    const asked = jsonIfThere(`${file}.answer.json`)?.picture;
    if (asked > pictures) {
      pictures = asked;
      takePicture(child.pid, path.join(out, `${label}${asked > 1 ? `-${asked}` : ''}.png`));
      fs.writeFileSync(`${file}.picture-${asked}`, '');
    }
  }
  const timedOut = !gone;
  if (timedOut) {
    stop(child);
    await sleep(1000); // let Windows release the files before the disk is read
  }
  fs.closeSync(log);
  return { result: jsonIfThere(`${file}.answer.json`), exitCode: gone?.exitCode ?? null, error: gone?.error || null, timedOut, seconds: (Date.now() - began) / 1000 };
}

/** One launch of an Electron release, which answers its script beside the picture it takes of itself. */
export async function launchElectron({ app, places, out, label, script, timeoutMs = 180000 }) {
  const shot = path.join(out, `${label}.png`);
  const log = fs.openSync(path.join(out, `${label}.log`), 'w');
  const args = [`--user-data-dir=${places.userData}`, `--write-jail=${places.sandbox}`];
  if (process.platform === 'linux') args.push('--no-sandbox');
  let gone = null;
  const child = spawn(app, args, {
    env: { ...process.env, MM_SHOT: shot, MM_EVAL: script },
    stdio: ['ignore', log, log],
    detached: process.platform !== 'win32',
  });
  child.on('error', (e) => { gone ??= { error: `could not start ${app}: ${e.message}`, exitCode: null }; });
  child.on('exit', (code) => { gone ??= { error: null, exitCode: code }; });
  const deadline = Date.now() + timeoutMs;
  const there = () => [shot, `${shot}.err.txt`].some((f) => fs.existsSync(f));
  while (!gone && !there() && Date.now() < deadline) await sleep(200);
  const timedOut = !gone && !there();
  await sleep(1500);
  stop(child);
  await sleep(2500);
  fs.closeSync(log);
  return { result: jsonIfThere(`${shot}.eval.json`), exitCode: gone?.exitCode ?? null, error: gone?.error || readIfThere(`${shot}.err.txt`), timedOut };
}
