/* Anonymous usage statistics (main's app/telemetry.rs and owner_telemetry.rs): once a day, what
 * version runs where, how many mods, which of the app's channels were called and how often, and
 * which heroes wear items picked in the item builder. It answers what a Discord poll cannot: how
 * many people are on an old version, which screens nobody opens, which catalog mods are actually
 * kept switched on.
 *
 * What it is not. No name, no Discord id (only whether somebody signed in), no Steam id, no
 * hardware, no paths, no names of mods that are not in the catalog (only how many there are), no
 * log. The install is a random id made here, from nothing, and Settings can make a new one. The
 * exact JSON that would go is one click away in Settings ("Show what is sent").
 *
 * When. Only a build CI made (it carries the download counter's token) or a run pointed at a test
 * service with MM_TELEMETRY_URL; never a run in the sandbox's write jail. Settings → Privacy
 * switches it off, and the signed remote config can too (`telemetry`). Off, the counts are dropped
 * and nothing waits to be sent.
 */
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { direct } from './net-direct.ts';
import { countNew } from './crash-log.ts';
import { buildToken, statKeysFor, type StatCategory } from './download-stats.ts';
import { jailRoots } from './write-jail.ts';

/** Ours, beside the problem reports (the report worker). */
export const PING_API = 'https://report.dota2modmanager.com/ping';
/** A day in milliseconds. */
export const DAY_MS = 86_400_000;
/** How long one install number lives before a new one replaces it. */
export const ID_LIFE_MS = 365 * DAY_MS;
/** Counts are kept on disk every this many calls, so a crash loses little. */
const SAVE_EVERY = 25;
/** The service drops anything past these; keeping under them here keeps a ping small. */
export const MAX_USAGE = 300;
const MAX_CATALOG = 200;
const MAX_HEROES = 150;
/** Distinct window errors kept in a day's usage. */
const MAX_ERROR_KEYS = 20;
const TIMEOUT_MS = 15_000;
/** The first ping waits for the start to settle; then a look once an hour. */
const FIRST_WAIT_MS = 90_000;
const LOOK_EVERY_MS = 3_600_000;

interface Saved { id: string; born: number; last_sent: number; usage: Record<string, number> }

/** A fresh install id: a random (v4) uuid as 32 hex digits, tied to nothing. */
export const newId = (): string => crypto.randomUUID().replaceAll('-', '');
/** An install id as newId writes it. */
export const validId = (id: unknown): id is string => typeof id === 'string' && /^[0-9a-f]{32}$/.test(id);

/** MM_TELEMETRY_URL is set: a test run, sending to the address it names. */
export const pointedElsewhere = (): boolean => !!process.env.MM_TELEMETRY_URL;
/** Where pings go. */
export const pingApi = (): string => process.env.MM_TELEMETRY_URL || PING_API;

/** Which builds may send: one CI made, or one pointed at a test service; never a jailed run otherwise. */
export function maySend(token: () => string | null = () => buildToken()): boolean {
  if (pointedElsewhere()) return true;
  if (jailRoots().length) return false;
  return !!token();
}

/** What the app knows about itself, for a ping. */
export interface Facts {
  version: string; os: string; lang: string; portable: boolean; beta: boolean; discord: boolean;
  records: readonly Record<string, unknown>[]; modsData: Record<string, StatCategory> | null;
}

/** The hero ids an item builder pick is for: its slot is `item:<hero>+<hero>:<slot>`. */
export function heroesOfSlot(slot: string): string[] {
  const [kind, heroes] = slot.split(':', 2);
  if (kind !== 'item' || heroes === undefined) return [];
  return heroes.split('+').map((h) => h.replace(/^(npc_dota_hero_)+/, '')).filter((h) => /^[a-z0-9_]+$/.test(h));
}

const keysOf = (f: Facts, r: Record<string, unknown>) =>
  statKeysFor(f.modsData, String(r.categoryId ?? ''), String(r.name ?? ''), typeof r.styleLabel === 'string' ? r.styleLabel : null);

/** The names of the user's own mods (no catalog key): what a crash report's log must not carry. */
export function ownNames(f: Facts): string[] {
  return f.records
    .filter((r) => r.categoryId !== 'cosmetic' && typeof r.name === 'string')
    .filter((r) => !keysOf(f, r).length && [...(r.name as string).trim()].length >= 3)
    .map((r) => r.name as string);
}

const sortedEntries = (o: Record<string, number>) => Object.entries(o).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0));

/** The ping: the facts reduced to counts and public catalog keys. */
export function payload(id: string, f: Facts, usage: Record<string, number>) {
  const enabled = f.records.filter((r) => r.enabled !== false);
  let catalog: string[] = [];
  let own = 0;
  const heroes: Record<string, number> = {};
  for (const r of enabled) {
    if (r.categoryId === 'cosmetic') {
      for (const h of heroesOfSlot(typeof r.slot === 'string' ? r.slot : '')) {
        if (h in heroes || Object.keys(heroes).length < MAX_HEROES) heroes[h] = (heroes[h] ?? 0) + 1;
      }
      continue;
    }
    const [key] = keysOf(f, r);
    if (key === undefined) own++;
    else if (catalog.length < MAX_CATALOG) catalog.push(key);
  }
  catalog = [...new Set(catalog)].sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
  return {
    id, version: f.version, os: f.os, lang: f.lang, build: f.portable ? 'portable' : 'installer', beta: f.beta, discord: f.discord,
    mods: enabled.length, own, catalog,
    heroes: Object.fromEntries(sortedEntries(heroes)),
    usage: Object.fromEntries(sortedEntries(usage).slice(0, MAX_USAGE)),
  };
}

