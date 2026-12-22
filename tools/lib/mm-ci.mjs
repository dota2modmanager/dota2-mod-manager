/* mm-ci (gpui/crates/mm-ci) is mm-core on a command line: the tools ask it what the app's own code
 * would say about a mod, a hero name or the signed config. This finds the program and talks to it.
 *
 * Nothing is looked for until something is asked, so that the tools' own logic, and --help, work on
 * a machine that has not built it. */
import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import readline from 'node:readline';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const EXE = process.platform === 'win32' ? 'mm-ci.exe' : 'mm-ci';

export const BUILD_HINT = 'build it with: cargo build --release -p mm-ci --manifest-path gpui/Cargo.toml';

/** Where the program is, or null. MM_CI names it outright and nothing else is tried then. */
export function findMmCi(env = process.env) {
  const places = env.MM_CI ? [env.MM_CI] : [
    path.join(ROOT, 'gpui', 'target', 'release', EXE),
    ...(env.CARGO_TARGET_DIR ? [path.resolve(env.CARGO_TARGET_DIR, 'release', EXE)] : []),
  ];
  return places.find((p) => fs.existsSync(p)) || null;
}

export function mmCiPath() {
  const found = findMmCi();
  if (!found) throw new Error(`mm-ci is not ${process.env.MM_CI ? `at MM_CI=${process.env.MM_CI}` : 'built'}; ${BUILD_HINT}`);
  return found;
}

/** One command, its JSON answer. */
export function mmCi(args, input = '') {
  const out = execFileSync(mmCiPath(), args, {
    input, encoding: 'utf8', maxBuffer: 256 * 1024 * 1024, stdio: ['pipe', 'pipe', 'pipe'], windowsHide: true,
  });
  return JSON.parse(out);
}

/**
 * `mm-ci fingerprint` kept running: one line asked, one line answered, in order. One process for a
 * whole run, asked as the downloads arrive. A file it cannot read answers with `error`; the promise
 * rejects only when the program itself is gone, and the next question starts another.
 */
export function fingerprinter() {
  const exe = mmCiPath();
  let running = null;

  const start = () => {
    const child = spawn(exe, ['fingerprint'], { stdio: ['pipe', 'pipe', 'inherit'], windowsHide: true });
    const self = { child, waiting: [] };
    const gone = (why) => {
      if (running === self) running = null;
      for (const w of self.waiting.splice(0)) w.reject(new Error(`mm-ci stopped: ${why}`));
    };
    child.on('error', (e) => gone(e.message));
    child.on('close', (code) => gone(`exit code ${code}`));
    child.stdin.on('error', () => {}); // the close above says it
    readline.createInterface({ input: child.stdout }).on('line', (line) => {
      self.waiting.shift()?.resolve(JSON.parse(line));
    });
    return self;
  };

  return {
    /** @param {string | { files: { name: string, path: string }[] }} what a VPK's path, or loose files */
    ask(what) {
      const self = running || (running = start());
      return new Promise((resolve, reject) => {
        self.waiting.push({ resolve, reject });
        self.child.stdin.write(`${typeof what === 'string' ? what : JSON.stringify(what)}\n`);
      });
    },
    close() {
      running?.child.stdin.end();
    },
  };
}
