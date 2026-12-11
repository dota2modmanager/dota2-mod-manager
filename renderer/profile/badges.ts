/* The profile's badges, worked out without the DOM (test/profile-badges.test.ts).
 *
 * Every badge speaks one visual language: its category gives the icon and the icon's motion, its
 * tier gives the material, the same four for all (I steel, II radiance, III gold, IV legend;
 * profile/Badge.tsx draws them). A tier once reached is the badge's; the page never takes one back.
 *
 * Until the catalog's account service keeps badges, they are worked out here from what the window
 * already knows: the account's catalog mods, their downloads and likes, the published presets, and
 * what this computer counted (crates/mm-core/src/app/usage_stats.rs). A number the window cannot
 * know yet (time on the server) is null, and that badge waits, saying so. The tiers
 * and thresholds are the ones proposed for the service, so moving them there changes the source,
 * not the badges. */

export type BadgeSource = 'server' | 'app' | 'hand';

export interface BadgeTier {
  name: () => string;
  /** the value the tier is reached at */
  need: number;
}

export interface BadgeDef {
  id: string;
  icon: string;
  /** the icon's own motion (styles/badges.css .m-*) */
  move: string;
  name: () => string;
  about: () => string;
  /** where the number will come from once the service keeps badges */
  source: BadgeSource;
  tiers: BadgeTier[];
  /** what is counted, as a label before the number ("лайков: 12") */
  what: () => string;
  /** a number as people read it */
  count: (n: number) => string;
}

/** What the badges are counted from; null is a number the window cannot know yet. */
export interface BadgeMetrics {
  tenureDays: number | null;
  likes: number | null;
  authored: number | null;
  downloads: number | null;
  presets: number | null;
  presetLikes: number | null;
  installed: number;
  hours: number;
}

const plain = (n: number): string => Math.round(n).toLocaleString('ru-RU').replace(/\s/g, ' ');
const big = (n: number): string => (n >= 1_000_000 ? L`${+(n / 1_000_000).toFixed(1)} млн` : n >= 1000 ? L`${+(n / 1000).toFixed(1)} тыс.` : plain(n));

export const BADGES: BadgeDef[] = [
  { id: 'tenure', icon: 'calendar_month', move: 'm-cal', source: 'server', name: () => L`Стаж`, about: () => L`Сколько ты с каталогом: с вступления на сервер Discord`,
    tiers: [{ name: () => L`Новичок`, need: 90 }, { name: () => L`Свой`, need: 180 }, { name: () => L`Старожил`, need: 365 }, { name: () => L`Ветеран`, need: 730 }],
    what: () => L`дней`, count: plain },
  { id: 'loved', icon: 'favorite', move: 'm-heart', source: 'server', name: () => L`Любимчик публики`, about: () => L`Лайки на твоих модах`,
    tiers: [{ name: () => L`Заметный`, need: 25 }, { name: () => L`Популярный`, need: 100 }, { name: () => L`Любимый`, need: 500 }, { name: () => L`Кумир`, need: 2000 }],
    what: () => L`лайков`, count: plain },
  { id: 'author', icon: 'edit', move: 'm-quill', source: 'server', name: () => L`Автор`, about: () => L`Моды в каталоге под твоим именем`,
    tiers: [{ name: () => L`Первый мод`, need: 1 }, { name: () => L`Автор`, need: 5 }, { name: () => L`Известный`, need: 15 }, { name: () => L`Мастер`, need: 50 }],
    what: () => L`модов`, count: plain },
  { id: 'reach', icon: 'download', move: 'm-dl', source: 'server', name: () => L`Охват`, about: () => L`Скачивания твоих модов`,
    tiers: [{ name: () => L`Первая тысяча`, need: 1000 }, { name: () => L`Десятки тысяч`, need: 10_000 }, { name: () => L`Сотня тысяч`, need: 100_000 }, { name: () => L`Миллион`, need: 1_000_000 }],
    what: () => L`скачиваний`, count: big },
  { id: 'presets', icon: 'star', move: 'm-star', source: 'server', name: () => L`Пресеты`, about: () => L`Опубликованные пресеты или лайки на них`,
    tiers: [{ name: () => L`Первый пресет`, need: 1 }, { name: () => L`Сборщик`, need: 5 }, { name: () => L`Эксперт`, need: 15 }, { name: () => L`Мастер пресетов`, need: 30 }],
    what: () => L`пресетов`, count: plain },
  { id: 'collector', icon: 'inventory_2', move: 'm-chest', source: 'app', name: () => L`Коллекционер`, about: () => L`Моды из каталога, которые стоят у тебя`,
    tiers: [{ name: () => L`Начало`, need: 10 }, { name: () => L`Коллекция`, need: 50 }, { name: () => L`Гуру`, need: 150 }, { name: () => L`Сокровищница`, need: 500 }],
    what: () => L`модов`, count: plain },
  { id: 'hours', icon: 'hourglass_top', move: 'm-hour', source: 'app', name: () => L`Часы в Dota`, about: () => L`Время в игре с включёнными модами`,
    tiers: [{ name: () => L`10 ч`, need: 10 }, { name: () => L`50 ч`, need: 50 }, { name: () => L`200 ч`, need: 200 }, { name: () => L`500 ч`, need: 500 }],
    what: () => L`часов`, count: (n) => (n > 0 && n < 10 ? n.toFixed(1) : plain(n)) },
];

