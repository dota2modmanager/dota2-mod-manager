/* The road's rewards, one table for every screen that draws them: the event tab (views/event.ts,
 * event/source.ts) and the shelf over My mods (views/library/rewards.ts). Which mod a mark pays
 * is the owner's call, made by the manifest's `slot`; until a mark has one, its id is null and
 * the shelf says the reward is on its way. The ids, names and pictures come from the manifest
 * itself (event:rewardsManifest), never hardcoded here.
 *
 * A mark reached is the player's for good: `syncUnlocked` keeps the reached thresholds in
 * localStorage (`mm-event-unlocked`), so the shelf goes on paying them out after the event ends. */
import type { EventRewardMod } from '../api/app.ts';
import { state } from '../core/store.ts';
import { eventToday } from '../ui/season.ts';

export interface Reward {
  at: number;
  icon: string;
  /** the category's own name: all a locked mark tells of its reward, no manifest name or picture */
  label: () => string;
  /** the manifest slot the mark pays; the id itself comes from the manifest, never from the code */
  slot: string;
}

const UNLOCKED_KEY = 'mm-event-unlocked';
/** the login prize's key inside the same store the marks use: a word, never a download count */
const LOGIN_KEY = 'login';

export const REWARD_LIST: Reward[] = [
  { at: 5000, icon: 'visibility', label: () => L`Вид вардов`, slot: '5000' },
  { at: 15000, icon: 'landscape', label: () => L`Карта`, slot: '15000' },
  { at: 30000, icon: 'local_shipping', label: () => L`Курьер`, slot: '30000' },
  { at: 50000, icon: 'pets', label: () => L`Вид Рошана`, slot: '50000' },
  { at: 80000, icon: 'person', label: () => L`Набор героя`, slot: '80000' },
];

/* The manifest, kept for the window's run once it answers. The core caches it on disk and fetches
 * at most every ten minutes; offline with no cached copy it answers an error, and the shelf says
 * the rewards are unavailable. A failed ask is retried no sooner than a minute, so a redraw does
 * not hammer the channel. */
let mods: EventRewardMod[] | null = null;
let offline = false;
let fetching: Promise<boolean> | null = null;
let triedAt = 0;

export const rewardMods = (): EventRewardMod[] | null => mods;
export const rewardsOffline = (): boolean => offline && !mods;

export function rewardMod(id: string | null): EventRewardMod | null {
  return id ? mods?.find((m) => m.id === id) ?? null : null;
}

/** The manifest entry a slot pays; null until the manifest names one (or when it has no slots). */
export function rewardForSlot(slot: string): EventRewardMod | null {
  return mods?.find((m) => m.slot === slot) ?? null;
}

/** The manifest id a reward pays; null = the reward is not picked yet. */
export function rewardId(r: Reward): string | null {
  return rewardForSlot(r.slot)?.id ?? null;
}

/** The manifest's name for the window's language. */
export function rewardName(m: EventRewardMod): string {
  return (window.I18N_LANG === 'ru' ? m.name.ru : undefined) ?? m.name.en;
}

/** The title of an OPEN reward: the manifest's name when it is here, the category's label otherwise.
 *  A locked one never calls this: it shows `label()` alone, so the manifest cannot spoil it. */
export function rewardLabel(r: Reward): string {
  const m = rewardForSlot(r.slot);
  return m ? rewardName(m) : r.label();
}

/** Ask for the manifest when it is not here yet; answers whether the answer changed, so the
 *  caller redraws once and not in a loop. */
export function ensureRewardMods(): Promise<boolean> {
  if (fetching) return fetching;
  if (mods || (offline && Date.now() - triedAt < 60_000)) return Promise.resolve(false);
  triedAt = Date.now();
  const wasOffline = offline;
  fetching = window.api.event.rewardsManifest().then((r) => {
    fetching = null;
    if (r.error || !r.mods) offline = true;
    else { offline = false; mods = r.mods; }
    return offline !== wasOffline || mods !== null;
  }).catch(() => {
    fetching = null;
    offline = true;
    return !wasOffline;
  });
  return fetching;
}

