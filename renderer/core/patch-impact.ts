/* Catalog mods a Dota update reached after their upload: asked of main once a session
 * (crates/mm-core/src/catalog/patch_impact.rs) and handed to every card and the mod's window.
 *
 * Until the answer comes, nothing is marked; it comes in place, card by card, through
 * onPatchImpact (catalog/card/hooks.ts), as the terrain answer does, so the grid is never drawn
 * twice. Offline with nothing kept, the answer is empty and no card is marked: a mark missing is
 * the quiet way for this to fail. */
import { keyOf } from './keys.ts';
import type { PatchMark } from '../api/content.ts';

let marks: Record<string, PatchMark> | null = null;
let asked = false;
const listeners = new Set<() => void>();

/** A card follows the answer through here. */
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
