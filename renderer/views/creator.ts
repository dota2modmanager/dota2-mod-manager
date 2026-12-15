/* The author's window (issue #236), opened from the account menu: the drafts from the main process
 * (crates/mm-core/src/tools/creator.rs), each saved as it is typed into, one written out as an archive for the catalog's
 * maintainer, and one sent to the catalog's upload API. The form is catalog/../creator/CreatorModal.tsx.
 *
 * It also lists the author's own mods in the catalog (catalog/author-mods.ts, under the author name
 * the user picks) and starts an update of one: a draft with `replaces` set, which the upload sends
 * as a new version of that mod rather than a new mod. */
import { state } from '../core/store.ts';
import { switchView } from '../core/router.ts';
import { myAuthors } from '../profile/identity.ts';
import { RAIL_SECTIONS } from '../core/constants.ts';
import { railSections } from '../catalog/rail-sections.ts';
import { catName } from '../core/categories.ts';
import { catalogConstants, catalogData } from '../catalog/data.ts';
import { toast } from '../ui/toast.ts';
import { confirmDialog } from '../ui/dialog.ts';
import { fmtDate, fmtMB } from '../ui/format.ts';
import { showCreatorModal } from '../catalog/modal/root.tsx';
import type { CreatorModel, CreatorTab, PublishedMod } from '../creator/CreatorModal.tsx';
import type { CreatorDraft } from '../api/creator.ts';
import type { CategoryData, Mod } from '../catalog/types.ts';
import { ensureHero, HERO_CATEGORIES, nameFor, swapHero } from '../creator/naming.ts';
import { draftAuthor, startingAuthor, updateDraftOf, type PublishedFilter } from '../creator/published.ts';
import { authorMods } from '../catalog/author-mods.ts';
import { markRulesSeen, rulesSeen } from '../creator/RulesNotice.tsx';
import { previewUrl } from '../ui/media.ts';
import { heroOf } from './hero-grid.ts';
import { categoryMods, findModByName, visibleCategories } from './catalog/lists.ts';
import { openModWindow } from './catalog/mod-window.ts';
import { closeOverlay, openOverlay, sharesOverlay, takeOverlay } from './catalog/overlay.ts';

// the categories the catalog's upload page refuses (BLACKLISTED_CATEGORIES in h6rd/Dota2PornFxWeb's upload.js)
const NOT_MODS = new Set(['packs', 'cursors', 'tools', 'news', 'guides', 'sites', 'fonts']);
const HERO_CATS = HERO_CATEGORIES;
const VIDEO_CATS = ['sounds', 'hero-sounds', 'huds', 'ti-bp-effects'];
const SLOT_EXCLUDE = new Set(['effects', 'icons', 'sounds']);

interface Options {
  heroes: string[];
  subcats: Record<string, { value: string; label: string }[]>;
  tags: Record<string, Record<string, string>>;
  slotTags: Record<string, string[]>;
  videoCats: string[];
  /** the catalog's authors and sources, by name, for the credits pickers */
  authors: string[];
  sources: string[];
}
type Rest = Omit<CreatorModel, 'categories' | 'heroCats' | 'published' | 'target' | 'replacedPreviews' | 'account' | 'discord' | 'hasAuthors' | keyof Options>;

/** Where the window keeps who the author said they are in the catalog. */
const AUTHOR_KEY = 'd2mm.creator.author';

const NO_FILTER: PublishedFilter = { query: '', category: '', sort: 'new' };

const catalogLoaded = () => Object.keys(catalogData()?.mods?.modsData || {}).length > 0;

function published(mod: Mod): PublishedMod {
  const category = mod._cat || '';
  const styles = mod.styles || [];
  return {
    key: `${category}/${mod.name}`,
    name: mod.name,
    category,
    categoryLabel: catName(category),
    preview: previewUrl(category, mod.preview || styles[0]?.preview),
    date: mod.meta?.date ? fmtDate(mod.meta.date) : '',
    at: mod.meta?.date || 0,
    styles: styles.length,
  };
}

/** The author's mods across the catalog, as their page in the catalog lists them. */
let cached: { author: string; data: unknown; mods: Mod[] } | null = null;
/** The author's mods across the catalog, as their page in the catalog lists them. Kept between
 *  draws for the same author and catalog: the search redraws on every key. */
function authorsMods(author: string): Mod[] {
  if (!author) return [];
  const data = catalogData();
  if (cached && cached.author === author && cached.data === data) return cached.mods;
  const mods = authorMods(author, visibleCategories().map((c): [string, Mod[]] => [c.id, categoryMods(c.id)]));
  cached = { author, data, mods };
  return mods;
}

/** A row's mod back from its key: the author's list first, any catalog mod after (an update draft
 *  outlives a change of the picked author). */
