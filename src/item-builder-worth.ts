/* The best look of every hero, for "Dress all heroes": what a player would put on if they owned
 * everything. A hero gets the most prized set the builder can put on whole, and over it the hero's
 * arcana and immortals, slot by slot, in their golden version where the game has one and in
 * matching pairs (Anti-Mage's two Golden Bashers of Mage Skulls rather than one of each).
 *
 * What makes a set prized is what the game's table says about where it came from: a set out of a
 * Collector's Cache, or one a treasure drops only as its rare extra, cannot be bought in the store
 * any more. The rarity the table gives a set ranks next, then its date. From main's
 * `crates/mm-core/src/item_builder/item_builder_worth.rs`. */
import { blockBounds, eachChild, listItems, type Bounds } from './schema.ts';
import type { ItemSet } from './item-builder-sets.ts';
import type { ItemSlot } from './item-builder-slots.ts';

/** Where the game's treasures put an item or a set, by its name in the table. */
export interface Drops {
  /** out of a Collector's Cache */
  cache: Set<string>;
  /** a treasure's rare extra (its additional_drop), not one of its regular drops */
  bonus: Set<string>;
  /** one of any treasure's regular drops */
  treasure: Set<string>;
}

function blockOf(text: string, bounds: Bounds, key: string): Bounds | null {
  let found: Bounds | null = null;
  eachChild(text, bounds, (c) => { if (!found && c.isBlock && c.key.toLowerCase() === key) found = c.body; });
  return found;
}

/** The table's loot lists: the names each lists, and the names its extras give. */
function lootLists(text: string): Map<string, { names: string[]; extras: string[] }> {
  const out = new Map<string, { names: string[]; extras: string[] }>();
  const section = blockOf(text, blockBounds(text, 0), 'loot_lists');
  if (!section) return out;
  eachChild(text, section, (c) => {
    if (!c.isBlock) return;
    const list = { names: [] as string[], extras: [] as string[] };
    eachChild(text, c.body, (e) => {
      if (!e.isBlock) { list.names.push(e.key); return; }
      // "additional_drop" and "escalating_chance_drop_by_rarity": a block with the one item it may
      // give beside the list's regular drop
      eachChild(text, e.body, (f) => { if (!f.isBlock && f.key.toLowerCase() === 'item') list.extras.push(f.value); });
    });
    out.set(c.key, list);
  });
  return out;
}

/** The loot list a treasure opens into, from its "treasure loot list" attribute. */
function treasureList(text: string, start: number): string | null {
  const attrs = blockOf(text, blockBounds(text, start), 'static_attributes');
  const list = attrs && blockOf(text, attrs, 'treasure loot list');
  if (!list) return null;
  let value: string | null = null;
  eachChild(text, list, (c) => { if (value === null && !c.isBlock && c.key.toLowerCase() === 'value') value = c.value; });
  return value;
}

/** Every name a list gives, through the lists it names; `bonus` once past an extra. */
function walk(lists: ReturnType<typeof lootLists>, name: string, bonus: boolean, seen: Set<string>, out: [string, boolean][]): void {
  const key = `${bonus ? 1 : 0}${name}`;
  if (seen.has(key)) return;
  seen.add(key);
  const list = lists.get(name);
  if (!list) { out.push([name, bonus]); return; }
  for (const n of list.names) walk(lists, n, bonus, seen, out);
  for (const n of list.extras) walk(lists, n, true, seen, out);
}

/** Where every treasure in the table puts its items and sets. */
export function drops(text: string): Drops {
  const lists = lootLists(text);
  const d: Drops = { cache: new Set(), bonus: new Set(), treasure: new Set() };
  for (const it of listItems(text)) {
    if (it.prefab !== 'treasure_chest') continue;
    const list = treasureList(text, it.start);
    if (!list) continue;
    const cache = it.name.toLowerCase().includes("collector's cache");
    const out: [string, boolean][] = [];
    walk(lists, list, false, new Set(), out);
    for (const [name, bonus] of out) {
      if (cache) d.cache.add(name);
      (bonus ? d.bonus : d.treasure).add(name);
    }
  }
  return d;
}

const RANK: Record<string, number> = { arcana: 8, immortal: 7, ancient: 6, legendary: 5, seasonal: 5, mythical: 4, rare: 3, uncommon: 2, common: 1 };
/** The game's own order of rarities; seasonal Battle Pass items sit with the legendary ones rather than over the arcanas. */
const rank = (rarity: string | undefined) => RANK[rarity ?? ''] ?? 0;
const year = (date: string | undefined) => { const y = Number.parseInt((date ?? '').slice(0, 4), 10); return Math.max(0, (Number.isFinite(y) && /^\d{4}/.test(date ?? '') ? y : 2012) - 2012); };
const golden = (name: string) => name.startsWith('Golden ');

