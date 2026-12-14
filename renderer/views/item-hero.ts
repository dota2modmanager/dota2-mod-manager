/* A hero's window in the item builder (catalog/builder/HeroModal.tsx), laid out as the game's own
 * loadout: the hero on the left, its tabs down the middle (its sets, each slot with what is on it,
 * the looks saved for it), and what the tab offers on the right. A slot's pane is
 * views/item-builder.ts, the sets' views/item-sets.ts, the looks views/item-looks.ts. Every way
 * into the builder opens this window: a hero from the hub, a slot's card found by the catalog's
 * search, a set.
 *
 * It used to be three windows, each opening the next with a way back, and the hero's own one a
 * column of rows that ran past the bottom of the screen once the 3D view was on. */
import { gemSetOf } from '../catalog/builder/gems.ts';
import { state } from '../core/store.ts';
import { firstCosmeticSlots, pickedIn } from '../core/installed.ts';
import { showHeroModal } from '../catalog/modal/root.tsx';
import { heroesOf, namesHero, setIsOn } from '../catalog/builder/logic.ts';
import { loadCosmeticIcons } from '../ui/cosmetic-icons.ts';
import { cosmeticName } from '../ui/cosmetic-name.ts';
import { confirmDialog, promptDialog } from '../ui/dialog.ts';
import { toast } from '../ui/toast.ts';
import { openPaint, type PaintPreview } from './hero-paint.ts';
import { loadSetIcons, setsPane, type SetsState } from './item-sets.ts';
import { afterPick, heroSets, isOpen, itemCosmeticSlots, openWindow, pendingPick, slotPane, slotState, takeOff, tryOnPick, type SlotState } from './item-builder.ts';
import { deleteLook, heroKey, lookIsOn, looksOf, renameLook, saveLook, wornPicks } from './item-looks.ts';
import { heroPortrait } from './item-hub.ts';
import { heldSlot, matchKey, matchNow, onMatch } from '../shell/match-state.ts';
import { closeOverlay } from './catalog/overlay.ts';
import { loadSlotEffects } from './catalog/lists.ts';
import { openMenu } from '../ui/menu.ts';
import { randomPicks, randomSet, type RandomMode } from '../catalog/builder/random-look.ts';
import type { CosmeticSlot, SlotPick } from '../catalog/types.ts';
import type { HeroPane, HeroTab } from '../catalog/builder/model.ts';

const heroSlots = (hero: string): CosmeticSlot[] => heroesOf(itemCosmeticSlots()).find(([h]) => h === hero)?.[1] || [];

/** A slot's pane kept while the player goes to other slots, and what the slot wore when it was opened. */
interface Draft { state: SlotState; base: string }

/** `drafts`: every slot's pane opened in this window, so a choice waits there until the one button puts
 *  them all on. It used to be one pane: going to the next slot dropped the choice made on this one,
 *  so each item took its own press and its own build. */
interface HeroState { heroName: string; busy: boolean; tab: HeroTab; slot: SlotState | null; sets: SetsState; drafts: Map<string, Draft> }

/** What a slot wears, as far as a waiting choice cares: when it changes another way (a set, a look,
 *  the take-off button, My mods), the choice made over the old one is let go. */
const wornKey = (slot: string): string => {
  const live = pickedIn(slot);
  return live ? [live.id, live.itemId, live.effectId ?? '', live.targetItemId ?? ''].join('|') : '';
};

/** Keep the open pane among the drafts, and let go of the ones whose slot changed under them. */
function keepDrafts(st: HeroState): void {
  if (st.slot && st.drafts.get(st.slot.slot)?.state !== st.slot) st.drafts.set(st.slot.slot, { state: st.slot, base: wornKey(st.slot.slot) });
  for (const [slot, d] of st.drafts) {
    if (wornKey(slot) === d.base) continue;
    st.drafts.delete(slot);
    if (st.slot?.slot === slot) {
      st.slot = slotState(slot, { view: st.slot.view });
      st.drafts.set(slot, { state: st.slot, base: wornKey(slot) });
    }
  }
}

/** The choices waiting, in the order of the hero's slots. */
const waiting = (st: HeroState, slots: CosmeticSlot[]): SlotPick[] =>
  slots.flatMap((s) => { const d = st.drafts.get(s.slot); const p = d && pendingPick(d.state); return p ? [p] : []; });

/** The tab a hero's window was left on, for the next hero: a person going through sets keeps going through sets. */
let lastTab: 'sets' | 'looks' | 'slot' = 'sets';