function modOf(key: string): Mod | null {
  const at = key.indexOf('/');
  const category = key.slice(0, at);
  const name = key.slice(at + 1);
  return authorsMods(m.author).find((x) => x._cat === category && x.name === name)
    || (() => { const hit = findModByName(category, name); return hit && hit._cat === category ? hit : null; })();
}

function options(categories: string[]): Options {
  const c = catalogConstants() as Record<string, unknown>;
  const groups = (catalogData()?.mods?.modsData || {}) as Record<string, CategoryData | undefined>;
  const tags: Record<string, Record<string, string>> = {};
  const slotTags: Record<string, string[]> = {};
  const known = (c.TAG_CONFIGS || {}) as Record<string, { map?: Record<string, string> } | undefined>;
  for (const id of categories) {
    const map = known[id]?.map;
    if (!map) continue;
    tags[id] = map;
    slotTags[id] = ((c.slotTags as Record<string, string[]> | undefined)?.[id] || Object.keys(map).filter((k) => !SLOT_EXCLUDE.has(k)));
  }
  const subcats: Record<string, { value: string; label: string }[]> = {};
  for (const id of categories) {
    const data = groups[id];
    if (!data || Array.isArray(data) || !Array.isArray(data.groups)) continue;
    subcats[id] = data.groups.filter((g) => g && g.id).map((g) => ({ value: String(g.id), label: String(g.name || g.id) }))
      .sort((a, b) => a.label.localeCompare(b.label));
  }
  return {
    heroes: Array.isArray(c.HEROES_LIST) ? c.HEROES_LIST.map(String) : [],
    subcats,
    tags,
    slotTags,
    videoCats: VIDEO_CATS.filter((id) => categories.includes(id)),
    authors: Object.keys((c.MOD_AUTHOR || {}) as Record<string, string>).sort((a, b) => a.localeCompare(b)),
    sources: Object.keys((c.MOD_SOURCES || {}) as Record<string, string>).sort((a, b) => a.localeCompare(b)),
  };
}

let open = false;
let m: Rest = {
  drafts: [], open: null, busy: false, consent: { accepted: false, version: '', at: null }, uploader: false, rulesSeen: false,
  historyOpen: false, historyItems: [], historyLoading: false, historyError: '', tab: 'drafts', author: '', filter: NO_FILTER, signingIn: false,
};
sharesOverlay(() => { open = false; });

function draw(): void {
  if (!open) return;
  // the catalog's own categories when it is loaded, so one it added since is offered too
  const listed = Object.keys(catalogData()?.mods?.modsData || {});
  const sections = listed.length ? railSections(listed) : RAIL_SECTIONS;
  const categories = sections.flatMap(([, ids]) => ids).filter((id) => !NOT_MODS.has(id)).map((id) => ({ value: id, label: catName(id) }));
  const draft = m.drafts.find((d) => d.id === m.open);
  const acc = state.settings?.account;
  const target = draft?.replaces ? modOf(`${draft.replaces.category}/${draft.replaces.name}`) : null;
  showCreatorModal({
    ...m, categories, heroCats: HERO_CATS, ...options(categories.map((x) => x.value)),
    published: catalogLoaded() ? authorsMods(m.author).map(published) : null,
    target: target ? published(target) : null,
    replacedPreviews: Object.fromEntries(m.drafts.filter((d) => d.replaces)
      .map((d) => { const mod = modOf(`${d.replaces!.category}/${d.replaces!.name}`); return [d.id, mod ? published(mod).preview : null]; })),
    account: acc ? { username: acc.username, avatar: acc.avatar || null, frame: acc.frame || null, label: acc.label || null } : null,
    discord: !!state.settings?.discordConfigured,
    hasAuthors: myAuthors(acc).length > 0,
  }, {
    close: closeOverlay,
    create: () => void create(),
    open: (id) => { m = { ...m, open: id }; draw(); },
    change: (id, fields) => void change(id, fields),
    attach: (id, style, kind) => void attach(id, style, kind),
    remove: (id) => void remove(id),
    export: (id) => void exportDraft(id),
    upload: (id) => void uploadDraft(id),
    acceptTerms: () => void acceptTerms(),
    dismissRules: () => { markRulesSeen(); m = { ...m, rulesSeen: true }; draw(); },
    showHistory: () => void loadHistory(true),
    hideHistory: () => { m = { ...m, historyOpen: false }; draw(); },
    history: () => void loadHistory(false),
    tab: (tab: CreatorTab) => { m = { ...m, tab }; draw(); },
    setAuthor,
    signIn: () => void signIn(),
    setFilter: (patch) => { m = { ...m, filter: { ...m.filter, ...patch } }; draw(); },
    startUpdate: (key) => void startUpdate(key),
    openInCatalog,
    profile: () => { closeOverlay(); void switchView('profile'); },
  });
}