/** Likes on presets lift the presets badge as far as the publications would: 25, 100, 500 likes for tiers II to IV. */
const PRESET_LIKE_TIERS = [Infinity, 25, 100, 500];

export interface BadgeState {
  def: BadgeDef;
  /** 0 for not yet, 1 to 4 */
  tier: number;
  /** the number counted, or null when the window cannot know it yet */
  value: number | null;
  /** what the next tier needs, or null at the top */
  next: number | null;
  /** 0..1 of the way from this tier to the next */
  progress: number;
  /** a moderator set the tier above what the numbers reach */
  raised?: boolean;
}

function valueOf(id: string, m: BadgeMetrics): number | null {
  switch (id) {
    case 'tenure': return m.tenureDays;
    case 'loved': return m.likes;
    case 'author': return m.authored;
    case 'reach': return m.downloads;
    case 'presets': return m.presets;
    case 'collector': return m.installed;
    case 'hours': return m.hours;
    default: return null;
  }
}

/** The tier a value reaches against a list of thresholds, lowest first. */
export function tierFor(value: number, needs: number[]): number {
  let t = 0;
  needs.forEach((need, i) => { if (value >= need) t = i + 1; });
  return t;
}

export function badgeState(def: BadgeDef, m: BadgeMetrics): BadgeState {
  const value = valueOf(def.id, m);
  const needs = def.tiers.map((t) => t.need);
  if (value === null) return { def, tier: 0, value: null, next: needs[0], progress: 0 };
  let tier = tierFor(value, needs);
  if (def.id === 'presets' && m.presetLikes !== null) tier = Math.max(tier, tierFor(m.presetLikes, PRESET_LIKE_TIERS));
  const next = tier < needs.length ? needs[tier] : null;
  const from = tier > 0 ? needs[tier - 1] : 0;
  const progress = next === null ? 1 : Math.max(0, Math.min(1, (value - from) / (next - from)));
  return { def, tier, value, next, progress };
}

/** The name the account service knows a computed badge by (the likes badge is `liked` there). */
export const serverBadgeId = (id: string): string => (id === 'loved' ? 'liked' : id);

/** The tier shown: the one the numbers reach, or the level a moderator set when that is higher. */
export function effectiveTier(computed: number, level: number | null | undefined): { tier: number; raised: boolean } {
  const set = typeof level === 'number' && Number.isFinite(level) ? Math.max(0, Math.min(4, Math.floor(level))) : 0;
  return set > computed ? { tier: set, raised: true } : { tier: computed, raised: false };
}

/** The badges with the moderators' levels laid over them (`levels` as the service sends it). */
export function withLevels(states: BadgeState[], levels: Record<string, number> | null | undefined): BadgeState[] {
  if (!levels) return states;
  return states.map((s) => {
    const { tier, raised } = effectiveTier(s.tier, levels[serverBadgeId(s.def.id)]);
    if (!raised) return s;
    const needs = s.def.tiers.map((t) => t.need);
    const next = tier < needs.length ? needs[tier] : null;
    return { ...s, tier, raised, next, progress: next === null ? 1 : 0 };
  });
}

