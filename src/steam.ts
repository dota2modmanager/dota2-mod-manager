// Finding Steam, and then finding Dota inside it.
//
// Only the first step differs by platform. Windows keeps the answer in the registry; Linux
// keeps it in a folder whose name depends on how Steam was installed, and there are four
// plausible ones; macOS keeps it in one, under Application Support. Everything after that is Steam's own layout rather than the platform's:
// libraryfolders.vdf lists the other drives, the game sits under steamapps/common, and both
// read the same on either system.
import { execFile, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { insideJail } from './write-jail.ts';

const WINDOWS = process.platform === 'win32';
const MAC = process.platform === 'darwin';

/** The value `reg query` printed for one entry, or null when it printed none. */
export function regValue(stdout: string): string | null {
  const m = stdout.match(/REG_SZ\s+(.+)/);
  return m ? m[1].trim() : null;
}

function regQuery(hive: string, key: string, value: string): Promise<string | null> {
  return new Promise((resolve) => {
    execFile('reg', ['query', `${hive}\\${key}`, '/v', value], (err, stdout) => {
      if (err || !stdout) return resolve(null);
      resolve(regValue(stdout));
    });
  });
}

/* parseLibraryFolders and steamappsDir are exported for the tests and used nowhere else.
 * Both read files Valve writes, in formats Valve changes without telling anybody, and a wrong
 * answer from either sends the app looking for the game on the wrong drive - which is the kind
 * of thing that is hard to notice and easy to pin down with a fixture. */
export function parseLibraryFolders(vdfText: string): string[] {
  // libraryfolders.vdf: "path" "C:\\..." entries
  const paths: string[] = [];
  const re = /"path"\s+"([^"]+)"/g;
  let m;
  while ((m = re.exec(vdfText)) !== null) {
    paths.push(m[1].replace(/\\\\/g, '\\'));
  }
  return paths;
}

/* Where Steam lives on Linux, in the order worth trying.
 *
 * ~/.steam/steam is a symlink Steam maintains for exactly this question and it survives the
 * moves Valve has made over the years. ~/.local/share/Steam is where the files actually are on
 * a current install, and XDG_DATA_HOME moves that for the people who set it. The flatpak build
 * sees none of the above: it has its own home under ~/.var/app.
 */
export function linuxSteamRoots(home = os.homedir(), env: NodeJS.ProcessEnv = process.env): string[] {
  // Linux paths, joined the Linux way whatever runs this (a test on Windows does)
  const join = path.posix.join;
  const xdg = env.XDG_DATA_HOME || join(home, '.local', 'share');
  return [join(home, '.steam', 'steam'), join(home, '.steam', 'root'), join(xdg, 'Steam'), join(home, '.var', 'app', 'com.valvesoftware.Steam', 'data', 'Steam')];
}

/** Where Steam lives on macOS: one folder, the client's own data under Application Support. */
export function macSteamRoots(home = os.homedir()): string[] {
  return [path.posix.join(home, 'Library', 'Application Support', 'Steam')];
}

/** Where Steam may live on a system that is not Windows: the macOS folder on a Mac, else Linux's. */
export function unixSteamRoots(home = os.homedir(), env: NodeJS.ProcessEnv = process.env, mac = MAC): string[] {
  return mac ? macSteamRoots(home) : linuxSteamRoots(home, env);
}

/* Steam spelled it SteamApps for years and steamapps after that. Windows does not care and
 * Linux does, so the folder that is actually on disk decides.
 */
export function steamappsDir(lib: string): string {
  for (const name of ['steamapps', 'SteamApps']) {
    const dir = path.join(lib, name);
    if (fs.existsSync(dir)) return dir;
  }
  return path.join(lib, 'steamapps');
}

