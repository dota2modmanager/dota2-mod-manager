/* "Dress all heroes": the best look of each hero (src/item-builder-worth.ts, from main's
 * item_builder_worth.rs) and the button that puts them on and takes them off (src/dress-all.ts). */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { bestLooks, drops, family, setWorth, Rng, type Drops } from '../src/item-builder-worth.ts';
import { DRESSED_ALL, batchSaves, dressAll, undressAll, type Wardrobe } from '../src/dress-all.ts';
import { Library } from '../src/library.ts';
import type { ItemSet } from '../src/item-builder-sets.ts';
import type { ItemSlot } from '../src/item-builder-slots.ts';

const none: Drops = { cache: new Set(), bonus: new Set(), treasure: new Set() };
const set = (id: string, name: string, hero: string, pieces: number, rarity = 'mythical', date = '2020-01-01'): ItemSet => ({
  id, name, heroIds: [hero], fit: pieces, heroLabel: hero, rarity, date, event: '', nameToken: '', descToken: '', styles: 1,
  pieces: Array.from({ length: pieces }, (_, i) => ({ name: `${name} ${i}`, itemId: `${id}${i}`, fits: true as const, slot: `item:${hero}:s${i}`, slotLabel: '' })),
});
const slot = (hero: string, name: string, options: ItemSlot['options']): ItemSlot => ({
  slot: `item:${hero}:${name}`, kind: 'item-effect', base: '', targetId: '', equipSlot: name, heroIds: [hero], heroLabel: hero, slotLabel: name, label: name, icon: '', options,
});

test("a pair's family is its name without the hand", () => {
  assert.equal(family('Golden Offhand Basher of Mage Skulls'), family('Golden Basher of Mage Skulls'));
  assert.equal(family('Off-Hand Blade'), family('Blade'));
  assert.notEqual(family('Basher of Mage Skulls'), family('Blade of Tears'));
});

test("where the treasures put things: a cache's, a rare extra, and a regular drop through the lists it names", () => {
  const table = `"items_game"
{
	"items"
	{
		"1"
		{
			"name"		"Collector's Cache 2020"
			"prefab"		"treasure_chest"
			"static_attributes"
			{
				"treasure loot list"
				{
					"value"		"cache_list"
				}
			}
		}
		"2"
		{
			"name"		"Treasure of Old"
			"prefab"		"treasure_chest"
			"static_attributes"
			{
				"treasure loot list"
				{
					"value"		"old_list"
				}
			}
		}
	}
	"loot_lists"
	{
		"cache_list"
		{
			"Set A"		"1"
		}
		"old_list"
		{
			"inner_list"		"1"
			"additional_drop"
			{
				"chance"		"1"
				"item"		"Set C"
			}
		}
		"inner_list"
		{
			"Set B"		"1"
		}
	}
}
`;
  const d = drops(table);
  assert.deepEqual([...d.cache], ['Set A']);
  assert.deepEqual([...d.treasure].sort(), ['Set A', 'Set B']);
  assert.deepEqual([...d.bonus], ['Set C']);
  // a cache's set is worth more than a regular drop's, and a rare extra's between
  const worth = (name: string) => setWorth(set('9', name, 'axe', 4), d);
  assert.ok(worth('Set A') > worth('Set C') && worth('Set C') > worth('Set B') && worth('Set B') > worth('Set D'));
});

test('each hero gets the most prized whole set, and over it the arcana and the prized pieces, golden and in pairs', () => {
  const slots = [
    slot('antimage', 'weapon', [{ id: '10', name: 'Basher of Mage Skulls', rarity: 'immortal' }, { id: '11', name: 'Golden Basher of Mage Skulls', rarity: 'immortal' }, { id: '12', name: 'Golden Blade of Tears', rarity: 'immortal', date: '2024-01-01' }]),
    slot('antimage', 'offhand_weapon', [{ id: '20', name: 'Golden Offhand Basher of Mage Skulls', rarity: 'immortal' }]),
    slot('antimage', 'head', [{ id: '30', name: 'Plain Hood', rarity: 'rare' }]),
    slot('antimage', 'hero_base', [{ id: '40', name: 'Arcana Body', rarity: 'arcana' }]),
    { ...slot('antimage', 'persona', [{ id: '50', name: 'Persona', rarity: 'arcana' }]), persona: { hero: 'antimage', part: false } },
  ];
  const sets = [set('1', 'Small Set', 'antimage', 2, 'arcana'), set('2', 'Big Set', 'antimage', 4), set('3', 'Old Set', 'antimage', 3, 'common', '2013-01-01')];
  const looks = bestLooks(slots, sets, none, new Rng(1));
  const look = looks.get('antimage')!;
  assert.equal(look.set?.id, '2', 'a set of two is a wrapper, not a look: the best real set');
  assert.deepEqual(look.over.map((p) => [p.slot, p.itemId, p.arcana]), [
    ['item:antimage:weapon', '11', false], ['item:antimage:offhand_weapon', '20', false], ['item:antimage:hero_base', '40', true],
  ], 'the golden pair over the newer single, and no persona');
  // the same seed, the same looks; a hero with nothing prized and no set has an empty look
  assert.deepEqual(bestLooks(slots, sets, none, new Rng(1)).get('antimage')!.set?.id, '2');
  assert.deepEqual(bestLooks([slot('axe', 'head', [{ id: '1', name: 'x', rarity: 'rare' }])], [], none, new Rng(1)).get('axe'), { set: null, over: [] });
  const r = new Rng(7);
  assert.ok(Array.from({ length: 50 }, () => r.below(3)).every((n) => n >= 0 && n < 3));
});

