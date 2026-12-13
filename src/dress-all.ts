/* "Dress all heroes" and its undo (renderer/catalog/screen/BuilderHub.tsx): every hero in their best
 * look at once (src/item-builder-worth.ts), the most prized set that goes on whole and the hero's
 * arcana and immortals over it, from one reading of the table. What the button put on carries a
 * mark (`dressedAll`), so "Undress" takes that off and nothing the player chose. The game is written
 * once, by the caller (src/ipc-game.ts). From main's `crates/mm-core/src/schema/schema_cosmetics.rs`. */
import { itemSets, itemSlots } from './item-builder.ts';
import { bestLooks, drops, Rng, type Look } from './item-builder-worth.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

/** The mark on what "Dress all" put on: "new" for a row it made, true for one of the player's old picks it turned back on. */
export const DRESSED_ALL = 'dressedAll';

/** What it did: heroes dressed, heroes left as they were because they wore a pick of the player's,
 *  and the arcanas and immortals put on over the sets. */
export interface Dressed { heroes: number; kept: number; arcanas: number; immortals: number }

type Lib = Pick<Library, 'list' | 'update' | 'removeRecord' | 'setEnabled' | 'save'>;

/** What it needs of the cosmetics (src/schema-cosmetics.ts), each with the game left alone. */
export interface Wardrobe {
  pickSet(setId: string, opts: { write: false; style: number; sets: ReturnType<typeof itemSets> }): unknown;
  pickCosmetic(slot: string, itemId: string, name: string, effectId: null, opts: { write: false }): unknown;
}

/** The library written once for a run of changes, not once per change. */
export function batchSaves<T>(library: Pick<Library, 'save'>, fn: () => T): T {
  const save = library.save;
  let dirty = false;
  library.save = () => { dirty = true; };
  try {
    return fn();
  } finally {
    library.save = save;
    if (dirty) library.save();
  }
}

const isCosmetic = (r: LibRecord) => r.categoryId === 'cosmetic';
const on = (r: LibRecord) => r.enabled !== false;

/**
 * Every hero in their best look. With `keepWorn`, a hero with any pick of the player's on keeps it.
 * `seed` draws among sets of about the same worth; the same seed, the same looks. `looks` stands in
 * for the table's, in a test.
 */
export function dressAll(library: Lib, wardrobe: Wardrobe, text: string, keepWorn: boolean, seed: bigint | number,
  { looks: given }: { looks?: () => Map<string, Look> } = {}): Dressed {
  const slots = given ? [] : itemSlots(text);
  const sets = given ? [] : itemSets(text, slots);
  const looks = given ? given() : bestLooks(slots, sets, drops(text), new Rng(seed));
  const done: Dressed = { heroes: 0, kept: 0, arcanas: 0, immortals: 0 };
  return batchSaves(library, () => {
    for (const [hero, look] of looks) {
      if (!look.set && !look.over.length) continue;
      const prefix = `item:${hero}:`;
      const mine = (r: LibRecord) => isCosmetic(r) && !!r.slot?.startsWith(prefix);
      if (keepWorn && library.list().some((r) => mine(r) && on(r))) { done.kept++; continue; }
      const before = new Set(library.list().filter((r) => isCosmetic(r) && on(r)).map((r) => r.id));
      const existed = new Set(library.list().map((r) => r.id));
      if (look.set) wardrobe.pickSet(look.set.id, { write: false, style: 0, sets });
      for (const p of look.over) {
        wardrobe.pickCosmetic(p.slot, p.itemId, p.name, null, { write: false });
        if (p.arcana) done.arcanas++; else done.immortals++;
      }
      // what the button put on, so undressing takes off that and nothing the player chose
      for (const r of [...library.list()]) {
        const made = !existed.has(r.id);
        if (!mine(r) || !(made || (on(r) && !before.has(r.id)))) continue;
        // a row it made and covered at once (a set's piece under the arcana) is not kept: switched
        // off beside the piece over it, it read as two items in one slot
        if (made && !on(r)) library.removeRecord(r.id);
        else library.update(r.id, { [DRESSED_ALL]: made ? 'new' : true });
      }
      done.heroes++;
    }
    return done;
  });
}

/** Take off what dressAll put on and the player has not changed since; the rest stays. A row the
 *  button made goes away, so a few hundred of them do not linger in My mods; an old pick of the
 *  player's it turned back on goes off again. The heroes it undressed. */
export function undressAll(library: Lib): number {
  return batchSaves(library, () => {
    const heroes = new Set<string>();
    for (const r of library.list().filter((x) => x[DRESSED_ALL] !== undefined)) {
      if (on(r)) { const slot = String(r.slot ?? ''); heroes.add(slot.split(':')[1] ?? slot); }
      if (r[DRESSED_ALL] === 'new') library.removeRecord(r.id);
      else {
        if (on(r)) library.setEnabled(r.id, false);
        library.update(r.id, { [DRESSED_ALL]: undefined });
      }
    }
    return heroes.size;
  });
}
