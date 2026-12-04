/* What the profile page shows, worked out without the DOM, so a test can hold the rules
 * (test/profile.test.ts). views/profile.ts gathers the data, profile/ProfileScreen.tsx draws it.
 *
 * Two kinds of numbers sit on one page and must not be mistaken for each other: what the catalog's
 * account service knows about the account (the role, likes, follows, published presets), and what
 * this computer counted (crates/mm-core/src/app/usage_stats.rs), which never leaves it. */
import type { UsageMod, UsageStats } from '../api/app.ts';
import type { Mod } from '../catalog/types.ts';

/** The roles whose holders make mods: their page opens on their own mods. The service sends the
 *  highest role a person has as `frame` (the catalog site's d2-frame-- names); modmanager is this
 *  app's developers. */
export const CREATOR_FRAMES = ['owner', 'modmaker', 'contributor', 'modmanager'] as const;

/** Every frame the service sends, as the catalog site draws them; anything else draws as none. */
export const FRAMES = ['owner', 'moderator', 'booster', 'minify', 'modmanager', 'modmaker', 'contributor', 'contentcreator', 'member'] as const;
export type Frame = typeof FRAMES[number];

export const safeFrame = (f: unknown): Frame | null =>
  (typeof f === 'string' && (FRAMES as readonly string[]).includes(f) ? f as Frame : null);

export const isCreator = (frame: unknown): boolean =>
  (CREATOR_FRAMES as readonly string[]).includes(String(frame));

/** How many of the most used mods the overview lists. */
export const TOP_SHOWN = 10;

export type ProfileTab = 'overview' | 'badges' | 'mods' | 'liked' | 'following' | 'presets' | 'privacy' | 'moderation';

/** The tabs in order; "My mods" for a creator frame, for someone who linked an author of the catalog,
 *  or for someone the service lets claim an author (`maker`, from `canClaim`, computed over all roles,
 *  not only the displayed one); "Moderation" only for the service's moderators. */
export function tabsFor(frame: unknown, signedIn: boolean, extra: { author?: boolean; maker?: boolean; moderator?: boolean } = {}): ProfileTab[] {
  if (!signedIn) return ['overview', 'badges', 'presets'];
  return [
    ...(isCreator(frame) || extra.author || extra.maker ? ['mods' as const] : []),
    'overview', 'badges', 'liked', 'following', 'presets', 'privacy',
    ...(extra.moderator ? ['moderation' as const] : []),
  ];
}

/** A catalog mod found by category and name, with the category it was found in. */
export type FindMod = (categoryId: string, name: string) => Mod | null;

export interface TopMod {
  usage: UsageMod;
  /** the catalog's mod, when the catalog still lists it */
  mod: Mod | null;
}

/** The most used mods, each matched to the catalog where it can be. */
export function topMods(stats: UsageStats | null, find: FindMod, max = TOP_SHOWN): TopMod[] {
  return (stats?.mods || [])
    .filter((u) => u.score > 0)
    .slice(0, max)
    .map((usage) => ({ usage, mod: find(usage.categoryId, usage.name) }));
}

/** Installed mods by category, the biggest first: what the collection is made of. */
export function byCategory(installed: { categoryId?: string; enabled?: boolean }[]): { categoryId: string; count: number; on: number }[] {
  const m = new Map<string, { count: number; on: number }>();
  for (const r of installed) {
    const c = r.categoryId || 'imported';
    if (c === 'cosmetic') continue;
    const e = m.get(c) || { count: 0, on: 0 };
    e.count += 1;
    if (r.enabled !== false) e.on += 1;
    m.set(c, e);
  }
  return [...m].map(([categoryId, e]) => ({ categoryId, ...e })).sort((a, b) => b.count - a.count || a.categoryId.localeCompare(b.categoryId));
}

/** Liked keys (the download counter's, core/download-counts.ts countKey) turned back into mods. A
 *  like on a mod the catalog no longer lists is counted, not shown. Newest like last in the list
 *  the service gives, so it is first here. */
export function likedMods(keys: string[], byKey: Map<string, Mod>): { mods: Mod[]; gone: number } {
  const mods: Mod[] = [];
  const seen = new Set<Mod>();
  let gone = 0;
  for (const k of [...keys].reverse()) {
    const m = byKey.get(k);
    if (!m) { gone += 1; continue; }
    if (seen.has(m)) continue;
    seen.add(m);
    mods.push(m);
  }
  return { mods, gone };
}

/** Days since the first counted thing, at least one. */
export function daysSince(since: number | null | undefined, now: number): number {
  if (!since || since > now) return 1;
  return Math.max(1, Math.ceil((now - since) / 86_400_000));
}
