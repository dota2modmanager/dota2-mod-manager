/* What a preset holds, sorted for reading: catalog mods by their category, a hero's items under
 * that hero in the order they sit on the body, and any other look from the game by its slot.
 * A preset of two hundred items read as one line of names was a wall nobody could find their hero
 * in; under the hero's name and picture, it is a few rows to scan. Drawn by PresetInside.tsx. */

/** One thing in a preset, as the screen hands it over. */
export type InsideEntry<T> =
  | { kind: 'mod'; categoryId: string; data: T }
  | { kind: 'look'; slot: string; data: T };

export interface Sorted<T> {
  /** catalog categories and non-item looks, biggest first */
  groups: { id: string; entries: T[] }[];
  /** heroes by the number of their items, then by token */
  heroes: { hero: string; entries: { slot: string; data: T }[] }[];
}

/** Where an item sits on the body, top to bottom; anything else after, by name. */
const BODY = ['head', 'hair', 'helmet', 'neck', 'shoulder', 'shoulders', 'arms', 'arm', 'armor', 'back', 'belt',
  'weapon', 'offhand', 'off_hand', 'shield', 'legs', 'tail', 'mount', 'ambient', 'misc', 'persona_selector'];
const place = (slot: string) => {
  const i = BODY.indexOf(slot);
  return i < 0 ? BODY.length : i;
};

/** `item:<hero>:<slot>` split, or null for a look that is not a hero's item. */
export function heroItem(slot: string): { hero: string; slot: string } | null {
  const m = /^item:([a-z0-9_]+):(.+)$/.exec(slot);
  return m ? { hero: m[1], slot: m[2] } : null;
}

export function sortInside<T>(entries: InsideEntry<T>[], lookGroup: (slot: string) => string): Sorted<T> {
  const groups = new Map<string, T[]>();
  const heroes = new Map<string, { slot: string; data: T }[]>();
  for (const e of entries) {
    if (e.kind === 'look') {
      const item = heroItem(e.slot);
      if (item) {
        heroes.set(item.hero, [...(heroes.get(item.hero) || []), { slot: item.slot, data: e.data }]);
        continue;
      }
    }
    const id = e.kind === 'mod' ? e.categoryId || 'other' : lookGroup(e.slot);
    groups.set(id, [...(groups.get(id) || []), e.data]);
  }
  return {
    groups: [...groups.entries()].sort((a, b) => b[1].length - a[1].length).map(([id, list]) => ({ id, entries: list })),
    heroes: [...heroes.entries()]
      .sort((a, b) => b[1].length - a[1].length || (a[0] < b[0] ? -1 : 1))
      .map(([hero, list]) => ({ hero, entries: [...list].sort((a, b) => place(a.slot) - place(b.slot) || (a.slot < b.slot ? -1 : 1)) })),
  };
}

/** A shuffle list a preset saved, as its badge says it: how many looks are in it, and whether it was shuffling. */
export interface InsideShuffle { n: number; on: boolean }

/**
 * Sorted contents with the preset's shuffle lists on them (src/shuffle-preset.ts saves them): a
 * category's on its group, a hero's on that hero. A list saved with nothing on gets a group or a
 * hero of its own at the end, or it would not show at all.
 * @param saved  the lists, by `slot:<slot>` and `hero:item:<hero>:`
 * @param looks  the ids of the saved looks there are now: a hero's list counts only those
 */
export function withShuffles<T>(s: Sorted<T>, saved: Record<string, { ids: string[]; on: boolean }> | undefined, lookGroup: (slot: string) => string, looks: Set<string>) {
  const groups = new Map<string, InsideShuffle>();
  const heroes = new Map<string, InsideShuffle>();
  for (const [key, list] of Object.entries(saved || {})) {
    if (!Array.isArray(list?.ids)) continue;
    const slot = /^slot:([a-z0-9_]+)$/.exec(key);
    const hero = /^hero:item:([a-z0-9_]+):$/.exec(key);
    const n = hero ? list.ids.filter((id) => looks.has(id)).length : list.ids.length;
    if (!n) continue;
    const shuffle = { n, on: list.on === true && n > 1 };
    if (slot) groups.set(lookGroup(slot[1]), shuffle);
    else if (hero) heroes.set(hero[1], shuffle);
  }
  const grouped = new Set(s.groups.map((g) => g.id));
  const dressed = new Set(s.heroes.map((h) => h.hero));
  return {
    groups: [
      ...s.groups.map((g) => ({ ...g, shuffle: groups.get(g.id) })),
      ...[...groups].filter(([id]) => !grouped.has(id)).map(([id, shuffle]) => ({ id, entries: [] as T[], shuffle })),
    ],
    heroes: [
      ...s.heroes.map((h) => ({ ...h, shuffle: heroes.get(h.hero) })),
      ...[...heroes].filter(([hero]) => !dressed.has(hero)).map(([hero, shuffle]) => ({ hero, entries: [] as { slot: string; data: T }[], shuffle })),
    ],
  };
}

/** A hero's token as a name, until the game's own name for it arrives: earth_spirit → Earth Spirit. */
export const tokenName = (hero: string) => hero.split('_').map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join(' ');
