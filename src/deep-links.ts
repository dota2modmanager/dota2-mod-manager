/* d2mm:// links: a preset or a single mod clicked anywhere on the system, a .d2mm preset file
 * opened from the file manager, and on Linux, telling the desktop that this program opens them.
 *
 * Nothing installs from a link or a file. A preset parks in the Presets tab exactly like a file
 * picked in the app; a mod (d2mm://mod/...) opens its window in the catalog. The user decides
 * either way. Both reach the app three ways: on the command line of a cold start, from a second
 * copy started with it, which hands it to the first and quits, and on macOS as an open-url or
 * open-file event, the one that starts the app included (macOpened).
 */
import fs from 'node:fs';
import path from 'node:path';
import { execFile } from 'node:child_process';
import { fileURLToPath } from 'node:url';

import { SCHEME } from './preset-link.ts';
import { RESTART_LINK, SHOW_LINK } from './match-notify.ts';

const PRESET_FILE = /\.d2mm$/i;

/** The .d2mm file an argument names, as a path: a path itself, or a file:// URL a Linux file manager hands %u; else null. */
export function presetFilePath(arg: unknown): string | null {
  if (typeof arg !== 'string' || !PRESET_FILE.test(arg) || arg.startsWith('-')) return null;
  if (/^file:\/\//i.test(arg)) { try { return fileURLToPath(arg); } catch { return null; } }
  return /^[a-z][a-z0-9+.-]+:\/\//i.test(arg) ? null : arg;
}

/** The first d2mm:// link or .d2mm file on a command line, if there is one. */
export function firstLink(argv: readonly unknown[] | null | undefined): string | undefined {
  // argv[0] is the program, and Electron's own switches never end in .d2mm
  for (const a of (argv || []).slice(1)) {
    if (typeof a === 'string' && a.startsWith(`${SCHEME}://`)) return a;
    const file = presetFilePath(a);
    if (file) return file;
  }
  return undefined;
}

/**
 * macOS hands a link (open-url) or a double-clicked .d2mm (open-file) over as an event, and the one
 * that starts the app arrives before there is a window or a Presets to take it. Those wait in
 * `drain` for the window's first load; later ones go straight to `take`.
 */
export function macOpened({ ready, take }: { ready: () => boolean; take: (what: string) => void }) {
  const early: string[] = [];
  return {
    on: (e: { preventDefault(): void }, what: string): void => {
      e.preventDefault();
      if (ready()) take(what); else early.push(what);
    },
    drain: (): string[] => early.splice(0),
  };
}

/** The part of a link the preset importer reads: what follows d2mm://preset/. */
function presetCode(url: string): string {
  return url.replace(new RegExp(`^${SCHEME}://preset/`), '');
}

/** A mod a link names: its category, its name in the catalog, and the look, when it picks one. */
export type ModLink = { cat: string; name: string; style: string | null };

const MOD_LINK = new RegExp(`^${SCHEME}://mod(?:/|$)`, 'i');

/** d2mm://mod/<category>/<name>[/<look>], each part URL-encoded: a name may hold a slash. */
export function modLinkUrl({ cat, name, style }: ModLink): string {
  return [`${SCHEME}://mod`, cat, name, ...(style ? [style] : [])].map((p, i) => (i ? encodeURIComponent(p) : p)).join('/');
}

/**
 * The mod a d2mm://mod/ link names, or null when it names none. Tolerant of what happens to a link
 * on its way here: a browser or the shell may add a slash at the end, and a query or a fragment
 * says nothing about the mod.
 */
export function parseModLink(url: string): ModLink | null {
  if (!MOD_LINK.test(url)) return null;
  const parts = url.replace(MOD_LINK, '').replace(/[?#].*$/, '').split('/').filter(Boolean);
  if (parts.length < 2 || parts.length > 3) return null;
  try {
    const [cat, name, style] = parts.map((p) => decodeURIComponent(p).trim());
    return cat && name ? { cat, name, style: style || null } : null;
  } catch { return null; } // a stray % that decodes to nothing
}

/** What a window has to be able to do for a link to reach it. */
type LinkWindow = { isDestroyed(): boolean; show(): void; focus(): void; webContents: { send(channel: string, ...args: unknown[]): void } };

/**
 * Take a link or a .d2mm in: a preset is parked, a mod is looked up by the window, and the window
 * comes forward and is told what arrived. Anything that is neither is ignored.
 */
export function handleDeepLink(url: string | null | undefined, { importPresetLink, importPresetFile, win }: {
  importPresetLink: (code: string) => unknown;
  /** a .d2mm, parked the way the app's own import parks it */
  importPresetFile?: (file: string) => unknown;
  win: () => LinkWindow | null | undefined;
}): void {
  const file = presetFilePath(url);
  if (file && importPresetFile) {
    // the same message a preset link sends: the window shows the parked preset, or why it was refused
    const w = win();
    const result = importPresetFile(file);
    if (w && !w.isDestroyed()) { w.show(); w.focus(); w.webContents.send('preset-link', result); }
    return;
  }
  if (!url || !url.startsWith(`${SCHEME}://`)) return;
  // match mode's heads-up (src/match-notify.ts): forward, and Restart & play pressed or only put in
  // focus. Any page may open these links, and the most they do is ask: the app confirms a restart
  const bare = url.replace(/\/+$/, '');
  if (bare === RESTART_LINK || bare === SHOW_LINK) { focusRestart(win(), bare === RESTART_LINK); return; }
  // a mod link that names nothing still reaches the window, which says so: a click that does
  // nothing at all looks like an app that did not hear it
  const [channel, payload] = MOD_LINK.test(url)
    ? ['mod-link', parseModLink(url)]
    : ['preset-link', importPresetLink(presetCode(url))];
  const w = win();
  if (w && !w.isDestroyed()) {
    w.show();
    w.focus();
    w.webContents.send(channel, payload);
  }
}

/** The window forward with Restart & play in focus, and with `press` pressed (match:focus-restart). */
export function focusRestart(w: LinkWindow | null | undefined, press: boolean): void {
  if (!w || w.isDestroyed()) return;
  w.show();
  w.focus();
  w.webContents.send('match:focus-restart', press);
}

/** The name of the .desktop file, its icon and the running window's class, all one word. */
const APP_ID = 'dota2-mod-manager';

/** The .desktop file for `exe`: the program, and the scheme and file type it opens. */
export function desktopEntry(exe: string): string {
  return [
    '[Desktop Entry]',
    'Type=Application',
    'Name=Dota 2 Mod Manager',
    'Comment=Mods for Dota 2, without the file juggling',
    // %u passes the clicked link through; the quotes are for a path with a space in it
    `Exec="${exe}" %u`,
    `Icon=${APP_ID}`,
    // what Electron names the window (package.json desktopName): without it the dock cannot tell
    // the running window belongs to this entry, and shows a generic icon beside it
    `StartupWMClass=${APP_ID}`,
    'Categories=Game;',
    'Terminal=false',
    `MimeType=x-scheme-handler/${SCHEME};application/x-d2mm;`,
    '',
  ].join('\n');
}

/* Linux has to be told this program exists before it can send it a link.
 *
 * On Windows the installer registers the scheme and on macOS the bundle declares it, but an
 * AppImage is one file somebody copied into a folder, and the session knows nothing about it.
 * The convention is a .desktop file in ~/.local/share/applications describing the program and
 * the schemes it handles, pointing at the file the user actually ran, which is what $APPIMAGE
 * holds. setAsDefaultProtocolClient then has something to point d2mm:// at.
 *
 * Best effort on purpose. A read-only home, a distribution with no update-desktop-database, a
 * desktop environment that ignores the directory: each of those ends with the app running
 * normally and preset links opening nothing, which is where Linux stood before this existed.
 */
/** Write the .desktop file on Linux when it is missing or says something else; elsewhere, nothing. */
export function installDesktopEntry({ platform, exe, home, diag, icon, refresh = defaultRefresh }: {
  platform: string; exe: string; home: string; diag: (msg: string) => void;
  /** the app's own PNG. Icon= names a theme icon, and inside an AppImage nothing provides one */
  icon?: string;
  /** tells the desktop to reread the folder; missing on a minimal system, and harmless then */
  refresh?: (dir: string) => void;
}): void {
  if (platform !== 'linux') return;
  if (icon) installIcon(icon, home, diag);
  try {
    const dir = path.join(home, '.local', 'share', 'applications');
    const file = path.join(dir, `${APP_ID}.desktop`);
    const entry = desktopEntry(exe);
    if (holds(file, Buffer.from(entry))) return;
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(file, entry);
    refresh(dir);
    diag(`desktop entry written: ${file}`);
  } catch (e) {
    diag(`desktop entry skipped: ${(e as Error).message}`);
  }
}

/* Whether `file` already says exactly `want`. One read, no existsSync before it: a check and then a
 * use is a race CodeQL rightly flags, and a missing file is simply one that says something else. */
function holds(file: string, want: Buffer): boolean {
  try { return fs.readFileSync(file).equals(want); } catch { return false; }
}

/* The icon goes where the freedesktop icon theme spec looks first for a user's own programs. The
 * size folder has to be the picture's real size, or a strict theme lookup skips it. Copied again
 * whenever it differs, so a release with a new icon replaces the old one. */
function installIcon(src: string, home: string, diag: (msg: string) => void): void {
  try {
    const dir = path.join(home, '.local', 'share', 'icons', 'hicolor', '512x512', 'apps');
    const file = path.join(dir, `${APP_ID}.png`);
    const want = fs.readFileSync(src);
    if (holds(file, want)) return;
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(file, want);
    diag(`desktop icon written: ${file}`);
  } catch (e) {
    diag(`desktop icon skipped: ${(e as Error).message}`);
  }
}

function defaultRefresh(dir: string): void {
  execFile('update-desktop-database', [dir], () => {});
}
