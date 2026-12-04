/* Who sees what of the profile, worked out without the DOM (test/profile-privacy.test.ts).
 *
 * Two levels. Open: other people see the sections switched on. Closed: they see the name, the
 * picture, the server role and the three badges by the name, nothing else. The badges by the name
 * are always shown, as Discord shows a member's badges: the person picked them to be seen.
 *
 * The choice is kept in the app's settings (`profilePrivacy`, owner/channel_args.rs checks its
 * shape). Other people do not see profiles yet: the catalog's account service will apply it when it
 * serves them, and this is the value it will be given. Until then the page shows what they would
 * see. A new profile starts closed. */

export type ProfileVisibility = 'public' | 'private';
export type PrivacySection = 'works' | 'badges' | 'links' | 'likes' | 'follows' | 'presets' | 'stats';

export interface Privacy {
  profile: ProfileVisibility;
  show: Record<PrivacySection, boolean>;
}

export const SECTIONS: PrivacySection[] = ['works', 'badges', 'links', 'presets', 'likes', 'follows', 'stats'];

/** Closed, and once opened the work and the badges are shown, what is liked and followed is not. */
export const DEFAULT_PRIVACY: Privacy = {
  profile: 'private',
  show: { works: true, badges: true, links: true, presets: true, likes: false, follows: false, stats: false },
};

/** The stored value, or the default for anything missing or not of its shape. */
export function readPrivacy(raw: unknown): Privacy {
  const r = (raw && typeof raw === 'object' ? raw : {}) as { profile?: unknown; show?: unknown };
  const show = (r.show && typeof r.show === 'object' ? r.show : {}) as Record<string, unknown>;
  const out: Privacy = {
    profile: r.profile === 'public' ? 'public' : 'private',
    show: { ...DEFAULT_PRIVACY.show },
  };
  for (const s of SECTIONS) if (typeof show[s] === 'boolean') out.show[s] = show[s] as boolean;
  return out;
}

/** The sections other people see, in the page's order; none while the profile is closed. */
export function visibleSections(p: Privacy): PrivacySection[] {
  return p.profile === 'public' ? SECTIONS.filter((s) => p.show[s]) : [];
}

export const withSection = (p: Privacy, s: PrivacySection, on: boolean): Privacy => ({ ...p, show: { ...p.show, [s]: on } });
export const withVisibility = (p: Privacy, profile: ProfileVisibility): Privacy => ({ ...p, show: { ...p.show }, profile });
