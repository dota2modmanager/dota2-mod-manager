/* The Optimization window's levels of detail and sliders (renderer/catalog/decor/levels.ts). */
import test from 'node:test';
import assert from 'node:assert/strict';
import { ALL_GROUPS, KEPT_GROUPS, LEVELS, withLevel, fromRecord, groupsOf, levelOf, lookOfRecord, stepOf, withStep } from '../renderer/catalog/decor/levels.ts';

test('each level takes out more than the one before, and the last takes out everything', () => {
  for (let i = 1; i < LEVELS.length; i++) {
    const before = groupsOf(LEVELS[i - 1]), now = groupsOf(LEVELS[i]);
    assert.ok(before.every((g) => now.includes(g)) && now.length > before.length, LEVELS[i]);
  }
  assert.equal(groupsOf('original').length, 0);
  assert.deepEqual(groupsOf('minimal'), ALL_GROUPS.filter((g) => g !== 'dusk' && g !== 'dark' && !KEPT_GROUPS.includes(g)), 'the dark look and the fog are no level of detail');
  assert.equal(levelOf([...groupsOf('low'), 'dark', 'fowEdge']), 'low', 'and a level is the same with them on');
});

test('a set of groups names its level whatever their order, or is custom', () => {
  assert.equal(levelOf([]), 'original');
  assert.equal(levelOf(['weather', 'eventFx']), 'high');
  assert.equal(levelOf([...groupsOf('low')].reverse()), 'low');
  assert.equal(levelOf(['weather']), 'custom');
});

test('a slider moves its own steps and leaves the others: no waterfalls with the grass kept', () => {
  const g = withStep(groupsOf('original'), 'water', 2);
  assert.deepEqual(g, ['waterfalls', 'river']);
  assert.equal(stepOf('water', g), 2);
  assert.equal(stepOf('plants', g), 0, 'the grass is still there');
  const back = withStep(withStep(g, 'plants', 1), 'water', 1);
  assert.deepEqual(back, ['critters', 'waterfalls']);
  assert.equal(stepOf('plants', ['grass']), 0, "a step counts from the slider's first group");
});

test('a dark map read back from its record opens on the step it was put on with', () => {
  // the build keeps the darker step alone; the slider's step counts from its first group
  assert.equal(stepOf('dark', lookOfRecord(['base:game', 'dark'])), 2);
  assert.equal(stepOf('dark', lookOfRecord(['dusk'])), 1);
  assert.equal(stepOf('dark', lookOfRecord(['weather:snow'])), 0);
  assert.deepEqual(lookOfRecord(['dark']), withStep([], 'dark', 2), 'and the same groups as the slider put there');
});

test('the debris slider keeps every rock on its middle step and opens old records as before', () => {
  const keepRocks = withStep(groupsOf('original'), 'debris', 2);
  assert.deepEqual(keepRocks, ['stains', 'smallRocks']);
  assert.equal(stepOf('debris', keepRocks), 2);
  const all = withStep(keepRocks, 'debris', 3);
  assert.deepEqual(all, ['stains', 'smallRocks', 'rocks']);
  assert.equal(stepOf('debris', all), 3);
  // records saved before smallRocks existed ("debris" or "stains" + "rocks") still open at max
  assert.deepEqual(fromRecord(['debris']), ['stains', 'smallRocks', 'rocks']);
  assert.deepEqual(fromRecord(['stains', 'rocks']), ['stains', 'smallRocks', 'rocks']);
  assert.equal(stepOf('debris', fromRecord(['stains', 'rocks'])), 3);
  assert.deepEqual(fromRecord(['stains', 'smallRocks']), ['stains', 'smallRocks']);
  assert.equal(stepOf('debris', fromRecord(['stains', 'smallRocks'])), 2);
});

test('Aghanim fog survives saved groups, a different level and an unrelated slider', () => {
  const saved = fromRecord(withStep([], 'fowEdge', 2));
  assert.deepEqual(saved, ['fowEdge', 'fowAghanim']);
  assert.equal(stepOf('fowEdge', withStep(withLevel('low', saved), 'water', 0)), 2);
  assert.deepEqual(withStep(saved, 'fowEdge', 1), ['fowEdge']);
  assert.deepEqual(withStep(saved, 'fowEdge', 0), []);
});
