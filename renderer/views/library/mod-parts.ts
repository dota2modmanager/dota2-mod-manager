/* The items inside an installed pack, each with a switch (crates/mm-core/src/install/mod_parts.rs).
 * A pack of a hero's cosmetics carries them at the slots' paths and sewn into the hero's body, often
 * both at once; the core finds each item by its materials, and switching one off takes it out of the
 * body and its slot together, so the hero wears the game's own item there again. */
import { esc } from '../../ui/format.ts';
import { toast } from '../../ui/toast.ts';
import { catalogName } from '../../ui/catalog-name.ts';
import { cosmeticIcon, loadCosmeticIcons } from '../../ui/cosmetic-icons.ts';
import type { ModPart } from '../../api/mods.ts';
import { recById, screen } from './state.ts';

function row(p: ModPart): string {
  const where = [p.inBody && L`в теле героя`, p.inSlot && L`отдельной моделью`, p.fx > 0 && L`эффекты и иконки способностей: ${p.fx}`].filter(Boolean).join(' · ');
  const icon = p.itemId ? cosmeticIcon(p.name) : null;
  return `
    <label class="pick-row parts-row" data-key="${esc(p.key)}">
      <input type="checkbox" class="lib-check" value="${esc(p.key)}"${p.on ? ' checked' : ''}>
      <span class="parts-icon" data-name="${esc(p.itemId ? p.name : '')}">${icon ? `<img src="${esc(icon)}" alt="">` : ''}</span>
      <span class="parts-text">
        <span class="pick-name">${esc(p.name)}</span>
        <span class="pick-sub">${esc([p.slotLabel, where].filter(Boolean).join(' · '))}</span>
      </span>
    </label>`;
}

function body(parts: ModPart[]): string {
  const heroes = [...new Set(parts.map((p) => p.hero))];
  if (heroes.length < 2) return parts.map(row).join('');
  return heroes.map((h) => `
    <div class="parts-hero">${esc(h || L`Без героя`)}</div>
    ${parts.filter((p) => p.hero === h).map(row).join('')}`).join('');
}

/** The pack's items with their switches; written again when the person applies a change. */
export async function modPartsDialog(id: string): Promise<void> {
  const rec = recById(id);
  if (!rec) return;
  const r = await window.api.mods.parts(id);
  if (r.error) { toast(`${catalogName(rec.name)}: ${r.error}`, 'error', 6000); return; }
  const parts = r.parts;
  if (!parts.length) { toast(L`В «${catalogName(rec.name)}» не нашлось предметов героя`, 'warn', 6000); return; }
  const overlay = document.createElement('div');
  overlay.className = 'confirm-overlay';
  overlay.innerHTML = `
    <div class="confirm-box wide">
      <div class="confirm-msg">${esc(L`Предметы в «${catalogName(rec.name)}»`)}</div>
      <div class="pick-sub parts-hint">${esc(L`Выключенный предмет вырезается и из тела героя, и из своего слота, вместе с его эффектами и иконками способностей: на его месте снова будет предмет из игры.`)}</div>
      <div class="pick-head">
        <label class="lib-selectall"><input type="checkbox" class="lib-check" id="partsAll">${L`Все включены`}</label>
        <span class="pick-count" id="partsCount"></span>
      </div>
      <div class="pick-list">${body(parts)}</div>
      <div class="confirm-actions">
        <button class="btn" data-c="no">${L`Отмена`}</button>
        <button class="btn btn-primary" data-c="yes">${L`Применить`}</button>
      </div>
    </div>`;
  document.body.appendChild(overlay);
  const boxes = [...overlay.querySelectorAll<HTMLInputElement>('.pick-list .lib-check')];
  const all = overlay.querySelector('#partsAll') as HTMLInputElement;
  const count = overlay.querySelector('#partsCount') as HTMLElement;
  const sync = () => {
    const n = boxes.filter((b) => b.checked).length;
    count.textContent = `${n} / ${boxes.length}`;
    all.checked = n === boxes.length;
    all.indeterminate = n > 0 && n < boxes.length;
  };
  all.addEventListener('change', () => { boxes.forEach((b) => { b.checked = all.checked; }); sync(); });
  boxes.forEach((b) => b.addEventListener('change', sync));
  sync();
  const names = parts.filter((p) => p.itemId).map((p) => p.name);
  void loadCosmeticIcons(names, (got) => {
    for (const n of got) {
      const src = cosmeticIcon(n);
      if (!src) continue;
      overlay.querySelectorAll<HTMLElement>('.parts-icon').forEach((el) => {
        if (el.dataset.name === n && !el.firstChild) el.innerHTML = `<img src="${esc(src)}" alt="">`;
      });
    }
  });
  const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') close(); };
  const close = () => { overlay.remove(); document.removeEventListener('keydown', onKey); };
  overlay.addEventListener('click', (e) => { if (e.target === overlay) close(); });
  overlay.querySelector('[data-c="no"]')?.addEventListener('click', close);
  const apply = overlay.querySelector('[data-c="yes"]') as HTMLButtonElement;
  apply.addEventListener('click', async () => {
    const off = boxes.filter((b) => !b.checked).map((b) => b.value);
    const was = parts.filter((p) => !p.on).map((p) => p.key);
    if (off.length === was.length && off.every((k) => was.includes(k))) { close(); return; }
    apply.disabled = true;
    const done = await window.api.mods.setParts(id, off);
    apply.disabled = false;
    if (done.error) { toast(`${catalogName(rec.name)}: ${done.error}`, 'error', 6000); return; }
    close();
    toast(off.length
      ? L`«${catalogName(rec.name)}»: выключено предметов: ${off.length}`
      : L`«${catalogName(rec.name)}»: все предметы снова включены`, 'ok', 6000);
    await screen.reload();
  });
  document.addEventListener('keydown', onKey);
}
