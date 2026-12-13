/* Community presets: the ones people published from the app, with their likes and dislikes (main's
 * presets/community_presets.rs).
 *
 * They live on the catalog's account service, the worker that keeps likes and follows
 * (src/cloud-social.ts): one sign-in, one database, the catalog's moderators. The list is public
 * and comes straight from the worker over HTTPS (`GET /api/presets`, cached at its edge for a
 * minute), so there is no mirror in between to forge it; it is kept here between starts so it is
 * there offline once seen. Writing (publishing, taking down, voting) goes through the same session
 * the likes use, in src/ipc-community.ts.
 *
 * A preset is its link's code and nothing else: catalog identities and looks from the game. The
 * code is decoded here with the link's own reader (src/preset-link.ts), and a preset taken is
 * resolved against the signed catalog like any received one, so nothing published can put an
 * unsigned byte on anybody's disk.
 */
import fs from 'node:fs';
import path from 'node:path';
import { decodePresetLink, type LinkMod } from './preset-link.ts';
import { direct, jsonOf } from './net-direct.ts';
import { t } from './i18n.ts';
import { errorText } from './error-text.ts';
import { Refused } from './cloud-social.ts';

/** The service's own limits (its presets routes): a list answer, a name, a description. */
export const MAX_PRESETS = 2000;
/** The longest name a published preset keeps. */
export const MAX_NAME = 80;
/** The longest description a published preset keeps. */
export const MAX_ABOUT = 500;
const TIMEOUT_MS = 15_000;
/** An answer bigger than this is not the list: 2000 presets of 64 KB codes at most, with room. */
const MAX_LIST_BYTES = 160 * 1024 * 1024;

type Rec = Record<string, unknown>;

/** A preset id as the service writes it: 12 characters of [0-9a-z]. */
export const isPresetId = (s: unknown): s is string => typeof s === 'string' && /^[0-9a-z]{12}$/.test(s);

/** A UTF-16 slice of a trimmed string, as main's slice_utf16(trim(..)) cuts. */
const text = (v: unknown, max: number) => (typeof v === 'string' ? v.trim().slice(0, max) : '');
/** A unix time in seconds; nothing sensible past the year 5000. */
const secs = (v: unknown) => (typeof v === 'number' && Number.isFinite(v) && v >= 0 && v < 1e11 ? Math.trunc(v) : 0);
const count = (v: unknown) => (typeof v === 'number' && Number.isFinite(v) && v >= 0 ? Math.trunc(Math.min(v, 1e9)) : 0);

/** One published preset as the window shows it, times in unix seconds. */
export interface CommunityPreset {
  id: string; name: string; about: string; author: string; created: number; updated: number;
  likes: number; dislikes: number; mods: LinkMod[];
}

/** The service's list as the window shows it: each preset whose code reads, with what it holds. */
export function normalizeList(raw: unknown): CommunityPreset[] {
  const list = (raw as Rec | null)?.presets;
  if (!Array.isArray(list)) return [];
  const seen = new Set<string>();
  const out: CommunityPreset[] = [];
  for (const p of list.slice(0, MAX_PRESETS) as Rec[]) {
    const id = text(p?.id, 12);
    if (!isPresetId(id) || seen.has(id)) continue;
    seen.add(id);
    let decoded;
    try { decoded = decodePresetLink(text(p.code, 64 * 1024)); } catch { continue; }
    if (!decoded.mods.length) continue;
    const name = text(p.name, MAX_NAME);
    out.push({
      id, name: name || decoded.name.slice(0, MAX_NAME), about: text(p.about, MAX_ABOUT), author: text(p.author, 80),
      created: secs(p.created), updated: secs(p.updated), likes: count(p.likes), dislikes: count(p.dislikes), mods: decoded.mods,
    });
  }
  return out;
}

/** What the signed-in person has to do with the list. */
export interface Mine { presets: string[]; votes: Record<string, 1 | -1>; canPublish: boolean; moderator: boolean }

/** `GET /api/presets/mine` as kept: their presets, their votes, whether the account may publish
 *  yet, and whether it moderates. */
