/* Another person's profile in a window, opened from the author's page in the catalog. The reply of
 * the account service (people:get) is the profile; the numbers of their mods are the catalog's, the
 * hours and installed mods come from the numbers store when they chose to show them. */
import { state } from '../core/store.ts';
import { toast } from '../ui/toast.ts';
import { showPersonModal } from '../catalog/modal/root.tsx';
import { countKey, downloadsOf } from '../core/download-counts.ts';
import { likesOf } from '../core/social.ts';
import { modsOfAuthors } from '../catalog/author-mods.ts';
import { categoryMods, visibleCategories } from './catalog/lists.ts';
import { openModWindow } from './catalog/mod-window.ts';
import { closeOverlay, openOverlay, sharesOverlay, takeOverlay } from './catalog/overlay.ts';
import { lookupPerson } from '../profile/lookup.ts';
import { personBadges, personMetrics, personSections, readPresets } from '../profile/person.ts';
import type { PersonModel } from '../profile/PersonModal.tsx';
import type { Mod } from '../catalog/types.ts';

let open = false;
sharesOverlay(() => { open = false; });

async function build(name: string): Promise<PersonModel | null> {
  const profile = await lookupPerson(name);
  if (!profile) return null;
  const cats = visibleCategories().map((c): [string, Mod[]] => [c.id, categoryMods(c.id)]);
  const mods = profile.authors.length ? modsOfAuthors(profile.authors, cats) : [];
  const catalog = profile.authors.length ? {
    authored: mods.length,
    likes: mods.reduce((n, m) => n + likesOf(countKey(m._cat || '', m)), 0),
    downloads: mods.reduce((n, m) => n + downloadsOf(m._cat || '', m), 0),
  } : null;
  const numbers = profile.statsId ? await window.api.profile.readStats(profile.statsId).catch(() => null) : null;
  const { badges, featured } = personBadges(profile, personMetrics(profile, catalog, numbers));
  // only the service's moderators get the badge button; anyone else, or nobody signed in, gets none
  const moderator = !!state.settings?.account && await window.api.authors.mine().then((r) => !r.error && 'moderator' in r && r.moderator === true).catch(() => false);
  return { profile, sections: personSections(profile), mods, badges, featured, presets: readPresets(profile.presets), numbers, moderator };
}

export async function openPerson(name: string, from: Element | null): Promise<void> {
  const m = await build(name);
  if (!m) { toast(L`Профиль не нашёлся`, 'error'); return; }
  takeOverlay();
  open = true;
  const draw = () => {
    if (!open) return;
    showPersonModal(m, {
      close: closeOverlay,
      openMod: (mod, el) => { closeOverlay(); void openModWindow(mod._cat || '', mod, el); },
      openLink: (url) => { if (url.startsWith('https://')) void window.api.misc.openExternal(url); },
    });
  };
  openOverlay(draw, from);
}
