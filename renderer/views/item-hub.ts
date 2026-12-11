/* The item builder's hub: every hero the game's own table lets the builder dress, with what is
 * on each. A hero opens its window (views/item-builder.ts).
 *
 * Written by h6rd (https://github.com/h6rd) in #117, developed further with TheFleece
 * (https://github.com/TheFleece).
 * Copyright (C) 2026 h6rd
 * Copyright (C) 2026 TheFleece
 * SPDX-License-Identifier: GPL-3.0-or-later
 * The additional terms in NOTICE apply: whoever carries this code keeps both names here and in
 * the credits of the program it goes into.
 */
import { state } from '../core/store.ts';
import { COSMETIC_PREFIX } from '../core/constants.ts';
import { catName, catIcon } from '../core/categories.ts';
import { pickedIn, firstCosmeticSlots } from '../core/installed.ts';
import { showScreen } from '../catalog/screen/root.tsx';
import { ATTRIBUTES, attributeRank, heroCardMeta, heroesOf } from '../catalog/builder/logic.ts';
import type { CosmeticSlot } from '../catalog/types.ts';
import type { ScreenActions, ScreenModel } from '../catalog/screen/model.ts';
import { plural } from '../ui/format.ts';
import { heroMatchesSearch } from '../ui/hero-name.ts';
import { paint } from '../ui/transitions.ts';
import { remember, view } from './catalog/state.ts';
import { afterPick, catalogActions, heroSets, itemCosmeticSlots } from './item-builder.ts';
import { confirmDialog } from '../ui/dialog.ts';
import { toast } from '../ui/toast.ts';
import { catalogOnShow, invalidateViews } from '../core/router.ts';
import { appliedIds, choosingNow, heldSlot, matchKey, matchNow, onChoosing, onMatch, setChoosing } from '../shell/match-state.ts';
import { addPlannedHero, heroIdOf, hubNarrowing } from '../catalog/builder/choose.ts';

const HUB = COSMETIC_PREFIX + 'items';

/** What the player types into the search while they pick the hero they will play: theirs is kept as it was. */
let chooseSearch = '';

// the search and "Надетые" narrow the hub in place, without reading the catalog again
const hubActions = (): ScreenActions => ({
  ...catalogActions(),
  cosmeticFilter: ({ search, installedOnly }) => {
    // while a hero is picked for match mode the player's own filters are not touched (catalog/builder/choose.ts)
    if (choosingNow()) {
      if (search !== undefined) chooseSearch = search;
      drawHub();
      return;
    }
    if (search !== undefined) view.cosSearch = search;
    if (installedOnly !== undefined) { view.filters.installedOnly = installedOnly; remember({ installedOnly }); }
    drawHub();
  },
  dressAll: () => void dressAll(),
  undressAll: () => void undressAll(),
  chooseHero: (id) => void planHero(id),
  cancelChoosing: () => setChoosing(false),
});

/** The hero picked in the grid is added to the plan (up to 5 heroes): built with Dota closed. */
async function planHero(id: string): Promise<void> {
  setChoosing(false);
  const now = matchNow();
  const current = now?.planned ? appliedIds(now) : [];
  const next = addPlannedHero(current, id);
  if (next.length === current.length) return;
  let r: { error?: string };
  try {
    r = await window.api.match.plan(next);
  } catch (err) {
    r = { error: String((err as Error)?.message || err) };
  }
  if (r.error) toast(r.error, 'error');
}

let dressing = false;

/** Every hero who wears nothing yet in their best look (crates/mm-core/src/item_builder/item_builder_worth.rs): one reading of the game's table in the core for all of them. */
async function dressAll(): Promise<void> {
  if (dressing) return;
  const ok = await confirmDialog(L`Каждый герой без надетых предметов получит лучшее, что есть в игре: набор из коллекционного сундука или редкий дроп сокровищницы, а поверх него аркану и имморталки, золотые и парами, где они есть. Кто уже что-то носит, останется как есть.`, { okLabel: L`Одеть всех`, danger: false });
  if (!ok) return;
  dressing = true;
  drawHub();
  let r: { error?: string; heroes?: number; kept?: number; arcanas?: number; immortals?: number };
  try {
    r = await window.api.cosmetics.dressAll(true);
  } catch (err) {
    r = { error: String((err as Error)?.message || err) };
  }
  dressing = false;
  const heroes = r.heroes || 0;
  const kept = r.kept || 0;
  if (r.error) toast(r.error, 'error');
  else if (!heroes) toast(L`Все герои уже одеты`);
  else {
    const worn = L`Одето героев: ${heroes}, аркан: ${r.arcanas || 0}, имморталок: ${r.immortals || 0}`;
    toast(kept ? `${worn}. ${L`Ещё ${kept} в своём`}` : worn);
  }
  if (!r.error && heroes) await afterPick();
  drawHub();
}

/** Take off what "dress all" put on; what the player picked since stays. */
async function undressAll(): Promise<void> {
  if (dressing) return;
  const ok = await confirmDialog(L`Снять предметы, которые надела кнопка «Одеть всех»? Что ты выбрал сам, останется.`, { okLabel: L`Снять`, danger: false });
  if (!ok) return;
  dressing = true;
  drawHub();
  let r: { error?: string; heroes?: number };
  try {
    r = await window.api.cosmetics.undressAll();
  } catch (err) {
    r = { error: String((err as Error)?.message || err) };
  }
  dressing = false;
  if (r.error) toast(r.error, 'error');
  else toast(L`Сняты предметы у героев: ${r.heroes || 0}`);
  if (!r.error && r.heroes) await afterPick();
  drawHub();
}

/** The groups' names, as the game's hero grid heads them. */
const GROUP_NAMES = (): string[] => [L`Сила`, L`Ловкость`, L`Интеллект`, L`Универсальные`, L`Другие`];