/** Where a window error was raised, as a usage key the report worker takes
 *  (`[a-z][A-Za-z0-9]{0,30}:[A-Za-z0-9]{1,40}`): the bundle file's name and line. Only the app's
 *  own file and line leave the machine, never the message, which can carry a path or a mod's name.
 *  Without a location, the error's kind (`rerr:TypeError`), or `rerr:other`. */
export function rendererErrorKey(text: string): string {
  const alnum = (s: string) => s.replace(/[^A-Za-z0-9]/g, '');
  const at = text.lastIndexOf('/assets/');
  if (at >= 0) {
    const rest = text.slice(at + '/assets/'.length);
    const file = rest.split('.js')[0];
    const after = rest.split('.js:')[1];
    const line = after === undefined ? '' : (/^\d*/.exec(after)?.[0] ?? '');
    const key = `${alnum(file)}${line}`.slice(0, 40);
    if (key) return `rerr:${key}`;
  }
  if (text.startsWith('scroll stuck')) return 'rerr:scrollStuck';
  for (const kind of ['TypeError', 'ReferenceError', 'RangeError', 'SyntaxError', 'SecurityError', 'AbortError', 'NotAllowedError', 'QuotaExceededError']) {
    if (text.includes(kind)) return `rerr:${kind}`;
  }
  return 'rerr:other';
}

/**
 * The counts, the install number and the daily send.
 * @param official whether this build may send at all (maySend)
 */
export function createTelemetry({ userData, official, now = Date.now }: { userData: string; official: boolean; now?: () => number }) {
  const file = path.join(userData, 'telemetry.json');
  let saved: Saved;
  try {
    const v = JSON.parse(fs.readFileSync(file, 'utf8'));
    saved = { id: v.id, born: Number(v.born) || 0, last_sent: Number(v.last_sent) || 0, usage: v.usage && typeof v.usage === 'object' ? v.usage : {} };
  } catch { saved = { id: '', born: 0, last_sent: 0, usage: {} }; }
  const save = () => { try { fs.writeFileSync(file, JSON.stringify(saved)); } catch { /* the next save */ } };
  if (!validId(saved.id)) { saved.id = newId(); save(); }
  let unsaved = 0;

  function countKey(key: string): void {
    if (!(key in saved.usage) && Object.keys(saved.usage).length >= MAX_USAGE) return;
    saved.usage[key] = (saved.usage[key] ?? 0) + 1;
    if (++unsaved >= SAVE_EVERY) { unsaved = 0; save(); }
  }

  return {
    official: () => official,
    id: () => saved.id,
    /** One call of a window channel. Only the channel's name is kept, never its arguments. */
    count: countKey,
    /** One error of the window, counted under where it was raised; at most MAX_ERROR_KEYS such keys a day. */
    countRendererError(text: string): void {
      const key = rendererErrorKey(text);
      const crowded = !(key in saved.usage) && Object.keys(saved.usage).filter((k) => k.startsWith('rerr:')).length >= MAX_ERROR_KEYS;
      countKey(crowded ? 'rerr:more' : key);
    },
    /** The counts on disk now: the process is about to end. */
    saveNow: save,
    /** Off: what was counted goes, so switching back on does not send the time it was off. */
    forgetCounts(): void { saved.usage = {}; save(); },
    /** A new id, and the counts start again: what was sent before cannot be joined to what comes. */
    newIdentity(): string { saved = { id: newId(), born: 0, last_sent: 0, usage: {} }; save(); return saved.id; },
    /** A number lives a year at most, then a new one starts with nothing behind it. A number from
     *  before numbers had an age starts its year now. */
    renewIfOld(at = now()): boolean {
      if (saved.born <= 0) { saved.born = at; save(); return false; }
      if (at - saved.born < ID_LIFE_MS) return false;
      saved = { id: newId(), born: at, last_sent: saved.last_sent, usage: {} };
      save();
      return true;
    },
    due: (at = now()) => at - saved.last_sent >= DAY_MS,
    usage: () => ({ ...saved.usage }),
    /** The ping went: its counts are subtracted (calls made while it was in flight stay). */
    sent(at: number, usage: Record<string, number>): void {
      saved.last_sent = at;
      for (const [k, n] of Object.entries(usage)) {
        if (k in saved.usage) saved.usage[k] = Math.max(0, saved.usage[k] - n);
        if (saved.usage[k] === 0) delete saved.usage[k];
      }
      save();
    },
  };
}

/**
 * The service as the app builds it, over its settings, library and catalog.
 * @param catalogMods the catalog's mods.json as last fetched (src/download-stats.ts)
 */