/** Draws the open hero window again; match mode turned on or off, or the game built for another hero,
 * while it is open moves its pauses. Not for a report that changes nothing of that. */
let redrawOpen: (() => void) | null = null;
let heldKey = '';
onMatch((s) => {
  const key = matchKey(s);
  if (key === heldKey) return;
  heldKey = key;
  redrawOpen?.();
});

/**
 * @param opts.slot  open on this slot's tab, with `query` typed into its search and `select` chosen
 */
export function openItemHeroModal(heroName: string, from: Element | null, opts: { slot?: string; query?: string; select?: string; view?: 'gems' } = {}): void {
  // the slots' effects first: a pick saved without them would lose the ones it has
  void loadSlotEffects(heroSlots(heroName).map((s) => s.slot)).then(() => openHero(heroName, from, opts));
}

function openHero(heroName: string, from: Element | null, opts: { slot?: string; query?: string; select?: string; view?: 'gems' }): void {
  const slots = heroSlots(heroName);
  const sets = heroSets(heroName);
  const first = slots[0]?.slot || 'looks';
  const tab = opts.slot || (lastTab === 'sets' && sets.length ? 'sets' : lastTab === 'looks' ? 'looks' : first);
  const st: HeroState = { heroName, busy: false, tab, slot: null, sets: { query: '', set: null }, drafts: new Map() };
  if (tab !== 'sets' && tab !== 'looks') st.slot = slotState(tab, opts);
  if (tab === 'sets') loadSetIcons(heroName);
  openWindow(from, true, (key) => drawHero(key, st));
  loadCosmeticIcons([...slots.map((s) => pickedIn(s.slot)?.name), ...looksOf(heroKey(slots)).flatMap((l) => l.picks.map((p) => p.name))]
    .filter((n): n is string => !!n), () => {}).catch(() => {});
}

/** Open the same item the Workshop recolors, with the 3D view visible. */
export async function openBuilderGems(set: string, from: Element | null): Promise<boolean> {
  if (!itemCosmeticSlots().length) await firstCosmeticSlots();
  for (const [hero, slots] of heroesOf(itemCosmeticSlots())) {
    for (const slot of slots) {
      const item = slot.options.find(option => gemSetOf(option.name) === set);
      if (!item) continue;
      previewOpen = true;
      openItemHeroModal(hero, from, { slot: slot.slot, select: item.id, view: 'gems' });
      return true;
    }
  }
  return false;
}

/** A slot's card from the catalog's search or favourites: its hero's window, on that slot. */
export function openItemSlotModal(slot: string, from: Element | null, opts: { query?: string; select?: string } = {}): void {
  const hero = heroesOf(itemCosmeticSlots()).find(([, slots]) => slots.some((s) => s.slot === slot))?.[0];
  if (hero) openItemHeroModal(hero, from, { slot, ...opts });
}

/** The 3D view is open: the stage's default, as the game's loadout shows the hero; turned off, it stays
 *  off from one hero to the next, for a machine it is slow on. */
let previewOpen = true;

/** The hero and slot whose options were exported ahead this run, once each. */
const prefetched = new Set<string>();

/** A slot's options exported in the background while the 3D view is on, so trying one on finds its model ready. */
function prefetchSlot(slots: CosmeticSlot[], tab: string): void {
  const preview = previewOpen ? heroPreview(slots, null, []) : null;
  const slot = slots.find((s) => s.slot === tab);
  if (!preview || !slot?.options.length || prefetched.has(`${preview.hero}|${tab}`)) return;
  prefetched.add(`${preview.hero}|${tab}`);
  void window.api.preview3d.prefetch(preview.hero, preview.slots, tab, slot.options.map((o) => o.id).filter(Boolean)).catch(() => 0);
}

/** What the 3D preview shows for the hero: each slot's stock item and what is picked on it, or the
 *  choice waiting on it in the window. */
