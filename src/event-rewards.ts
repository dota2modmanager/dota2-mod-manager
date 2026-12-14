/* The event's rewards (main's catalog/event_rewards.rs): the manifest on the project's own CDN, the
 * mods it names, and their archives. The manifest is small and public, fetched at most every ten
 * minutes and kept on disk, so a window opened offline still shows the rewards it saw last. Only
 * files served by that host under /events/ are taken; an entry naming any other place is skipped
 * whole.
 *
 * An archive is held to the manifest's own sha256 and size, with no published-list waiver: these
 * bytes have one source, so a mismatch is a corrupt file, not a stale list. The install itself is
 * the catalog's (src/catalog-install.ts), so the slots, the write jail and the transaction are the
 * ones every mod goes through.
 */
import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { t } from './i18n.ts';
import { downloadTarget } from './installer-downloads.ts';
import type { DirectAnswer, DirectRequest } from './net-direct.ts';
import type { Download, downloadFile } from './net-download.ts';
import { packed } from './shared-pack.ts';
import type { AppProgress } from './app-context.ts';
import type { CatalogPayload } from './catalog-install.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

/** The manifest's home: the project's bucket, under /events/. */
export const MANIFEST_URL = 'https://cdn.dota2modmanager.com/events/winter/manifest.json';
const HOST = 'https://cdn.dota2modmanager.com/events/';
const CACHE_FILE = 'event-rewards.json';
const TTL_MS = 10 * 60 * 1000;
const TIMEOUT_MS = 15_000;

/** One reward as the manifest names it, checked. */
export interface Reward {
  id: string; name: { en: string; ru?: string }; kind: string; file: string; preview: string | null;
  size: number; sha256: string; hero?: string; slot?: string;
}

/** Only the project's own host under /events/ serves a reward's file or preview. The prefix ends at
 *  the path, so a look-alike host or a userinfo trick does not pass it. */
const allowed = (url: unknown): url is string => typeof url === 'string' && url.toLowerCase().startsWith(HOST) && url.length > HOST.length;
const text = (v: unknown) => (typeof v === 'string' && v ? v : null);
/** An id or a category: a name, never a path. */
const slug = (s: unknown): s is string => typeof s === 'string' && /^[A-Za-z0-9_-]{1,100}$/.test(s);
const isObject = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);

/** One manifest entry, kept only when it can be installed. */
function clean(m: unknown): Reward | null {
  if (!isObject(m) || !slug(m.id) || !isObject(m.name) || !slug(m.kind)) return null;
  const en = text(m.name.en);
  const file = text(m.file);
  const sha = text(m.sha256)?.toLowerCase();
  if (!en || !allowed(file) || !sha || !/^[0-9a-f]{64}$/.test(sha)) return null;
  if (typeof m.size !== 'number' || !Number.isFinite(m.size) || m.size <= 0) return null;
  const out: Reward = { id: m.id, name: { en }, kind: m.kind, file, preview: allowed(m.preview) ? m.preview : null, size: m.size, sha256: sha };
  const ru = text(m.name.ru);
  if (ru) out.name.ru = ru;
  if (slug(m.hero)) out.hero = m.hero;
  // which mark or prize the entry pays; an entry without one is kept but never shown
  if (slug(m.slot)) out.slot = m.slot;
  return out;
}

/** The entries a manifest text yields; null when it is not a manifest at all. */
export function parse(body: string): Reward[] | null {
  let v: unknown;
  try { v = JSON.parse(body); } catch { return null; }
  if (!isObject(v) || !Array.isArray(v.mods)) return null;
  return v.mods.map(clean).filter((r): r is Reward => r !== null);
}

/**
 * The manifest for this app: `manifest` the entries, `list` what the window is handed.
 * @param direct the network call (src/net-direct.ts)
 */
