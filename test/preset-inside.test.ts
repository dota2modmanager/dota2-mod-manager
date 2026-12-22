// What a preset holds, sorted for reading (renderer/presets/inside.ts).
import test from 'node:test';
import assert from 'node:assert/strict';
import { heroItem, sortInside, tokenName, withShuffles } from '../renderer/presets/inside.ts';

test("a hero's items go under the hero, top of the body first, and the rest by category", () => {
  const s = sortInside([
    { kind: 'mod', categoryId: 'trees', data: 'Crate Trees' },
    { kind: 'look', slot: 'item:centaur:weapon', data: 'Axe' },
    { kind: 'look', slot: 'item:earth_spirit:head', data: 'Helm' },
    { kind: 'look', slot: 'item:centaur:head', data: 'Hat' },
    { kind: 'look', slot: 'item:centaur:tail', data: 'Tail' },
    { kind: 'look', slot: 'weather', data: 'Rain' },
    { kind: 'mod', categoryId: 'trees', data: 'Pumpkin Trees' },
  ], (slot) => `cosmetic:${slot}`);
  assert.deepEqual(s.groups, [{ id: 'trees', entries: ['Crate Trees', 'Pumpkin Trees'] }, { id: 'cosmetic:weather', entries: ['Rain'] }]);
  assert.deepEqual(s.heroes.map((h) => [h.hero, h.entries.map((e) => e.data)]), [['centaur', ['Hat', 'Axe', 'Tail']], ['earth_spirit', ['Helm']]]);
});

test('only item:<hero>:<slot> is a hero item, and a token reads as a name', () => {
  assert.deepEqual(heroItem('item:queenofpain:head'), { hero: 'queenofpain', slot: 'head' });
  assert.equal(heroItem('weather'), null);
  assert.equal(heroItem('item:'), null);
  assert.equal(tokenName('earth_spirit'), 'Earth Spirit');
});

// ---------- the shuffle lists a preset saved ----------

const group = (slot: string) => `cosmetic:${slot}`;
const sorted = () => sortInside([
  { kind: 'look', slot: 'weather', data: 'Rain' },
  { kind: 'look', slot: 'item:centaur:head', data: 'Hat' },
], group);

test('a shuffle list goes on the category or the hero it is for, with its switch', () => {
  const s = withShuffles(sorted(), {
    'slot:weather': { ids: ['1', '2', '3'], on: true },
    'hero:item:centaur:': { ids: ['a', 'b'], on: false },
  }, group, new Set(['a', 'b']));
  assert.deepEqual(s.groups, [{ id: 'cosmetic:weather', entries: ['Rain'], shuffle: { n: 3, on: true } }]);
  assert.deepEqual(s.heroes.map((h) => [h.hero, h.shuffle]), [['centaur', { n: 2, on: false }]]);
});

test('a list saved with nothing on still shows, after what does', () => {
  const s = withShuffles(sorted(), {
    'slot:music': { ids: ['9', '10'], on: true },
    'hero:item:axe:': { ids: ['a', 'b'], on: true },
  }, group, new Set(['a', 'b']));
  assert.deepEqual(s.groups.map((g) => [g.id, g.entries, g.shuffle]), [['cosmetic:weather', ['Rain'], undefined], ['cosmetic:music', [], { n: 2, on: true }]]);
  assert.deepEqual(s.heroes.map((h) => [h.hero, h.entries.length, h.shuffle]), [['centaur', 1, undefined], ['axe', 0, { n: 2, on: true }]]);
});

test("a hero's list counts the saved looks that still exist, and one look is not shuffling", () => {
  const s = withShuffles(sorted(), {
    'hero:item:centaur:': { ids: ['a', 'gone'], on: true },
    'hero:item:axe:': { ids: ['gone'], on: true },
    'hero:item:axe+lina:': { ids: ['a'], on: true },
  }, group, new Set(['a']));
  assert.deepEqual(s.heroes.map((h) => [h.hero, h.shuffle]), [['centaur', { n: 1, on: false }]]);
  assert.equal(s.groups.length, 1);
});

test('a preset saved without shuffle lists shows as it always did', () => {
  const s = withShuffles(sorted(), undefined, group, new Set());
  assert.deepEqual(s.groups, [{ id: 'cosmetic:weather', entries: ['Rain'], shuffle: undefined }]);
  assert.deepEqual(s.heroes.map((h) => [h.hero, h.shuffle]), [['centaur', undefined]]);
});
