/* The item hub's "Dress all heroes" and its undo (src/dress-all.ts), and the effects a hero's slots
 * offer, which the window reads apart from the slots when it opens a hero (renderer/views/catalog/
 * lists.ts loadSlotEffects). Each writes the game once, in the background, as a pick does. */
import { electron } from './electron.ts';
import { errorText } from './error-text.ts';
import { dressAll, undressAll } from './dress-all.ts';
import { runSteps } from './steps.ts';
import type { AppContext } from './app-context.ts';

/** Register this module's channels, over the services src/main.ts hands it. */
export function registerDressIpc({ blocked, library, schemaService }: Pick<AppContext, 'blocked' | 'library' | 'schemaService'>): void {
  const { ipcMain } = electron();
  // a random whole set on every hero, in one go; a hero already wearing a pick keeps it unless the window says otherwise
  ipcMain.handle('cosmetics:dressAll', async (e, keepWorn) => {
    const stop = blocked('cosmetics');
    if (stop) return stop;
    try {
      const seed = process.hrtime.bigint();
      const done = dressAll(library, schemaService, schemaService.vanilla(), keepWorn !== false, seed);
      await schemaService.refreshInBackground();
      return { ok: true, ...done };
    } catch (err) { return { error: errorText(err) }; }
  });
  // what "dress all" put on and the player left as it was, off again
  ipcMain.handle('cosmetics:undressAll', async () => {
    const stop = blocked('cosmetics');
    if (stop) return stop;
    try {
      const heroes = undressAll(library);
      if (heroes > 0) await schemaService.refreshInBackground();
      return { ok: true, heroes };
    } catch (err) { return { error: errorText(err) }; }
  });
  // the effects each slot offers depend on the game's table alone: read with the slots once per table
  let memo: { text: string; fx: Map<string, unknown> } | null = null;
  ipcMain.handle('cosmetics:effects', async (e, wanted) => {
    try {
      const text = schemaService.vanilla();
      if (memo?.text !== text) {
        const { slots } = await runSteps(schemaService.cosmeticSlotsSteps());
        memo = { text, fx: new Map(slots.flatMap((s) => (s.effects ? [[s.slot, s.effects] as [string, unknown]] : []))) };
      }
      const fx = memo.fx;
      return Object.fromEntries((wanted as string[]).flatMap((slot) => (fx.has(slot) ? [[slot, fx.get(slot)]] : [])));
    } catch { return {}; }
  });
}
