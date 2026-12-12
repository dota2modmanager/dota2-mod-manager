/* The Catalog: everything on offer, and the one screen that puts it on screen.
 *
 * This file is the screen's front: what the rail and the screen can ask for, which screen is on
 * show, and the banners over it. Its parts live beside it in views/catalog/: the data it reads
 * (lists.ts), the screens (screens.ts), the overlay its windows share (overlay.ts), a mod's window
 * (mod-window.ts), installing (install.ts) and the free looks (cosmetics.ts). What they draw with
 * is catalog/, in React. */
import { $ } from '../core/dom.ts';
import { COSMETIC_PREFIX } from '../core/constants.ts';
import { railSections } from '../catalog/rail-sections.ts';
import { state } from '../core/store.ts';
import { tableOn } from '../ui/game-files.ts';
import { registerView, switchView, catalogOnShow } from '../core/router.ts';
import { ITEMS_HOME, enterSection, sectionOnShow } from './catalog/sections.ts';
import { setChoosing } from '../shell/match-state.ts';
import { pickedIn } from '../core/installed.ts';
import { catName, catIcon } from '../core/categories.ts';
import { toast } from '../ui/toast.ts';
import { paint } from '../ui/transitions.ts';
import { refreshSidebarStatus } from '../ui/statusbar.ts';
import { refreshNotices, noticeBannerHtml, bindNotice } from '../ui/notice.ts';
import { bindItemBuilder } from './item-builder.ts';
import { openItemHeroModal } from './item-hero.ts';
import { itemRailEntry } from './item-hub.ts';
import { setHeroLayout } from './hero-grid.ts';
import { showScreen } from '../catalog/screen/root.tsx';
import type { ScreenActions } from '../catalog/screen/model.ts';
import { renderRail as drawRail, type RailModel } from '../catalog/rail/Rail.tsx';
import { bannerLayer } from '../catalog/layers.ts';
import { categoryNote } from '../catalog/category-note.ts';
import { catalogConstants } from '../catalog/data.ts';
import type { Mod } from '../catalog/types.ts';
import { pickStyle } from '../catalog/looks.ts';
import type { ModLink } from '../api/content.ts';
import { buildModIndex, categoryMods, cosmeticSlotList, favoriteCosmetics, favoriteMods, findLinkedMod, isItemCosmeticSlot, visibleCategories } from './catalog/lists.ts';
import { renderAuthor, renderCategory, renderCosmeticCategory, renderFavorites, renderHome, renderRecent, renderSearchResults } from './catalog/screens.ts';
import { AUTHOR_PREFIX } from '../catalog/author-mods.ts';
import { openModWindow } from './catalog/mod-window.ts';
import { afterCosmeticPick, openCosmeticWindow, pickCosmetic } from './catalog/cosmetics.ts';
import { openArcanaWindow } from './catalog/arcana.ts';
import { openMapLooks } from './catalog/map-looks.ts';
import { openSounds } from './catalog/sounds.ts';
import { openBackground } from './catalog/background.ts';
import { openHud } from './catalog/hud.ts';
import { openCursor } from './catalog/cursor.ts';
import { openRank } from './catalog/rank.ts';
import { openDecor } from './catalog/decor.ts';
import { openCreator } from './creator.ts';
import { openPerson } from './person.ts';
import { remember, screen, startFilters, view } from './catalog/state.ts';
import { onDownloadCounts } from '../core/download-counts.ts';
import { tellFollowNews } from '../catalog/follow-news.ts';

// one pane, two tabs (views/catalog/sections.ts)
registerView('catalog', () => { enterSection('catalog'); return renderCatalog(); });
registerView('items', () => { enterSection('items'); return renderCatalog(); });

// ---------- the rail (catalog/rail/Rail.tsx) ----------

function railModel(): RailModel {
  return sectionOnShow() === 'items' ? itemsRail() : catalogRail();
}

function catalogRail(): RailModel {
  const cats = new Set(visibleCategories().map((c) => c.id));
  const favCount = favoriteMods().length + favoriteCosmetics().length;
  const sections: RailModel['sections'] = [{ label: null, items: [
    { id: 'all', icon: 'apps', name: L`Все категории` },
    { id: 'favorites', icon: 'favorite', name: L`Избранное`, count: favCount, fav: true },
  ] }];
  for (const [label, ids] of railSections(cats)) {
    sections.push({ key: label, label: tr(label), items: ids.map((id) => ({ id, icon: catIcon(id), name: catName(id) })) });
  }
  return { active: state.activeCategory, sections };
}

