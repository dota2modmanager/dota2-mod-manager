/* Match mode's listener (src/match-mode.ts): the port Dota posts its reports to, and the file in the
 * game that tells Dota where it is (src/match-gsi.ts). Set up when match mode is switched on and at the
 * app's start; an error is kept for the pill, and tried again from the dialog's refresh.
 *
 * The Tauri build's set_up and its helpers in crates/mm-core/src/owner/owner_match.rs, ported.
 */
import crypto from 'node:crypto';

import { t } from './i18n.ts';
import * as gsi from './match-gsi.ts';
import { isOn } from './match-hold.ts';
import type { MatchDeps, Timings, Watch } from './match-watch.ts';

/** The listener and the file: set up, tried again, and stopped. */
export function createListener({ deps, w, ms, now, onReport }: {
  deps: MatchDeps; w: Watch; ms: Timings; now: () => number;
  /** a report that carried the token */
  onReport: (r: gsi.Report) => void;
}) {
  const { settings, diag, running } = deps;
  const on = () => isOn(settings);

  /** The token the file gives Dota, made once and kept. */
  function token(): string {
    const kept = settings.get('matchModeToken');
    if (typeof kept === 'string' && kept) return kept;
    const made = crypto.randomUUID().replace(/-/g, '');
    settings.set('matchModeToken', made);
    return made;
  }

  /** The file in place for the game in the settings, naming `port`; a change while Dota is open is owed a restart. */
  function putFile(port: number): string | null {
    const game = settings.get('dotaGamePath');
    if (!game) return t('Сначала укажи путь к Dota 2 в настройках');
    try {
      if (gsi.writeCfg(game, port, token())) {
        diag(`match mode: wrote ${gsi.cfgPath(game)}`);
        if (running()) w.restart = true;
      }
      return null;
    } catch (e) {
      return t('Не удалось записать файл для Dota: {0}', (e as Error).message);
    }
  }

  /** The listener, unless one runs: its port, null while another call is still opening it, or why not. */
  async function open(): Promise<{ port: number } | { error: string } | null> {
    if (w.listener) return { port: w.listener.port };
    if (w.opening) return null;
    w.opening = true;
    const last = settings.get('matchPort');
    try {
      const listener = await gsi.listen((deps.ports ?? gsi.ports)(typeof last === 'number' ? last : null), (body) => {
        const r = gsi.parse(body, token());
        if (r) onReport(r);
      });
      w.listener = listener;
      settings.set('matchPort', listener.port);
      diag(`match mode: listening on 127.0.0.1:${listener.port}`);
      return { port: listener.port };
    } catch (e) {
      const err = e as NodeJS.ErrnoException;
      diag(`match mode: no listener: ${err.message}`);
      return { error: err.code === 'EADDRINUSE' || err.code === 'EACCES'
        ? t('Порты {0}-{1} заняты другими программами: Dota не сможет сообщить о матче', gsi.PORT, gsi.PORT + gsi.PORT_SPAN - 1)
        : err.message };
    } finally {
      w.opening = false;
    }
  }

  async function stop() {
    const l = w.listener;
    w.listener = null;
    if (l) { await l.close(); diag('match mode: listener stopped'); }
  }

  /** Detection set up: the listener open, then the file written with the port it got. An error is kept for the pill. */
  async function setUp() {
    const opened = await open();
    if (opened === null) return; // another switch is opening it, and sets up when it is done
    const error = 'error' in opened ? opened.error : putFile(opened.port);
    // a retry that fails the same way says nothing new
    if (error && error !== w.error) diag(`match mode: ${error}`);
    w.error = error;
  }

  /** Detection that failed to set up tried again from the dialog's refresh, at most every so often. */
  async function retrySetUp() {
    const due = w.retryAt === null || now() >= w.retryAt;
    if (!on() || !due || !w.error) return;
    w.retryAt = now() + ms.retry;
    await setUp();
  }

  return { setUp, retrySetUp, stop };
}