/** The title bar's sign-in (shell/titlebar.ts), from here: the rest of the window hears of it
 *  through 'mm:account', and so does this window, below. */
async function signIn(): Promise<void> {
  m = { ...m, signingIn: true };
  draw();
  toast(L`Открыл Discord в браузере — подтверди вход там`, 'ok', 6000);
  const r = await window.api.account.signIn();
  if (r.error) toast(r.error, 'error', 7000);
  else toast(L`Привет, ${r.account.username}`);
  state.settings = await window.api.settings.get();
  m = { ...m, signingIn: false };
  document.dispatchEvent(new Event('mm:account'));
}

/** The author the window starts on for whoever is signed in now. */
function defaultAuthor(): string {
  const listed = catalogLoaded() ? options([]).authors : [];
  return startingAuthor(localStorage.getItem(AUTHOR_KEY), myAuthors(state.settings?.account)[0] || state.settings?.account?.username, listed);
}

// signed in or out here, in the title bar or anywhere else: the head follows, and an author not
// picked yet is the new account's when the catalog knows it
document.addEventListener('mm:account', () => {
  if (!open) return;
  if (!m.author) {
    const author = defaultAuthor();
    if (author) m = { ...m, author, filter: NO_FILTER };
  }
  draw();
});

function setAuthor(name: string): void {
  if (name) localStorage.setItem(AUTHOR_KEY, name);
  else localStorage.removeItem(AUTHOR_KEY);
  // another author's mods: what was typed into the search was about the last one's
  m = { ...m, author: name, filter: NO_FILTER };
  draw();
}

/** An update of a mod already in the catalog: the draft started for it before, or a new one with
 *  what the catalog knows about the mod already filled in, so only the VPK and the picture are left. */
async function startUpdate(key: string): Promise<void> {
  const mod = modOf(key);
  if (!mod) { toast(L`Этого мода больше нет в каталоге`, 'error'); return; }
  const category = mod._cat || '';
  const started = updateDraftOf(m.drafts, { name: mod.name, category });
  if (started) { m = { ...m, open: started.id }; draw(); return; }
  const tags = Object.fromEntries(Object.entries(mod.tags || {}).filter(([, on]) => on).map(([k]) => [k, true]));
  const hero = HERO_CATS.includes(category) ? heroOf(mod.name) : '';
  m = { ...m, busy: true };
  draw();
  // an update sends no author (creator_upload.rs upload_form), so the credits are skipped rather
  // than asked for; the name and the category are the catalog's, and replaces is what makes it an update
  const r = await window.api.creator.save(null, {
    name: mod.name, category, hero, tags, authorMode: 'skip',
    ...(mod._groupId ? { subcategory: String(mod._groupId) } : {}),
    replaces: { category, name: mod.name },
  });
  m = { ...m, busy: false };
  if (r.error) { toast(r.error, 'error'); draw(); return; }
  put(r.draft);
  m = { ...m, open: r.draft.id };
  draw();
}

/** The mod's own window in the catalog, which takes the overlay over from this one. */
function openInCatalog(key: string): void {
  const mod = modOf(key);
  if (!mod) { toast(L`Этого мода больше нет в каталоге`, 'error'); return; }
  // the row is gone the moment the mod's window draws over this one, so it grows from the middle
  openModWindow(mod._cat || '', mod, null);
}

/** Ask the catalog what became of the submissions; the panel shows loading, then the answer. */
async function loadHistory(show: boolean): Promise<void> {
  m = { ...m, ...(show ? { historyOpen: true } : {}), historyLoading: true, historyError: '' };
  draw();
  const r = await window.api.creator.history();
  m = { ...m, historyLoading: false, historyItems: r.error ? [] : r.items || [], historyError: r.error || '' };
  draw();
}

const put = (d: CreatorDraft) => { m = { ...m, drafts: [d, ...m.drafts.filter((x) => x.id !== d.id)] }; };

/** The window, on the list of drafts, or on one of them. */
export async function openCreator(from: Element | null, draftId: string | null = null): Promise<void> {
  const r = await window.api.creator.list();
  if (r.error) { toast(r.error, 'error'); return; }
  takeOverlay();
  open = true;
  const author = defaultAuthor();
  m = {
    drafts: r.drafts, open: r.drafts.some((d) => d.id === draftId) ? draftId : null, busy: false, consent: r.consent, uploader: r.uploader, rulesSeen: rulesSeen(),
    historyOpen: false, historyItems: [], historyLoading: false, historyError: '',
    // the author's mods first when there are any, as that is what an author comes back for
    tab: authorsMods(author).length ? 'mods' : 'drafts', author, filter: author === m.author ? m.filter : NO_FILTER, signingIn: false,
  };
  openOverlay(draw, from);
  // what became of the updates already sent, for the rows' chips; offline it just stays empty.
  // Asked without a key too: the history also comes from the author names the account confirmed
  void loadHistory(false);
}

