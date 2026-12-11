/* The catalog's screens as catalog/screen/Screen.tsx draws them: the favourites, the home page,
 * the search results, one category, one slot of free looks. Each works out its model and hands it
 * over inside paint(), so a view transition captures the new screen whole. */
import { arcanaLeads } from './arcana.ts';
import { mapLookLead } from './map-looks.ts';
import { soundLead } from './sounds.ts';
import { backgroundLead } from './background.ts';
import { hudLead } from './hud.ts';
import { cursorLead } from './cursor.ts';
import { rankLead } from './rank.ts';
import { decorLead } from './decor.ts';
import { toolsForSearch } from '../../catalog/screen/tool-search.ts';
import { RAW_BASE, COSMETIC_PREFIX, cosmeticMeta } from '../../core/constants.ts';
import { tileSized } from '../../ui/media.ts';
import { state } from '../../core/store.ts';
import { pickedIn, firstCosmeticSlots } from '../../core/installed.ts';
import { catName, catIcon } from '../../core/categories.ts';
import { isAdult, adultShown } from '../../core/adult.ts';
import { plural } from '../../ui/format.ts';
import { heroName, catalogMatchesSearch } from '../../ui/hero-name.ts';
import { paint } from '../../ui/transitions.ts';
import { heroOf, heroMatches, heroGridWanted, heroTiles, heroLayout } from '../hero-grid.ts';
import { renderItemCosmeticHub } from '../item-hub.ts';
import { canBeInstalled } from '../../catalog/mods.ts';
import { collectTags, collectGroups } from '../../catalog/tags.ts';
import { narrowed as filtersNarrowed } from '../../catalog/filters.ts';
import { favKey } from '../../catalog/favorites.ts';
import { recentStrip } from '../../catalog/recent.ts';
import { isInstalled } from '../../catalog/looks.ts';
import { catalogConstants, catalogData } from '../../catalog/data.ts';
import { showScreen } from '../../catalog/screen/root.tsx';
import type { ScreenActions, ToolbarModel } from '../../catalog/screen/model.ts';
import type { CosmeticItem } from '../../catalog/cosmetic/CosmeticCard.tsx';
import { slotLooks } from '../../catalog/cosmetic/slot-looks.ts';
import { tableOn } from '../../ui/game-files.ts';
import type { Mod } from '../../catalog/types.ts';
import { authorMods } from '../../catalog/author-mods.ts';
import { downloadsOf, formatCount } from '../../core/download-counts.ts';
import { applyFilters, authorsOf, categoryMods, collectSlots, cosmeticFavValue, favoriteCosmetics, favoriteMods, filterCosmetics,
  isGroupedCategory, isItemCosmeticSlot, searchCosmetics, tagLabel, visibleCategories, type Look } from './lists.ts';
import { view } from './state.ts';

const NOTHING = () => L`Ничего не найдено — сбрось фильтры`;

/** Looks as the cards draw them (catalog/cosmetic/CosmeticCard.tsx). */
const cosmeticItems = (list: Look[], withCat = false): CosmeticItem[] => list.map(({ slot, o }) => ({
  slot,
  id: o.id,
  name: o.name,
  favKey: favKey(COSMETIC_PREFIX + slot, cosmeticFavValue(slot, o)),
  picked: pickedIn(slot)?.itemId === o.id,
  fallbackIcon: cosmeticMeta(slot).icon,
  catName: withCat ? catName(COSMETIC_PREFIX + slot) : undefined,
  muted: !isItemCosmeticSlot(slot) && !tableOn(),
}));

export async function renderFavorites(actions: ScreenActions): Promise<void> {
  const all = favoriteMods();
  const mods = applyFilters(all);
  // starred looks live in the same list, kept in their own section: they install a slot of
  // the game's own schema rather than a file, so mixing them into the mod grid would lie
  const cosAll = favoriteCosmetics();
  const cos = filterCosmetics(cosAll);
  const installable = all.some(canBeInstalled) || cosAll.length > 0;
  const empty = !all.length && !cosAll.length;

  await paint(() => showScreen({
    kind: 'list',
    key: 'favorites',
    title: L`Избранное`,
    accent: searchAccent(),
    toolbar: empty ? null : toolbarModel(mods.length + cos.length, { installable, fav: false, all }),
    note: empty ? L`Здесь пусто — жми на сердечко у мода в каталоге` : undefined,
    mods: all.length ? { heading: cosAll.length > 0, mods, withCat: true, emptyText: NOTHING() } : null,
    cosmetics: cosAll.length ? { items: cosmeticItems(cos, true), emptyText: NOTHING() } : null,
  }, actions));
}

