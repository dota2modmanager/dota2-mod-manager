/* How a Mac copy learns of a new version, in electron-updater's place (src/updater.ts).
 *
 * The .dmg is ad-hoc signed and not notarized, and Squirrel.Mac installs only an update signed by
 * the same developer, so nothing could be fetched and installed anyway. The release publishes no
 * latest-mac.yml for the same reason. What is left is the version: GitHub's newest release, or
 * the mirror's latest.yml in the hours GitHub is down, both naming the version every platform
 * ships. The window then offers the release page (renderer/shell/updates.ts, 'download').
 *
 * Stable only, as the Rust build's Mac copy was: GitHub's "latest release" is never a prerelease,
 * and a tester's beta has no page that /releases/latest answers with.
 */
import { cmpVersion } from './remote-config-format.ts';
import type { UpdaterLike } from './updater.ts';

/** The newest stable release, as the API answers it. */
export const RELEASE_API = 'https://api.github.com/repos/dota2modmanager/dota2-mod-manager/releases/latest';

/** What of fetch this reads: the status and the body as text. */
type Get = (url: string, init: { headers: Record<string, string> }) => Promise<{ ok: boolean; status: number; text(): Promise<string> }>;

/** The version a GitHub release names in its tag, without the v; null for anything else. */
export function tagVersion(json: string): string | null {
  try {
    const tag = String((JSON.parse(json) as { tag_name?: unknown }).tag_name ?? '').trim().replace(/^v/, '');
    return /^\d+\.\d+\.\d+/.test(tag) ? tag : null;
  } catch {
    return null;
  }
}

/** The version an electron-updater feed (latest.yml) names on its top line; null when it names none. */
export function feedVersion(yml: string): string | null {
  const m = /^version:\s*['"]?(\d+\.\d+\.\d+[^'"\s]*)/m.exec(yml);
  return m ? m[1] : null;
}

/**
 * A stand-in for electron-updater that only looks. setFeedURL picks the source: GitHub's API for
 * the github provider, `<url>latest.yml` for the mirror's generic one. A version newer than
 * `current` fires update-available; a failure fires error, which sends createUpdater to the mirror.
 */
export function releasePageUpdater({ current, get }: { current: string; get: Get }): UpdaterLike & { quitAndInstall(): void } {
  const handlers: { available: ((info: { version: string }) => void)[]; error: ((err: unknown) => void)[] } = { available: [], error: [] };
  let mirror: string | null = null;

  async function look(): Promise<void> {
    const url = mirror ? `${mirror}latest.yml` : RELEASE_API;
    try {
      const res = await get(url, { headers: mirror ? {} : { accept: 'application/vnd.github+json' } });
      if (!res.ok) throw new Error(`${url} answered ${res.status}`);
      const body = await res.text();
      const version = mirror ? feedVersion(body) : tagVersion(body);
      if (!version) throw new Error(`${url} names no version`);
      if (cmpVersion(version, current) > 0) for (const fn of handlers.available) fn({ version });
    } catch (err) {
      for (const fn of handlers.error) fn(err);
    }
  }

  return {
    channel: null,
    allowPrerelease: false,
    autoDownload: false,
    setFeedURL(options) {
      mirror = options.provider === 'generic' && typeof options.url === 'string' ? options.url : null;
    },
    checkForUpdates: () => look(),
    on(event: 'update-available' | 'update-downloaded' | 'error', fn: ((info: { version: string }) => void) | ((err: unknown) => void)) {
      if (event === 'update-available') handlers.available.push(fn as (info: { version: string }) => void);
      else if (event === 'error') handlers.error.push(fn as (err: unknown) => void);
      return this;
    },
    quitAndInstall() {
      throw new Error('a Mac copy installs from the release page');
    },
  };
}
