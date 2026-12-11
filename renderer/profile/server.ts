/* What the profile exchanges with the catalog's account service, worked out without the DOM
 * (test/profile-server.test.ts): the person's choice in the worker's shape, the state of their author
 * claims, the words for a refusal and the author picker's list (the names a moderator types are in profile/give.ts). */
import type { AuthorClaim, PeopleChoice } from '../api/app.ts';
import type { Privacy } from './privacy.ts';
import { SECTIONS } from './privacy.ts';
import type { ProfileLink } from './links.ts';

/** The app's settings turned into what the service keeps: visibility, sections, links, pinned works and badges. */
export function toChoice(privacy: Privacy, links: ProfileLink[], works: string[], badges: string[]): PeopleChoice {
  const show = {} as PeopleChoice['show'];
  for (const s of SECTIONS) show[s] = !!privacy.show[s];
  return {
    visibility: privacy.profile,
    show,
    links: links.map((l) => ({ type: l.type, url: l.url })),
    pinned: { works: [...works], badges: [...badges] },
  };
}

/** Whether the service already holds this choice; anything it left out counts as different. */
export function sameChoice(server: Partial<PeopleChoice> | null | undefined, local: PeopleChoice): boolean {
  if (!server || server.visibility !== local.visibility || !server.show || !server.links || !server.pinned) return false;
  if (SECTIONS.some((s) => !!server.show![s] !== local.show[s])) return false;
  const list = (a: unknown[] | undefined): string => JSON.stringify(a || []);
  return list(server.links.map((l) => [l.type, l.url])) === list(local.links.map((l) => [l.type, l.url]))
    && list(server.pinned.works) === list(local.pinned.works)
    && list(server.pinned.badges) === list(local.pinned.badges);
}

export interface ClaimView {
  confirmed: string[];
  pending: AuthorClaim[];
  /** the last refusal of a name that is neither confirmed nor waiting */
  rejected: AuthorClaim[];
}

export function claimView(claims: AuthorClaim[] | null | undefined): ClaimView {
  const list = claims || [];
  const confirmed = list.filter((c) => c.status === 'approved').map((c) => c.author);
  const pending = list.filter((c) => c.status === 'pending');
  const taken = new Set([...confirmed, ...pending.map((c) => c.author)].map((a) => a.toLowerCase()));
  const rejected = list.filter((c) => c.status === 'rejected' && !taken.has(c.author.toLowerCase()));
  return { confirmed, pending, rejected };
}

/** A refusal of the author or moderation channels in plain words. */
export function accountErrorText(code: string | null | undefined, fallback: string): string {
  switch (code) {
    case 'author_taken': return L`Это имя уже выбрал другой человек`;
    case 'author_claimed': return L`Это имя у тебя уже есть: на проверке или подтверждено`;
    case 'too_many_claims': return L`Слишком много заявок: отзови одну или дождись ответа`;
    case 'not_a_maker': return L`Связать автора могут только мододелы сервера`;
    case 'not_a_moderator': return L`Это доступно только модераторам`;
    case 'unauthorized': return L`Войди через Discord ещё раз`;
    default: return fallback;
  }
}

/** The catalog's authors for the picker: not the ones somebody has taken, not the ones already mine,
 *  matching the query by a part of the name, the biggest first. */
export function pickable(
  catalog: { name: string; count: number }[], taken: string[], mine: string[], query: string, max = 40,
): { name: string; count: number }[] {
  const out = new Set([...taken, ...mine].map((n) => n.trim().toLowerCase()));
  const q = query.trim().toLowerCase();
  return catalog
    .filter((a) => !out.has(a.name.trim().toLowerCase()) && (!q || a.name.toLowerCase().includes(q)))
    .sort((a, b) => b.count - a.count || a.name.localeCompare(b.name))
    .slice(0, max);
}

/** An event's id as the service takes it: lower case letters, digits and dashes. */
export const validEventId = (id: string): boolean => /^[a-z0-9][a-z0-9-]{1,39}$/.test(id);

/** A timestamp from the service as a date: seconds or milliseconds since 1970, either way. */
export function stampDate(n: number | null | undefined, lang = 'ru-RU'): string {
  if (!n || !Number.isFinite(n) || n <= 0) return '';
  const ms = n < 1e11 ? n * 1000 : n;
  return new Date(ms).toLocaleDateString(lang, { day: 'numeric', month: 'short', year: 'numeric' });
}

/** The Halloween badge is held when the account's page lists it. */
export const PUMPKIN_EVENT = 'halloween-2026';
export const hasPumpkin = (events: readonly { id: string }[] | undefined): boolean => !!events?.some((e) => e.id === PUMPKIN_EVENT);

/** The running event's own badges: the road's, everybody's, with its level, and the sides', for who took one. */
export const EVENT_BADGES = ['season-2-road', 'season-2-sides'] as const;
let eventClaim: Promise<boolean> | null = null;

/** Ask for the event's badges: once a run unless `again`; quiet either way. True when one was given now. */
export function claimEventBadges(again = false): Promise<boolean> {
  if (eventClaim && !again) return eventClaim;
  eventClaim = Promise.all(EVENT_BADGES.map((id) => window.api.badges.claimEvent(id).catch(() => null)))
    .then((rs) => rs.some((r) => !!r && !r.error && r.granted === 1));
  return eventClaim;
}
