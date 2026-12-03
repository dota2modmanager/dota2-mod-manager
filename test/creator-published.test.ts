import test from 'node:test';
import assert from 'node:assert/strict';

import { categoryCounts, filterPublished, knownAuthor, publishedStats, recentSubmission, sameMod, startingAuthor, updateDraftOf } from '../renderer/creator/published.ts';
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

test('the author is the catalog\'s own spelling, the saved one first, then the account', () => {
  const authors = ['Alice', 'bob'];
  assert.equal(knownAuthor('BOB', authors), 'bob');
  assert.equal(knownAuthor('nobody', authors), '');
  assert.equal(knownAuthor('', authors), '');
  assert.equal(startingAuthor('alice', 'bob', authors), 'Alice');
  // a saved name the catalog stopped listing gives way to the account
  assert.equal(startingAuthor('gone', 'Bob', authors), 'bob');
  assert.equal(startingAuthor(null, 'stranger', authors), '');
  // with no catalog loaded nothing can be checked, so the saved pick stands
  assert.equal(startingAuthor('gone', 'bob', []), 'gone');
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