function heroPreview(slots: CosmeticSlot[], active: SlotState | null, drafts: SlotState[]) {
  const hero = slots.find((s) => s.heroIds?.length)?.heroIds?.[0];
  // a persona's slots too: picked, it is the body, and its slots dress it (crates/mm-core/src/models/hero_preview.rs); not
  // the ability effects slots, whose stock item has no model and whose picks bring none
  const dressed = slots.filter((s) => s.targetId && !s.abilityFx);
  if (!hero || !dressed.length) return null;
  const tries = new Map(drafts.map((d) => [d.slot, tryOnPick(d)]));
  const previewSlots = dressed.map(s => {
    const live = pickedIn(s.slot);
    const tryOn = tries.get(s.slot);
    const selected = tryOn ?? live;
    return { slot: s.slot, stock: selected?.targetItemId || s.targetId as string, ...(s.slot === active?.slot && s.form ? { form: s.form } : {}),
      ...(tryOn ? { tryOn } : {}) };
  });
  const pick = (slot: typeof previewSlots[number]) => slot.tryOn ?? pickedIn(slot.slot);
  return {
    hero,
    slots: previewSlots,
    // the hero's own pedestal stands under it too: a new one draws the stage again
    sig: JSON.stringify([...previewSlots.map(s => [s.slot, s.stock, pick(s)?.itemId ?? '', pick(s)?.effectId ?? '', pick(s)?.targetItemId ?? '', s.form ?? 0]),
      state.settings?.heroPedestals?.[hero.replace(/^npc_dota_hero_/, '')] ?? '',
      state.settings?.heroPedestalHeights?.[hero.replace(/^npc_dota_hero_/, '')] ?? 0]),
    open: previewOpen,
    gemSlots: Object.fromEntries(previewSlots.flatMap((s, i) => {
      const item = pick(s);
      const set = gemSetOf(dressed[i].options.find(o => o.id === item?.itemId)?.name);
      return set ? [[set, s.slot]] : [];
    })),
  };
}

/** What the recolour window shows the hero in: what each slot wears now, and that item's id. */
function paintPreview(slots: CosmeticSlot[]): PaintPreview | null {
  const p = heroPreview(slots, null, []);
  if (!p) return null;
  return { hero: p.hero, slots: p.slots, sig: p.sig, items: Object.fromEntries(p.slots.map((s) => [s.slot, String(pickedIn(s.slot)?.itemId || s.stock)])) };
}

/** The hero's npc name without its prefix (juggernaut), out of the slots' hero ids. */
const heroNpc = (slots: CosmeticSlot[]): string | null => slots.find((s) => s.heroIds?.length)?.heroIds?.[0]?.replace(/^npc_dota_hero_/, '') || null;

