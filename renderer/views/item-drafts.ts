/* The choices waiting in a hero's window of the item builder (views/item-hero.ts): each slot's pane
 * stays while the player goes to other slots, the one button puts every slot's choice on in one write
 * (src/schema-pick-many.ts), and the 3D preview shows them all meanwhile. The window used to keep one
 * pane: going to the next slot dropped the choice made on this one, so each item took its own press
 * and its own build. */
import { gemSetOf } from '../catalog/builder/gems.ts';
import { effectKey, stagedItemAction } from '../catalog/builder/logic.ts';
import { pickedIn } from '../core/installed.ts';
import { state } from '../core/store.ts';
import { slotData } from './catalog/lists.ts';
import { emptyOption, slotState, tryOnPick, type SlotState } from './item-builder.ts';
import type { CosmeticSlot, SlotPick } from '../catalog/types.ts';

/** A slot's pane kept while the player goes to other slots, and what the slot wore when it was opened. */
interface Draft { state: SlotState; base: string }

/** The window's open pane, and every slot's pane opened in it. */
export interface Drafts { slot: SlotState | null; drafts: Map<string, Draft> }

/** What a slot wears, as far as a waiting choice cares: when it changes another way (a set, a look,
 *  the take-off button, My mods), the choice made over the old one is let go. */
const wornKey = (slot: string): string => {
  const live = pickedIn(slot);
  return live ? [live.id, live.itemId, live.effectId ?? '', live.targetItemId ?? ''].join('|') : '';
};

/** Keep the open pane among the drafts, and let go of the ones whose slot changed under them. */
export function keepDrafts(st: Drafts): void {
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

/**
 * What a slot's pane would change in the game: null when the pane shows what is on. itemId '' takes
 * the slot's pick off.
 */
export function pendingPick(st: SlotState): SlotPick | null {
  const data = slotData(st.slot);
  if (!data) return null;
  const act = stagedItemAction(data.effects, pickedIn(st.slot), { ...st, busy: false });
  if (act.off) return null;
  if (act.remove) return { slot: st.slot, itemId: '' };
  const chosen = [...emptyOption(data), ...data.options].find((o) => o.id === st.selectedId);
  if (!chosen) return null;
  return {
    slot: st.slot, itemId: st.selectedId, name: chosen.name, effectId: effectKey(data.effects, st.effectIds, st.style, st.donor),
    ...(st.targetItemId ? { targetItemId: st.targetItemId } : {}),
  };
}

/** The choices waiting, in the order of the hero's slots. */
export const waiting = (st: Drafts, slots: CosmeticSlot[]): SlotPick[] =>
  slots.flatMap((s) => { const d = st.drafts.get(s.slot); const p = d && pendingPick(d.state); return p ? [p] : []; });

/** What the rail says waits on a slot: the item's name, or "Стандартный" for a pick to come off. */
export const stagedName = (queued: SlotPick[], slot: string): string | null => {
  const q = queued.find((p) => p.slot === slot);
  return q ? (q.itemId ? q.name || q.itemId : L`Стандартный`) : null;
};

/** What the 3D preview shows for the hero: each slot's stock item and what is picked on it, or the
 *  choice waiting on it in the window. `open`: the 3D view is on. */
export function heroPreview(slots: CosmeticSlot[], st: Drafts | null, open: boolean) {
  const hero = slots.find((s) => s.heroIds?.length)?.heroIds?.[0];
  // a persona's slots too: picked, it is the body, and its slots dress it (crates/mm-core/src/models/hero_preview.rs); not
  // the ability effects slots, whose stock item has no model and whose picks bring none
  const dressed = slots.filter((s) => s.targetId && !s.abilityFx);
  if (!hero || !dressed.length) return null;
  const active = st?.slot;
  const tries = new Map([...(st?.drafts.values() ?? [])].map((d) => [d.state.slot, tryOnPick(d.state)]));
  const previewSlots = dressed.map(s => {
    const tryOn = tries.get(s.slot);
    const selected = tryOn ?? pickedIn(s.slot);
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
    open,
    gemSlots: Object.fromEntries(previewSlots.flatMap((s, i) => {
      const item = pick(s);
      const set = gemSetOf(dressed[i].options.find(o => o.id === item?.itemId)?.name);
      return set ? [[set, s.slot]] : [];
    })),
  };
}
