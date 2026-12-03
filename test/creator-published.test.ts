import test from 'node:test';
import assert from 'node:assert/strict';

import { AUTHOR_MAX, authorAsTyped, categoryCounts, draftAuthor, filterPublished, knownAuthor, publishedStats, recentSubmission, sameMod, startingAuthor, updateDraftOf } from '../renderer/creator/published.ts';
import type { CreatorDraft } from '../renderer/api/creator.ts';

const NOW = Date.parse('2026-12-04T12:00:00Z');
const daysAgo = (n: number) => new Date(NOW - n * 24 * 60 * 60 * 1000).toISOString();

test('a mod name matches the history however the worker spaced a hero name', () => {
  assert.ok(sameMod('Anti-Mage Blade', 'Anti Mage Blade'));
  assert.ok(sameMod("Nature's Prophet Wood", 'natures prophet wood'));
  assert.ok(!sameMod('Pudge Hook', 'Pudge Hooks'));
  assert.ok(!sameMod('', ''));
  assert.ok(!sameMod(undefined, 'x'));
});

test('the author is the name kept before, else the Discord name, in the catalog\'s spelling when it has one', () => {
  const authors = ['Alice', 'bob'];
  assert.equal(knownAuthor('BOB', authors), 'bob');
  assert.equal(knownAuthor('nobody', authors), '');
  assert.equal(knownAuthor('', authors), '');
  assert.equal(startingAuthor('alice', 'bob', authors), 'Alice');
  // a name the catalog does not list is still the author's own: a new author
  assert.equal(startingAuthor('Newcomer', 'Bob', authors), 'Newcomer');
  assert.equal(startingAuthor(null, 'stranger', authors), 'stranger');
  assert.equal(startingAuthor('', 'Bob', authors), 'bob');
  assert.equal(startingAuthor('  ', null, authors), '');
  assert.equal(startingAuthor(null, undefined, []), '');
});

test('a typed author is kept as typed, trimmed and cut to 80, or in the catalog\'s spelling', () => {
  const authors = ['Alice', 'bob'];
  assert.equal(authorAsTyped('  ALICE ', authors), 'Alice');
  assert.equal(authorAsTyped('  Brand New  ', authors), 'Brand New');
  assert.equal(authorAsTyped('', authors), '');
  assert.equal(authorAsTyped(null, authors), '');
  assert.equal(authorAsTyped('x'.repeat(100), authors), 'x'.repeat(AUTHOR_MAX));
  assert.equal(authorAsTyped('Brand New', []), 'Brand New');
});

test('a new draft credits the catalog\'s author, a new one, or nobody', () => {
  const authors = ['Alice', 'bob'];
  assert.deepEqual(draftAuthor('alice', authors), { author: 'Alice', authorMode: 'existing' });
  assert.deepEqual(draftAuthor(' Newcomer ', authors), { author: 'Newcomer', authorMode: 'new' });
  assert.deepEqual(draftAuthor('', authors), { authorMode: 'skip' });
});

test('the draft that updates a mod is found by its category and name', () => {
  const draft = (id: string, replaces: CreatorDraft['replaces']) => ({ id, replaces }) as CreatorDraft;
  const drafts = [draft('a', null), draft('b', { category: 'heroes', name: 'Anti-Mage Blade' }), draft('c', { category: 'huds', name: 'Blade' })];
  assert.equal(updateDraftOf(drafts, { category: 'heroes', name: 'Anti Mage Blade' })?.id, 'b');
  assert.equal(updateDraftOf(drafts, { category: 'heroes', name: 'Blade' }), null);
  assert.equal(updateDraftOf([], { category: 'huds', name: 'Blade' }), null);
});

test('a row shows the newest submission: on moderation always, a decision only while recent', () => {
  const items = [
    { name: 'Blade', status: 'accepted', createdAt: daysAgo(40) },
    { name: 'Blade', status: 'rejected', createdAt: daysAgo(3), reason: 'no preview' },
    { name: 'Other', status: 'moderation', createdAt: daysAgo(90) },
    { name: 'Old', status: 'accepted', createdAt: daysAgo(45) },
  ];
  assert.equal(recentSubmission(items, 'Blade', NOW)?.reason, 'no preview');
  assert.equal(recentSubmission(items, 'Other', NOW)?.status, 'moderation');
  assert.equal(recentSubmission(items, 'Old', NOW), null);
  assert.equal(recentSubmission(items, 'Missing', NOW), null);
});

test('the head counts updates on moderation and turned down, not new mods', () => {
  const items = [
    { kind: 'update', status: 'moderation' },
    { kind: 'update' },
    { kind: 'update', status: 'rejected' },
    { status: 'rejected' },
    { kind: 'update', status: 'accepted' },
  ];
  assert.deepEqual(publishedStats(7, items), { mods: 7, moderation: 2, rejected: 1 });
  assert.deepEqual(publishedStats(0, []), { mods: 0, moderation: 0, rejected: 0 });
});

test('the toolbar narrows by name, bare or as typed, and by category, newest or by name', () => {
  const row = (name: string, category: string, at: number) => ({ name, category, categoryLabel: category.toUpperCase(), at });
  const list = [row('Anti-Mage Blade', 'heroes', 30), row('Blue Hud', 'huds', 50), row('Axe Helm', 'heroes', 10)];
  const f = { query: '', category: '', sort: 'new' as const };
  assert.deepEqual(filterPublished(list, f).map((p) => p.name), ['Blue Hud', 'Anti-Mage Blade', 'Axe Helm']);
  assert.deepEqual(filterPublished(list, { ...f, sort: 'name' }).map((p) => p.name), ['Anti-Mage Blade', 'Axe Helm', 'Blue Hud']);
  assert.deepEqual(filterPublished(list, { ...f, query: 'antimage' }).map((p) => p.name), ['Anti-Mage Blade']);
  assert.deepEqual(filterPublished(list, { ...f, query: 'mage bl' }).map((p) => p.name), ['Anti-Mage Blade']);
  assert.deepEqual(filterPublished(list, { ...f, category: 'heroes' }).map((p) => p.name), ['Anti-Mage Blade', 'Axe Helm']);
  assert.deepEqual(filterPublished(list, { ...f, query: 'nothing' }), []);
  assert.deepEqual(categoryCounts(list), [{ id: 'heroes', label: 'HEROES', n: 2 }, { id: 'huds', label: 'HUDS', n: 1 }]);
});
