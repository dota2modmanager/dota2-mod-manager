/* "Report a problem" (main's owner_report.rs): the support report (src/diagnostics-gather.ts),
 * what the user wrote and the screenshots they pasted, sent in one zip to our report service
 * instead of being saved for them to attach somewhere.
 *
 * The service answers a short number the user can say in Discord, and a secret that stays here
 * (`reports-sent.json` in the app's data), so they can see what became of a report or take it back.
 *
 * Nothing leaves without the button: no report is ever sent on its own, except an app crash's short
 * one when the user ticked "send these without asking". The words go to the service as the user
 * typed them; the report itself has the home folder taken out of every path, as the saved one has.
 */
import fs from 'node:fs';
import path from 'node:path';
import AdmZip from 'adm-zip';
import { direct, jsonOf } from './net-direct.ts';
import { markSeen, scrub, scrubNames, scrubPaths, unseenFull } from './crash-log.ts';

/** Ours: a Cloudflare Worker on the project's domain. MM_REPORT_URL points a test elsewhere. */
export const REPORT_API = 'https://report.dota2modmanager.com';
const SEND_TIMEOUT_MS = 90_000;
const ASK_TIMEOUT_MS = 4_000;
/** What the service takes; checked here too, so a big paste fails before the upload, not after it. */
export const MAX_ZIP = 12 * 1024 * 1024;
/** The most screenshots a report carries. */
export const MAX_SHOTS = 3;
const KEPT = 30;
/** How many of the newest reports are asked about when the window opens. */
const ASKED = 5;
const NOTE_IN_META = 300;
/** Lines of the app's log a crash report carries: the end, where the crash is. */
const CRASH_LOG_LINES = 50;

const api = () => process.env.MM_REPORT_URL || REPORT_API;

/** A pasted picture, as the window hands it over: a data URL or bare base64 of a PNG or JPEG. */
export function decodeShot(text: string): { ext: 'png' | 'jpg'; bytes: Buffer } | null {
  const at = text.indexOf(';base64,');
  const b64 = (at >= 0 ? text.slice(at + 8) : text).trim();
  if (!/^[A-Za-z0-9+/]*={0,2}$/.test(b64)) return null;
  const bytes = Buffer.from(b64, 'base64');
  if (bytes.subarray(0, 4).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47]))) return { ext: 'png', bytes };
  if (bytes.subarray(0, 3).equals(Buffer.from([0xff, 0xd8, 0xff]))) return { ext: 'jpg', bytes };
  return null;
}

const short = (note: string) => [...note].slice(0, NOTE_IN_META).join('');
const b64url = (v: unknown) => Buffer.from(JSON.stringify(v)).toString('base64url');

/** The header the service lists a report by: never more than these fields, and the words cut short
 *  (the whole text is in the zip). */
export const meta = (version: string, os: string, lang: string, note: string, discord: string | null, shots: number): string =>
  b64url({ kind: 'user', version, os, lang, note: short(note), discord, shots });

/** The header of a crash report: `kind` crash, and the signature to group the same crash by. */
export const crashMeta = (version: string, os: string, lang: string, note: string, signature: string): string =>
  b64url({ kind: 'crash', version, os, lang, note: short(note), shots: 0, signature });

/** The same crash from two machines gets the same signature: the line of our code it came from,
 *  or the message when there is none. FNV-1a, enough to group by. */
export function signature(text: string): string {
  const lines = text.split('\n');
  const key = (lines.find((l) => l.trimStart().startsWith('at ')) ?? lines[0] ?? '').trim();
  let h = 0xcbf29ce484222325n;
  for (const b of Buffer.from(key)) h = ((h ^ BigInt(b)) * 0x100000001b3n) & 0xffffffffffffffffn;
  return h.toString(16).padStart(16, '0');
}

/** The service's refusals, as words the window has its own text for. */
export function refused(status: number, body: Buffer): string {
  const code = (jsonOf(body) as { error?: unknown } | null)?.error;
  if (status === 429) return code === 'busy' ? 'busy' : 'enough';
  if (status === 413) return 'big';
  return `HTTP ${status}`;
}

