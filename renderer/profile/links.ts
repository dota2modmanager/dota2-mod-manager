/* The links on a profile, worked out without the DOM (test/profile-links.test.ts): which services,
 * what each accepts, and the address a nickname turns into. A link is always https and always on
 * its own service's domain, so a profile cannot carry somebody to a page that pretends to be
 * Steam; "Website" takes any https address. Kept in the app's settings (`profileLinks`,
 * owner/channel_args.rs checks the shape again) for the catalog's service to show to others. */

export type LinkType = 'github' | 'telegram' | 'steam' | 'discord' | 'youtube' | 'twitch' | 'vk' | 'site';

export interface ProfileLink { type: LinkType; url: string }

export const MAX_LINKS = 8;

interface LinkKind {
  label: string;
  icon: string;
  /** the hosts its addresses live on; empty for any */
  hosts: string[];
  /** what to type, shown in the field */
  hint: string;
  /** a bare nickname or id made into an address, or null when it cannot be one */
  fromName?: (name: string) => string | null;
}

const NAME = /^[A-Za-z0-9_.-]{2,64}$/;
const named = (base: string) => (n: string) => (NAME.test(n) ? `${base}${n}` : null);

export const LINK_KINDS: Record<LinkType, LinkKind> = {
  github: { label: 'GitHub', icon: 'code', hosts: ['github.com'], hint: 'github.com/name', fromName: named('https://github.com/') },
  telegram: { label: 'Telegram', icon: 'send', hosts: ['t.me', 'telegram.me'], hint: '@name', fromName: named('https://t.me/') },
  steam: {
    label: 'Steam', icon: 'sports_esports', hosts: ['steamcommunity.com'], hint: 'steamcommunity.com/id/name',
    fromName: (n) => (/^\d{17}$/.test(n) ? `https://steamcommunity.com/profiles/${n}` : NAME.test(n) ? `https://steamcommunity.com/id/${n}` : null),
  },
  discord: {
    label: 'Discord', icon: 'forum', hosts: ['discord.com', 'discord.gg'], hint: 'discord.gg/invite',
    fromName: (n) => (/^\d{17,20}$/.test(n) ? `https://discord.com/users/${n}` : null),
  },
  youtube: { label: 'YouTube', icon: 'smart_display', hosts: ['youtube.com', 'youtu.be'], hint: '@channel', fromName: named('https://www.youtube.com/@') },
  twitch: { label: 'Twitch', icon: 'live_tv', hosts: ['twitch.tv'], hint: 'twitch.tv/name', fromName: named('https://www.twitch.tv/') },
  vk: { label: 'VK', icon: 'group', hosts: ['vk.com', 'vk.ru'], hint: 'vk.com/name', fromName: named('https://vk.com/') },
  site: { label: '', icon: 'language', hosts: [], hint: 'https://…' },
};

export const LINK_TYPES = Object.keys(LINK_KINDS) as LinkType[];

const onHost = (host: string, hosts: string[]): boolean =>
  !hosts.length || hosts.some((h) => host === h || host.endsWith(`.${h}`));

/** What was typed, as the address the profile keeps, or the reason it will not do. */
export function normalizeLink(type: LinkType, input: string): { url: string } | { error: 'empty' | 'scheme' | 'host' | 'name' } {
  const kind = LINK_KINDS[type];
  const raw = input.trim();
  if (!raw) return { error: 'empty' };
  const bare = raw.replace(/^@/, '');
  if (!/^[a-z]+:\/\//i.test(raw) && !raw.includes('/') && !raw.includes('.') && kind.fromName) {
    const url = kind.fromName(bare);
    return url ? { url } : { error: 'name' };
  }
  let u: URL;
  try {
    u = new URL(/^[a-z]+:\/\//i.test(raw) ? raw : `https://${raw}`);
  } catch {
    return { error: kind.fromName ? 'name' : 'scheme' };
  }
  if (u.protocol !== 'https:' || u.username || u.password) return { error: 'scheme' };
  const host = u.hostname.toLowerCase();
  if (!onHost(host, kind.hosts)) return { error: 'host' };
  if (u.href.length > 300) return { error: 'name' };
  return { url: u.href };
}

/** The stored list, kept only in its shape: known services, https, at most MAX_LINKS, no repeats. */
export function readLinks(raw: unknown): ProfileLink[] {
  if (!Array.isArray(raw)) return [];
  const out: ProfileLink[] = [];
  for (const l of raw) {
    if (!l || typeof l !== 'object') continue;
    const { type, url } = l as { type?: unknown; url?: unknown };
    if (typeof type !== 'string' || !(type in LINK_KINDS) || typeof url !== 'string') continue;
    const n = normalizeLink(type as LinkType, url);
    if ('url' in n && !out.some((o) => o.url === n.url)) out.push({ type: type as LinkType, url: n.url });
    if (out.length === MAX_LINKS) break;
  }
  return out;
}

/** A link as people read it: the address without the scheme and the trailing slash. */
export const shortLink = (url: string): string => url.replace(/^https:\/\/(www\.)?/, '').replace(/\/$/, '');