/* Items: the builder first, it is what most people come here for, then the standard slots whose
 * look the game lets you change (weather, terrain, couriers, wards...). Shown before the game's
 * table is read too, so the tab is never an empty column. */
function itemsRail(): RailModel {
  // the builder is there once the game's table has items to build from (a stub table has none)
  const entry = itemRailEntry();
  const sections: RailModel['sections'] = entry ? [{ label: null, items: [{ ...entry, name: L`Конструктор героев` }] }] : [];
  const looks = cosmeticSlotList()
    .filter((x) => !isItemCosmeticSlot(x.slot)) // the builder's slots have one entry of their own
    .map((s) => {
      const id = COSMETIC_PREFIX + s.slot;
      return { id, icon: catIcon(id), name: catName(id), dot: Boolean(pickedIn(s.slot)), muted: !tableOn() };
    });
  if (looks.length) sections.push({ label: L`Виды из игры`, items: looks });
  return { active: state.activeCategory, sections };
}

// The search in the title bar stays: in a category it narrows that category, and "All categories"
// shows what it finds everywhere (renderCatalog). It used to be cleared here, and a search could not
// be carried from one category to the next.
function pickCategory(id: string): Promise<void> {
  state.activeCategory = id;
  view.filters = startFilters();
  view.cosSearch = '';
  return renderCatalog();
}

function renderRail(): void {
  drawRail($('#catRail'), railModel(), pickCategory);
}

// ---------- the screen (catalog/screen/) ----------

/** What the screen can ask for (catalog/screen/model.ts, ScreenActions). */
const actions: ScreenActions = {
  openCategory: async (id) => {
    state.activeCategory = id;
    view.filters = startFilters();
    await renderCatalog(); // the grid has to exist before it can be scrolled to the top
    $('#main').scrollTop = 0;
  },
  openRecent: () => void actions.openCategory('recent'),
  filter: (patch) => {
    Object.assign(view.filters, patch);
    remember(patch);
    renderCatalog();
  },
  resetFilters: () => {
    view.filters = { ...startFilters(), sort: view.filters.sort, author: '' };
    remember({ author: '' });
    renderCatalog();
  },
  toggleTag: (tag) => {
    const tags = view.filters.tags;
    if (tags.has(tag)) tags.delete(tag);
    else tags.add(tag);
    renderCatalog();
  },
  // the way back and the grid/list switch both end on the whole category, unpicked
  allHeroes: () => {
    view.filters.hero = '';
    renderCatalog();
  },
  layout: (v) => {
    setHeroLayout(v);
    actions.allHeroes();
  },
  pickHero: (hero) => {
    // the mods no hero claims have no entry in the hero dropdown: they sit last in the list
    if (!hero) setHeroLayout('list');
    view.filters.hero = hero;
    renderCatalog();
    $('#main')?.scrollTo({ top: 0 });
  },
  retry: () => loadCatalog(true),
  openMod: (mod: Mod, card) => openModWindow(mod._cat || '', mod, card),
  favChanged: () => {
    if (!catalogOnShow()) return;
    // in a list that IS the favourites, the card has to leave it
    if (state.activeCategory === 'favorites' || view.filters.favOnly) renderCatalog();
    else renderRail();
  },
  openCosmetic: (slot, id, card) => { void openCosmeticWindow(slot, id, card); },
  cosmeticFavChanged: () => actions.favChanged(),
  cosmeticFilter: ({ search, ...patch }) => {
    Object.assign(view.filters, patch);
    remember(patch);
    if (search !== undefined) view.cosSearch = search;
    renderCatalog();
  },
  openHero: (hero, card) => openItemHeroModal(hero, card),
  openArcana: (set, card) => void openArcanaWindow(set, card),
  openMapLooks: (kind, card) => void openMapLooks(kind, card),
  openSounds: (card) => void openSounds(card),
  openBackground: (card) => void openBackground(card),
  openHud: (card) => void openHud(card),
  openCursor: (card) => void openCursor(card),
  openRank: (card) => void openRank(card),
  openDecor: (card, kind) => void openDecor(card, kind),
  openCreator: (card) => void openCreator(card),
  openPerson,
};

