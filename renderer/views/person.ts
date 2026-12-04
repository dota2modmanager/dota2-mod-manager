/* Another person's public profile as a page, for any author name in the catalog. The reply of the
 * account service (people:get) is the profile when the author has an account; without one the page
 * still shows their mods from the catalog. The numbers of their mods are the catalog's, the hours
 * and installed mods come from the numbers store when they chose to show them.
 *
 * The switch never waits for the fetch: the page is drawn at once with what the name alone gives
 * (the catalog's mods) and again when the service has answered. profile/PersonScreen.tsx draws it. */
import { goBack, registerView, switchView } from '../core/router.ts';
import { state } from '../core/store.ts';
import { paint } from '../ui/transitions.ts';
import { countKey, downloadsOf } from '../core/download-counts.ts';
import { followersOf, likesOf, refreshSocial } from '../core/social.ts';
import { modsOfAuthors } from '../catalog/author-mods.ts';
import { categoryMods, visibleCategories } from './catalog/lists.ts';
import { openModWindow } from './catalog/mod-window.ts';
import { closeOverlay } from './catalog/overlay.ts';
import { lookupPerson } from '../profile/lookup.ts';
import { isMyAuthor } from '../profile/identity.ts';
import { personBadges, personMetrics, personSections, readPresets, type PersonPreset, type PersonSection } from '../profile/person.ts';
import { showPerson } from '../profile/root.tsx';
import type { BadgeState, FeaturedItem } from '../profile/badges.ts';
import type { PersonProfile, ProfileNumbers } from '../api/app.ts';
import type { Mod } from '../catalog/types.ts';

export interface PersonModel {
  name: string;
  /** the service has not answered yet */
  loading: boolean;
  /** null: the author has no account on the service */
  profile: PersonProfile | null;
  /** the account's sections after the works, which are always there */
  sections: PersonSection[];
  mods: Mod[];
  stats: { mods: number; downloads: number; likes: number; followers: number };
  badges: BadgeState[];
  featured: FeaturedItem[];
  presets: PersonPreset[];
  numbers: ProfileNumbers | null;
  /** the viewer is one of the service's moderators: they may give this person badges */
  moderator: boolean;
}

export interface PersonActions {
  back: () => void;
  openMod: (mod: Mod, from: Element | null) => void;
  openLink: (url: string) => void;
}

let current = '';
let last: PersonModel | null = null;

registerView('person', () => renderPerson(), { everyVisit: true });

/** The catalog's mods under the names, the pinned ones first in the order the person chose. */
function worksOf(names: string[], pinned: string[] | undefined): Mod[] {
  const cats = visibleCategories().map((c): [string, Mod[]] => [c.id, categoryMods(c.id)]);
  const mods = modsOfAuthors(names, cats);
  const order = new Map((pinned || []).map((k, i) => [k, i]));
  const key = (x: Mod) => `${x._cat || ''}/${x.name}`;
  return [...mods].sort((x, y) => (order.get(key(x)) ?? 1e6) - (order.get(key(y)) ?? 1e6));
}

function counted(name: string, mods: Mod[]): PersonModel['stats'] {
  return {
    mods: mods.length,
    downloads: mods.reduce((n, m) => n + downloadsOf(m._cat || '', m), 0),
    likes: mods.reduce((n, m) => n + likesOf(countKey(m._cat || '', m)), 0),
    followers: followersOf(name),
  };
}

/** What the name alone gives, before the service has said anything. */
function bare(name: string, loading: boolean): PersonModel {
  const mods = worksOf([name], undefined);
  return { name, loading, profile: null, sections: [], mods, stats: counted(name, mods), badges: [], featured: [], presets: [], numbers: null, moderator: false };
}

async function build(name: string): Promise<PersonModel> {
  const [profile] = await Promise.all([lookupPerson(name), refreshSocial()]);
  if (!profile) return bare(name, false);
  const names = profile.authors.length ? profile.authors : [name];
  const mods = worksOf(names, profile.pinnedWorks);
  const stats = counted(name, mods);
  const numbers = profile.statsId && !profile.private ? await window.api.profile.readStats(profile.statsId).catch(() => null) : null;
  const { badges, featured } = personBadges(profile, personMetrics(profile, { authored: stats.mods, likes: stats.likes, downloads: stats.downloads }, numbers));
  // only the service's moderators get the badge button; anyone else, or nobody signed in, gets none
  const moderator = !!state.settings?.account && await window.api.authors.mine().then((r) => !r.error && 'moderator' in r && r.moderator === true).catch(() => false);
  const sections = personSections(profile).filter((s) => s !== 'works');
  return { name, loading: false, profile, sections, mods, stats, badges, featured, presets: readPresets(profile.presets), numbers, moderator };
}

const actions: PersonActions = {
  // nothing to go back to (the page was the first thing opened): the catalog is where authors live
  back: () => { void (goBack() ?? switchView('catalog')); },
  openMod: (mod, from) => void openModWindow(mod._cat || '', mod, from),
  openLink: (url) => { if (url.startsWith('https://')) void window.api.misc.openExternal(url); },
};

async function renderPerson(): Promise<void> {
  const name = current;
  // the same person again shows what was drawn while the service is asked once more
  const first = last && last.name === name ? last : bare(name, true);
  await paint(() => showPerson(first, actions));
  // not awaited: the switch must not wait for the service
  void build(name).then(async (m) => {
    last = m;
    if (state.view !== 'person' || current !== name) return;
    await paint(() => showPerson(m, actions));
  });
}

/** The author's profile page; the signed-in user's own author name opens their profile instead. */
export function openPerson(name: string): void {
  name = name.trim();
  if (!name) return;
  closeOverlay();
  if (isMyAuthor(state.settings?.account, name)) { void switchView('profile'); return; }
  current = name;
  void switchView('person');
}
