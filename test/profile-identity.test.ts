/* Who is "me" as an author (renderer/profile/identity.ts): only the confirmed author names. */
import test from 'node:test';
import assert from 'node:assert/strict';

(globalThis as Record<string, unknown>).window = { I18N_LANG: 'ru' };
(globalThis as Record<string, unknown>).L = (strings: TemplateStringsArray | string, ...values: unknown[]) => (typeof strings === 'string'
  ? strings
  : strings.reduce((out, part, i) => out + part + (i < values.length ? String(values[i]) : ''), ''));

const { myAuthors, isMyAuthor, hasConfirmed } = await import('../renderer/profile/identity.ts');

test('only the confirmed author names are mine, the account name proves nothing', () => {
  assert.deepEqual(myAuthors({ username: 'Harlord', authors: ['hrdq', 'H6rd'] }), ['hrdq', 'H6rd']);
  assert.deepEqual(myAuthors({ username: 'Harlord', authors: [] }), []);
  assert.deepEqual(myAuthors({ username: 'Harlord' }), []);
  assert.deepEqual(myAuthors(null), []);
  assert.deepEqual(myAuthors({ authors: ['  ', 'x'] }), ['x']);
});

test('a name is mine when it is a confirmed one, in any case', () => {
  const acc = { username: 'Harlord', authors: ['HrDq'] };
  assert.equal(isMyAuthor(acc, ' hrdq '), true);
  assert.equal(isMyAuthor(acc, 'Harlord'), false);
  assert.equal(isMyAuthor({ username: 'Harlord' }, 'Harlord'), false);
  assert.equal(isMyAuthor(acc, ''), false);
  assert.equal(hasConfirmed(acc), true);
  assert.equal(hasConfirmed({ username: 'a' }), false);
});
