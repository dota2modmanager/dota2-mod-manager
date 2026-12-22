/* An ability effects pick goes over what the worn items give the same ability
 * (src/item-builder-fx-first.ts), and a slot takes the music of the ability it marks
 * (src/item-builder-ability-fx.ts fxVisuals). */
import test from 'node:test';
import assert from 'node:assert/strict';
import { fxOverWorn, fxTaken, withoutTaken } from '../src/item-builder-fx-first.ts';
import { fxVisuals, hasModifiers, soundOf } from '../src/item-builder-ability-fx.ts';
import type { SchemaPatch } from '../src/schema-merge.ts';

const mod = (type: string, asset: string, modifier: string, extra = '') =>
  `\t\t\t\t"asset_modifier"\r\n\t\t\t\t{\r\n\t\t\t\t\t"type"\t\t"${type}"\r\n\t\t\t\t\t"asset"\t\t"${asset}"\r\n\t\t\t\t\t"modifier"\t\t"${modifier}"\r\n${extra}\t\t\t\t}\r\n`;
const item = (id: string, prefab: string, ...mods: string[]) =>
  `\t\t"${id}"\r\n\t\t{\r\n\t\t\t"name"\t\t"Item ${id}"\r\n\t\t\t"prefab"\t\t"${prefab}"\r\n\t\t\t"visuals"\r\n\t\t\t{\r\n${mods.join('')}\t\t\t}\r\n\t\t}\r\n`;

const FURY = 'particles/units/heroes/hero_juggernaut/juggernaut_blade_fury.vpcf';
const HEAL = 'particles/units/heroes/hero_juggernaut/juggernaut_healing_ward.vpcf';
const TABLE = `"items_game"\r\n{\r\n\t"items"\r\n\t{\r\n${[
  item('1', 'default_item', mod('particle', FURY, 'particles/stock_fury.vpcf')),
  item('10', 'wearable', mod('particle', FURY, 'particles/sword_a_fury.vpcf'), mod('particle', HEAL, 'particles/sword_a_heal.vpcf')),
  item('11', 'wearable', mod('particle', FURY, 'particles/sword_b_fury.vpcf')),
  item('12', 'wearable', mod('particle', HEAL, 'particles/sword_c_heal.vpcf')),
  item('13', 'wearable', mod('ability_icon', 'juggernaut_blade_fury', 'juggernaut/sword_d_fury'), mod('sound', 'Hero_Juggernaut.BladeFuryStart', 'Hero_Juggernaut.BladeFuryStart.D')),
].join('')}\t}\r\n}\r\n`;

const block = (...mods: string[]) => `"900"\r\n{\r\n\t"visuals"\r\n\t{\r\n${mods.join('')}\t}\r\n}`;

test('what a pick replaces is read by particle path, ability icon and sound event', () => {
  assert.deepEqual([...fxTaken(block(mod('particle', FURY, 'x.vpcf'), mod('ability_icon', 'Juggernaut_Blade_Fury', 'y'), mod('sound', 'Hero_Juggernaut.BladeFuryStart', 'z'), mod('model', 'a.vmdl', 'b.vmdl')))].sort(),
    ['ability_icon:juggernaut_blade_fury', FURY, 'sound:hero_juggernaut.bladefurystart']);
  assert.deepEqual([...fxTaken('"900"\r\n{\r\n\t"name"\t"no visuals"\r\n}')], []);
  assert.equal(withoutTaken(block(mod('particle', HEAL, 'x.vpcf')), new Set([FURY])), null, 'nothing of it taken');
});

test('a pick takes its swaps out of the other patches and the game\'s items, which keep the rest', () => {
  const pick: SchemaPatch = { id: '1', block: item('1', 'default_item', mod('particle', FURY, 'particles/sword_x_fury.vpcf'), mod('ability_icon', 'juggernaut_blade_fury', 'x'), mod('sound', 'Hero_Juggernaut.BladeFuryStart', 'x')), source: 'Sword X' };
  const worn: SchemaPatch = { id: '10', block: item('10', 'wearable', mod('particle', FURY, 'particles/sword_a_fury.vpcf'), mod('particle', HEAL, 'particles/sword_a_heal.vpcf')), source: 'Sword A' };
  const other: SchemaPatch = { id: '50', block: item('50', 'wearable', mod('particle', HEAL, 'h.vpcf')), source: 'Other' };
  const out = fxOverWorn(TABLE, [pick, worn, other], (p) => p === pick);
  assert.equal(out[0], pick, 'the pick as it was');
  assert.doesNotMatch(out[1].block, /sword_a_fury/);
  assert.match(out[1].block, /sword_a_heal/, 'its other ability keeps its effect');
  assert.equal(out[2], other, 'a patch with none of it is left as it was');
  const added = out.slice(3);
  assert.deepEqual(added.map((p) => p.id), ['11', '13'], 'the game\'s items that replace it; not the stock one, nor one already patched');
  assert.doesNotMatch(added[0].block, /sword_b_fury/);
  assert.doesNotMatch(added[1].block, /sword_d_fury|BladeFuryStart\.D/, 'the worn icon and sound give way too');
  assert.ok(added.every((p) => p.source === 'Sword X'));
  assert.deepEqual(fxOverWorn(TABLE, [worn], () => false), [worn], 'no pick: nothing taken');
});

/** The Interstellar Astrarium's head as the game writes it: icon and particle marked for slot 2, its music not. */
const ASTRARIUM = `"visuals"\r\n{\r\n${[
  mod('particle', 'particles/units/heroes/hero_tinker/tinker_machine.vpcf', 'particles/cosmic_mom.vpcf', '\t\t\t\t\t"apply_when_equipped_in_ability_effects_slot"\t\t"2"\r\n'),
  mod('ability_icon', 'tinker_march_of_the_machines', 'tinker/tinker_cosmic/march', '\t\t\t\t\t"apply_when_equipped_in_ability_effects_slot"\t\t"2"\r\n'),
  mod('sound', 'Hero_Tinker.March_of_the_Machines', 'Hero_Tinker.March_of_the_Machines.Cosmic'),
  mod('sound', 'Hero_Tinker.Laser', 'Hero_Tinker.Laser.Cosmic'),
].join('')}}`;

test('the ability\'s own sound goes into the slot unmarked, and another ability\'s stays out', () => {
  const out = fxVisuals(ASTRARIUM, 2);
  assert.match(out, /March_of_the_Machines\.Cosmic/, 'the march\'s music');
  assert.match(out, /tinker\/tinker_cosmic\/march/);
  assert.doesNotMatch(out, /Laser\.Cosmic/);
  assert.equal(hasModifiers(fxVisuals(ASTRARIUM, 3)), false, 'slot 3 takes nothing');
  assert.equal(soundOf('Hero_Tinker.March_of_the_Machines', 'tinker_march_of_the_machines'), true);
  assert.equal(soundOf('Hero_Tinker.Laser', 'tinker_march_of_the_machines'), false);
  assert.equal(soundOf('Hero_Tinker', 'tinker_march_of_the_machines'), false);
});