function drawHero(key: number, st: HeroState): void {
  const { heroName } = st;
  // read again on every draw: a persona picked or taken off changes which slots the hero has
  const slots = heroSlots(heroName);
  const sets = heroSets(heroName);
  const hero = heroKey(slots);
  const again = () => { if (isOpen(key)) drawHero(key, st); };
  redrawOpen = again;
  // one change at a time, then the window again with what is on
  const busy = async (work: () => Promise<void>) => {
    if (st.busy) return;
    st.busy = true;
    again();
    try { await work(); } finally { st.busy = false; again(); }
  };
  const goSlot = (slot: string, select = '') => {
    st.tab = slot;
    // the slot's own pane again, with what was chosen on it; a piece opened from its set is chosen afresh
    st.slot = (!select && st.drafts.get(slot)?.state) || slotState(slot, { select });
    lastTab = 'slot';
    again();
  };
  // a slot the hero lost (a persona taken off) leaves its tab for the first one
  if (st.tab !== 'sets' && st.tab !== 'looks' && st.tab !== 'pedestal' && !slots.some((s) => s.slot === st.tab)) {
    st.tab = sets.length ? 'sets' : slots[0]?.slot || 'looks';
    st.slot = st.tab === 'sets' || st.tab === 'looks' ? null : slotState(st.tab);
  }
  keepDrafts(st);
  const queued = waiting(st, slots);
  // all the choices waiting go on at once, the game written once (src/schema-cosmetics.ts pickMany)
  const wearAll = () => void busy(async () => {
    const picks = waiting(st, slots);
    if (!picks.length) return;
    // the panes hold still while it is written: a click then would be a choice the write never saw
    const panes = [...st.drafts.values()].map((d) => d.state);
    for (const p of panes) p.busy = true;
    let r: Awaited<ReturnType<typeof window.api.cosmetics.pickMany>>;
    try { r = await window.api.cosmetics.pickMany(hero, picks); } finally { for (const p of panes) p.busy = false; }
    if (r.error) { toast(r.error, 'error'); return; }
    const one = picks.length === 1 ? picks[0] : null;
    toast(!one ? L`Надето предметов: ${picks.length}` : one.itemId ? L`Надето: ${cosmeticName(one.name || '')}` : L`Вернули как в игре`);
    // what is on changed under every choice that waited: keepDrafts lets them go
    await afterPick();
  });
  const looks = looksOf(hero);
  let pane: HeroPane;
  const heroId = heroNpc(slots) || '';
  if (st.tab === 'sets') pane = setsPane(heroName, st.sets, again, goSlot);
  else if (st.tab === 'pedestal' && heroId) pane = { kind: 'pedestal', hero: heroId };
  else if (st.tab === 'looks') {
    pane = {
      kind: 'looks',
      looks: looks.map((l) => {
        const on = lookIsOn(l, slots);
        return { id: l.id, name: l.name, pictures: l.picks.map((p) => p.name).filter(Boolean), on, held: on && slots.some((s) => heldSlot(s.slot, matchNow())) };
      }),
      canSave: slots.some((s) => pickedIn(s.slot)) && !looks.some((l) => lookIsOn(l, slots)),
    };
  } else {
    const p = st.slot && slotPane(st.slot, again, wearAll);
    if (p) {
      // the one button puts on every slot's choice; it says so once another slot has one waiting
      const others = queued.some((q) => q.slot !== st.slot?.slot);
      if (st.busy) p.m.action = { label: L`Надеваю…`, icon: 'hourglass_top', off: true };
      else if (others) p.m.action = { label: L`Надеть всё (${queued.length})`, icon: 'checkroom' };
      const choose = p.actions.choose;
      p.actions.choose = id => { previewOpen = true; choose(id); };
      const view = p.actions.view;
      p.actions.view = tab => { if (tab === 'gems') previewOpen = true; view(tab); };
    }
    pane = p ? { kind: 'slot', ...p } : { kind: 'looks', looks: [], canSave: false };
  }
  const worn = sets.find((s) => setIsOn(s, pickedIn));
  const over = catalogModsOn(heroName);
  prefetchSlot(slots, st.tab);
  showHeroModal(key, {
    hero: heroName,
    portrait: heroPortrait(heroName),
    attr: state.heroAttrs?.[slots[0]?.heroIds?.[0] || ''] || '',
    tab: st.tab,
    slots: slots.map((s) => ({
      slot: s.slot,
      label: s.slotLabel || s.label || '',
      icon: s.icon || 'checkroom',
      liveName: pickedIn(s.slot)?.name || null,
      options: s.options.length,
      held: !!pickedIn(s.slot) && heldSlot(s.slot, matchNow()),
      staged: ((q) => (q ? (q.itemId ? q.name || q.itemId : L`Стандартный`) : null))(queued.find((q) => q.slot === s.slot)),
    })),
    changed: slots.filter((s) => pickedIn(s.slot)).length,
    pending: queued.length,
    over: over.map((r) => ({ id: r.id, name: r.name })),
    held: slots.some((s) => pickedIn(s.slot) && heldSlot(s.slot, matchNow())),
    busy: st.busy,
    sets: sets.length ? { count: sets.length, on: worn ? worn.name : null } : null,
    looks: looks.length,
    preview: heroPreview(slots, st.slot, [...st.drafts.values()].map((d) => d.state)),
    paint: heroNpc(slots),
    pedestal: heroId ? { hero: heroId, model: state.settings?.heroPedestals?.[heroId] ?? null } : null,
    pane,
  }, {
    close: closeOverlay,
    tab: (tab) => {
      if (tab === st.tab && tab !== 'sets') return;
      if (tab === 'sets') { st.sets.set = null; lastTab = 'sets'; loadSetIcons(heroName); }
      if (tab === 'looks') lastTab = 'looks';
      if (tab === 'sets' || tab === 'looks' || tab === 'pedestal') { st.tab = tab; st.slot = null; again(); } else goSlot(tab);
    },
    redraw: again,
    togglePreview: () => { previewOpen = !previewOpen; again(); },
    openPaint: () => { const npc = heroNpc(slots); if (npc) void openPaint(npc, heroName, () => openItemHeroModal(heroName, null), paintPreview(slots)); },
    takeOff: (slot) => void busy(async () => {
      await takeOff(slot);
      // the slot's pane starts again from what is on now: the stock item
      if (st.slot?.slot === slot) st.slot = slotState(slot);
    }),
    discard: () => {
      st.drafts.clear();
      if (st.slot) st.slot = slotState(st.slot.slot, { view: st.slot.view });
      again();
    },
    resetAll: () => void busy(async () => {
      const ids = slots.map((s) => pickedIn(s.slot)?.id).filter((id): id is string => !!id);
      const off = catalogModsOn(heroName).map((r) => r.id);
      if (!ids.length && !off.length) return;
      if (ids.length) {
        const r = await window.api.mods.removeMany(ids);
        if (r.error) { toast(r.error, 'error'); return; }
      }
      // the hero's catalog mods are switched off, not deleted: My mods turns them back on
      if (off.length) {
        const r = await window.api.mods.setEnabledMany(off, false);
        if (r.error) { toast(r.error, 'error'); return; }
      }
      toast(L`Вернули как в игре`);
      await afterPick();
      if (st.slot) st.slot = slotState(st.slot.slot);
    }),
    switchOff: (id) => void busy(async () => {
      const r = await window.api.mods.setEnabled(id, false);
      if (r.error) { toast(r.error, 'error'); return; }
      toast(L`Мод выключен, он остался в «Моих модах»`);
      await afterPick();
    }),
    saveLook: () => void (async () => {
      const picks = wornPicks(slots);
      if (!picks.length) return;
      const name = await promptDialog(L`Как назвать образ?`, { value: L`Образ ${looks.length + 1}`, okLabel: L`Сохранить` });
      if (!name) return;
      await saveLook(hero, name, picks);
      toast(L`Образ сохранён: ${name}`);
      again();
    })(),
    random: (from) => {
      const r = from.getBoundingClientRect();
      const wearRandom = (mode: Exclude<RandomMode, 'set'>, none: string) => void busy(async () => {
        // a pick noted broken is broken through the item table; built as files alone nothing is noted
        const noted = state.settings?.schemaPatch ? slots : slots.map((s) => ({ ...s, options: s.options.map(({ note: _, ...o }) => o) }));
        const picks = randomPicks(noted, wornPicks(slots), mode);
        if (!picks) { toast(none, 'warn'); return; }
        const res = await window.api.cosmetics.wearLook(hero, picks);
        if (res.error) { toast(res.error, 'error'); return; }
        toast(L`Надет случайный образ`);
        await afterPick();
        if (st.slot) st.slot = slotState(st.slot.slot);
      });
      const set = randomSet(sets, worn?.id ?? null);
      openMenu([
        { label: L`Дополнить пустые слоты`, icon: 'add_circle', disabled: !slots.some((s) => !pickedIn(s.slot)), onPick: () => wearRandom('fill', L`Пустых слотов нет`) },
        { label: L`Перетряхнуть весь образ`, icon: 'shuffle', onPick: () => wearRandom('all', L`Слотам нечего предложить`) },
        { label: L`Только арканы и имморталки`, icon: 'auto_awesome', onPick: () => wearRandom('top', L`У героя нет аркан и имморталок`) },
        { separator: true },
        { label: L`Случайный набор`, icon: 'inventory_2', disabled: !set, onPick: () => void busy(async () => {
          if (!set) return;
          const res = await window.api.cosmetics.pickSet(set.id);
          if (res.error) { toast(res.error, 'error'); return; }
          toast(L`Надето: ${cosmeticName(set.name)}`);
          await afterPick();
          if (st.slot) st.slot = slotState(st.slot.slot);
        }) },
      ], r.left, r.bottom + 4);
    },
    wearLook: (id) => void busy(async () => {
      const look = looks.find((l) => l.id === id);
      if (!look) return;
      const r = await window.api.cosmetics.wearLook(hero, look.picks);
      if (r.error) { toast(r.error, 'error'); return; }
      toast(r.applied === r.picks ? L`Надето: ${look.name}` : L`Надето ${r.applied} из ${r.picks}`);
      await afterPick();
    }),
    renameLook: (id) => void (async () => {
      const look = looks.find((l) => l.id === id);
      const name = look && await promptDialog(L`Новое название образа`, { value: look.name, okLabel: L`Сохранить` });
      if (!name) return;
      await renameLook(id, name);
      again();
    })(),
    deleteLook: (id) => void (async () => {
      const look = looks.find((l) => l.id === id);
      if (!look || !await confirmDialog(L`Удалить образ «${cosmeticName(look.name)}»? Надетые предметы останутся.`)) return;
      await deleteLook(id);
      again();
    })(),
  });
}

/** The catalog's mods for this hero that are on: a model or arcana mod from the Heroes category is
 * drawn over the slots, so the window would say "Стандартный" while the game shows the mod. A mod
 * inside a pack is left out: it is switched through its pack in My mods. */
function catalogModsOn(hero: string) {
  return [...state.installedIndex.values()].filter((r) => r.categoryId === 'heroes' && r.enabled !== false && !r.packId && namesHero(r.name, hero));
}

