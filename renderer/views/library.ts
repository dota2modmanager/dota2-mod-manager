/* My mods: what is installed, and in the order the game loads it.
 *
 * This file reads what the screen shows out of main and hands it to React (library/). Its parts
 * live beside it in views/library/: the state (state.ts), the model (build.ts, rows.ts), what the
 * screen can ask for (actions.ts), what a row's menu does (record-actions.ts), the foreign files
 * (external.ts), imports (import.ts) and the event's rewards shelf (rewards.ts). */
import { state } from '../core/store.ts';
import { onTerrainAges } from '../core/terrain-age.ts';
import { registerView } from '../core/router.ts';
import { applyInstalled, refreshInstalledIndex } from '../core/installed.ts';
import { refreshPatchState, paintMasterSwitch } from '../ui/statusbar.ts';
import { paint } from '../ui/transitions.ts';
import { refreshNotices } from '../ui/notice.ts';
import { loadOrder } from '../library/order.ts';
import { pruneSelection } from '../library/selection.ts';
import { labels } from '../library/labels.ts';
import type { LibRecord } from '../library/types.ts';
import { showLibrary } from '../library/root.tsx';
import { actions } from './library/actions.ts';
import { libraryModel } from './library/build.ts';
import { lib, screen } from './library/state.ts';
import { bindRowSelect } from './library/row-select.ts';
import { onInstalling } from './catalog/install.ts';

export { handleImportResult } from './library/import.ts';

// a visit to the screen draws it fresh, the rows' entrance and all (router.js asks only when stale)
registerView('library', (o) => renderLibrary(!o?.background));
// Ctrl and Shift with a click, Ctrl+A, Escape and Delete over the rows
bindRowSelect(() => actions.bulk('remove'));
// the catalog's answer on the terrains' ages lands after a first draw: the stale pills on the
// rows follow it in place (a fix on offer makes one clickable), the way the catalog's cards do
onTerrainAges(() => { if (lib.records.some((r) => r.staleMap)) draw(); });
// the rewards shelf follows a download in flight; a catalog install can land a reward's mod too
onInstalling(() => { if (state.view === 'library') screen.draw(); });
window.addEventListener('mm:catalog', () => { if (state.view === 'library') screen.draw(); });

/** Read the mods, the folder and the patch state from main again, and draw. */
async function renderLibrary(fresh = false): Promise<void> {
  // Asked all at once: each answer is independent of the others, and one after another they
  // added up to the screen's whole wait. The banners over the list are about the folder on disk
  // right now (a mod can go missing between two visits), so the settings are read again too.
  const [res, settings, repair, master] = await Promise.all([
    window.api.mods.list(),
    window.api.settings.get(),
    window.api.patch.repairState().catch(() => ({ state: 'idle' }) as typeof lib.repair),
    window.api.mods.masterState().then((ms) => !!ms.off, () => false),
    refreshNotices(),
    refreshPatchState(), // the schema conflicts and foreign-patcher banners
  ]);
  state.settings = settings;
  labels.map = state.settings.modLabels || {};
  lib.stuck = res.verifyStuck || [];
  lib.repair = repair;
  // A tool is not a mod: it sits in the app's own folder and the game never mounts it. Its card in
  // the catalog says everything, so it is not listed here; the index below still gets the full
  // list, which is what tells the card it is already downloaded.
  lib.records = (res.installed as LibRecord[]).filter((r) => r.categoryId !== 'tools');
  lib.order = loadOrder(lib.records);
  lib.external = res.external || [];
  lib.slots = res.slots || 0;
  lib.slotCeil = res.slotCeil || 98;
  applyInstalled(res.installed); // the tab's counter and the catalog's badges follow the folder
  state.masterOff = master;
  paintMasterSwitch();
  pruneSelection(lib.sel, lib.records);
  if (fresh) lib.key++;
  await paint(draw);
}

function draw(): void {
  // the rows of a drop are already where they end up (library/drag.ts): that draw moves nothing
  if (lib.still) lib.still = false;
  else lib.motion++;
  showLibrary(libraryModel(), actions);
  lib.moved = '';
}

screen.draw = draw;
screen.reload = async () => {
  await refreshInstalledIndex();
  await renderLibrary();
};