/** A refusal the window says in its own words (`off`, `note`, `big`, `offline`, `busy`, ...). */
export class ReportRefused extends Error {}

/** One zip, out of named entries. */
export function zipOf(entries: [string, Buffer][]): Buffer {
  const zip = new AdmZip();
  for (const [name, bytes] of entries) zip.addFile(name, bytes);
  return zip.toBuffer();
}

/** One report sent from here, as `reports-sent.json` keeps it. */
type Sent = { id: string; secret: string; at: string; note: string; status: string; fixed_in?: unknown };

/** What the reports are made of, asked when one is sent. */
export interface ReportDeps {
  /** the app's data folder: `reports-sent.json` and `crashes.json` */
  userData: string;
  version: () => string;
  lang: () => string;
  /** whether the signed config switched `report` off */
  off: () => boolean;
  /** the Discord name, when the user is signed in */
  accountName: () => string | null;
  /** the day's ping without its install number and counts */
  crashFacts: () => unknown;
  /** the user's own mods' names, which a log tail must not carry */
  ownNames: () => string[];
  /** the app's log file */
  logFile: () => string;
  log?: (line: string) => void;
}

/** The system, as main writes it: `win32 x64`. */
const platform = () => `${process.platform} ${process.arch}`;

/**
 * The reports: sending one, the ones sent from here (kept with their secrets in
 * `reports-sent.json`), and taking one back.
 */