async function renderCatalog(): Promise<void> {
  // picking the hero to play (match mode's "Plan to play as") is a thing of the Hero builder's grid alone
  if (state.activeCategory !== ITEMS_HOME) setChoosing(false);
  const cat = state.catalog;
  if (!cat || cat.error) {
    bannerLayer().replaceChildren();
    // paint() may run this a frame late: a "Loading" landing after the catalog drew stayed for good
    await paint(() => state.catalog === cat && showScreen(cat
      ? { kind: 'offline', offline: Boolean(cat.offline), error: String(cat.error) }
      : { kind: 'loading' }, actions));
    return;
  }

  renderRail();
  await refreshNotices();

  const active = state.activeCategory;
  // the search finds things everywhere from the front page, and narrows a category picked with it
  if (active === 'all') await (state.search.trim() ? renderSearchResults(actions) : renderHome(actions));
  else if (active === 'favorites') await renderFavorites(actions);
  else if (active === 'recent') await renderRecent(actions);
  else if (active.startsWith(AUTHOR_PREFIX)) await renderAuthor(active.slice(AUTHOR_PREFIX.length), actions);
  else if (active.startsWith(COSMETIC_PREFIX)) await renderCosmeticCategory(active.slice(COSMETIC_PREFIX.length), actions);
  else await renderCategory(active, actions);
  // the no-game banner goes on last so it ends up on top: a user with no Dota has a more
  // pressing problem than whatever the network wanted to say
  const banners = bannerLayer();
  banners.replaceChildren();
  showCategoryNote(banners, active);
  showNoticeBanner(banners);
  showNoGameBanner(banners);
}

/* The catalog maintainer's note on the category on screen (catalog/category-note.ts), quiet and
 * under any notice: it is advice about these mods, not news. Drawn from parts as text, never as
 * the note's own HTML; a link to another category opens it here. */
function showCategoryNote(banners: HTMLElement, cat: string): void {
  const parts = categoryNote(catalogConstants().categoryNotes, cat);
  if (!parts) return;
  const el = document.createElement('div');
  el.className = 'banner note';
  el.innerHTML = '<span class="ms">info</span><div class="banner-body"></div>';
  const body = el.querySelector('.banner-body') as HTMLElement;
  for (const p of parts) {
    if (p.kind === 'text') { body.append(p.text); continue; }
    if (p.kind === 'code') { const c = document.createElement('code'); c.textContent = p.text; body.append(c); continue; }
    const a = document.createElement('a');
    a.href = '#';
    a.textContent = p.text;
    a.addEventListener('click', (e) => {
      e.preventDefault();
      if (p.cat) void pickCategory(p.cat);
      else if (p.url) void window.api.misc.openExternal(p.url);
    });
    body.append(a);
  }
  banners.append(el);
}

/* A notice that arrived from the network (see ui/notice.ts). Drawn after the screen, the same way
 * the no-game banner is, so no category screen has to know about it. */
function showNoticeBanner(banners: HTMLElement): void {
  const html = noticeBannerHtml();
  if (!html) return;
  const holder = document.createElement('div');
  holder.innerHTML = html;
  banners.prepend(holder.firstElementChild as Element);
  bindNotice(banners, () => renderCatalog());
}

/* Without Dota there is a catalog and no way to install from it, and the only sign of that
 * used to be a grey line in the status bar - the news arrived as a refusal, after the click.
 * The banner says it before that, on whichever catalog screen the user is standing on, and
 * carries the two answers with it so nobody has to go looking through Settings. */
function showNoGameBanner(banners: HTMLElement): void {
  if (state.settings?.dotaPathValid) return;
  const el = document.createElement('div');
  el.className = 'banner warn';
  el.innerHTML = `
    <span class="ms">warning</span>
    <div class="banner-body"><b>${L`Dota 2 не найдена`}</b>${L` — моды ставить некуда. Проверь, что игра установлена, или укажи её папку вручную.`}</div>
    <button class="btn btn-sm" id="findDotaBtn"><span class="ms">search</span>${L`Искать снова`}</button>
    <button class="btn btn-sm btn-primary" id="pickDotaBtn"><span class="ms">folder_open</span>${L`Указать папку`}</button>`;
  banners.prepend(el);

  const settled = async (found: boolean) => {
    state.settings = await window.api.settings.get();
    await refreshSidebarStatus();
    if (found) toast(L`Dota 2 найдена — можно ставить моды`);
    renderCatalog();
  };
  $('#findDotaBtn').addEventListener('click', async () => {
    const found = await window.api.settings.detectDota();
    if (!found) { toast(L`Не нашёл автоматически — укажи папку вручную`, 'warn'); return; }
    settled(true);
  });
  $('#pickDotaBtn').addEventListener('click', async () => {
    const r = await window.api.settings.browseDota();
    if (r?.error) { toast(r.error, 'error', 6000); return; }
    if (r?.path) settled(true);
  });
}

// ---------- loading ----------

const CATALOG_MAX_AGE = 30 * 60 * 1000;
// the new mods of followed authors are told once a start, not after every refresh
let followNewsTold = false;

