/* Where an installed copy looks for a new version, and on which channel.
 *
 * Moved out of main.js on 2026-09-19, unchanged in what it does, so the beta channel had
 * somewhere to live and so this could be tested against a stand-in for electron-updater rather
 * than only by releasing something.
 *
 * Two feeds. GitHub is the origin; https://cdn.dota2modmanager.com/updates/ is a copy this
 * project also owns, tried only after GitHub fails. On 2026-08-17 GitHub was down for three
 * hours, which meant no installed copy could check for or fetch an update, and nobody noticed,
 * because an app that fails to update looks exactly like an app. Each four-hourly round starts at
 * GitHub again: the mirror is for the hours it is down, not a place to settle into.
 *
 * Two channels. Everybody reads `latest`; the testers the maintainer picked read `beta`, which is
 * a different manifest (beta.yml) in the same place. src/beta.ts decides who is on which, and the
 * decision is re-read rather than remembered: a tester taken off the list is back on the stable
 * channel at the next check, without anybody touching their machine.
 *
 * A portable copy cannot replace itself: electron-updater installs by handing the download to the
 * NSIS installer, and a portable build has none, so it would download 100 MB and then fail
 * quietly. It still looks, and says where the new copy lives.
 *
 * A Mac copy cannot replace itself either: the bundle is ad-hoc signed, and Squirrel.Mac installs
 * only an update signed by the same developer. It is `manual`: it looks (src/updater-mac.ts stands in
 * for electron-updater there) and sends the window to the release page for the .dmg.
 */
import { BETA_CHANNEL } from './beta.ts';

/** What of electron-updater's AppUpdater this drives; the tests hand in a stand-in. */
export interface UpdaterLike {
  channel: string | null;
  allowPrerelease: boolean;
  autoDownload: boolean;
  setFeedURL(options: Record<string, unknown>): void;
  checkForUpdates(): unknown;
  on(event: 'update-available' | 'update-downloaded', fn: (info: { version: string }) => void): unknown;
  on(event: 'error', fn: (err: unknown) => void): unknown;
}

/** What the window is told: a version exists, is fetched, is to be fetched beside a portable copy, or from the release page. */
export type UpdateNews = { type: 'available' | 'portable' | 'download' | 'downloaded'; version: string };

/** The copy of each release this project keeps, for the hours GitHub is not answering. */
export const MIRROR = 'https://cdn.dota2modmanager.com/updates/';
const GITHUB = { provider: 'github', owner: 'dota2modmanager', repo: 'dota2-mod-manager' };
/** How often an open window looks again. */
export const EVERY = 4 * 60 * 60 * 1000;

/* One address for both channels: electron-updater asks for latest.yml or beta.yml by itself, and
   the mirror carries both (tools/mirror-plan.js). */
export const mirrorFor = (): string => MIRROR;

/**
 * @param deps.autoUpdater  electron-updater's, or a stand-in in the tests
 * @param deps.channel      'latest' or 'beta', read fresh on every check
 * @param deps.send         tells the window an update exists
 * @param deps.every        so a test does not wait four hours
 */
export function createUpdater({
  autoUpdater, isPortable = false, manual = false, channel = () => 'latest', send = () => {}, log = () => {},
  // ms first, to read as "every four hours, do this"; setInterval takes them the other way round
  every = (ms, fn) => setInterval(fn, ms),
}: {
  autoUpdater: UpdaterLike;
  isPortable?: boolean;
  /** a copy that cannot install an update: told of a version, pointed at the release page */
  manual?: boolean;
  channel?: () => string;
  send?: (news: UpdateNews) => void;
  log?: (msg: string) => void;
  every?: (ms: number, fn: () => void) => unknown;
}) {
  let lastError: string | null = null;
  let portableVersion: string | null = null;
  let onMirror = false;

  /** Point electron-updater at a feed for this channel, and say which one it is. */
  function aim(useMirror: boolean): boolean {
    const name = channel();
    autoUpdater.channel = name;
    // a beta is a prerelease on GitHub, and the stable channel must never be offered one
    autoUpdater.allowPrerelease = name === BETA_CHANNEL;
    try {
      autoUpdater.setFeedURL(useMirror ? { provider: 'generic', url: mirrorFor() } : { ...GITHUB });
    } catch (err) {
      log(`update feed unusable: ${(err as Error)?.message || err}`);
      return false;
    }
    onMirror = useMirror;
    return true;
  }

  function check() {
    if (!aim(onMirror)) return;
    Promise.resolve(autoUpdater.checkForUpdates()).catch(() => {});
  }

  function start() {
    autoUpdater.autoDownload = !isPortable && !manual;

    autoUpdater.on('update-available', (info) => {
      if (manual) { send({ type: 'download', version: info.version }); return; }
      if (isPortable) portableVersion = info.version;
      send({ type: isPortable ? 'portable' : 'available', version: info.version });
    });
    autoUpdater.on('update-downloaded', (info) => send({ type: 'downloaded', version: info.version }));

    // Silent for the user - being offline is not something to interrupt anybody about - but
    // remembered, because "it never updates" is a support question and this is the answer to it.
    autoUpdater.on('error', (err) => {
      lastError = String((err as Error)?.message || err).slice(0, 500);
      if (onMirror) return;
      log(`update check failed on GitHub, trying the mirror: ${lastError}`);
      if (aim(true)) Promise.resolve(autoUpdater.checkForUpdates()).catch(() => {});
    });

    check();
    every(EVERY, () => {
      onMirror = false; // every round starts at the origin
      check();
    });
  }

  /**
   * The channel may have changed: the switch was flipped, the account signed out, or the signed
   * list stopped naming it. Re-aim and look again, so the answer arrives now rather than in four
   * hours.
   */
  function recheck() {
    onMirror = false;
    check();
    return channel();
  }

  return {
    start,
    recheck,
    lastError: () => lastError,
    portableVersion: () => portableVersion,
    channel: () => channel(),
  };
}