/** The store holds the reached marks (numbers) and, once won, the login prize's word. */
function readUnlocked(): (number | string)[] {
  try {
    const a = JSON.parse(localStorage.getItem(UNLOCKED_KEY) || '[]');
    return Array.isArray(a)
      ? [...new Set(a.filter((n): n is number | string => typeof n === 'number' || n === LOGIN_KEY))]
      : [];
  } catch { return []; }
}

function writeUnlocked(v: (number | string)[]): void {
  try { localStorage.setItem(UNLOCKED_KEY, JSON.stringify(v)); } catch { /* full or private */ }
}

/** Remember the marks the count of downloads has reached. Called wherever the event's state is
 *  recomputed, so a mark crossed with the tab closed is still kept. */
export function syncUnlocked(downloads: number): void {
  const had = readUnlocked();
  const now = [...new Set([...had, ...REWARD_LIST.filter((r) => downloads >= r.at).map((r) => r.at)])];
  if (now.length === had.length) return;
  writeUnlocked(now);
}

/** The marks the player has reached, in the road's order. */
export function unlockedRewards(): Reward[] {
  const got = new Set(readUnlocked());
  return REWARD_LIST.filter((r) => got.has(r.at));
}

/* The site's gift: not a mark of the road but a prize of the gift game (the catalog site's
 * /gift/ page). Opened once per account by the key the game gave (event:giftRedeem); the flag
 * is kept here so the shelf goes on showing it after the event ends. */
const GIFT_OK_KEY = 'mm-gift-ok';
/** the gift card's id: not a download count, so it never collides with a mark */
export const GIFT_AT = 0;

export function giftOpen(): boolean {
  try { return localStorage.getItem(GIFT_OK_KEY) === '1'; } catch { return false; }
}

export function giftReward(): Reward {
  return { at: GIFT_AT, icon: 'redeem', label: () => L`Подарок с сайта`, slot: 'gift' };
}

/* The login prize: not a mark and not the site's game, but a thank-you for signing in to the app
 * through Discord while the event runs. Kept in the same store as the marks, under the word
 * `login`, so it is the player's for good once won. The test account never wins it. */
/** a sentinel below every mark and the gift's 0, so it never collides with either */
export const LOGIN_AT = -1;

export function loginReward(): Reward {
  return { at: LOGIN_AT, icon: 'card_giftcard', label: () => L`Подарок за вход`, slot: 'login' };
}

export function loginOpen(): boolean {
  return readUnlocked().includes(LOGIN_KEY);
}

/** Open the login prize if a real Discord account is signed in during the event. Answers whether
 *  it opened just now, so the caller plays the handing-over once and not on every redraw. */
export function syncLogin(): boolean {
  if (!eventToday('winter') || !state.settings?.account?.id || loginOpen()) return false;
  writeUnlocked([...readUnlocked(), LOGIN_KEY]);
  return true;
}

/** The shelf's `at` for a manifest id, so the reveal's download button takes the shelf's own path. */
export function rewardAtForId(id: string): number | null {
  const slot = rewardMod(id)?.slot;
  if (!slot) return null;
  return REWARD_LIST.find((r) => r.slot === slot)?.at
    ?? (slot === giftReward().slot ? GIFT_AT : slot === loginReward().slot ? LOGIN_AT : null);
}

/** Spend a typed gift key (event:giftRedeem); the core normalises the layout and look-alikes.
 *  On success the gift is the account's for good: the shelf reads the flag kept here. */
export async function redeemGift(code: string): Promise<{ ok?: boolean; error?: string }> {
  const r = await window.api.event.giftRedeem(code);
  if (!r.error) { try { localStorage.setItem(GIFT_OK_KEY, '1'); } catch { /* full or private */ } }
  return r;
}

/** The worker's refusal of a gift key, in words (crates/mm-core/src/catalog/event_gift.rs). */
export function giftRefusal(error: string): string {
  switch (error) {
    case 'signin': return L`Войди через кнопку «Войти»`;
    case 'empty': return L`Введи код с сайта`;
    case 'taken': return L`Этот код уже использован другим аккаунтом`;
    case 'already': return L`Подарок уже открыт на этом аккаунте`;
    case 'notoken': return L`Эта сборка не умеет принимать коды`;
    case 'offline': return L`Воркер ивента не ответил. Попробуй позже`;
    default: return L`Такого кода нет. Проверь буквы и цифры`;
  }
}