/** A library on disk and a wardrobe that puts each pick on as a row of its own, the hero's old one off. */
function stand() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-dress-'));
  const library = new Library(dir);
  const put = (slotId: string, itemId: string, name: string) => {
    for (const r of library.list()) if (r.slot === slotId && r.enabled !== false) library.setEnabled(r.id, false);
    const old = library.list().find((r) => r.slot === slotId && r.itemId === itemId);
    if (old) { library.setEnabled(old.id, true); return; }
    const rec = library.add({ name, categoryId: 'cosmetic', styleLabel: null, fileRef: null, preview: null, files: [] } as never);
    library.update(rec.id, { slot: slotId, itemId });
  };
  const wardrobe: Wardrobe = {
    pickSet: () => put('item:axe:head', '100', 'Set Head'),
    pickCosmetic: (s, id, name) => put(s, id, name),
  };
  return { dir, library, wardrobe, put };
}

const TABLE = 'items_game';

test('dressing puts the look on and marks it; undressing takes off only that, and a hero wearing a pick keeps it', (t) => {
  const f = stand();
  t.after(() => fs.rmSync(f.dir, { recursive: true, force: true }));
  // the player's old pick, off, which the look turns back on, and another hero's pick
  f.put('item:axe:weapon', '200', 'Old Axe');
  f.library.setEnabled(f.library.list()[0].id, false);
  f.put('item:pudge:head', '300', 'Mine');
  let saves = 0;
  const save = f.library.save.bind(f.library);
  f.library.save = () => { saves++; save(); };
  const looks = new Map([
    ['axe', { set: { id: 's' } as ItemSet, over: [{ slot: 'item:axe:weapon', itemId: '200', name: 'Old Axe', arcana: false }, { slot: 'item:axe:hero_base', itemId: '201', name: 'Arcana', arcana: true }] }],
    ['pudge', { set: null, over: [{ slot: 'item:pudge:head', itemId: '301', name: 'Hook', arcana: false }] }],
  ]);
  const done = dressAll(f.library, f.wardrobe, TABLE, true, 1n, { looks: () => looks });
  assert.deepEqual(done, { heroes: 1, kept: 1, arcanas: 1, immortals: 1 });
  assert.equal(saves, 1, 'the library is written once');
  const by = Object.fromEntries(f.library.list().map((r) => [r.name, r]));
  assert.equal(by['Set Head'][DRESSED_ALL], 'new');
  assert.equal(by.Arcana[DRESSED_ALL], 'new');
  assert.equal(by['Old Axe'][DRESSED_ALL], true, "the player's old pick, turned back on");
  assert.equal(by.Mine[DRESSED_ALL], undefined, 'pudge kept his');
  assert.equal(undressAll(f.library), 1);
  const left = Object.fromEntries(f.library.list().map((r) => [r.name, r]));
  assert.deepEqual(Object.keys(left).sort(), ['Mine', 'Old Axe']);
  assert.equal(left['Old Axe'].enabled, false, 'off again, and the mark gone');
  assert.equal(left['Old Axe'][DRESSED_ALL], undefined);
  assert.equal(undressAll(f.library), 0);
});

test('a batch writes once even when it fails, and nothing when nothing changed', () => {
  let saves = 0;
  const lib = { save: () => { saves++; } };
  assert.throws(() => batchSaves(lib, () => { lib.save(); lib.save(); throw new Error('x'); }));
  assert.equal(saves, 1);
  batchSaves(lib, () => 1);
  assert.equal(saves, 1);
});
