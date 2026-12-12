/* The works pinned to the top of the profile (renderer/profile/pins.ts): six at most, in the order
 * pinned, a seventh refused, and a pin whose mod is gone kept but not drawn. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { MAX_PINS, pinKey, pinnedFirst, readPins, togglePin } from '../renderer/profile/pins.ts';
import type { Mod } from '../renderer/catalog/types.ts';

const mod = (name: string): Mod => ({ name, _cat: 'heroes' });

test('pin, unpin, and a seventh refused', () => {
  let pins: string[] = [];
  for (let i = 0; i < MAX_PINS; i++) pins = togglePin(pins, `heroes/m${i}`).pins;
  assert.equal(pins.length, MAX_PINS);
  const seventh = togglePin(pins, 'heroes/extra');
  assert.ok(seventh.full);
  assert.deepEqual(seventh.pins, pins, 'nothing pushed out unseen');
  assert.deepEqual(togglePin(pins, 'heroes/m0').pins, pins.slice(1));
});

test('the pinned first in the order pinned, a gone mod not drawn', () => {
  const mods = [mod('A'), mod('B'), mod('C')];
  const { pinned, rest } = pinnedFirst(mods, ['heroes/C', 'heroes/Gone', 'heroes/A']);
  assert.deepEqual(pinned.map((m) => m.name), ['C', 'A']);
  assert.deepEqual(rest.map((m) => m.name), ['B']);
  assert.equal(pinKey(mods[0]), 'heroes/A');
});

test('the stored list is read only in its shape', () => {
  assert.deepEqual(readPins(['heroes/A', 'heroes/A', 7, 'no-slash', 'heroes/B']), ['heroes/A', 'heroes/B']);
  assert.deepEqual(readPins(null), []);
});