/** The first of the places Steam may live that is there. */
export function pickSteamRoot(candidates: (string | null)[], windows = WINDOWS, exists: (p: string) => boolean = fs.existsSync): string | null {
  for (let c of candidates) {
    if (!c) continue;
    // The registry answers with either slash; a POSIX path must be left exactly as it is.
    if (windows) c = c.replace(/\//g, '\\');
    if (exists(c)) return c;
  }
  return null;
}

const STEAM_KEYS = [['HKCU', 'SOFTWARE\\Valve\\Steam', 'SteamPath'], ['HKLM', 'SOFTWARE\\WOW6432Node\\Valve\\Steam', 'InstallPath'], ['HKLM', 'SOFTWARE\\Valve\\Steam', 'InstallPath']] as const;

function regQuerySync(hive: string, key: string, value: string): string | null {
  try { return regValue(execFileSync('reg', ['query', `${hive}\\${key}`, '/v', value], { encoding: 'utf-8', windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'] })); } catch { return null; }
}

let registryRoot: { root: string | null } | null = null;

/**
 * Where Steam itself is installed, asked without waiting: MM_STEAM_ROOT when it is set (to an
 * empty folder in the tests, so a developer's own Steam stays out of them), else the registry on
 * Windows or the usual folders elsewhere. The real registry is read once a run.
 */
export function steamInstallRoot({ env = process.env, windows = WINDOWS, mac = MAC, home = os.homedir(), query, exists = fs.existsSync }: {
  env?: NodeJS.ProcessEnv; windows?: boolean; mac?: boolean; home?: string;
  /** the registry, for the tests; the real one when left out */
  query?: (hive: string, key: string, value: string) => string | null;
  exists?: (p: string) => boolean;
} = {}): string | null {
  const over = env.MM_STEAM_ROOT;
  if (over !== undefined) return over && exists(over) ? over : null;
  if (!windows) return pickSteamRoot(unixSteamRoots(home, env, mac), false, exists);
  const ask = () => pickSteamRoot(STEAM_KEYS.map(([hive, key, value]) => (query ?? regQuerySync)(hive, key, value)), true, exists);
  if (query) return ask();
  registryRoot ??= { root: ask() };
  return registryRoot.root;
}

async function findSteamRoot(): Promise<string | null> {
  return pickSteamRoot(WINDOWS
    ? [
        await regQuery('HKCU', 'SOFTWARE\\Valve\\Steam', 'SteamPath'),
        await regQuery('HKLM', 'SOFTWARE\\WOW6432Node\\Valve\\Steam', 'InstallPath'),
        await regQuery('HKLM', 'SOFTWARE\\Valve\\Steam', 'InstallPath'),
      ]
    : unixSteamRoots());
}

/* Libraries to look through when Steam itself did not tell us, in the places people put them.
 * On Windows that is every drive letter; on Linux the roots are the same handful as above,
 * plus the one folder a second library usually ends up in. A Mac has the one root: a library on
 * another disk is under /Volumes, with a name only libraryfolders.vdf knows.
 */
export function fallbackLibraries(windows = WINDOWS, home = os.homedir(), mac = MAC): string[] {
  if (mac && !windows) return macSteamRoots(home);
  if (!windows) return [...linuxSteamRoots(home), path.posix.join(home, 'Games', 'SteamLibrary')];
  const libs = [];
  for (const drive of 'CDEFGH') {
    libs.push(
      `${drive}:\\Program Files (x86)\\Steam`,
      `${drive}:\\Program Files\\Steam`,
      `${drive}:\\Steam`,
      `${drive}:\\Games\\Steam`,
      `${drive}:\\SteamLibrary`
    );
  }
  return libs;
}

/** Where Dota is: the libraries Steam names first, then the usual places, the first real install. */
export async function findDotaGamePath(): Promise<string | null> {
  return findDotaIn(await findSteamRoot(), fallbackLibraries());
}

/**
 * The game folder of the first library that holds a real install: Steam's own root, the
 * libraries its libraryfolders.vdf lists, then the fallbacks, each looked at once.
 */
export function findDotaIn(steamRoot: string | null, fallbacks: string[]): string | null {
  const libs: string[] = [];
  if (steamRoot) {
    libs.push(steamRoot);
    const vdf = path.join(steamappsDir(steamRoot), 'libraryfolders.vdf');
    if (fs.existsSync(vdf)) {
      try {
        libs.push(...parseLibraryFolders(fs.readFileSync(vdf, 'utf-8')));
      } catch { /* ignore parse errors, fall back to scan */ }
    }
  }
  libs.push(...fallbacks);

  const seen = new Set<string>();
  for (const lib of libs) {
    if (!lib || seen.has(lib.toLowerCase())) continue;
    seen.add(lib.toLowerCase());
    const game = path.join(steamappsDir(lib), 'common', 'dota 2 beta', 'game');
    if (validateGamePath(game)) return game; // the leftovers of a moved library are not a hit
  }
  return null;
}

/* A folder called "dota" is not a Dota install.
 *
 * This used to check for the subfolder and nothing else, and that is exactly how a user lost
 * 43 mods (2026-08-14). He had moved his library from C to F; Steam left the empty tree behind
 * on C, as it does; the app looked at "...\dota 2 beta\game\dota", said yes, and spent weeks
 * installing into a corpse. The library listed everything, the game showed nothing, and the
 * app's own log said "pak01_dir.vpk not found" a thousand times without anyone acting on it.
 *
 * So the test is Valve's own: the base content pak, or the executable. Either one is enough,
 * and the leftovers of a move have neither. The executable has a different name and a
 * different folder on Linux, and on macOS it is an app bundle under bin/osx64.
 *
 * Two markers rather than one because a single file can be absent from a real install for a
 * moment - mid-download, or while Steam verifies. Note which pak this is: game\dota\pak01_dir
 * is the game's own content and is always there. The pak01 files in game\dota_<language> are
 * the voice pack, which plenty of people never download, and testing for those would call a
 * working install broken.
 *
 * A run held to a sandbox (src/write-jail.ts) knows no game outside it, so detection cannot hand it
 * the real one: that is how a sandbox run once came to write into the real game.
 */
export function validateGamePath(p: string | null | undefined): boolean {
  if (!p || !insideJail(p)) return false;
  try {
    return fs.existsSync(path.join(p, 'dota', 'pak01_dir.vpk'))
      || fs.existsSync(path.join(p, 'bin', 'win64', 'dota2.exe'))
      || fs.existsSync(path.join(p, 'bin', 'linuxsteamrt64', 'dota2'))
      || fs.existsSync(path.join(p, 'bin', 'osx64', 'dota2.app'));
  } catch {
    return false;
  }
}