export function createEventRewards({ userData, direct, url = MANIFEST_URL, now = Date.now }: {
  userData: string; direct: (url: string, req?: DirectRequest) => Promise<DirectAnswer>; url?: string; now?: () => number;
}) {
  const cacheFile = path.join(userData, CACHE_FILE);
  let entries: Reward[] | null = null;
  // the last attempt, success or failure: a host that cannot be reached waits its turn too
  let at: number | null = null;
  let turn: Promise<Reward[]> | null = null;

  const fresh = (): Reward[] | Error | null => {
    if (at === null || now() - at >= TTL_MS) return null;
    return entries ?? new Error(t('Награды недоступны без сети'));
  };

  async function fetchNow(): Promise<Reward[]> {
    let got: { body: string; list: Reward[] } | null = null;
    try {
      const a = await direct(url, { timeoutMs: TIMEOUT_MS });
      const body = a.body.toString('utf8');
      const list = a.status >= 200 && a.status < 300 ? parse(body) : null;
      if (list) got = { body, list };
    } catch { /* offline: the copy on disk below */ }
    at = now();
    if (got) {
      // a cache we cannot write is still a manifest we can use now
      try { fs.writeFileSync(cacheFile, got.body); } catch { /* kept in memory */ }
      entries = got.list;
      return got.list;
    }
    let cached: Reward[] | null = null;
    try { cached = parse(fs.readFileSync(cacheFile, 'utf8')); } catch { /* never fetched */ }
    entries = cached;
    if (!cached) throw new Error(t('Награды недоступны без сети'));
    return cached;
  }

  /** The entries, from the last answer while it is fresh; one fetch at a time. */
  async function manifest(): Promise<Reward[]> {
    const kept = fresh();
    if (kept instanceof Error) throw kept;
    if (kept) return kept;
    turn ??= fetchNow().finally(() => { turn = null; });
    return turn;
  }

  /** The entries as the window takes them: no file address and no hash, those are the app's. */
  async function list() {
    return (await manifest()).map((e) => ({
      id: e.id, name: e.name, kind: e.kind, preview: e.preview, size: e.size, ...(e.hero ? { hero: e.hero } : {}), ...(e.slot ? { slot: e.slot } : {}),
    }));
  }

  /** Test only: entries kept as if the manifest had just answered. */
  function seed(list: Reward[]) { entries = list; at = now(); }

  return { manifest, list, seed };
}

/** The rewards createEventRewards makes. */
export type EventRewards = ReturnType<typeof createEventRewards>;

const sha256File = (file: string) => crypto.createHash('sha256').update(fs.readFileSync(file)).digest('hex');

/**
 * Bring one reward's archive into the download cache, to the manifest's own sha256 and size, where
 * the catalog install then finds it by name. A cached copy that still hashes to the manifest's sha
 * is taken as is: a reinstall after a delete never leaves the disk.
 */
export async function fetchReward(inst: { downloadsDir: string; rememberDownload(key: string, e: { size: number; sha256: string; at: number }): void },
  entry: Reward, download: typeof downloadFile, progress: (evt: AppProgress) => void): Promise<string> {
  const { dest, key } = downloadTarget(inst, entry.kind, entry.file);
  try {
    if (fs.statSync(dest).size === entry.size && sha256File(dest) === entry.sha256) return dest;
    // a copy cut short or replaced upstream is not a cached copy
    fs.rmSync(dest, { force: true });
  } catch { /* not cached */ }
  fs.mkdirSync(path.dirname(dest), { recursive: true });
  let d: Download;
  try {
    // the manifest is the only source of this hash: no origin waiver on a mismatch
    d = await download(entry.file, dest, {
      expectSha256: entry.sha256, fromPublishedList: false,
      onProgress: (loaded, total) => progress({ type: 'download', label: entry.name.en, loaded, total }),
    });
  } catch (err) {
    if ((err as { checksum?: boolean }).checksum) throw new Error(t('Файл награды повреждён'));
    throw new Error(t('Не удалось скачать {0}: {1}', entry.name.en, (err as Error).message));
  }
  if (d.bytes !== entry.size) {
    fs.rmSync(dest, { force: true });
    throw new Error(t('Файл награды повреждён'));
  }
  inst.rememberDownload(key, { size: d.bytes, sha256: d.sha256, at: Date.now() });
  return dest;
}

/** A cache the archive goes into, and the catalog install that takes it from there. */
export interface RewardInstallDeps {
  rewards: Pick<EventRewards, 'manifest'>;
  library: Pick<Library, 'findByKey' | 'list' | 'update'>;
  installer: Parameters<typeof fetchReward>[0] & { requireGameFolder(): string };
  install: (payload: CatalogPayload) => Promise<{ error?: string; record?: LibRecord }>;
  download: typeof downloadFile;
  progress: (evt: AppProgress) => void;
}

/**
 * One reward, installed as a catalog mod: the archive fetched to the manifest's own sha256 first,
 * then the catalog install finds it in the download cache by name. The record gets the mark the
 * shelf reads (`event:<id>`), so it knows its reward after a restart.
 */
export async function installReward({ rewards, library, installer, install, download, progress }: RewardInstallDeps, id: string) {
  const entry = (await rewards.manifest()).find((e) => e.id === id);
  if (!entry) throw new Error(t('Награда не найдена'));
  const name = entry.name.en;
  const mark = `event:${id}`;
  if (library.findByKey(entry.kind, name) || packed(library, entry.kind, name) || library.list().some((r) => r.source === mark)) {
    return { error: t('Уже установлено'), already: true };
  }
  // a reward with nowhere to go does not cost a download first
  installer.requireGameFolder();
  try {
    await fetchReward(installer, entry, download, progress);
  } catch (err) {
    progress({ type: 'error', label: name, message: (err as Error).message });
    throw err;
  }
  const out = await install({ categoryId: entry.kind, name, fileRef: entry.file, preview: entry.preview });
  if (out.error || !out.record) return out;
  // the install's own transaction has landed; a record without the mark is still found by kind and name
  return { ...out, record: library.update(out.record.id, { source: mark }) ?? out.record };
}
