/* What the cloud channels may be handed (main's channel_args.rs and channel_profile_args.rs): likes
 * and follows, the author names a person claims, their profile page, the badges, the event, the
 * community presets, the creator's uploads and the reports. src/channel-args.ts merges these in.
 */
import { type Check, fail, str, bool, num, oneOf, optional, list, shape, bytes, json } from './channel-checks.ts';
import { MAX_AUTHOR, MAX_MOD_KEY } from './cloud-social.ts';

const MB = 1024 * 1024;
const ID = str(200, 1);

/** An event's id on the account service: 2-40 of a-z, 0-9 and a dash, not starting with a dash. */
export const BADGE_ID: Check = (v) =>
  (typeof v === 'string' && /^[a-z0-9][a-z0-9-]{1,39}$/.test(v) ? null : fail('an event id of a-z, 0-9 and dashes, 2-40 characters'));

const whole = (max: number): Check => (v) =>
  (typeof v === 'number' && Number.isInteger(v) && v >= 0 && v <= max ? null : fail(`a whole number from 0 to ${max}`));

/** The names of a multi-level award's levels: one to six. */
const TIER_NAMES: Check = (v) => (Array.isArray(v) && v.length === 0 ? fail('1-6 level names') : list(str(30, 1), 6)(v));

const BADGE_EVENT = shape({
  id: BADGE_ID, kind: oneOf('event', 'award'), name: str(60, 1), about: optional(str(200)),
  icon: optional(str(40, 1)), roleId: optional(str(25)), tiers: optional(TIER_NAMES),
});

/** People a moderator names: Discord ids, author names, profile handles; fifty of each at most. */
const TARGETS = shape({
  ids: optional(list(str(25, 5), 50)), authors: optional(list(str(MAX_AUTHOR, 1), 50)), handles: optional(list(str(40, 1), 50)),
});

/** One person: a Discord id, a profile handle or an author name, and only one of them. */
const TARGET: Check = (v) => {
  const bad = shape({ id: optional(str(25, 5)), handle: optional(str(40, 1)), author: optional(str(MAX_AUTHOR, 1)) })(v);
  if (bad) return bad;
  const named = Object.values(v as object).filter((x) => x !== null && x !== undefined).length;
  return named === 1 ? null : fail('exactly one of id, handle, author');
};

/** The badges the service works out itself, which a moderator may raise. */
const LEVEL_BADGE = oneOf('tenure', 'liked', 'author', 'reach', 'presets', 'collector', 'hours');

/** The services a profile link may name; the address is checked apart. */
export const LINK_TYPES = oneOf('github', 'telegram', 'steam', 'discord', 'youtube', 'twitch', 'vk', 'site');

/** A profile link: https, short, nothing a page could be fooled by. Which host goes with which
 *  service the window checks (renderer/profile/links.ts); here only a plain https address. */
export const HTTPS_LINK: Check = (v) => {
  const bad = str(300, 9)(v);
  if (bad) return bad;
  const s = v as string;
  const ok = s.startsWith('https://') && s.length > 8 && !/[\s\p{Cc}]/u.test(s) && !s.slice(8).split('/')[0].includes('@');
  return ok ? null : 'an https address';
};

const SECTIONS = ['works', 'badges', 'links', 'presets', 'likes', 'follows', 'stats'];
/** What a person chose to show on their profile page, as the account service reads it. */
const PEOPLE_CHOICE = shape({
  visibility: optional(oneOf('public', 'private')),
  show: optional(shape(Object.fromEntries(SECTIONS.map((k) => [k, optional(bool)])))),
  links: optional(list(shape({ type: LINK_TYPES, url: HTTPS_LINK }), 8)),
  pinned: optional(shape({ works: optional(list(str(300, 1), 6)), badges: optional(list(str(40, 1), 3)) })),
});

const none = [
  'social:state', 'profile:stats', 'authors:list', 'authors:mine', 'authors:pending', 'people:mine',
  'badges:events', 'badges:claimPumpkin', 'event:rewardsManifest', 'event:road', 'event:state',
  'creator:accept', 'creator:history', 'diag:sent', 'telemetry:preview', 'telemetry:newId',
  'crash:unseen', 'crash:seen', 'crash:send', 'catalog:changed',
];

/** The checks, by channel. */
export const CLOUD_ARGS: Record<string, Check[]> = {
  ...Object.fromEntries(none.map((c) => [c, []])),
  'social:mark': [oneOf('like', 'follow'), str(MAX_MOD_KEY, 1), bool],
  'profile:submissions': [str(MAX_AUTHOR, 1)],
  'profile:syncStats': [optional(bool)],
  'profile:readStats': [str(24, 24)],
  'event:giftRedeem': [str(64, 1)],
  'event:download': [str(MAX_MOD_KEY, 1)],
  'event:act': [str(16, 1), json(2048)],
  'event:rewardInstall': [shape({ id: str(100, 1) })],
  'community:list': [optional(bool)],
  'community:publish': [ID, optional(str(500))],
  'community:unpublish': [ID],
  'community:vote': [ID, num(-1, 1)],
  'community:take': [ID],
  'authors:claim': [str(MAX_AUTHOR, 1)],
  'authors:unclaim': [str(MAX_AUTHOR, 1)],
  'authors:decide': [str(MAX_AUTHOR, 1), bool, optional(str(300))],
  'people:save': [PEOPLE_CHOICE],
  'people:get': [str(MAX_AUTHOR, 1)],
  'badges:saveEvent': [BADGE_EVENT],
  'badges:grant': [BADGE_ID, TARGETS, optional(whole(6))],
  'badges:claimEvent': [BADGE_ID],
  'badges:revoke': [BADGE_ID, TARGET],
  'badges:setLevel': [LEVEL_BADGE, whole(4), TARGETS],
  'creator:fromRecord': [ID],
  'creator:upload': [ID, optional(list(optional(bytes(8 * MB)), 3))],
  'diag:send': [shape({ note: str(4000, 3), shots: optional(list(str(6 * MB), 3)), discord: optional(bool) })],
  'diag:forget': [str(6, 6)],
};