/** A pair's shared name: "Golden Offhand Basher of Mage Skulls" and "Golden Basher of Mage Skulls" are one family. */
export function family(name: string): string {
  const lower = name.toLowerCase().replace(/off-hand/g, 'offhand').replace(/off hand/g, 'offhand');
  return lower.split(/[^\p{L}\p{N}']+/u).filter((w) => w && !['offhand', 'mainhand', 'left', 'right', 'main'].includes(w)).join(' ');
}

/** How much a set is worth putting on first. */
export function setWorth(set: ItemSet, d: Drops): number {
  const source = d.cache.has(set.name) ? 40 : d.bonus.has(set.name) ? 36 : d.treasure.has(set.name) ? 10 : 0;
  const pieces = set.pieces.filter((p) => p.fits).length;
  return source + rank(set.rarity) * 5 + (golden(set.name) ? 10 : 0) + pieces + year(set.date);
}

/** One item put on over the set. */
export interface Piece { slot: string; itemId: string; name: string; arcana: boolean }

/** A hero's best look: the set, then the pieces that go over it. */
export interface Look { set: ItemSet | null; over: Piece[] }

/** A simple seeded generator (xorshift64): the same seed dresses the same way, another one draws again. */
export class Rng {
  #s: bigint;
  constructor(seed: bigint | number) { this.#s = (BigInt(seed) | 1n) & 0xffff_ffff_ffff_ffffn; }
  /** A number below `n`. */
  below(n: number): number {
    const m = 0xffff_ffff_ffff_ffffn;
    let s = this.#s;
    s ^= (s << 13n) & m;
    s ^= s >> 7n;
    s ^= (s << 17n) & m;
    this.#s = s;
    return Number(s % BigInt(Math.max(1, n)));
  }
}

/** The best look of each hero by its first hero id: the slots the builder offers (without personas
 *  and ability effects slots), its sets, and where the treasures put things. Among sets within a few
 *  points of the best, the draw picks one, so dressing again can give another look. */
export function bestLooks(slots: ItemSlot[], sets: ItemSet[], d: Drops, rng: Rng): Map<string, Look> {
  const byHero = new Map<string, ItemSlot[]>();
  for (const s of slots) {
    if (s.persona || s.abilityFx !== undefined || s.heroIds.length !== 1) continue;
    byHero.set(s.heroIds[0], [...(byHero.get(s.heroIds[0]) ?? []), s]);
  }
  const heroSets = new Map<string, ItemSet[]>();
  for (const set of sets) {
    if (set.heroIds.length === 1 && set.pieces.every((p) => p.fits)) heroSets.set(set.heroIds[0], [...(heroSets.get(set.heroIds[0]) ?? []), set]);
  }
  const out = new Map<string, Look>();
  for (const hero of [...byHero.keys()].sort()) {
    const look: Look = { set: null, over: [] };
    const all = heroSets.get(hero);
    if (all) {
      // a set of a piece or two is an immortal's wrapper, not a look: a real set where the hero has one
      const whole = all.filter((s) => s.pieces.length >= 3);
      const list = whole.length ? whole : all;
      const best = Math.max(0, ...list.map((s) => setWorth(s, d)));
      const top = list.filter((s) => setWorth(s, d) + 3 >= best);
      look.set = top[rng.below(top.length)];
    }
    look.over = topPieces(byHero.get(hero)!, d);
    out.set(hero, look);
  }
  return out;
}

type Option = ItemSlot['options'][number];

/** The arcana or immortal each slot gets, if it has one: the arcana first, then a pair over a single
 *  piece, golden over plain, a treasure's rare extra or a cache's over the rest, newest last. */
function topPieces(slots: ItemSlot[], d: Drops): Piece[] {
  const prized = (o: Option) => rank(o.rarity) >= 7;
  // in how many of the hero's slots each family has a prized piece
  const families = new Map<string, Set<string>>();
  for (const s of slots) {
    for (const o of s.options.filter(prized)) {
      const k = `${golden(o.name)}|${family(o.name)}`;
      families.set(k, (families.get(k) ?? new Set()).add(s.slot));
    }
  }
  const worth = (o: Option) => {
    const pair = families.get(`${golden(o.name)}|${family(o.name)}`)?.size ?? 1;
    const source = d.bonus.has(o.name) ? 2 : d.cache.has(o.name) ? 1 : 0;
    return rank(o.rarity) * 100_000 + Math.min(pair, 9) * 10_000 + (golden(o.name) ? 1_000 : 0) + source * 100 + year(o.date);
  };
  const out: Piece[] = [];
  for (const s of slots) {
    // the same worth: the first by name, as the slot lists them
    let best: Option | null = null;
    for (const o of s.options.filter(prized)) if (!best || worth(best) < worth(o)) best = o;
    if (best) out.push({ slot: s.slot, itemId: best.id, name: best.name, arcana: best.rarity === 'arcana' });
  }
  return out;
}
