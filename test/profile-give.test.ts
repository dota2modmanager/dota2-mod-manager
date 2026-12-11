/* Giving badges as a moderator (renderer/profile/give.ts): who was typed, what can be given, and
 * the levels each choice has. */
import test from 'node:test';
import assert from 'node:assert/strict';

(globalThis as Record<string, unknown>).window = { I18N_LANG: 'ru' };
(globalThis as Record<string, unknown>).L = (strings: TemplateStringsArray | string, ...values: unknown[]) => (typeof strings === 'string'
  ? strings
  : strings.reduce((out, part, i) => out + part + (i < values.length ? String(values[i]) : ''), ''));

const g = await import('../renderer/profile/give.ts');

test('a 17 to 20 digit number is a Discord id, a handle-shaped word is tried both ways, a name is an author', () => {
  const w = g.giveTargets('123456789012345678, k3j9x0a1bc\nBob Ross;  12345\n\nBob Ross');
  assert.deepEqual(w.targets.ids, ['123456789012345678']);
  assert.deepEqual(w.targets.handles, ['k3j9x0a1bc']);
  assert.deepEqual(w.targets.authors, ['k3j9x0a1bc', 'Bob Ross', '12345']);
  assert.deepEqual(w.both, ['k3j9x0a1bc']);
  assert.equal(g.hasTargets(g.giveTargets('  ').targets), false);
  assert.equal(g.hasTargets(w.targets), true);
});

test('at most fifty of each kind are sent', () => {
  const text = Array.from({ length: 60 }, (_, i) => `name${i}`).join(',');
  assert.equal(g.giveTargets(text).targets.authors?.length, 50);
});

test('a word tried both ways is not reported missing once something was done', () => {
  assert.deepEqual(g.notFound(['k3j9x0a1bc', 'ghost'], ['k3j9x0a1bc'], 1), ['ghost']);
  assert.deepEqual(g.notFound(['k3j9x0a1bc'], ['k3j9x0a1bc'], 0), ['k3j9x0a1bc']);
  assert.deepEqual(g.notFound(undefined, [], 0), []);
});

test('taking a badge back names one person: an id, a handle then an author, or an author', () => {
  assert.deepEqual(g.revokeTargets('123456789012345678'), [{ id: '123456789012345678' }]);
  assert.deepEqual(g.revokeTargets('k3j9x0a1bc'), [{ handle: 'k3j9x0a1bc' }, { author: 'k3j9x0a1bc' }]);
  assert.deepEqual(g.revokeTargets(' Bob '), [{ author: 'Bob' }]);
  assert.deepEqual(g.revokeTargets(' '), []);
});

const events = [
  { id: 'verified', kind: 'award', name: 'Проверенный', about: '', icon: '', created: 0, holders: 0, tiers: null },
  { id: 'hall-of-fame', kind: 'award', name: 'Зал славы', about: '', icon: '', created: 0, holders: 0, tiers: ['Бронза', 'Серебро', 'Золото'] },
  { id: 'cup', kind: 'event', name: 'Кубок', about: '', icon: '', created: 0, holders: 0, tiers: null },
] as const;

test('the options are the seven counted badges, then awards, then events', () => {
  const o = g.giveOptions(events as never);
  assert.deepEqual(o.map((x) => x.kind), ['level', 'level', 'level', 'level', 'level', 'level', 'level', 'award', 'award', 'event']);
  assert.deepEqual(o.slice(0, 7).map((x) => x.value), ['level:tenure', 'level:liked', 'level:author', 'level:reach', 'level:presets', 'level:collector', 'level:hours']);
  assert.equal(o[0].names?.length, 4);
  assert.equal(o.find((x) => x.value === 'badge:verified')?.names, null);
  assert.deepEqual(o.find((x) => x.value === 'badge:hall-of-fame')?.names, ['Бронза', 'Серебро', 'Золото']);
});

test('a choice becomes the call it asks for, and a level is kept within the names', () => {
  assert.deepEqual(g.giveCall('level:liked'), { kind: 'level', badge: 'liked' });
  assert.deepEqual(g.giveCall('badge:cup'), { kind: 'badge', event: 'cup' });
  assert.equal(g.giveCall('other'), null);
  const o = g.giveOptions(events as never);
  const fame = o.find((x) => x.value === 'badge:hall-of-fame');
  assert.equal(g.giveTier(fame, 9), 3);
  assert.equal(g.giveTier(fame, 0), 1);
  assert.equal(g.giveTier(o.find((x) => x.value === 'badge:verified'), 2), undefined, 'a single award has no level');
  assert.equal(g.giveTier(o[0], 4), 4);
});

test('level names are typed with commas: up to four, trimmed, no repeats', () => {
  assert.deepEqual(g.parseTiers('A, B ,, A, C'), ['A', 'B', 'C']);
  assert.deepEqual(g.parseTiers('1,2,3,4,5,6,7'), ['1', '2', '3', '4', '5', '6']);
  assert.equal(g.parseTiers(' , '), undefined);
});