/** An author's page, from anywhere in the window. */
export async function openAuthorPage(name: string): Promise<void> {
  if (state.view !== 'catalog') await switchView('catalog');
  state.activeCategory = AUTHOR_PREFIX + name;
  view.filters = startFilters();
  renderCatalog();
}

export async function loadCatalog(force = false): Promise<void> {
  if (force) toast(L`Обновляю каталог…`);
  state.catalog = null;
  if (catalogOnShow()) renderCatalog();
  const cat = await window.api.catalog.load(force);
  state.catalog = cat;
  if (!cat.error) buildModIndex();
  if (catalogOnShow()) renderCatalog();
  window.dispatchEvent(new Event('mm:catalog')); // Home shows its newest mods (views/home.ts)
  if (!cat.error && !followNewsTold) {
    followNewsTold = true;
    const all = visibleCategories().flatMap((c) => categoryMods(c.id).map((m) => ({ ...m, _cat: c.id }) as Mod));
    void tellFollowNews(all, (name) => void openAuthorPage(name));
  }
  if (!cat.error && waitingLink) {
    const link = waitingLink;
    waitingLink = null;
    void openModLink(link);
  }
  // The list is on screen and it is yesterday's: say so once rather than pretend it is fresh
  // or throw the whole thing away, which is what an empty window during a GitHub outage is.
  if (cat.stale) toast(L`Каталог не обновился, показан последний загруженный`, 'warn');
  else if (force && !cat.error) toast(L`Каталог обновлён`);

  // cached catalog goes stale fast (new mods appear upstream) - refresh in the background
  if (!force && !cat.error && Date.now() - (cat.fetchedAt || 0) > CATALOG_MAX_AGE) void refreshInBackground();
}

// a load or a background refresh under way: the next check waits for it
let catalogBusy = false;

/** Fetch the catalog again behind the list on screen; true when it came. */
async function refreshInBackground(): Promise<boolean> {
  catalogBusy = true;
  try {
    const fresh = await window.api.catalog.load(true);
    if (fresh.error) return false;
    state.catalog = fresh;
    buildModIndex();
    if (catalogOnShow()) renderCatalog();
    return true;
  } catch {
    return false;
  } finally {
    catalogBusy = false;
  }
}

const CATALOG_CHECK_EVERY = 10 * 60 * 1000;

/** While the window is open, ask now and then whether GitHub's catalog moved on, and fetch it when it did. */
export function watchCatalog(): void {
  setInterval(async () => {
    if (catalogBusy) return;
    catalogBusy = true; // held across the question too, so a slow answer is not asked twice
    let changed = false;
    try {
      changed = !!(await window.api.catalog.changed()).changed;
    } catch { /* the next tick asks again */ }
    catalogBusy = false;
    if (!changed || !(await refreshInBackground())) return;
    window.dispatchEvent(new Event('mm:catalog')); // Home and the profile redraw from the new list
    toast(L`Каталог обновлён`);
  }, CATALOG_CHECK_EVERY);
}

// ---------- a d2mm://mod/ link (crates/mm-core/src/catalog/deep_links.rs) ----------

/* A link to one mod, from the site or a chat: the catalog opens on the mod's category with the
 * mod's window on top, on the look the link names. When the link is what started the app, it
 * arrives before the catalog does, so it waits for the list and opens once that is in. */
let waitingLink: ModLink | null = null;

export async function openModLink(link: ModLink | null): Promise<void> {
  if (!link) { toast(L`Эта ссылка не ведёт на мод`, 'warn'); return; }
  if (!state.catalog || state.catalog.error) { waitingLink = link; return; }
  const mod = findLinkedMod(link.cat, link.name);
  if (!mod) { toast(L`Мода «${link.name}» нет в каталоге`, 'warn', 6000); return; }
  const cat = mod._cat || link.cat;
  const look = link.style ? (mod.styles || []).findIndex((s) => s.label === link.style) : -1;
  if (look >= 0) pickStyle(cat, mod, look);
  if (state.view !== 'catalog') await switchView('catalog');
  await pickCategory(cat);
  $('#main').scrollTop = 0;
  openModWindow(cat, mod, null);
}

window.api.catalog.onModLink((link) => void openModLink(link));

// what the window's parts reach back into the screen for (views/catalog/state.ts)
screen.redraw = renderCatalog;
// a list sorted by popularity is put in order again once the numbers it sorts by arrive
onDownloadCounts(() => { if (catalogOnShow() && view.filters.sort === 'popular') void renderCatalog(); });
screen.rail = renderRail;
screen.favChanged = actions.favChanged;
// The item builder lives in views/item-builder.ts and reaches the catalog only through this.
bindItemBuilder({ pickCosmetic, afterPick: afterCosmeticPick, actions });
