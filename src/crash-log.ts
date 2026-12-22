/* The app's own crashes, kept for the next start (main's app/crash_log.rs): an exception nothing
 * caught in the main process is written to `crashes.json` in the app's data the moment it happens.
 *
 * The next start reads it twice. The usage statistics count the new ones (`crash:app`, only a
 * number, src/telemetry.ts), and the window offers to send a report about them
 * (renderer/ui/crash.ts): the report itself goes only on the user's word, or on its own when they
 * ticked "send these without asking" once.
 *
 * The text is the exception's message and stack, with the home folder taken out, the same as
 * everything else in the support report.
 */
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

/** The file, in the app's data. */
export const CRASH_FILE = 'crashes.json';
/** Older ones fall off: ten crashes in a row say the same thing as twenty. */
const KEPT = 10;
const TEXT_MAX = 4000;

type Crash = Record<string, unknown>;

function read(dir: string): Crash[] {
  try {
    const v = JSON.parse(fs.readFileSync(path.join(dir, CRASH_FILE), 'utf8'));
    return Array.isArray(v) ? v.filter((c) => c && typeof c === 'object') : [];
  } catch { return []; }
}

function write(dir: string, list: Crash[]): void {
  try { fs.writeFileSync(path.join(dir, CRASH_FILE), JSON.stringify(list.slice(-KEPT), null, 2)); } catch { /* the crash still goes to the log */ }
}

/** The home folder taken out of a text, case aside: `%USERPROFILE%` on Windows, `~` elsewhere. */
export function scrub(text: string, home: string | null = os.homedir()): string {
  if (!home || home.length < 3) return text;
  const mark = process.platform === 'win32' ? '%USERPROFILE%' : '~';
  const hay = text.toLowerCase();
  const needle = home.toLowerCase();
  // lowercasing keeps offsets only for text whose length it does not change: exact case then
  if (hay.length !== text.length) return text.split(home).join(mark);
  let out = '';
  let at = 0;
  for (let i = hay.indexOf(needle, at); i >= 0; i = hay.indexOf(needle, at)) {
    out += text.slice(at, i) + mark;
    at = i + needle.length;
  }
  return out + text.slice(at);
}

/** Every absolute path in a text as `<path>`: a drive, a share, or a Unix home, media or mount. */
export function scrubPaths(text: string): string {
  const chars = [...text];
  const startsPath = (i: number) => {
    const beforeOk = i === 0 || !/[\p{L}\p{N}]/u.test(chars[i - 1]);
    const drive = i + 2 < chars.length && /[A-Za-z]/.test(chars[i]) && chars[i + 1] === ':' && (chars[i + 2] === '\\' || chars[i + 2] === '/');
    const unc = i + 1 < chars.length && chars[i] === '\\' && chars[i + 1] === '\\';
    const rest = chars.slice(i, i + 8).join('');
    const unix = ['/home/', '/Users/', '/mnt/', '/media/', '/run/'].some((p) => rest.startsWith(p));
    return beforeOk && (drive || unc || unix);
  };
  let out = '';
  for (let i = 0; i < chars.length;) {
    if (!startsPath(i)) { out += chars[i++]; continue; }
    let j = i;
    for (; j < chars.length; j++) {
      const c = chars[j];
      if ('\n"\'«»`'.includes(c)) break;
      if ((c === ':' || c === ',' || c === ';') && chars[j + 1] === ' ') break;
    }
    out += '<path>';
    i = j;
  }
  return out;
}

/** The names of the user's own mods taken out of a text, the longest first. */
export function scrubNames(text: string, names: string[]): string {
  let out = text;
  for (const n of [...names].sort((a, b) => b.length - a.length)) out = out.split(n).join('<own mod>');
  return out;
}

/** Write one crash down now: when, the version, where (the process) and the text, scrubbed. */
export function recordCrash(dir: string, version: string, thread: string, text: string, at = new Date().toISOString()): void {
  const list = read(dir);
  list.push({ at, version, thread, text: [...scrub(text)].slice(0, TEXT_MAX).join('') });
  write(dir, list);
}

/** The crashes the statistics have not counted yet, marked counted. */
export function countNew(dir: string): number {
  const list = read(dir);
  let n = 0;
  for (const c of list) if (c.counted !== true) { c.counted = true; n++; }
  if (n) write(dir, list);
  return n;
}

/** The same crashes as written: the report carries them. */
export const unseenFull = (dir: string): Crash[] => read(dir).filter((c) => c.seen !== true);

/** The crashes the window has not offered a report about yet: only what the user reads. */
export const unseen = (dir: string) => unseenFull(dir).map((c) => ({ at: c.at, version: c.version, thread: c.thread, text: c.text }));

/** After the window asked (or sent on its own): the next start does not ask about these again. */
export function markSeen(dir: string): void {
  const list = read(dir);
  if (!list.length) return;
  for (const c of list) c.seen = true;
  write(dir, list);
}