/** The catalog's own list of what arrived lately, newest first, as mods the app knows. */
export function recentMods(): Mod[] {
  return (catalogData()?.mods?.recentlyAddedMods || [])
    .map((r) => {
      const hit = state.modIndex.get(r.name.toLowerCase());
      return hit ? { ...hit.mod, _cat: hit.categoryId } as Mod : null;
    })
    .filter((m): m is Mod => Boolean(m && (adultShown() || !isAdult(m))));
}

export async function renderHome(actions: ScreenActions): Promise<void> {
  const { strip: recent, total: recentTotal } = recentStrip(recentMods());
  const tiles = visibleCategories().map((c) => ({
    id: c.id,
    name: catName(c.id),
    preview: tileSized(c.preview ? `${RAW_BASE}/assets/previews/categories/${encodeURIComponent(c.preview)}` : null),
  }));
  await paint(() => showScreen({ kind: 'home', recent, recentTotal, tiles }, actions));
}

/* One author's mods from every category (catalog/author-mods.ts), with what they add up to: the
 * count and the downloads, the two numbers an author and a fan both ask about. */
export async function renderAuthor(name: string, actions: ScreenActions): Promise<void> {
  const all = authorMods(name, visibleCategories().map((c): [string, Mod[]] => [c.id, categoryMods(c.id)]));
  const mods = applyFilters(all);
  const downloads = all.reduce((n, m) => n + downloadsOf(m._cat || '', m), 0);
  const stats = [`${all.length} ${plural(all.length, 'мод', 'мода', 'модов')}`];
  if (downloads > 0) stats.push(L`Скачиваний: ${formatCount(downloads)}`);
  await paint(() => showScreen({
    kind: 'list',
    key: `author:${name}`,
    title: name,
    back: 'home',
    accent: searchAccent(),
    toolbar: all.length ? toolbarModel(mods.length, { installable: all.some(canBeInstalled), all }) : null,
    meta: all.length ? stats.join(' · ') : undefined,
    follow: name,
    note: all.length ? undefined : L`В каталоге нет модов этого автора`,
    mods: all.length ? { heading: false, mods, withCat: true, emptyText: NOTHING() } : null,
    cosmetics: null,
  }, actions));
}

/* Everything the catalog lists as recently added, as a grid with the toolbar: the strip on the
 * front page stops at twelve, and the list runs to a couple of hundred (issue #292). */
export async function renderRecent(actions: ScreenActions): Promise<void> {
  const all = recentMods();
  const mods = applyFilters(all);
  await paint(() => showScreen({
    kind: 'list',
    key: 'recent',
    title: L`Недавно добавленные`,
    back: 'home',
    accent: searchAccent(),
    toolbar: toolbarModel(mods.length, { installable: all.some(canBeInstalled), all }),
    mods: { heading: false, mods, withCat: true, emptyText: NOTHING() },
    cosmetics: null,
  }, actions));
}

// how many looks a search shows before it just says how many more there are: a query like
// "loading" matches a couple of thousand of them
const COS_SEARCH_LIMIT = 120;

export async function renderSearchResults(actions: ScreenActions): Promise<void> {
  const q = state.search.trim().toLowerCase();
  let mods: Mod[] = [];
  for (const c of visibleCategories()) {
    for (const m of categoryMods(c.id)) {
      if (m.name && catalogMatchesSearch(m.name, q)) mods.push({ ...m, _cat: c.id });
    }
  }
  // the search reaches the free cosmetics too, in their own section below the mods
  const cosAll = searchCosmetics(q);
  // whether the "Установленные" chip makes sense at all - decided before filtering, or the chip
  // would vanish once it filtered everything out and could never be undone
  const installable = mods.some(canBeInstalled) || cosAll.length > 0;
  const all = mods;
  mods = applyFilters(mods);
  const cos = filterCosmetics(cosAll);
  const shownCos = cos.slice(0, COS_SEARCH_LIMIT);

  // weather, a background or a mod of one's own: the tool that does it, above whatever mods the
  // word also names. Not when the toolbar narrows to installed or starred mods: a tool is neither
  const f = view.filters;
  const tools = f.favOnly || f.installedOnly ? [] : toolsForSearch(q);
  const leads = {
    decorLead: tools.includes('map') ? decorLead('terrains') : null,
    backgroundLead: tools.includes('background') ? backgroundLead('backgrounds') : null,
    creatorLead: tools.includes('creator'),
  };
  const anyTool = tools.length > 0;

  await paint(() => showScreen({
    kind: 'list',
    key: 'search',
    title: L`Поиск:`,
    accent: state.search.trim(),
    toolbar: toolbarModel(mods.length + cos.length + Number(!!leads.decorLead) + Number(!!leads.backgroundLead) + Number(leads.creatorLead), { installable, all }),
    note: !mods.length && !cos.length && !anyTool ? L`Ничего не найдено` : undefined,
    ...leads,
    mods: mods.length || anyTool ? { heading: cos.length > 0, mods, withCat: true } : null,
    cosmetics: cos.length ? {
      items: cosmeticItems(shownCos, true),
      more: cos.length > shownCos.length ? L`…и ещё ${cos.length - shownCos.length} — уточни запрос` : undefined,
    } : null,
  }, actions));
}

