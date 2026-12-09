/* A whole-map terrain the game's new map left behind (crates/mm-core/src/game/terrain_age.rs),
 * and the one click that fixes it. The "старая карта" pill opens this window when a fix is on
 * offer: the author's new build for a catalog terrain, or a rebuild on the saved settings for
 * "Своя карта" (its catalog base is refreshed by the build, owner_studios.rs). When the author
 * has not published a build for the new map yet there is nothing to click and the window does
 * not open: the pill's own title says that instead (core/terrain-age.ts staleTerrainText). */
import { esc } from '../../ui/format.ts';
import { catalogName } from '../../ui/catalog-name.ts';
import { staleFix } from '../../core/terrain-age.ts';
import { recById } from './state.ts';

/** What the window was closed with. */
export type StaleMapChoice = 'update' | 'rebuild' | null;

/** The window's markup for a record with a fix on offer. */
export function staleMapHtml(name: string, fix: 'update' | 'rebuild'): string {
  const [btn, advice] = fix === 'update'
    ? [L`Обновить и включить`, L`Автор выложил сборку для новой карты: обнови ландшафт, и он включится обратно.`]
    : [L`Пересобрать`, L`Карту можно пересобрать под новую с теми же настройками — и она включится обратно.`];
  return `
    <div class="confirm-box cover-box" role="dialog" aria-modal="true" aria-labelledby="staleTitle">
      <div class="tool-head">
        <span class="ms">history</span>
        <div>
          <div class="tool-title" id="staleTitle">${esc(L`Карта в игре новее ландшафта «${name}»`)}</div>
          <div class="tool-sub">${esc(L`Dota обновила карту, а ландшафт собран под прежнюю: с ним пропадают деревья, падает FPS и может не работать поиск матча. Он выключен.`)} ${esc(advice)}</div>
        </div>
      </div>
      <div class="confirm-actions">
        <button class="btn btn-primary" data-c="${fix}">${esc(btn)}</button>
        <button class="btn" data-c="close">${esc(L`Закрыть`)}</button>
      </div>
    </div>`;
}

/** Open the window for a record; resolves to what the user chose. */
export function showStaleMap(id: string): Promise<StaleMapChoice> {
  const rec = recById(id);
  const fix = rec?.staleMap ? staleFix(rec) : null;
  if (!rec || (fix !== 'update' && fix !== 'rebuild')) return Promise.resolve(null);
  return new Promise((resolve) => {
    const overlay = document.createElement('div');
    overlay.className = 'confirm-overlay';
    overlay.innerHTML = staleMapHtml(catalogName(rec.name), fix);
    document.body.appendChild(overlay);
    const done = (v: StaleMapChoice) => { overlay.remove(); document.removeEventListener('keydown', onKey); resolve(v); };
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') done(null); };
    overlay.addEventListener('click', (e) => {
      const el = e.target as HTMLElement;
      if (el === overlay) { done(null); return; }
      const c = el.closest<HTMLElement>('[data-c]')?.dataset.c;
      if (c === 'update' || c === 'rebuild') done(c);
      else if (c === 'close') done(null);
    });
    document.addEventListener('keydown', onKey);
    overlay.querySelector<HTMLElement>(`[data-c="${fix}"]`)?.focus();
  });
}
