/* Giving badges as a moderator, worked out without the DOM (test/profile-give.test.ts): who the
 * moderator typed, what can be given, and which levels it has. A badge is either one of the seven
 * the service counts itself, which a moderator may raise to a level (profile/badges.ts), or an event
 * or award of the catalog, given as it is or at one of its levels. */
import type { BadgeEvent, BadgeTarget, BadgeTargets, LevelBadge } from '../api/app.ts';
import { BADGES, serverBadgeId } from './badges.ts';

/** A profile handle as the service makes it: ten lower case letters and digits. */
const HANDLE = /^[a-z0-9]{10}$/;
const DISCORD_ID = /^\d{17,20}$/;

export interface GiveWho {
  targets: BadgeTargets;
  /** the names sent as both a handle and an author, since the text cannot say which it is */
  both: string[];
}

/** Names pasted in one box: a 17 to 20 digit number is a Discord id, a handle-shaped word is tried
 *  as a handle and as an author name, anything else is an author name. At most fifty of each. */
export function giveTargets(text: string): GiveWho {
  const ids: string[] = [];
  const authors: string[] = [];
  const handles: string[] = [];
  const both: string[] = [];
  const add = (list: string[], v: string) => { if (!list.includes(v)) list.push(v); };
  for (const raw of text.split(/[,\n\r;]+/)) {
    const t = raw.trim();
    if (!t) continue;
    if (DISCORD_ID.test(t)) add(ids, t);
    else {
      add(authors, t);
      if (HANDLE.test(t)) { add(handles, t); add(both, t); }
    }
  }
  const targets: BadgeTargets = {};
  if (ids.length) targets.ids = ids.slice(0, 50);
  if (authors.length) targets.authors = authors.slice(0, 50);
  if (handles.length) targets.handles = handles.slice(0, 50);
  return { targets, both };
}

export const hasTargets = (t: BadgeTargets): boolean => !!(t.ids?.length || t.authors?.length || t.handles?.length);

/** What the service did not find. A word tried both ways is found when anything was done; the rest is reported. */
export function notFound(unknown: readonly string[] | undefined, both: readonly string[], done: number): string[] {
  return (unknown || []).filter((u) => !(done > 0 && both.includes(u)));
}

/** The people to take a badge from, one at a time, in the order to try: the text is one person. */
export function revokeTargets(text: string): BadgeTarget[] {
  const t = text.trim();
  if (!t) return [];
  if (DISCORD_ID.test(t)) return [{ id: t }];
  return HANDLE.test(t) ? [{ handle: t }, { author: t }] : [{ author: t }];
}

export type GiveKind = 'level' | 'award' | 'event';
export interface GiveOption { value: string; kind: GiveKind; label: string; names: string[] | null }

const LEVEL = 'level:';
const BADGE = 'badge:';

/** The badges that can be given: the seven counted ones first, then the awards, then the events. */
export function giveOptions(events: readonly BadgeEvent[]): GiveOption[] {
  const counted = BADGES.map((b): GiveOption => ({
    value: `${LEVEL}${serverBadgeId(b.id)}`, kind: 'level', label: b.name(), names: b.tiers.map((t) => t.name()),
  }));
  const made = (kind: 'award' | 'event') => events.filter((e) => (e.kind === 'award' ? 'award' : 'event') === kind)
    .map((e): GiveOption => ({ value: `${BADGE}${e.id}`, kind, label: e.name, names: e.tiers?.length ? e.tiers : null }));
  return [...counted, ...made('award'), ...made('event')];
}

/** What a chosen option asks the service for. */
export type GiveCall =
  | { kind: 'level'; badge: LevelBadge }
  | { kind: 'badge'; event: string };

export function giveCall(value: string): GiveCall | null {
  if (value.startsWith(LEVEL)) return { kind: 'level', badge: value.slice(LEVEL.length) as LevelBadge };
  if (value.startsWith(BADGE)) return { kind: 'badge', event: value.slice(BADGE.length) };
  return null;
}

/** The level to send: a counted badge needs one (1 to 4); an award with levels takes one, else none. */
export function giveTier(option: GiveOption | undefined, picked: number): number | undefined {
  if (!option?.names) return undefined;
  return Math.max(1, Math.min(option.names.length, Math.floor(picked) || 1));
}

/** Level names typed in one box, separated by commas: up to four, each up to 30 characters; none when empty. */
export function parseTiers(text: string): string[] | undefined {
  const names: string[] = [];
  for (const raw of text.split(/[,;\n]+/)) {
    const t = raw.trim().slice(0, 30);
    if (t && !names.includes(t)) names.push(t);
  }
  return names.length ? names.slice(0, 4) : undefined;
}