export async function renderCategory(categoryId: string, actions: ScreenActions): Promise<void> {
  const f = view.filters;
  const all = categoryMods(categoryId).map((m) => ({ ...m, _cat: categoryId }));
  // the one category the catalog leaves flat, and the only one where the eye is looking for
  // a hero rather than reading 463 names in a row
  const byHero = categoryId === 'heroes';
  if (byHero) for (const m of all) m._group = heroOf(m.name);
  const tags = collectTags(all);
  const slots = collectSlots(all, categoryId);
  // hero dropdowns are long enough that catalog order is useless - sort them A-Z
  const groups = isGroupedCategory(categoryId) ? collectGroups(all) : [];
  if (categoryId === 'hero-items') groups.sort((a, b) => a.localeCompare(b));
  const heroes = byHero
    ? (catalogConstants().HEROES_LIST || [])
      .filter((h) => all.some((m) => heroMatches(h, m.name)))
      .sort((a, b) => a.localeCompare(b))
    : [];
  const mods = applyFilters(all, categoryId);
  const installable = all.some(canBeInstalled);
  const toolbar = toolbarModel(mods.length, { tags, slots, groups, heroes, categoryId, installable, all });
  if (byHero && heroGridWanted(f)) {
    // every hero: the grid is for finding one, the list's filters narrow the list
    const tiles = await heroTiles(all, (cat: string, m: object) => isInstalled(cat, m as Mod));
    await paint(() => showScreen({ kind: 'heroes', key: `cat:${categoryId}:heroes`, title: catName(categoryId), toolbar, tiles }, actions));
    return;
  }

  // Picking one hero out of the dropdown already answers the question the headings answer,
  // so the grid stops repeating it.
  const grouped = (isGroupedCategory(categoryId) || byHero) && !f.group && !f.hero && f.sort === 'default';
  // hero groups are ours rather than the catalog's, so the order is ours to make: A-Z, with
  // the mod that names no hero at the end rather than in the middle of the alphabet
  if (grouped && byHero) mods.sort((a, b) => (a._group ? 0 : 1) - (b._group ? 0 : 1) || String(a._group).localeCompare(String(b._group)));

  // the arcanas the app builds itself lead the tools, unless the toolbar narrows them away
  const lead = categoryId === 'tools' && !f.favOnly ? await arcanaLeads() : null;
  const mapLead = !f.favOnly ? await mapLookLead(categoryId) : null;
  const soundCard = !f.favOnly ? soundLead(categoryId) : null;
  const backgroundCard = !f.favOnly ? backgroundLead(categoryId) : null;
  const hudCard = !f.favOnly ? hudLead(categoryId) : null;
  const cursorCard = !f.favOnly ? cursorLead(categoryId) : null;
  const rankCard = !f.favOnly ? rankLead(categoryId) : null;
  const decorCard = !f.favOnly ? decorLead(categoryId) : null;
  await paint(() => showScreen({
    kind: 'list',
    key: `cat:${categoryId}`,
    title: (byHero && heroName(f.hero)) || catName(categoryId),
    accent: searchAccent(),
    back: byHero && f.hero ? 'heroes' : undefined,
    toolbar,
    lead: lead?.filter((a) => !f.installedOnly || a.installed) ?? null,
    mapLead: mapLead && (!f.installedOnly || mapLead.installed) ? mapLead : null,
    soundLead: soundCard && (!f.installedOnly || soundCard.installed) ? soundCard : null,
    backgroundLead: backgroundCard && (!f.installedOnly || backgroundCard.installed) ? backgroundCard : null,
    hudLead: hudCard && (!f.installedOnly || hudCard.changed !== null) ? hudCard : null,
    cursorLead: cursorCard && (!f.installedOnly || cursorCard.installed) ? cursorCard : null,
    rankLead: rankCard && (!f.installedOnly || rankCard.installed) ? rankCard : null,
    decorLead: decorCard && (!f.installedOnly || decorCard.installed) ? decorCard : null,
    mods: { heading: false, mods, grouped, emptyText: NOTHING() },
    cosmetics: null,
  }, actions));
}

