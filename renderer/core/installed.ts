/* What the user already has, indexed so any screen can ask about one mod.
 *
 * The catalog asks to grey out an install button, the library asks to draw a row, the
 * cosmetics screen asks what currently dresses a slot. All three read the same index, and
 * it is rebuilt from one call rather than each screen fetching its own list.
 */
import { state } from './store.ts';
import { $ } from './dom.ts';
import { invalidateViews } from './router.ts';
import { keyOf } from './keys.ts';
import { setCosmeticNames } from '../ui/cosmetic-name.ts';
import { wornSignature } from '../catalog/shuffle/rules.ts';
import { looksMoved } from '../catalog/shuffle/store.ts';
import { catalogName, catalogLabel } from '../ui/catalog-name.ts';
import type { LibRecord, Match } from '../library/types.ts';

export { keyOf };

// label for a fingerprint match (array of catalog identities that share the content)
export function matchLabel(matches: Match): string {
  return matches.map((m) => catalogName(m.name) + (m.styleLabel ? ` · ${catalogLabel(m.styleLabel)}` : '')).join(' / ');
}

/** Counts every reading of the picks, so what is worked out from them can be kept until they move
 *  (views/catalog/lists.ts cosmeticSlotList). */
export let picksRead = 0;

// refresh the catalog "installed" lookup + the library tab counter from a list
export function applyInstalled(installed: LibRecord[]): void {
  picksRead++;
  state.installedIndex.clear();
  state.cosmeticPicks.clear();
  for (const rec of installed) {
    state.installedIndex.set(keyOf(rec.categoryId, rec.name, rec.styleLabel), rec);
    // What is live in a cosmetic slot is read from the records themselves, not from the
    // slot list: the option lists only change when the game does, while a pick can be
    // deleted or switched off from the Library at any moment.
    if (rec.categoryId === 'cosmetic' && rec.slot && rec.enabled !== false) state.cosmeticPicks.set(rec.slot, rec);
    // A mod inside a pack is still installed: the catalog's badge says so, a second install is
    // not offered, and the mod window switches it through the pack (views/catalog/mod-window.ts).
    // The shared pack folds mods in by itself when the slots run out, so this is the usual case.
    if (rec.kind === 'pack') {
      for (const m of rec.members ?? []) {
        const k = keyOf(m.categoryId, m.name, m.styleLabel ?? null);
        if (!state.installedIndex.has(k)) {
          state.installedIndex.set(k, { id: m.id, name: m.name, categoryId: m.categoryId, styleLabel: m.styleLabel ?? null,
            enabled: m.enabled !== false && rec.enabled !== false, files: [], packId: rec.id, packName: rec.name });
        }
      }
    }
  }
  // tools live in the index so their card knows it has them, but they are not in the Library
  // and must not be counted on its tab
  $('#libCount').textContent = String(installed.filter((r) => r.categoryId !== 'tools').length || '');

  // Screens that are not on show keep what they built, so somebody has to tell them the
  // folder moved under them - a mod installed from the catalog changes a row in the Library
  // and a badge on a card. Compared rather than announced every time: opening the Library
  // re-reads the folder on each visit, and an unchanged read must not throw away the catalog
  // the user is about to switch back to.
  // Sorted, because the folder is read again on every visit to the Library and the order it
  // comes back in is not promised. Comparing an unsorted join made an identical read look
  // like a change, and the catalog was thrown away for nothing.
  const sig = installed.map((r) => `${r.id}:${r.enabled === false ? 0 : 1}:${r.slot ?? ''}:${r.itemId ?? ''}:${r.targetItemId ?? ''}:${(r.members ?? []).map((m) => `${m.id}${m.enabled === false ? 0 : 1}`).join(',')}`).sort().join('|');
  if (sig !== lastInstalledSig) { lastInstalledSig = sig; invalidateViews(); }
  // its own comparison: a hero's item with another effect is a change to Shuffle and not to the screens
  const worn = wornSignature(installed);
  if (worn !== lastWorn) { lastWorn = worn; looksMoved(); }
}

// what applyInstalled() last saw, so it can tell a real change from a re-read
let lastWorn = '';
let lastInstalledSig: string | null = null;

// the record that currently dresses a cosmetic slot, if any
export function pickedIn(slot: string): LibRecord | null {
  return state.cosmeticPicks.get(slot) || null;
}

// Every cosmetic slot the game's schema exposes, with its options and current pick. Not
// folded into refreshInstalledIndex(): the option lists run to a couple hundred KB and
// most of the app's actions (toggling a regular mod, searching the catalog) never need
// them, so this is fetched only where a cosmetic pick could actually have changed.
export async function refreshCosmeticSlots(): Promise<void> {
  const { slots, sets, names, heroAttrs } = await window.api.cosmetics.slots();
  setCosmeticNames(names || {});
  state.cosmeticSlots = slots || [];
  state.cosmeticSets = sets || []; // the item builder's sets, read with the slots they fill
  state.heroAttrs = heroAttrs || {};
  // Picks, safe mode and translated labels can change the catalog's rail as well as the
  // screen asking - so nothing kept is still right.
  invalidateViews();
}

let first: Promise<void> | null = null;
/**
 * The list as the window first reads it, once however many screens ask while it is on its way: at
 * start the catalog does not wait for it (app.ts), and the screens that need it wait for this one
 * read rather than each starting their own.
 */
export function firstCosmeticSlots(): Promise<void> {
  if (state.cosmeticSlots) return Promise.resolve();
  first ||= refreshCosmeticSlots().finally(() => { first = null; });
  return first;
}

export async function refreshInstalledIndex(): Promise<void> {
  const { installed } = await window.api.mods.list();
  applyInstalled(installed);
}