export const allBadges = (m: BadgeMetrics): BadgeState[] => BADGES.map((d) => badgeState(d, m));

/** Up to three shown by the name: the ones picked, while still earned, else the highest tiers. */
export const FEATURED_MAX = 3;
export function featured(states: BadgeState[], picked: string[]): BadgeState[] {
  const earned = states.filter((s) => s.tier > 0);
  const chosen = picked.map((id) => earned.find((s) => s.def.id === id)).filter((s): s is BadgeState => !!s);
  if (chosen.length) return chosen.slice(0, FEATURED_MAX);
  return [...earned].sort((a, b) => b.tier - a.tier).slice(0, FEATURED_MAX);
}

/** An event badge stands by the name under this prefix in the picked list: `event:<id>`. */
export const EVENT_PIN = 'event:';
export const eventPin = (id: string): string => `${EVENT_PIN}${id}`;

export interface EventShown { id: string; kind?: string; name: string; about: string; icon: string; at: number; tier?: number; tierName?: string | null }

/** The service's special awards and the events apart: awards are shown in their own group, above the events. */
export function splitAwards<T extends { kind?: string }>(list: readonly T[]): { awards: T[]; events: T[] } {
  return { awards: list.filter((e) => e.kind === 'award'), events: list.filter((e) => e.kind !== 'award') };
}

/** An award's name with its level's name when it has one: "Зал славы · Легенда". */
export const awardTitle = (e: { name: string; tierName?: string | null }): string => (e.tierName ? `${e.name} · ${e.tierName}` : e.name);
export type FeaturedItem = { kind: 'tier'; state: BadgeState } | { kind: 'event'; event: EventShown };

/** The id a featured item is kept under: the badge's own, or `event:<id>`. */
export const featuredId = (f: FeaturedItem): string => (f.kind === 'tier' ? f.state.def.id : eventPin(f.event.id));

/** Up to three by the name, tier badges and event badges together: the ones picked, in the order
 *  picked, while still held, else the highest tiers (events are only shown when picked). */
export function featuredItems(states: BadgeState[], events: EventShown[], picked: string[]): FeaturedItem[] {
  const earned = states.filter((s) => s.tier > 0);
  const chosen: FeaturedItem[] = [];
  for (const id of picked) {
    if (id.startsWith(EVENT_PIN)) {
      const event = events.find((e) => e.id === id.slice(EVENT_PIN.length));
      if (event) chosen.push({ kind: 'event', event });
    } else {
      const state = earned.find((s) => s.def.id === id);
      if (state) chosen.push({ kind: 'tier', state });
    }
  }
  if (chosen.length) return chosen.slice(0, FEATURED_MAX);
  return [...earned].sort((a, b) => b.tier - a.tier).slice(0, FEATURED_MAX).map((state) => ({ kind: 'tier', state }));
}

/** A badge picked, or put back; three at most, the oldest pick gives way. */
export function togglePicked(picked: string[], id: string): string[] {
  const rest = picked.filter((x) => x !== id);
  return picked.includes(id) ? rest : [...rest, id].slice(-FEATURED_MAX);
}

/** Badges whose tier went up since the page last looked; the first look only remembers. */
export function risen(states: BadgeState[], seen: Record<string, number> | null): BadgeState[] {
  if (!seen) return [];
  return states.filter((s) => s.tier > (seen[s.def.id] || 0));
}

/** What is remembered: the highest tier each badge has reached, never lowered. */
export function remember(states: BadgeState[], seen: Record<string, number> | null): Record<string, number> {
  const out: Record<string, number> = { ...(seen || {}) };
  for (const s of states) out[s.def.id] = Math.max(out[s.def.id] || 0, s.tier);
  return out;
}

/** Roman numerals for the tiers: four for the counted badges, six for an award's levels. */
export const ROMAN = ['', 'I', 'II', 'III', 'IV', 'V', 'VI'];
export const TIER_NAME = (): string[] => ['', L`Сталь`, L`Сияние`, L`Золото`, L`Легенда`];