export function normalizeMine(raw: unknown): Mine {
  const r = (raw && typeof raw === 'object' ? raw : {}) as Rec;
  const presets = Array.isArray(r.presets) ? r.presets.filter(isPresetId) : [];
  const votes: Record<string, 1 | -1> = {};
  if (r.votes && typeof r.votes === 'object' && !Array.isArray(r.votes)) {
    for (const [id, v] of Object.entries(r.votes).slice(0, 5000)) if (isPresetId(id) && (v === 1 || v === -1)) votes[id] = v;
  }
  return { presets, votes, canPublish: r.canPublish === true, moderator: r.moderator === true };
}

/**
 * The list kept between starts, and the signed-in person's part of it while the session lasts.
 * @param userData where `community-presets.json` is kept
 */
export function createCommunityPresets({ userData, log = () => {} }: { userData: string; log?: (line: string) => void }) {
  const file = path.join(userData, 'community-presets.json');
  let cache: CommunityPreset[] | null = null;
  let mine: Mine | null = null;

  function list(): CommunityPreset[] {
    if (!cache) {
      try { cache = normalizeList(JSON.parse(fs.readFileSync(file, 'utf8'))); } catch { cache = []; }
    }
    return cache;
  }

  /** The service's list now; throws when it cannot be had (an error that begins "JSON" when the
   *  answer was not the list), the last one kept standing. */
  async function refresh(api: string): Promise<CommunityPreset[]> {
    try {
      const a = await direct(`${api}/api/presets`, { timeoutMs: TIMEOUT_MS });
      if (a.status !== 200) throw new Error(`HTTP ${a.status}`);
      if (a.body.length > MAX_LIST_BYTES) throw new Error('JSON: too big');
      const raw = jsonOf(a.body);
      if (raw === null) throw new Error('JSON: does not parse');
      if (!Array.isArray((raw as Rec).presets)) throw new Error('JSON: no presets');
      cache = normalizeList(raw);
      fs.writeFileSync(file, a.body);
      log(`community presets: ${cache.length}`);
      return cache;
    } catch (err) {
      log(`community presets not fetched: ${(err as Error).message}`);
      throw err;
    }
  }

  return {
    list, refresh,
    get: (id: string) => list().find((p) => p.id === id) ?? null,
    /** A preset taken down leaves the list here before the service's next answer. */
    forget(id: string) {
      if (cache) cache = cache.filter((p) => p.id !== id);
      if (mine) mine.presets = mine.presets.filter((x) => x !== id);
    },
    /** The counts a vote came back with, put on the kept list so the next draw shows them. */
    counted(id: string, likes: number, dislikes: number) {
      const p = cache?.find((x) => x.id === id);
      if (p) { p.likes = likes; p.dislikes = dislikes; }
    },
    mine: () => mine,
    setMine: (m: Mine | null) => { mine = m; },
    /** One vote changed in what is kept of the signed-in person. */
    voted(id: string, vote: number) {
      if (!mine) return;
      if (vote === 1 || vote === -1) mine.votes[id] = vote; else delete mine.votes[id];
    },
    /** A preset just published is theirs before `/mine` is asked again. */
    published(id: string) {
      if (mine && !mine.presets.includes(id)) mine.presets.push(id);
    },
  };
}

/** The service's refusal said for people; the codes are its presets routes' own. */
export function said(err: unknown): string {
  const code = err instanceof Refused ? err.code : null;
  switch (code) {
    case 'account_too_new': return t('Аккаунт Discord слишком новый: оценивать и публиковать можно с аккаунта старше двух недель');
    case 'own_preset': return t('Свой пресет оценить нельзя');
    case 'not_your_preset': return t('Это не твой пресет');
    case 'no_such_preset': return t('Пресет уже снят с публикации');
    case 'too_many_presets': return t('Опубликовано слишком много пресетов — сними старые');
    case 'too_many_votes': return t('Слишком много оценок с одного аккаунта');
    case 'bad_code': case 'empty_preset': return t('В пресете нет модов, которые донесёт ссылка');
    case 'too_many_mods': return t('Слишком много модов в пресете');
    case 'bad_name': return t('Введи название пресета');
    default: return errorText(err);
  }
}
