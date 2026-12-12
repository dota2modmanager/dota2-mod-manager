/* The heroes left out of everybody's look (settings everyoneExcluded, src/item-builder-everyone.ts). */
import test from 'node:test';
import assert from 'node:assert/strict';

import { everyoneHeroes } from '../src/item-builder-everyone.ts';

const pick = (slot: string, enabled = true) => ({ categoryId: 'cosmetic', slot, enabled });

test('with nobody left out every hero the picks dress is asked for', () => {
  assert.equal(everyoneHeroes([pick('item:luna:head')], []), undefined);
  assert.equal(everyoneHeroes([pick('item:luna:head')], null), undefined);
});

test("the heroes left out are not built for, nor are picks that are off or no one's", () => {
  const records = [pick('item:luna:head'), pick('item:axe+lina:weapon'), pick('item:pudge:back', false), pick('item::courier'), { categoryId: 'hud', slot: 'item:sven:x' }];
  assert.deepEqual(everyoneHeroes(records, ['axe']), ['luna', 'lina']);
  assert.deepEqual(everyoneHeroes(records, ['luna', 'axe', 'lina']), [], 'everyone left out: nothing is built');
});
