/* Catalog mods a Dota update reached after they were uploaded, said in the mod's window before
 * anybody installs one (renderer/core/patch-impact.ts; the cards say nothing: most such mods keep
 * working). The pre-patch pill in My mods (src/update-impact.ts) says the same of an installed mod,
 * from the player's own disk; this says it of every catalog mod, from the repository's comparison of
 * each Dota build with the one before it.
 *
 * `patch-impact.json` on the catalog-data branch holds, per recent build, which catalog mods replace
 * files that build changed or removed. It holds no verdict: whether the mod is older than the build
 * is decided here, against the date the catalog gives the mod's upload, so an author who rebuilds
 * after the patch clears the mark the moment the catalog has the new file. Whole-map terrains are
 * not in it: src/terrain-age.ts marks them by the map's own date. One small file, fetched once per
 * session and kept in userData; offline, the copy kept last time answers. From main's
 * `crates/mm-core/src/catalog/patch_impact.rs`. */
import fs from 'node:fs';
import path from 'node:path';

/** Where the comparison is published: the branch the catalog job commits to. */
export const PI_URL = 'https://raw.githubusercontent.com/dota2modmanager/dota2-mod-manager/catalog-data/patch-impact.json';

/** The format this reads. A file of another one is ignored, as if there were none. */
const FORMAT = 1;

/** The comparison as published. */
export interface Impact { format: number; last?: { build?: number }; builds: unknown[] }

const valid = (v: unknown): v is Impact => !!v && typeof v === 'object' && (v as Impact).format === FORMAT && Array.isArray((v as Impact).builds);

/** The copy kept in userData. */
export function impactStore(userData: string) {
  const file = path.join(userData, 'catalog-patch-impact.json');
  return {
    file,
    /** The copy kept last time, when it is one this reads. */
    load(): Impact | null {
      try { const v: unknown = JSON.parse(fs.readFileSync(file, 'utf8')); return valid(v) ? v : null; } catch { return null; }
    },
    /** Fetched text, checked and kept. An answer this cannot read leaves the old copy in place. */
    store(text: string): Impact {
      const v: unknown = JSON.parse(text);
      if (!valid(v)) throw new Error('patch-impact.json: not a format this version reads');
      fs.mkdirSync(path.dirname(file), { recursive: true });
      fs.writeFileSync(file, text);
      return v;
    },
  };
}

/** One mod's row in a build: how many of its files the build changed and removed, and of the changed,
 *  how many were Panorama layouts or scripts and how many models. */
interface Reach { changed: number; removed: number; layout: number; models: number }

const join = (a: Reach, b: Reach): Reach => ({ changed: Math.max(a.changed, b.changed), removed: Math.max(a.removed, b.removed), layout: Math.max(a.layout, b.layout), models: Math.max(a.models, b.models) });

/** How bad an old copy of these files is, worst first: a layout or script of an older game is what
 *  stopped Dota at start after 7.42 (src/hud-repatch.ts), and a model of an older game can lose
 *  animations the new one has. The rest is usually invisible, and the card says nothing of it. */
const level = (r: Reach) => (r.layout > 0 ? 2 : r.models > 0 ? 1 : 0);
const LEVELS = ['minor', 'models', 'layout'] as const;

interface Build { build: number; at: number; mods: [string, string, string | null, Reach][] }

function builds(impact: Impact): Build[] {
  const out: Build[] = [];
  for (const b of impact.builds as Record<string, unknown>[]) {
    const at = Date.parse(String(b?.date ?? ''));
    if (!b || !Number.isInteger(b.build) || !Number.isFinite(at) || !Array.isArray(b.mods)) continue;
    const mods: Build['mods'] = [];
    for (const m of b.mods as unknown[]) {
      if (!Array.isArray(m) || typeof m[0] !== 'string' || typeof m[1] !== 'string') continue;
      const n = (i: number) => (Number.isInteger(m[i]) ? Math.max(0, m[i] as number) : 0);
      mods.push([m[0], m[1], typeof m[2] === 'string' && m[2] ? m[2] : null, { changed: n(3), removed: n(4), layout: n(5), models: n(6) }]);
    }
    out.push({ build: b.build as number, at, mods });
  }
  return out.sort((a, b) => b.build - a.build);
}

/** Every mod of a category, flat or in groups, as mods.json has them. */
function modsOf(data: unknown): Record<string, unknown>[] {
  if (Array.isArray(data)) return data;
  const groups = (data as { groups?: { mods?: unknown[] }[] } | null)?.groups;
  return Array.isArray(groups) ? groups.flatMap((g) => (Array.isArray(g?.mods) ? g.mods as Record<string, unknown>[] : [])) : [];
}

/** A mark, as the window reads it (renderer/api/content.ts PatchMark). */
export interface PatchMark {
  level: typeof LEVELS[number]; build: number; date: number; uploaded: number;
  changed: number; removed: number; layout: number; models: number; looks: string[]; builds: number;
}

/**
 * The marks, by card key (`category|name|`): for every catalog mod uploaded before a build that
 * reached its files, the worst such build (the newest of equals), how many of the mod's files it
 * changed and removed, the looks it reached, and how many builds since the upload reached the mod.
 * A mod with no upload date is never marked: a wrong "may break" on a working mod costs its author players.
 */
export function patchMarks(modsData: unknown, impact: Impact): Record<string, PatchMark> {
  const reached = new Map<string, { build: number; at: number; reach: Reach; looks: string[] }[]>();
  for (const b of builds(impact)) {
    for (const [cat, name, look, r] of b.mods) {
      const key = `${cat}|${name}|`;
      const list = reached.get(key) ?? [];
      reached.set(key, list);
      if (list.at(-1)?.build !== b.build) list.push({ build: b.build, at: b.at, reach: { changed: 0, removed: 0, layout: 0, models: 0 }, looks: [] });
      const l = list.at(-1)!;
      l.reach = join(l.reach, r);
      if (look) l.looks.push(look);
    }
  }
  const out: Record<string, PatchMark> = {};
  if (!modsData || typeof modsData !== 'object' || Array.isArray(modsData)) return out;
  for (const [cat, data] of Object.entries(modsData)) {
    for (const m of modsOf(data)) {
      if (typeof m?.name !== 'string') continue;
      const key = `${cat}|${m.name}|`;
      const list = reached.get(key);
      const up = Number((m.meta as { date?: unknown } | undefined)?.date);
      if (!list || !(up > 0)) continue;
      const upMs = Math.trunc(up * 1000);
      const after = list.filter((b) => b.at > upMs);
      if (!after.length) continue;
      const worst = after.reduce((a, b) => (level(b.reach) > level(a.reach) || (level(b.reach) === level(a.reach) && b.build > a.build) ? b : a));
      out[key] = { level: LEVELS[level(worst.reach)], build: worst.build, date: worst.at, uploaded: upMs, ...worst.reach, looks: worst.looks, builds: after.length };
    }
  }
  return out;
}
