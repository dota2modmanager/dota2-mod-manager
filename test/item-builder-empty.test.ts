/* A slot worn empty (src/item-builder-empty.ts): the slot's own stock item picked for it puts the
 * model that draws nothing under the stock path, and leaves no particle of the item behind. */
import test from 'node:test';
import assert from 'node:assert/strict';
import { emptySlotPatch } from '../src/item-builder-empty.ts';
import { EMPTY_MODEL } from '../src/loadout-pedestal.ts';

const TABLE = '"items_game"\r\n{\r\n\t"items"\r\n\t{\r\n'
  + '\t\t"100"\r\n\t\t{\r\n\t\t\t"name"\t\t"Axe Belt"\r\n\t\t\t"prefab"\t\t"default_item"\r\n\t\t\t"item_slot"\t\t"belt"\r\n'
  + '\t\t\t"model_player"\t\t"models/heroes/axe/axe_belt.vmdl"\r\n\t\t\t"used_by_heroes"\r\n\t\t\t{\r\n\t\t\t\t"npc_dota_hero_axe"\t\t"1"\r\n\t\t\t}\r\n'
  + '\t\t\t"visuals"\r\n\t\t\t{\r\n\t\t\t\t"asset_modifier"\r\n\t\t\t\t{\r\n\t\t\t\t\t"type"\t\t"particle_create"\r\n\t\t\t\t\t"modifier"\t\t"particles/a.vpcf"\r\n\t\t\t\t}\r\n\t\t\t}\r\n\t\t}\r\n'
  + '\t\t"101"\r\n\t\t{\r\n\t\t\t"name"\t\t"Axe Nothing"\r\n\t\t\t"prefab"\t\t"default_item"\r\n\t\t\t"item_slot"\t\t"misc"\r\n\t\t}\r\n'
  + '\t\t"200"\r\n\t\t{\r\n\t\t\t"name"\t\t"Paid Belt"\r\n\t\t\t"prefab"\t\t"wearable"\r\n\t\t\t"item_slot"\t\t"belt"\r\n\t\t}\r\n'
  + '\t}\r\n}\r\n';

test('a stock item picked for its own slot puts the empty model under its path and keeps no particle', () => {
  const p = emptySlotPatch(TABLE, '100')!;
  assert.equal(p.id, '100');
  assert.deepEqual(p.assetCopies, [{ from: EMPTY_MODEL, to: 'models/heroes/axe/axe_belt.vmdl' }]);
  assert.doesNotMatch(p.block, /particles\/a\.vpcf/, 'its own particle goes with it');
  assert.match(p.block, /axe_belt\.vmdl/, 'the table keeps the path the file now stands at');
  assert.match(p.block, /^\t*"100"/);
  assert.deepEqual(p.heroes, ['npc_dota_hero_axe']);
});

test('a paid item or an unknown id is no empty slot, and a stock item with no model has nothing to take off', () => {
  assert.equal(emptySlotPatch(TABLE, '200'), null);
  assert.equal(emptySlotPatch(TABLE, '999'), null);
  assert.equal(emptySlotPatch(TABLE, '100', '101'), null, 'a stock item put on another slot, as a persona\'s are');
  assert.ok(emptySlotPatch(TABLE, '100', '100'), 'the window names the slot it empties');
  assert.throws(() => emptySlotPatch(TABLE, '101'), /101/);
});
