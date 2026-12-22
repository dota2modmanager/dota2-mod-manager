/* Match mode (src/match-mode.ts) handed what it needs of the running app: Dota closed and started,
 * the item builder's build, Steam's launch options, and the heads-up as a system notification.
 *
 * The Tauri build sends the heads-up on Windows as a "reminder" toast (src-tauri/src/toast_windows.rs):
 * Windows turns Do not disturb on while a game runs, and a plain notification then goes to the panel
 * without a banner, where a reminder still shows. Electron's Notification takes the same toast XML.
 * Its button and a click open d2mm:// links, which Windows hands to the running app (src/deep-links.ts).
 * Elsewhere a plain notification: a click puts Restart & play in focus, and macOS's button presses it.
 */
import { execFile } from 'node:child_process';

import { electron } from './electron.ts';
import { launchOptions, steamAccountDir } from './gamelang-steam.ts';
import { launchFlag } from './match-gsi.ts';
import { createMatchMode, type MatchMode as Mode } from './match-mode.ts';
import { createShuffle, type Shuffle, type ShuffleDeps } from './shuffle.ts';

/** Match mode as the app has it: with the shuffle, which rolls at the close match mode sees. */
export type MatchMode = Mode & { shuffle: Shuffle };
import { RESTART_LINK, SHOW_LINK } from './match-notify.ts';
import type { MatchDeps, Notifier } from './match-watch.ts';
import type { BrowserWindow } from 'electron';

const DOTA = { win32: 'dota2.exe', other: 'dota2' };

/** The command that asks Dota to close, as its window's close button does, or with `force` ends it. */
export function closeCommand(platform: string, force: boolean): [string, string[]] {
  if (platform === 'win32') return ['taskkill', [...(force ? ['/F'] : []), '/IM', DOTA.win32]];
  // -x and never -f: the latter would also match the Steam command line that mentions the game
  return ['pkill', [force ? '-KILL' : '-TERM', '-x', DOTA.other]];
}

/** Ask Dota to close: resolves when the system signalled it, which is not the same as it being gone. */
export function closeDota(force: boolean, { platform = process.platform, run = execFile as typeof execFile } = {}): Promise<void> {
  const [cmd, args] = closeCommand(platform, force);
  return new Promise((resolve, reject) => {
    run(cmd, args, { windowsHide: true }, (err, stdout, stderr) => {
      if (!err) { resolve(); return; }
      const said = String(stderr || stdout || '').trim() || err.message;
      reject(new Error(`${cmd}: ${said}`));
    });
  });
}

const escape = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;').replace(/'/g, '&apos;');

/** The Windows reminder: the words, the button that opens RESTART_LINK, Dismiss, and a click opening SHOW_LINK. */
export function toastXml(title: string, body: string, button: string): string {
  return `<toast scenario="reminder" activationType="protocol" launch="${escape(SHOW_LINK)}"><visual><binding template="ToastGeneric">`
    + `<text>${escape(title)}</text><text>${escape(body)}</text></binding></visual><actions>`
    + `<action activationType="protocol" arguments="${escape(RESTART_LINK)}" content="${escape(button)}"/>`
    + '<action activationType="system" arguments="dismiss" content=""/></actions></toast>';
}

/** The heads-up as a system notification; nothing is shown while the window is in front of the player. */
export function createNotifier({ win, focusRestart, diag, platform = process.platform }: {
  win: () => BrowserWindow | null;
  /** the link's work, for a click this process hears itself */
  focusRestart: (press: boolean) => void;
  diag: (msg: string) => void;
  platform?: string;
}): Notifier {
  const { Notification } = electron();
  let shown: Electron.Notification | null = null;
  let last: { title: string; button: string } | null = null;

  function put(title: string, body: string, button: string, silent: boolean) {
    const n = platform === 'win32'
      ? new Notification({ toastXml: toastXml(title, body, button) })
      : new Notification({ title, body, silent, actions: platform === 'darwin' ? [{ type: 'button', text: button }] : [] });
    n.on('click', () => focusRestart(false));
    n.on('action', () => focusRestart(true));
    n.on('failed', (_e, error) => diag(`match mode: the notification failed: ${error}`));
    shown?.close();
    shown = n;
    n.show();
  }

  return {
    show(title, body, button) {
      const w = win();
      if (w && w.isVisible() && w.isFocused()) return false;
      if (!Notification.isSupported()) { diag('match mode: notifications are not supported here'); return false; }
      last = { title, button };
      put(title, body, button, false);
      return true;
    },
    // Electron cannot rename a notification where it is: the one up is put up again, quietly
    rename(body) {
      if (!shown || !last) return;
      put(last.title, body, last.button, true);
    },
    hide() {
      shown?.close();
      shown = null;
      last = null;
    },
  };
}

/** Match mode, built over the app. `game` is the game watch and the crash watch's part in it. */
export function matchModeForApp({ settings, library, diag, win, schemaService, isRunning, running, expectClose, launch, focusRestart, blocked, modsOff }: Pick<MatchDeps, 'settings' | 'diag' | 'isRunning' | 'running' | 'expectClose' | 'launch'> & Pick<ShuffleDeps, 'library' | 'blocked' | 'modsOff'> & {
  win: () => BrowserWindow | null;
  schemaService: ShuffleDeps['schemaService'] & { cancel(): unknown };
  focusRestart: (press: boolean) => void;
}): MatchMode {
  const shuffle: Shuffle = createShuffle({
    settings, library, schemaService, blocked, modsOff, log: diag,
    restarting: () => mode.restarting(),
    send: (channel, what) => win()?.webContents.send(channel, what),
  });
  const mode = createMatchMode({
    settings, library, diag, running, isRunning, expectClose, launch, shuffle,
    send: (channel, value) => win()?.webContents.send(channel, value),
    closeDota: (force) => closeDota(force),
    build: async () => {
      // through the shuffle: after a close this is the build writing its roll, and one that fails takes it back
      const r = await shuffle.carry(schemaService.refreshInBackground());
      return r.error ? { error: r.error } : {};
    },
    cancelBuilds: () => { schemaService.cancel(); },
    launchFlag: () => {
      const game = settings.get('dotaGamePath');
      return launchFlag(launchOptions(game), !!steamAccountDir(game));
    },
    notifier: createNotifier({ win, focusRestart, diag }),
  });
  return Object.assign(mode, { shuffle });
}