function hubModel(): ScreenModel {
  const choosing = choosingNow();
  const narrow = hubNarrowing(choosing, { search: view.cosSearch, installedOnly: view.filters.installedOnly }, chooseSearch);
  const q = narrow.search.trim().toLowerCase();
  const shown = heroesOf(itemCosmeticSlots(), state.heroAttrs).filter(([hero, slots]) =>
    heroMatchesSearch(hero, q) && (!narrow.installedOnly || slots.some((s) => pickedIn(s.slot))));
  const names = GROUP_NAMES();
  const groups = [...ATTRIBUTES, 'other'].map((attr, i) => ({
    attr,
    name: names[i],
    heroes: shown.filter(([, slots]) => attributeRank(slots, state.heroAttrs) === i).map(([hero, slots]) => ({
      hero,
      id: heroIdOf(slots),
      icon: heroPortraits.get(hero) || null,
      installed: slots.some((s) => pickedIn(s.slot)),
      held: slots.some((s) => pickedIn(s.slot) && heldSlot(s.slot, matchNow())),
      meta: heroCardMeta(slots, heroSets(hero), pickedIn),
    })),
  })).filter((g) => g.heroes.length);
  return {
    kind: 'builder' as const,
    title: L`Конструктор героев`,
    search: narrow.search,
    installedOnly: narrow.installedOnly,
    count: (narrow.search || narrow.installedOnly) ? `${shown.length} ${plural(shown.length, 'герой', 'героя', 'героев')}` : '',
    choosing,
    dressing,
    dressed: [...state.cosmeticPicks.values()].some((r) => r.dressedAll),
    groups,
  };
}

const drawHub = () => showScreen(hubModel(), hubActions());

/** The hub's first hero by name (Abaddon), once the item table is read; null until then. */
export const firstHubHero = (): string | null =>
  heroesOf(itemCosmeticSlots(), state.heroAttrs).map(([hero]) => hero).sort((a, b) => a.localeCompare(b))[0] || null;

const hubNote = (note: string) => paint(() => showScreen(
  { kind: 'list', key: 'cos:items:note', title: catName(HUB), toolbar: null, note, mods: null, cosmetics: null }, hubActions()));

export async function renderItemCosmeticHub(): Promise<void> {
  // said only while there is something to wait for: the game's schema, or the portraits the first time
  const waiting = !state.cosmeticSlots || heroesOf(itemCosmeticSlots()).some(([hero]) => !heroPortraits.has(hero));
  if (waiting) await hubNote(L`Читаем схему игры…`);
  await firstCosmeticSlots();
  const list = heroesOf(itemCosmeticSlots());
  await loadHeroPortraits(list);
  if (state.activeCategory !== HUB) return; // moved on while reading
  if (!list.length) { await hubNote(L`Схема игры не прочиталась — проверь путь к Dota 2 в настройках.`); return; }
  view.filters.favOnly = false;
  await paint(drawHub);
}

// A hero's portrait from hero selection, upright as the game's own grid shows them, read out of the
// installed game (crates/mm-core/src/game/game_icons.rs heroPortraits): the game keeps them as plain PNG, so this
// needs no toolchain and no network. Keyed by the label the hub shows. They used to ship inside
// the app, 132 of Valve's pictures in a GPL repository.
const heroPortraits = new Map<string, string | null>();

/** A hero's portrait by the label the hub shows, for its window's stage; null before the hub read it or when the game has none. */
export const heroPortrait = (label: string): string | null => heroPortraits.get(label) || null;

async function loadHeroPortraits(heroes: [string, CosmeticSlot[]][]): Promise<void> {
  const want = new Map<string, string[]>(); // hero id -> the labels that show it
  for (const [label, slots] of heroes) {
    const id = slots[0]?.heroIds?.[0];
    if (id && !heroPortraits.has(label)) want.set(id, [...(want.get(id) || []), label]);
  }
  if (!want.size) return;
  let got: Record<string, string> = {};
  try { got = await window.api.cosmetics.heroPortraits([...want.keys()], true); } catch { /* no game: glyphs */ }
  for (const [id, labels] of want) for (const label of labels) heroPortraits.set(label, got[id] || null);
}

/** The builder's one entry in the catalog rail (catalog/rail/Rail.tsx), or null with no item slots. */
export function itemRailEntry() {
  const slots = itemCosmeticSlots();
  if (!slots.length) return null;
  return { id: HUB, icon: catIcon(HUB), name: catName(HUB), dot: slots.some((s) => pickedIn(s.slot)) };
}

/** Draw the hub again after a pick, when it is the screen on show; it stays where it was scrolled. */
export async function refreshItemHub(): Promise<void> {
  if (!catalogOnShow() || state.activeCategory !== HUB || !state.cosmeticSlots) return;
  drawHub();
}

// the paused ticks follow match mode: drawn again when it goes on or off or the game is built for
// another hero (Restart & play), and a screen kept while the player was elsewhere (turned off from
// My mods, say) draws again when it is shown
let heldKey = '';
onMatch((s) => {
  const key = matchKey(s);
  if (key === heldKey) return;
  heldKey = key;
  invalidateViews();
  void refreshItemHub();
});

// picking the hero to play (the match mode dialog's "Plan to play as"): the grid is drawn for it while
// it lasts and drawn as it was after; Escape gives it up
const giveUp = (e: KeyboardEvent) => { if (e.key === 'Escape') setChoosing(false); };
onChoosing((on) => {
  chooseSearch = '';
  if (on) document.addEventListener('keydown', giveUp);
  else document.removeEventListener('keydown', giveUp);
  invalidateViews();
  void refreshItemHub();
});
