/* What the app sees of the game after Play: whether Dota is open (src/game-watch.ts, for the
 * status bar and the channels that write the game) and whether it closed seconds after Play
 * (src/crash-watch.ts). The two share one answer from the system, asked by the game watch. Play
 * itself is src/ipc-launch.ts. */
import { createGameWatch, type GameWatch } from './game-watch.ts';
import { createCrashWatch } from './crash-watch.ts';
import { dotaIsRunning } from './game-upkeep.ts';
import { PlayClock, enabledMods } from './usage-stats.ts';
import type { Settings } from './settings.ts';
import type { Library } from './library.ts';

/**
 * Both watches over one process check.
 * @param send  to the window, when there is one
 * @returns the game watch, which the gate asks, and `launched`, which Play calls
 */
export function watchGame({ settings, library, diag, send, isRunning = () => dotaIsRunning(), onRunning = () => {}, onVerdict = () => {}, play }: {
  settings: Pick<Settings, 'get' | 'set'>;
  library: Pick<Library, 'list'>;
  diag: (msg: string) => void;
  send: (channel: string, value: unknown) => void;
  isRunning?: () => Promise<boolean>;
  /** Dota opened or closed (match mode's onRunning), after the window is told */
  onRunning?: (running: boolean) => void;
  /** a run's verdict, for the hunt for a mod that closes Dota (src/bisect-service.ts): a quick exit
   *  after Play, or a run of a minute or more */
  onVerdict?: (crashed: boolean) => void;
  /** the hours played with a mod on, for the profile page: whether the master switch is off, and
   *  where a minute of play goes (src/usage-stats.ts) */
  play?: { masterOff: () => boolean; count: (ms: number) => void };
}): { gameWatch: GameWatch; launched: () => void; expectedClose: () => void } {
  const crashWatch = createCrashWatch({
    lastGood: () => settings.get('lastGoodGameAt') ?? null, setLastGood: (at) => settings.set('lastGoodGameAt', at), mods: () => library.list(),
  });
  const clock = new PlayClock();
  // the master switch is a look at the mods folder: asked only while Dota is or was just open
  const onLook = (open: boolean) => {
    if (!play) return;
    const withMods = (open || clock.running()) && enabledMods(library.list()).length > 0 && !play.masterOff();
    const ms = clock.tick(open, withMods, Date.now());
    if (ms !== null) play.count(ms);
  };
  const gameWatch = createGameWatch({ isRunning, onLook, send: (running) => {
    send('game:running', running);
    const before = settings.get('lastGoodGameAt');
    const exit = crashWatch.running(running);
    if (exit) { diag(`Dota closed ${exit.seconds}s after Play; new since the last game: ${exit.suspects.length}`); send('game:quickExit', exit); }
    onRunning(running);
    // after the quick-exit event: the hunt's own step lands as "game:bisect" and takes the bar over
    if (exit) onVerdict(true);
    else if (settings.get('lastGoodGameAt') !== before) onVerdict(false);
  } });
  return { gameWatch, launched: () => crashWatch.launched(), expectedClose: () => crashWatch.expectedClose() };
}
