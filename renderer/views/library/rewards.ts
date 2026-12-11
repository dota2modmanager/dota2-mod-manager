/* The event's rewards over the mods list: the road's marks (event/rewards.ts) as cards that pay
 * out here, each one the manifest's mod installed through event:rewardInstall. The shelf stands
 * while the event runs, and after it for as long as any mark was reached. Deleting a reward's mod
 * leaves its card with the download button: the prize is the player's to keep, and "deleted it,
 * want it back" is answered here rather than in the catalog.
 *
 * Two prizes are not marks of the road: the site's gift (a code) and the login prize (signing in
 * through Discord during the event). Their locked cards keep their origin to themselves - only a
 * question mark and "???" - and opening either plays the handing-over (event/reveal.ts). */
import { eventToday } from '../../ui/season.ts';
import { eventSource } from '../../event/source.ts';
import {
  GIFT_AT, LOGIN_AT, REWARD_LIST, ensureRewardMods, giftOpen, giftRefusal, giftReward, loginOpen,
  loginReward, redeemGift, rewardId, rewardLabel, rewardMod, rewardsOffline, syncLogin, syncUnlocked,
  unlockedRewards, type Reward,
} from '../../event/rewards.ts';
import { showReveal } from '../../event/reveal.ts';
import type { RewardCardModel, RewardsShelfModel } from '../../library/model.ts';
import { state } from '../../core/store.ts';
import { refreshInstalledIndex } from '../../core/installed.ts';
import { toast } from '../../ui/toast.ts';
import { lib, screen } from './state.ts';

/* The installs this shelf asked for, by the manifest id: how much of the archive arrived, and
 * whether it is being put in already. The shared progress bar reports by the reward's name. */
const inflight = new Map<string, { percent: number | null; stage: boolean }>();
let hooked = false;

function hookProgress(): void {
  if (hooked) return;
  hooked = true;
  window.api.onProgress((evt) => {
    let touched = false;
    for (const [id, st] of inflight) {
      const m = rewardMod(id);
      if (!m || m.name.en !== evt.label) continue;
      if (evt.type === 'download') {
        st.percent = evt.total > 0 ? Math.min(99, Math.floor((evt.loaded / evt.total) * 100)) : null;
        touched = true;
      } else if (evt.type === 'stage') {
        st.stage = true;
        touched = true;
      }
    }
    if (touched && state.view === 'library') screen.draw();
  });
}

const redraw = () => { if (state.view === 'library') screen.draw(); };

export function rewardsShelf(): RewardsShelfModel | null {
  // a mark crossed with the event tab closed is still the player's: keep it before looking
  if (eventToday('winter')) syncUnlocked(eventSource().state().downloads);
  // the login prize opens once, with the handing-over; later draws find it already kept.
  // The manifest may not be here yet: the id comes from it, never from the code.
  if (syncLogin()) {
    void ensureRewardMods().then(() => {
      const id = rewardId(loginReward());
      if (id) void showReveal(id, () => installReward(LOGIN_AT));
    });
  }
  const open = new Set(unlockedRewards().map((r) => r.at));
  const gift = giftReward();
  const login = loginReward();
  const gotGift = giftOpen();
  const gotLogin = loginOpen();
  if (!eventToday('winter') && !open.size && !gotGift && !gotLogin) return null;
  // the manifest names and pictures the open cards; a changed answer redraws once, not in a loop
  void ensureRewardMods().then((changed) => { if (changed) redraw(); });
  const card = (r: Reward, isOpen: boolean, secret: boolean): RewardCardModel => {
    const id = rewardId(r);
    const m = rewardMod(id);
    const base = {
      at: r.at, icon: r.icon, label: rewardLabel(r), preview: m?.preview ?? null,
      size: m?.size ?? null, recordId: null, percent: null, ...(secret ? { secret: true } : {}),
    };
    // a locked card tells nothing of its reward: no manifest name, size or picture (the preview
    // stays null so no <img> is ever set), only the category - and a secret prize only "???"
    if (!isOpen) {
      return secret
        ? { ...base, label: '???', preview: null, size: null, state: 'locked' }
        : { ...base, label: r.label(), preview: null, size: null, state: 'locked' };
    }
    if (!id || !m) return { ...base, state: 'soon' };
    // the mark the install put on the record, or the manifest's kind and name after a restart
    const rec = lib.records.find((x) => x.source === `event:${id}`)
      ?? lib.records.find((x) => x.categoryId === m.kind && x.name === m.name.en);
    if (rec) return { ...base, state: 'installed', recordId: rec.id };
    const busy = inflight.get(id);
    if (busy) return { ...base, state: 'installing', percent: busy.stage ? null : busy.percent };
    return { ...base, state: 'ready' };
  };
  // the road's five marks, then the two secret prizes: the site's gift and the login prize
  return {
    cards: [
      ...REWARD_LIST.map((r) => card(r, open.has(r.at), false)),
      card(gift, gotGift, true),
      card(login, gotLogin, true),
    ],
    offline: rewardsOffline(),
    showGiftCode: !gotGift,
  };
}

/** The card's download: the reward's archive fetched to the manifest's sha256 and installed as a
 *  catalog mod (event:rewardInstall), then the list read again so the card says "Installed". */
export async function installReward(at: number): Promise<void> {
  const reward = REWARD_LIST.find((r) => r.at === at)
    ?? (at === GIFT_AT ? giftReward() : at === LOGIN_AT ? loginReward() : undefined);
  const id = reward ? rewardId(reward) : null;
  const m = rewardMod(id);
  if (!id || !m || inflight.has(id)) return;
  if (!state.settings?.dotaPathValid) {
    toast(L`Сначала укажи путь к Dota 2 в настройках`, 'warn');
    return;
  }
  inflight.set(id, { percent: null, stage: false });
  hookProgress();
  redraw();
  let r: { ok?: boolean; error?: string; already?: boolean };
  try {
    r = await window.api.event.rewardInstall(id);
  } catch (err) {
    r = { error: String((err as Error)?.message || err) };
  }
  inflight.delete(id);
  if (r.error && !r.already) toast(`${m.name.en}: ${r.error}`, 'error', 7000);
  await refreshInstalledIndex();
  await screen.reload();
}

/** The gift code field's "Получить": spend the key, and on success play the handing-over and open
 *  the card. A refusal is said in words (the same the event tab uses); answers whether it opened. */
export async function redeemGiftCode(code: string): Promise<boolean> {
  const r = await redeemGift(code);
  if (r.error) { toast(giftRefusal(r.error), 'warn'); return false; }
  const id = rewardId(giftReward());
  if (id) void showReveal(id, () => installReward(GIFT_AT));
  redraw();
  return true;
}
