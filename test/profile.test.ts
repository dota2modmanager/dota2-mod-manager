import test from 'node:test';
import assert from 'node:assert/strict';

import { byCategory, daysSince, isCreator, likedMods, safeFrame, tabsFor, topMods } from '../renderer/profile/model.ts';
import type { UsageMod, UsageStats } from '../renderer/api/app.ts';
import type { Mod } from '../renderer/catalog/types.ts';

const usage = (name: string, score: number, categoryId = 'heroes'): UsageMod =>
  ({ categoryId, name, installs: 1, enables: 0, launches: 0, firstAt: 1, lastAt: 1, score });

test('the roles that make mods open on their own mods; everyone else does not get the tab', () => {
  for (const f of ['owner', 'modmaker', 'contributor', 'modmanager']) assert.ok(isCreator(f), f);
  for (const f of ['member', 'booster', 'moderator', null, undefined, 'Owner']) assert.ok(!isCreator(f), String(f));
  assert.deepEqual(tabsFor('modmaker', true), ['mods', 'overview', 'badges', 'liked', 'following', 'presets', 'privacy']);
  assert.deepEqual(tabsFor('member', true), ['overview', 'badges', 'liked', 'following', 'presets', 'privacy']);
  assert.deepEqual(tabsFor('member', true, { author: true, moderator: true }), ['mods', 'overview', 'badges', 'liked', 'following', 'presets', 'privacy', 'moderation']);
  assert.ok(tabsFor('booster', true, { maker: true }).includes('mods'), 'a mod maker keeps My mods under any displayed role');
  assert.ok(!tabsFor('booster', true, {}).includes('mods'));
  assert.deepEqual(tabsFor('owner', false), ['overview', 'badges', 'presets'], 'without the service nothing of the account is shown');
});

test('a frame the service sends is drawn only when the app knows it', () => {
  assert.equal(safeFrame('contributor'), 'contributor');
  assert.equal(safeFrame('x" onerror="1'), null);
  assert.equal(safeFrame(7), null);
});

test('the top list keeps the order the core counted, matches the catalog, and drops zero', () => {
  const stats: UsageStats = { since: 1, installs: 3, launches: 0, lastLaunchAt: null, presetsApplied: 0, playedHours: 0,
    mods: [usage('A', 9), usage('Gone', 4), usage('Z', 0)] };
  const a = { name: 'A' } as Mod;
  const top = topMods(stats, (c, n) => (c === 'heroes' && n === 'A' ? a : null));
  assert.deepEqual(top.map((t) => t.usage.name), ['A', 'Gone']);
  assert.equal(top[0].mod, a);
  assert.equal(top[1].mod, null, 'a mod the catalog dropped is still listed, by its name');
  assert.deepEqual(topMods(null, () => null), []);
});

test('the collection by category: looks from the game are not mods, the biggest first', () => {
  const rows = byCategory([
    { categoryId: 'heroes' }, { categoryId: 'heroes', enabled: false }, { categoryId: 'terrain' },
    { categoryId: 'cosmetic' }, {},
  ]);
  assert.deepEqual(rows, [
    { categoryId: 'heroes', count: 2, on: 1 },
    { categoryId: 'imported', count: 1, on: 1 },
    { categoryId: 'terrain', count: 1, on: 1 },
  ]);
});

test('likes come back as mods, newest first, and a like on a mod gone from the catalog is counted', () => {
  const a = { name: 'A' } as Mod;
  const b = { name: 'B' } as Mod;
  const byKey = new Map([['heroes/A', a], ['heroes/B', b], ['heroes/B/Look', b]]);
  const r = likedMods(['heroes/A', 'heroes/Old', 'heroes/B', 'heroes/B/Look'], byKey);
  assert.deepEqual(r.mods, [b, a], 'one mod liked twice through its looks is shown once');
  assert.equal(r.gone, 1);
});

test('days with the app: never zero, never negative', () => {
  const day = 86_400_000;
  assert.equal(daysSince(null, 5 * day), 1);
  assert.equal(daysSince(day, day), 1);
  assert.equal(daysSince(day, 3.5 * day), 3);
  assert.equal(daysSince(10 * day, day), 1);
});
