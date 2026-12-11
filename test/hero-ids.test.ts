/* A catalog hero's game id (renderer/catalog/hero-ids.ts): the key of its attribute and its
 * portrait in the heroes grid. A hero missing here stands under Other with no picture. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { heroIdOf, heroIdsByName } from '../renderer/catalog/hero-ids.ts';

const ids = heroIdsByName([
  { heroLabel: 'Anti-Mage', heroIds: ['antimage'] },
  { heroLabel: 'Centaur Warrunner', heroIds: ['centaur'] },
]);

test('a hero the slots name is found by its letters', () => {
  assert.equal(heroIdOf('Anti Mage', ids), 'antimage');
});

test('a hero newer than the slots is found by its folder, when the attributes know it', () => {
  assert.equal(heroIdOf('Kez', ids, { kez: 'agi' }), 'kez');
  assert.equal(heroIdOf('Kez', ids, {}), '');
});

test('Bex Bogg is "bex" to the game, and an intelligence hero', () => {
  assert.equal(heroIdOf('Bex Bogg', ids, { bex: 'int' }), 'bex');
  // once the slots name him, they are used as for any other hero
  assert.equal(heroIdOf('Bex Bogg', heroIdsByName([{ heroLabel: 'Bex', heroIds: ['bex'] }]), {}), 'bex');
});
