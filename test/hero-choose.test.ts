/* Picking the hero to play in the Hero builder's grid (renderer/catalog/builder/choose.ts, shell/match-state.ts):
 * what the grid narrows by meanwhile, which id a tile stands for, and that the player's own filters are
 * never written over, so they are what they were when the choosing ends. */
import test from 'node:test';
import assert from 'node:assert/strict';

const g = globalThis as unknown as Record<string, unknown>;
g.window = { I18N_LANG: 'ru' };
g.L = (strings: TemplateStringsArray | string) => (typeof strings === 'string' ? strings : strings.join(''));

const { hubNarrowing, heroIdOf, addPlannedHero, removePlannedHero, MAX_PLAN_HEROES } = await import('../renderer/catalog/builder/choose.ts');
const { choosingNow, onChoosing, setChoosing, slotHeroes } = await import('../renderer/shell/match-state.ts');

const own = { search: 'luna', installedOnly: true };

test('outside choosing the hub is narrowed by the player\'s own search and worn chip', () => {
  assert.deepEqual(hubNarrowing(false, own, 'ignored'), own);
});

test('while choosing every hero is shown, narrowed only by what was typed for the choosing', () => {
  assert.deepEqual(hubNarrowing(true, own, ''), { search: '', installedOnly: false }, 'a hero with nothing on can be chosen');
  assert.deepEqual(hubNarrowing(true, own, 'ax'), { search: 'ax', installedOnly: false });
});

test('the player\'s own filters are not touched by choosing: what the grid used before comes back as it was', () => {
  const before = { ...own };
  hubNarrowing(true, own, 'ax');
  assert.deepEqual(own, before);
  // the same inputs after the choosing give the same narrowing as before it
  assert.deepEqual(hubNarrowing(false, own, 'ax'), hubNarrowing(false, before, ''));
});

test('a tile stands for the hero its slots name, a slot of one hero first', () => {
  assert.equal(heroIdOf([{ slot: 'item:luna:head' }]), 'luna');
  assert.equal(heroIdOf([{ slot: 'item:luna:head' }, { slot: 'item:luna:weapon' }]), 'luna');
  // a slot shared with another hero (axe+lina) names both: the one only this hero's slot names wins
  assert.equal(heroIdOf([{ slot: 'item:axe+lina:weapon' }, { slot: 'item:lina:head' }]), 'lina');
  assert.equal(heroIdOf([{ slot: 'item:axe+lina:weapon' }]), 'axe', 'no better way to tell');
  assert.equal(heroIdOf([{}, { heroIds: [] }]), null);
  assert.equal(heroIdOf([]), null);
});

test('the id comes from the slot\'s name, as the pause marks read it, and not from the table\'s own ids', () => {
  // if the two ever disagree for a hero, the tile still chooses the hero whose slots stay in the game
  const slots = [{ slot: 'item:nevermore:head', heroIds: ['npc_dota_hero_shadow_fiend'] }];
  assert.equal(heroIdOf(slots), 'nevermore');
  const id = heroIdOf(slots)!;
  // the same rule the hold reads: this tile's slots are not held when the build is for the hero it chose
  assert.equal(slotHeroes(slots[0].slot).includes(id), true);
  // a slot whose name says nothing falls back on the table's id, written the way the build writes it
  assert.equal(heroIdOf([{ slot: 'looks', heroIds: ['npc_dota_hero_luna'] }]), 'luna');
});

test('choosing is a flag the grid is told about once, and ending it twice says nothing the second time', () => {
  const told: boolean[] = [];
  onChoosing((on) => told.push(on));
  assert.equal(choosingNow(), false);
  setChoosing(true);
  setChoosing(true);
  assert.equal(choosingNow(), true);
  setChoosing(false);
  setChoosing(false);
  assert.equal(choosingNow(), false);
  assert.deepEqual(told, [true, false]);
});

test('planned hero list adds up to 5 unique heroes and removes individually', () => {
  assert.equal(MAX_PLAN_HEROES, 5);
  let list: string[] = [];
  list = addPlannedHero(list, 'npc_dota_hero_luna');
  list = addPlannedHero(list, 'axe');
  list = addPlannedHero(list, 'luna'); // duplicate ignored
  list = addPlannedHero(list, 'lina');
  assert.deepEqual(list, ['luna', 'axe', 'lina']);
  list = addPlannedHero(list, 'pudge');
  list = addPlannedHero(list, 'invoker');
  list = addPlannedHero(list, 'juggernaut'); // past 5 ignored
  assert.deepEqual(list, ['luna', 'axe', 'lina', 'pudge', 'invoker']);
  assert.deepEqual(removePlannedHero(list, 'npc_dota_hero_axe'), ['luna', 'lina', 'pudge', 'invoker']);
});