export async function renderCosmeticCategory(slot: string, actions: ScreenActions): Promise<void> {
  if (slot === 'items') return renderItemCosmeticHub();
  const meta = cosmeticMeta(slot);
  const waiting = (note: string) => paint(() => showScreen(
    { kind: 'list', key: `cos:${slot}:note`, title: tr(meta.label), toolbar: null, note, mods: null, cosmetics: null }, actions));
  // said only while the schema is still being read: shown on every typed letter, the note took the
  // slot's screen away and the search box lost its focus after one character
  if (!state.cosmeticSlots) await waiting(L`Читаем схему игры…`);
  await firstCosmeticSlots();
  if (state.activeCategory !== COSMETIC_PREFIX + slot) return; // moved on while reading

  const data = (state.cosmeticSlots || []).find((s) => s.slot === slot);
  if (!data) {
    await waiting(L`Схема игры не прочиталась — проверь путь к Dota 2 в настройках.`);
    return;
  }

  const f = view.filters;
  const q = view.cosSearch.trim().toLowerCase();
  const list = slotLooks(slot, data.options, q, filterCosmetics);
  // same rule as the mod grid: a number only once the list in front of you is a subset
  const narrow = Boolean(view.cosSearch.trim() || f.installedOnly || f.favOnly);
  await paint(() => showScreen({
    kind: 'cosmetics',
    key: `cos:${slot}`,
    title: tr(meta.label),
    sort: f.sort,
    search: view.cosSearch,
    installedOnly: f.installedOnly,
    favOnly: f.favOnly,
    count: narrow ? `${list.length} ${plural(list.length, 'результат', 'результата', 'результатов')}` : '',
    items: cosmeticItems(list),
  }, actions));
}

// ---------- the toolbar (catalog/screen/Toolbar.tsx) ----------

const GROUP_LABEL: Record<string, string> = {
  'hero-items': 'Все герои', 'item-effects': 'Все предметы', creeps: 'Все крипы', towers: 'Все башни', 'creep-deny': 'Все типы',
};

// Is the list in front of you shorter than the category itself? That, and only that, is when
// a number of results is worth printing: it answers "did that chip do anything". Sorting is
// not narrowing - the same mods come back in another order - so it does not count.
// An author remembered from another category and with nothing here is set aside, and narrows nothing.
const narrowed = (author: string) => filtersNarrowed({ ...view.filters, author }) || Boolean(state.search.trim());

/** The search a list is narrowed by, beside its title. */
const searchAccent = () => state.search.trim() || undefined;

interface ToolbarParts {
  tags?: string[]; slots?: string[]; groups?: string[]; heroes?: string[];
  categoryId?: string | null; installable?: boolean; fav?: boolean;
  /** the list before the toolbar narrows it, for its authors */
  all?: Mod[];
}

function toolbarModel(resultCount: number,
  { tags = [], slots = [], groups = [], heroes = [], categoryId = null, installable = true, fav = true, all = [] }: ToolbarParts): ToolbarModel {
  const f = view.filters;
  const { authors, author } = authorsOf(all);
  return {
    resultCount,
    showCount: narrowed(author),
    sort: f.sort,
    authors: authors.map((a) => ({ value: a.name, label: `${a.name} (${a.count})` })),
    author,
    heroes,
    hero: f.hero,
    groups,
    group: f.group,
    groupLabel: tr(GROUP_LABEL[categoryId || ''] || 'Все группы'),
    groupIcon: categoryId === 'hero-items' ? 'person' : (categoryId && catIcon(categoryId)) || 'group',
    slots: slots.map((s) => ({ id: s, label: tagLabel(categoryId, s) })),
    slot: f.slot,
    installable,
    installedOnly: f.installedOnly,
    fav,
    favOnly: f.favOnly,
    tags: tags.map((t) => ({ id: t, label: tagLabel(categoryId, t), on: f.tags.has(t) })),
    layout: categoryId === 'heroes' ? heroLayout() : null,
  };
}
