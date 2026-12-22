/* What the window draws of the shuffle (renderer/catalog/shuffle/rules.ts). */
import test from 'node:test';
import assert from 'node:assert/strict';

import { anyShuffling, canShuffle, inList, listed, shuffling, wornSignature } from '../renderer/catalog/shuffle/rules.ts';

const groups = {
  'slot:courier': { ids: ['10', '11'], on: true },
  'slot:weather': { ids: ['20', '21'], on: false },
  'slot:terrain': { ids: ['30'], on: true },
};

test('a look is flagged in its own category only', () => {
  assert.equal(inList(groups, 'slot:courier', '10'), true);
  assert.equal(inList(groups, 'slot:weather', '10'), false);
  assert.equal(inList(groups, 'slot:music', '10'), false);
  assert.equal(listed(groups, 'slot:courier'), 2);
  assert.equal(listed(groups, 'slot:music'), 0);
});

test('a category shuffles with its switch on and two looks in its list', () => {
  assert.equal(shuffling(groups, 'slot:courier'), true);
  assert.equal(shuffling(groups, 'slot:weather'), false, 'switched off');
  assert.equal(shuffling(groups, 'slot:terrain'), false, 'one look is nothing to shuffle');
  assert.equal(shuffling(groups, 'slot:music'), false);
});

test('ReShuffle is there only while something is shuffling', () => {
  assert.equal(anyShuffling(groups), true);
  assert.equal(anyShuffling({ 'slot:weather': groups['slot:weather'], 'slot:terrain': groups['slot:terrain'] }), false);
  assert.equal(anyShuffling({}), false);
});

test("a hero's items get no shuffle button: they are the Hero builder's", () => {
  assert.equal(canShuffle('courier'), true);
  assert.equal(canShuffle('loading_screen'), true);
  assert.equal(canShuffle('items'), false);
  assert.equal(canShuffle('item:axe:head'), false);
});

test('the window asks about its shuffles again when a look goes on or off, or changes effect, and not otherwise', () => {
  const head = { categoryId: 'cosmetic', enabled: true, slot: 'item:axe:head', itemId: '101' };
  const belt = { categoryId: 'cosmetic', enabled: true, slot: 'item:axe:belt', itemId: '999' };
  const was = wornSignature([head, belt]);
  assert.equal(wornSignature([belt, head]), was, 'read again in another order');
  assert.equal(wornSignature([head, belt, { categoryId: 'cosmetic', enabled: false, slot: 'item:axe:head', itemId: '201' }]), was, 'a row that is switched off');
  assert.equal(wornSignature([head, belt, { categoryId: 'heroes', enabled: true }]), was, 'a catalog mod');
  assert.notEqual(wornSignature([{ ...head, itemId: '201' }, belt]), was, 'another item');
  assert.notEqual(wornSignature([{ ...head, effectId: '12' }, belt]), was, 'the same item with an effect');
  assert.notEqual(wornSignature([{ ...head, targetItemId: '7' }, belt]), was, 'the same item over another one');
  assert.notEqual(wornSignature([head, { ...belt, enabled: false }]), was, 'a look taken off');
});