/** The terms are formal: the app records the agreement through its own API, as the site's dialog does. */
async function acceptTerms(): Promise<void> {
  m = { ...m, busy: true };
  draw();
  const r = await window.api.creator.accept();
  m = { ...m, busy: false, ...(r.consent ? { consent: r.consent } : {}) };
  if (r.error) toast(r.error, 'error');
  draw();
}

async function create(): Promise<void> {
  // the author named in the window's head, or who signed in; credited as the catalog's own author
  // when it knows the name, as a new one when it does not
  const listed = catalogLoaded() ? options([]).authors : [];
  const r = await window.api.creator.save(null, draftAuthor(m.author || state.settings?.account?.username || '', listed));
  if (r.error) { toast(r.error, 'error'); return; }
  put(r.draft);
  m = { ...m, open: r.draft.id };
  draw();
}

async function change(id: string, fields: Parameters<typeof window.api.creator.save>[1]): Promise<void> {
  const d = m.drafts.find((x) => x.id === id);
  const category = fields.category ?? d?.category ?? '';
  const hero = fields.hero ?? d?.hero ?? '';
  // the name is held to the catalog's rules the moment it is saved: title case, Latin only,
  // the room the hero allows, and the hero's own name in a hero's mod
  if (fields.name !== undefined) fields = { ...fields, name: nameFor(fields.name, hero, HERO_CATS.includes(category)) };
  // a new hero replaces the one the name already carries, or joins it at the front
  if (fields.hero && d && HERO_CATS.includes(category)) {
    const heroes = (catalogConstants().HEROES_LIST as string[] | undefined) || [];
    const swapped = d.name ? swapHero(d.name, fields.hero, heroes) : null;
    if (swapped !== null) fields = { ...fields, name: nameFor(swapped, fields.hero, true) };
    else if (fields.name === undefined) fields = { ...fields, name: ensureHero(d.name, fields.hero) };
  }
  const r = await window.api.creator.save(id, fields);
  if (r.error) { toast(r.error, 'error'); return; }
  put(r.draft);
  draw();
}

async function attach(id: string, style: number, kind: 'vpk' | 'picture'): Promise<void> {
  m = { ...m, busy: true };
  draw();
  const r = await window.api.creator.attach(id, style, kind);
  m = { ...m, busy: false };
  if (r.error) toast(r.error, 'error', 7000);
  else if (r.draft) put(r.draft);
  draw();
}

async function remove(id: string): Promise<void> {
  const d = m.drafts.find((x) => x.id === id);
  if (!await confirmDialog(L`Удалить черновик «${d?.name || L`Без названия`}»?`)) return;
  const r = await window.api.creator.remove(id);
  if (r.error) { toast(r.error, 'error'); return; }
  m = { ...m, drafts: m.drafts.filter((x) => x.id !== id), open: null };
  draw();
}

async function exportDraft(id: string): Promise<void> {
  m = { ...m, busy: true };
  draw();
  const r = await window.api.creator.export(id);
  m = { ...m, busy: false };
  draw();
  if (r.error) toast(r.error, 'error', 8000);
  else if (!r.cancelled) toast(L`Архив сохранён · ${fmtMB(r.size || 0)} МБ`);
}

async function uploadDraft(id: string): Promise<void> {
  m = { ...m, busy: true };
  draw();
  const update = !!m.drafts.find((x) => x.id === id)?.replaces;
  const r = await window.api.creator.upload(id);
  if (r.error) {
    m = { ...m, busy: false };
    draw();
    toast(r.error, 'error', 10000);
    return;
  }
  // The catalog has it now, so the local copy has done its job: delete the draft itself, not
  // just its row, or it comes back the next time the window opens. A failed delete leaves the
  // draft in the list, since it is still on disk.
  const gone = await window.api.creator.remove(id);
  m = {
    ...m,
    busy: false,
    ...(gone.error ? {} : { drafts: m.drafts.filter((x) => x.id !== id), open: m.open === id ? null : m.open }),
  };
  draw();
  toast(update ? L`Обновление отправлено на модерацию` : L`Мод отправлен на модерацию`);
  // the row of the mod gets its "on moderation" chip from the catalog's own record
  void loadHistory(false);
  if (r.url) void window.api.misc.openExternal(r.url);
  if (gone.error) toast(L`Мод отправлен, но черновик не удалился: ${gone.error}`, 'error', 10000);
}
