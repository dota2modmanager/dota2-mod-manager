/* Somebody else's profile as the service gives it, worked out without the DOM
 * (test/profile-person.test.ts): which sections the reply holds, the badges counted from what it
 * and the catalog say, and the preset list in whatever shape it arrives. The parts a person hides
 * are missing from the reply, so what is present is what is shown. */
import type { PersonProfile, ProfileNumbers } from '../api/app.ts';
import { allBadges, featuredItems, withLevels, type BadgeMetrics, type BadgeState, type FeaturedItem } from './badges.ts';

export type PersonSection = 'works' | 'badges' | 'links' | 'presets' | 'stats';

/** The sections the reply carries, in the page's order. A closed profile carries none. */
export function personSections(p: PersonProfile): PersonSection[] {
  if (p.private) return [];
  const out: PersonSection[] = [];
  if (p.pinnedWorks !== undefined) out.push('works');
  if (p.badges !== undefined) out.push('badges');
  if (p.links?.length) out.push('links');
  if (Array.isArray(p.presets)) out.push('presets');
  if (p.statsId) out.push('stats');
  return out;
}

export interface PersonPreset { name: string; likes: number; dislikes: number }

/** A published-presets list of unknown shape, kept to the entries that have a name. */
export function readPresets(raw: unknown): PersonPreset[] {
  if (!Array.isArray(raw)) return [];
  const out: PersonPreset[] = [];
  for (const r of raw) {
    if (!r || typeof r !== 'object') continue;
    const { name, likes, dislikes } = r as { name?: unknown; likes?: unknown; dislikes?: unknown };
    if (typeof name !== 'string' || !name.trim()) continue;
    out.push({ name: name.slice(0, 120), likes: Number(likes) || 0, dislikes: Number(dislikes) || 0 });
  }
  return out;
}

export interface CatalogNumbers { authored: number; likes: number; downloads: number }

/** What the badges are counted from: the service's numbers for the person, the catalog's for their
 *  mods, and the numbers store's for hours and installed mods. A number nobody gave waits. */
export function personMetrics(p: PersonProfile, catalog: CatalogNumbers | null, nums: ProfileNumbers | null): BadgeMetrics {
  const b = p.badges;
  return {
    tenureDays: b ? b.tenureDays : null,
    likes: catalog ? catalog.likes : null,
    authored: catalog ? catalog.authored : null,
    downloads: catalog ? catalog.downloads : null,
    presets: b ? b.presets : null,
    presetLikes: b ? b.presetLikes : null,
    installed: nums?.installed ?? 0,
    hours: nums?.hours ?? 0,
  };
}

/** The badges with their tiers, and the ones standing by the name (the person's own picks). */
export function personBadges(p: PersonProfile, metrics: BadgeMetrics): { badges: BadgeState[]; featured: FeaturedItem[] } {
  const badges = withLevels(allBadges(metrics), p.levels);
  return { badges, featured: featuredItems(badges, p.events || [], p.pinnedBadges || []) };
}
