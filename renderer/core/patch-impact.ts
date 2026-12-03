/* Catalog mods a Dota update reached after their upload: asked of main once a session
 * (crates/mm-core/src/catalog/patch_impact.rs) and read by the mod's window, the only place that
 * speaks of it (catalog/patch-mark.ts says why the cards do not).
 *
 * Until the answer comes, nothing is said; a window already open is drawn again through
 * onPatchImpact (views/catalog/mod-window.ts). Offline with nothing kept, the answer is empty: a
 * note missing is the quiet way for this to fail. */
import { keyOf } from './keys.ts';
import type { PatchMark } from '../api/content.ts';

let marks: Record<string, PatchMark> | null = null;
let asked = false;
const listeners = new Set<() => void>();

/** The open window follows the answer through here. */
export function onPatchImpact(fn: () => void): () => void {
  listeners.add(fn);
  return () => { listeners.delete(fn); };
}

function ask(): void {
  if (asked) return;
  asked = true;
  const answer = (m: Record<string, PatchMark> | null | undefined) => {
    marks = m || {};
    for (const fn of listeners) fn();
  };
  window.api.catalog.patchImpact().then((r) => answer(r?.marks)).catch(() => answer(null));
}

/** The mark of a catalog mod, or null: none, not asked yet, or a mod the catalog does not date. */
export function patchMarkOf(categoryId: string, mod: { name: string; _custom?: boolean } | null | undefined): PatchMark | null {
  if (!mod || mod._custom || categoryId === 'tools') return null;
  if (!marks) { ask(); return null; }
  return marks[keyOf(categoryId, mod.name, null)] || null;
}

/** Asked again after a game update, when the marks may have moved. */
export function forgetPatchImpact(): void {
  asked = false;
  marks = null;
  for (const fn of listeners) fn();
}
