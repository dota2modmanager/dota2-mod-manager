/* The Clarity profile's two buttons on the Presets screen (presets/ClarityCard.tsx): each asks the
 * core (owner_clarity.rs), says what came of it, and draws the screen again from what is now true. */
import { refreshInstalledIndex } from '../../core/installed.ts';
import { toast } from '../../ui/toast.ts';
import type { PresetsActions } from '../../presets/model.ts';

type Answer = { error?: string; errors?: string[]; left?: string[] };

async function ask(f: () => Promise<Answer>): Promise<Answer> {
  // a channel that rejects must not leave the button spinning: it answers like any failure
  try { return await f(); } catch (err) { return { error: String((err as Error)?.message || err) }; }
}

export function clarityActions(redraw: () => Promise<void>): PresetsActions['clarity'] {
  const after = async () => { await refreshInstalledIndex(); await redraw(); };
  return {
    apply: async () => {
      const r = await ask(() => window.api.clarity.apply());
      if (r.error) toast(r.error, 'error', 7000);
      else if (r.errors?.length) toast(L`Профиль включён не полностью: ${r.errors.join('; ')}`, 'warn', 9000);
      else toast(L`Профиль включён`);
      await after();
    },
    revert: async () => {
      const r = await ask(() => window.api.clarity.revert());
      if (r.error) toast(r.error, 'error', 7000);
      else if (r.errors?.length) toast(L`Вернуть удалось не всё: ${r.errors.join('; ')}`, 'warn', 9000);
      else if (!r.left?.includes('pack')) toast(L`Всё возвращено как было`);
      if (r.left?.includes('decor')) toast(L`Оптимизацию ты менял сам после профиля: она оставлена как есть`, 'warn', 8000);
      if (r.left?.includes('pack')) toast(L`Часть модов профиля уже в общем паке: убери их в «Моих модах»`, 'warn', 9000);
      await after();
    },
  };
}
