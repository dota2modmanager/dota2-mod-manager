/* The hunt for the mod that closes Dota right after Play (src/bisect.ts): a quick exit with no new
 * mods to point at offers to halve the mods that are on, and every run after that narrows the pool
 * until one mod is left. The state lives in settings ("bisect"), so the hunt survives a restart of
 * the app; the switching goes through the batch switch (src/switch-many.ts), so the item table is
 * rebuilt once per step, not once per mod. The window draws the hunt's bar from `game:bisect`
 * (renderer/shell/updates.ts). From main's `crates/mm-core/src/owner/owner_bisect.rs`. */
import { bisectFromJson, bisectOutcome, restoreStep, startBisect, type Bisect, type BisectStep } from './bisect.ts';
import { t } from './i18n.ts';
import { switchManyFor } from './switch-many.ts';
import type { AppContext } from './app-context.ts';
import type { Settings } from './settings.ts';
import type { LibRecord } from './types.ts';

/** What the window shows of a hunt: counts of the step, and the culprit with its name once found. */
export interface BisectView { step: number; on: number; pool: number; total: number; found: { id: string; name: string } | null }

/** The event the window draws the hunt's bar from; null once the hunt is over. */
export const BISECT_EVENT = 'game:bisect';

/**
 * @param deps.switchMany  switches a selection of mods, one rebuild for the batch
 * @param deps.blocked     why the game folder cannot be written now (Dota open), or null
 * @param deps.afterStep   after each step's switches: the menu background's fit follows the mods
 */
export function createBisect({ settings, library, installer, schemaService, switchMany, blocked, send, diag, afterStep = () => {} }: {
  settings: Pick<Settings, 'get' | 'set'>;
  library: { list(): LibRecord[]; find(id: string): LibRecord | null | undefined };
  /** for the batch switch, when `switchMany` is not given */
  installer?: AppContext['installer'];
  schemaService?: AppContext['schemaService'];
  switchMany?: (ids: string[], enabled: boolean) => Promise<{ errors: string[] }>;
  blocked: (what: 'toggle') => object | null;
  send: (channel: string, value: unknown) => void;
  diag: (msg: string) => void;
  afterStep?: () => void;
}) {
  const toggle = switchMany ?? switchManyFor({ installer: installer!, library: library as AppContext['library'], settings: settings as AppContext['settings'], schemaService: schemaService! });
  const kept = () => bisectFromJson(settings.get('bisect'));
  const save = (next: Bisect | null) => settings.set('bisect', next);
  const view = (b: Bisect): BisectView => {
    const rec = b.found ? library.find(b.found) : null;
    return { step: b.step, on: b.on.length, pool: b.pool.length, total: b.original.length, found: b.found && rec ? { id: b.found, name: rec.name } : null };
  };
  const state = () => { const b = kept(); return b ? view(b) : null; };
  const emit = () => send(BISECT_EVENT, state());
  /** One step's switches, off first: the mods that go off leave the game before the ones that come back take their pak slots. */
  async function apply(step: BisectStep): Promise<string[]> {
    const errors: string[] = [];
    if (step.off.length) errors.push(...(await toggle(step.off, false)).errors);
    if (step.on.length) errors.push(...(await toggle(step.on, true)).errors);
    afterStep();
    return errors;
  }

  return {
    /** The hunt kept in settings, as the window shows it, or null. */
    state,
    /** "Switch off half of the mods and try again": the hunt begins over the mods that are on. */
    async start(): Promise<object> {
      if (kept()) return { error: t('Поиск виновника уже идёт') };
      const stop = blocked('toggle');
      if (stop) return stop;
      const begun = startBisect(library.list().filter((r) => r.enabled !== false).map((r) => r.id));
      if (!begun) return { error: t('Включено меньше двух модов: делить пополам нечего') };
      // saved before the switching: if the app dies mid-step, the hunt is still there after a
      // restart, and its next verdict narrows the same pool
      save(begun.state);
      diag(`bisect: hunt over ${begun.state.original.length} mods; step 1 leaves ${begun.state.on.length} on`);
      const errors = await apply(begun.step);
      emit();
      return { ok: true, state: view(begun.state), errors };
    },
    /** "Turn back on what you had": the hunt over, the mods it started with back on. With a culprit
     *  found its last step already restored everything else, and the culprit stays off. */
    async restore(): Promise<object> {
      const b = kept();
      if (!b) return { ok: true, state: null };
      if (b.found === null) {
        const stop = blocked('toggle');
        if (stop) return stop;
        diag('bisect: hunt stopped, the mods it started with go back on');
        const errors = await apply(restoreStep(b));
        save(null);
        emit();
        return { ok: true, state: null, errors };
      }
      save(null);
      emit();
      return { ok: true, state: null };
    },
    /** The watch's verdict for a hunt in flight: a quick exit (`crashed`), or a run of a minute or more. */
    async outcome(crashed: boolean): Promise<void> {
      const b = kept();
      // no hunt, or one over: only the user's buttons clear it
      if (!b || b.found !== null) return;
      const next = bisectOutcome(b, crashed);
      // the state goes first: if the switching dies halfway, the next verdict continues from here
      save(next.state);
      const errors = await apply(next.step);
      diag(`bisect: Dota ${crashed ? 'closed early in' : 'ran a minute or more after'} the step's run; ${next.step.off.length} switched off, ${next.step.on.length} back on${errors.length ? `, ${errors.length} error(s)` : ''}`);
      emit();
    },
  };
}

/** The hunt, as the app hands it around. */
export type BisectService = ReturnType<typeof createBisect>;