export function telemetryFor({ userData, settings, library, catalogMods, featureOff, appVersion, log }: {
  userData: string; settings: { get(key: string): unknown }; library: { list(): readonly object[] };
  catalogMods: () => Record<string, StatCategory> | null; featureOff: (name: string) => boolean; appVersion: () => string; log: (line: string) => void;
}) {
  return createTelemetryService({
    telemetry: createTelemetry({ userData, official: maySend() }),
    switchedOn: () => settings.get('telemetry') !== false,
    remoteOff: () => featureOff('telemetry'),
    facts: () => ({
      version: appVersion(), os: `${process.platform} ${process.arch}`, lang: String(settings.get('uiLang') ?? ''),
      portable: !!process.env.PORTABLE_EXECUTABLE_DIR, beta: appVersion().includes('-'), discord: !!settings.get('account'),
      records: library.list() as Record<string, unknown>[], modsData: catalogMods(),
    }),
    newCrashes: () => countNew(userData),
    log,
  });
}

/** The counts createTelemetry keeps. */
export type Telemetry = ReturnType<typeof createTelemetry>;

/**
 * The owner's half: whether it is on, the ping as it would go, the daily send, the switch and the
 * window's two channels' answers.
 * @param switchedOn Settings' switch: counting goes on while it is
 * @param remoteOff whether the signed config switched `telemetry` off: nothing is sent then
 * @param facts what the app knows about itself now
 * @param newCrashes the app's crashes not counted yet, marked counted
 */
export function createTelemetryService({ telemetry, switchedOn, remoteOff, facts, newCrashes = () => 0, log = () => {}, now = Date.now }: {
  telemetry: Telemetry; switchedOn: () => boolean; remoteOff: () => boolean; facts: () => Facts;
  newCrashes?: () => number; log?: (line: string) => void; now?: () => number;
}) {
  /** Switched on in Settings and not switched off by the remote config. */
  const on = () => switchedOn() && !remoteOff();
  const ping = () => payload(telemetry.id(), facts(), telemetry.usage());

  /** The service deletes the raw pings of an install number (`DELETE /ping/<id>`), not waited for.
   *  A build that never sends has none to delete. */
  function forgetRemote(id: string): void {
    if (!telemetry.official() || !validId(id)) return;
    void direct(`${pingApi()}/${id}`, { method: 'DELETE', timeoutMs: TIMEOUT_MS })
      .then((a) => log(`stats: asked to forget this install's pings: HTTP ${a.status}`))
      .catch((err) => log(`stats: could not ask to forget this install's pings: ${(err as Error).message}`));
  }

  /** One day's ping, if it is due and allowed; the counts it carried are taken off only once it is in. */
  async function sendIfDue(): Promise<void> {
    const at = now();
    if (!telemetry.official() || !on() || !telemetry.due(at)) return;
    telemetry.renewIfOld(at);
    const usage = telemetry.usage();
    const body = payload(telemetry.id(), facts(), usage);
    try {
      const a = await direct(pingApi(), { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body), timeoutMs: TIMEOUT_MS });
      if (a.status >= 200 && a.status < 300) telemetry.sent(at, usage);
      else log(`stats: HTTP ${a.status}`);
    } catch (err) { log(`stats: ${(err as Error).message}`); }
  }

  return {
    ping,
    sendIfDue,
    /** What a crash report carries of the statistics: the ping without its install number and counts. */
    crashFacts() { const { id: _id, usage: _usage, ...rest } = ping(); return rest; },
    /** The user's own mods' names, which a crash report's log tail must not carry. */
    ownNames: () => ownNames(facts()),
    /** The daily send, for as long as the app runs. */
    start(): void {
      if (!telemetry.official()) return;
      // the app's crashes since the last start, as a number (src/crash-log.ts): counted once each
      if (switchedOn()) for (let n = newCrashes(); n > 0; n--) telemetry.count('crash:app');
      const look = () => { void sendIfDue().finally(() => setTimeout(look, LOOK_EVERY_MS).unref?.()); };
      // a test run (MM_TELEMETRY_URL) does not wait for the start to settle
      setTimeout(look, pointedElsewhere() ? 5_000 : FIRST_WAIT_MS).unref?.();
    },
    /** One channel the window called, while Settings' switch is on. */
    count(channel: string): void { if (switchedOn()) telemetry.count(channel); },
    /** One error of the window, while Settings' switch is on. */
    countRendererError(text: string): void { if (switchedOn()) telemetry.countRendererError(text); },
    /** Settings' switch changed: off drops what was counted here and asks the service to delete
     *  this install's raw pings. */
    switched(isOn: boolean): void {
      if (!isOn) { telemetry.forgetCounts(); forgetRemote(telemetry.id()); }
    },
    /** telemetry:preview */
    preview: () => ({ ping: ping(), official: telemetry.official(), on: on(), url: pingApi() }),
    /** telemetry:newId */
    newId(): { ok: true; id: string } {
      const old = telemetry.id();
      const id = telemetry.newIdentity();
      forgetRemote(old);
      return { ok: true, id };
    },
  };
}