export function createReports({ userData, version, lang, off, accountName, crashFacts, ownNames, logFile, log = () => {} }: ReportDeps) {
  const store = path.join(userData, 'reports-sent.json');
  const readSent = (): Sent[] => {
    try { const v = JSON.parse(fs.readFileSync(store, 'utf8')); return Array.isArray(v) ? v : []; } catch { return []; }
  };
  const writeSent = (list: Sent[]) => { try { fs.writeFileSync(store, JSON.stringify(list.slice(-KEPT), null, 2)); } catch { /* kept next time */ } };
  /** One zip to the service; the number and secret it answers are kept. Answers the number. */
  async function post(zip: Buffer, header: string, firstLine: string): Promise<string> {
    if (zip.length > MAX_ZIP) throw new ReportRefused('big');
    let a;
    try {
      a = await direct(`${api()}/report`, { method: 'POST', headers: { 'Content-Type': 'application/zip', 'X-Report-Meta': header }, body: zip, timeoutMs: SEND_TIMEOUT_MS });
    } catch (err) {
      log(`report: ${(err as Error).message}`);
      throw new ReportRefused('offline');
    }
    if (a.status < 200 || a.status >= 300) {
      log(`report: HTTP ${a.status}`);
      throw new ReportRefused(refused(a.status, a.body));
    }
    const got = jsonOf(a.body) as { id?: unknown; secret?: unknown } | null;
    if (typeof got?.id !== 'string' || typeof got.secret !== 'string') throw new ReportRefused('HTTP 200');
    const list = readSent();
    list.push({ id: got.id, secret: got.secret, at: new Date().toISOString(), note: firstLine, status: 'new' });
    writeSent(list);
    log(`report: sent #${got.id} (${Math.floor(zip.length / 1024)} KB)`);
    return got.id;
  }

  /** The reports sent from here, newest first, the newest few asked what became of them. The
   *  secret never goes back to the window. */
  async function sent() {
    const list = readSent();
    let changed = false;
    await Promise.all(list.slice(-ASKED).map(async (r) => {
      if (typeof r.id !== 'string' || typeof r.secret !== 'string') return;
      try {
        const a = await direct(`${api()}/report/${r.id}`, { headers: { 'X-Report-Secret': r.secret }, timeoutMs: ASK_TIMEOUT_MS });
        if (a.status !== 200) return;
        const v = jsonOf(a.body) as Record<string, unknown> | null;
        for (const k of ['status', 'fixed_in'] as const) {
          const x = v?.[k];
          if (x !== undefined && x !== null && JSON.stringify(r[k]) !== JSON.stringify(x)) { (r as Record<string, unknown>)[k] = x; changed = true; }
        }
      } catch { /* asked again next time */ }
    }));
    if (changed) writeSent(list);
    return [...list].reverse().map((r) => ({ id: r.id, at: r.at, note: r.note, status: r.status, fixedIn: r.fixed_in ?? null }));
  }

  /** Take a report back: deleted on the service (gone there already counts), then forgotten here. */
  async function forget(id: string) {
    const list = readSent();
    const at = list.findIndex((r) => r.id === id);
    if (at < 0) throw new ReportRefused('unknown');
    let a;
    try {
      a = await direct(`${api()}/report/${id}`, { method: 'DELETE', headers: { 'X-Report-Secret': String(list[at].secret ?? '') }, timeoutMs: ASK_TIMEOUT_MS * 3 });
    } catch { throw new ReportRefused('offline'); }
    if (!(a.status >= 200 && a.status < 300) && a.status !== 404) throw new ReportRefused(refused(a.status, a.body));
    list.splice(at, 1);
    writeSent(list);
    return { ok: true };
  }

  /** diag:send: the words, the support report and the pasted pictures. Answers the number. */
  async function send(a: { note?: unknown; shots?: unknown; discord?: unknown }, entries: () => Promise<[string, Buffer][]>) {
    if (off()) throw new ReportRefused('off');
    const note = String(a.note ?? '').trim();
    if ([...note].length < 3) throw new ReportRefused('note');
    const shots = (Array.isArray(a.shots) ? a.shots : []).slice(0, MAX_SHOTS)
      .map((s) => (typeof s === 'string' ? decodeShot(s) : null)).filter((s) => s !== null);
    const discord = a.discord === true ? accountName() : null;
    const all: [string, Buffer][] = [['NOTE.txt', Buffer.from(note)], ...await entries()];
    shots.forEach((s, i) => all.push([`screenshots/${i + 1}.${s.ext}`, s.bytes]));
    const zip = zipOf(all);
    if (zip.length > MAX_ZIP) throw new ReportRefused('big');
    const header = meta(version(), platform(), lang(), note, discord, shots.length);
    const id = await post(zip, header, [...(note.split('\n')[0] ?? '')].slice(0, 120).join(''));
    return { ok: true, id };
  }

  /** The end of the app's log with every absolute path and the user's own mods' names taken out:
   *  the notice promises neither ever leaves, and a log line can hold both. */
  function logTail(): string {
    let text = '';
    try { text = fs.readFileSync(logFile(), 'utf8'); } catch { /* no log yet */ }
    const lines = text.split(/\r?\n/);
    if (lines.at(-1) === '') lines.pop();
    return scrubNames(scrubPaths(scrub(lines.slice(-CRASH_LOG_LINES).join('\n'))), ownNames());
  }

  /** crash:send: the short report a crash sends (the crashes as written, the statistics' facts,
   *  the end of the log), not the full one: the game path, the settings and the screenshots go
   *  only on the user's button. */
  async function sendCrash() {
    if (off()) throw new ReportRefused('off');
    const crashes = unseenFull(userData);
    const last = crashes.at(-1);
    if (!last) return { ok: false };
    const text = String(last.text ?? '');
    const zip = zipOf([
      ['CRASH.json', Buffer.from(JSON.stringify(crashes, null, 2))],
      ['facts.json', Buffer.from(JSON.stringify(crashFacts(), null, 2))],
      ['log-tail.txt', Buffer.from(logTail())],
    ]);
    const note = `[app crash] ${text.split('\n')[0] || 'crash'}`;
    const id = await post(zip, crashMeta(version(), platform(), lang(), note, signature(text)), [...note].slice(0, 120).join(''));
    markSeen(userData);
    return { ok: true, id };
  }

  return { send, sendCrash, sent, forget, logTail };
}
