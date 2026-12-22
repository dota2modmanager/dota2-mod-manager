/* The profile page's numbers (src/usage-stats.ts) and the author's submissions as GitHub's search
 * gives them (src/catalog-submissions.ts): main's app/usage_stats.rs and catalog/submissions.rs
 * tests, in TypeScript.
 */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { PlayClock, recordUsage, usageSnapshot, enabledMods, usageKey, trimMods, MAX_MODS } from '../src/usage-stats.ts';
import { credited, parseSubmissions, searchUrl, mergedHistory, SEARCH_API, PREVIEW_PREFIX, type Submission } from '../src/catalog-submissions.ts';

const dir = () => fs.mkdtempSync(path.join(os.tmpdir(), 'mm-usage-'));

test('a launch counts every mod that was on and puts it first', () => {
  const d = dir();
  recordUsage(d, 1, { kind: 'installed', category: 'heroes', name: 'Axe Kratos' });
  recordUsage(d, 2, { kind: 'installed', category: 'terrain', name: 'Lava' });
  recordUsage(d, 3, { kind: 'enabled', category: 'heroes', name: 'Axe Kratos' });
  const lib = [
    { categoryId: 'terrain', name: 'Lava' },
    { categoryId: 'heroes', name: 'Axe Kratos', enabled: false },
    { categoryId: 'cosmetic', name: 'Some look', slot: 'head', itemId: 1 },
  ];
  recordUsage(d, 4, { kind: 'launched', on: enabledMods(lib) });
  recordUsage(d, 5, { kind: 'launched', on: enabledMods(lib) });
  recordUsage(d, 6, { kind: 'presetApplied' });
  const s = usageSnapshot(d);
  assert.equal(s.installs, 2);
  assert.equal(s.launches, 2);
  assert.equal(s.presetsApplied, 1);
  assert.equal(s.since, 1);
  assert.equal(s.mods.length, 2, 'a look from the game is not a mod');
  assert.equal(s.mods[0].name, 'Lava');
  assert.equal(s.mods[0].launches, 2);
  assert.equal(s.mods[1].enables, 1);
});

test('a file that does not read starts again, and the list stays small', () => {
  const d = dir();
  fs.writeFileSync(path.join(d, 'usage-stats.json'), '{not json');
  assert.deepEqual(usageSnapshot(d).mods, []);
  recordUsage(d, 7, { kind: 'presetApplied' });
  assert.equal(usageSnapshot(d).since, 7, 'counting started again from a clean file');
  const mods: Record<string, Record<string, unknown>> = {};
  for (let i = 0; i < MAX_MODS + 5; i++) mods[`heroes/m${i}`] = { lastAt: i };
  trimMods(mods);
  assert.equal(Object.keys(mods).length, MAX_MODS);
  assert.ok(!('heroes/m0' in mods) && 'heroes/m5' in mods, 'the oldest went first');
});

test('play is counted while Dota is open with mods, and written a minute at a time', () => {
  const c = new PlayClock();
  const s = 1000;
  assert.equal(c.tick(true, true, 0), null, 'the first look only starts the clock');
  assert.equal(c.tick(true, true, 30 * s), null, 'half a minute is kept in memory');
  assert.equal(c.tick(true, true, 65 * s), 65 * s);
  assert.equal(c.tick(true, false, 95 * s), null, 'with every mod off, time is not counted');
  assert.equal(c.tick(true, true, 1_000 * s), null, 'a gap of minutes was sleep');
  assert.equal(c.tick(false, true, 1_010 * s), 10 * s, 'closing writes what is left');
  assert.equal(c.tick(false, true, 2_000 * s), null, 'closed Dota is not play');
  const d = dir();
  recordUsage(d, 1, { kind: 'played', ms: 90 * 60_000 });
  recordUsage(d, 2, { kind: 'played', ms: 3 * 60_000 });
  assert.ok(Math.abs(usageSnapshot(d).playedHours - 13 / 60) < 1e-9, 'one write adds ten minutes at most');
});

test('nameless and oversized records are not counted', () => {
  assert.equal(usageKey('', 'x'), null);
  assert.equal(usageKey('heroes', '  '), null);
  assert.equal(usageKey('heroes', 'a'.repeat(201)), null);
  assert.equal(usageKey(' heroes ', ' Axe '), 'heroes/Axe');
});

const PR = (n: number) => `https://github.com/h6rd/Dota2PornFxData/pull/${n}`;

test('the history has one row per pull request, the newest first', () => {
  const uploads = [
    { name: 'Old', status: 'rejected', reason: 'no', createdAt: '2026-10-01T00:00:00Z', url: PR(1) },
    { name: 'Undated', status: 'moderation' },
  ];
  const found = [
    { name: 'Old', state: 'rejected', kind: 'new', createdAt: '2026-10-01T00:00:00Z', url: PR(1) },
    { name: 'Fresh', state: 'accepted', kind: 'update', createdAt: '2026-11-01T00:00:00Z', url: PR(2) },
  ] as Submission[];
  const out = mergedHistory(uploads, found);
  assert.deepEqual(out.map((r) => r.name), ['Fresh', 'Old', 'Undated']);
  assert.equal(out[1].reason, 'no', "the upload's own record wins over the search's row");
  assert.deepEqual([out[0].status, out[0].kind], ['accepted', 'update'], "the search's state words are the ones the panel reads");
});

test('both shapes of description name the author, and a source does not', () => {
  assert.deepEqual(credited('**Name:** Hero Loadout\n**Links:** author: `Harlord`, modder: `Other`\n'), [['author', 'Harlord'], ['modder', 'Other']]);
  assert.deepEqual(credited('**Links:** author: `XIIIpsiblade`, modded: `Harlord`')[1], ['modder', 'Harlord']);
  assert.deepEqual(credited('**Links:** author: Harlord, author: Arthas, preview: https://youtu.be/x'), [['author', 'Harlord'], ['author', 'Arthas']]);
  const newer = '📦 **Name:** **X**\n👤 **Author:** **beedota** _(new)_\n👤 **Author:** **bb_b_bb, bandanaw** _(new)_\n🔗 **Source:** `https://sfmlab.com/`\n';
  assert.deepEqual(credited(newer).map(([, n]) => n), ['beedota', 'bb_b_bb', 'bandanaw']);
  assert.deepEqual(credited('🔗 **Source:** **Harlord**\n**Links:** source: `Harlord`'), []);
});

test('the state of the pull request is the state of the submission', () => {
  const item = (n: number, state: string, merged: boolean, title: string, body: string, at: string) =>
    ({ number: n, state, title, body, created_at: at, pull_request: { merged_at: merged ? '2026-11-01T00:00:00Z' : null } });
  const body = '**Category:** heroes\n**Links:** author: `Harlord`\n\n![preview](https://raw.githubusercontent.com/h6rd/Dota2PornFxData/submission/a/b.webp)';
  const out = parseSubmissions({ items: [
    item(1, 'closed', true, 'Mod: Kunkka Viking', body, '2026-10-29T10:00:00Z'),
    item(2, 'closed', false, 'Update: Kunkka Viking', body, '2026-11-02T10:00:00Z'),
    item(3, 'open', false, 'Mod: Next', '👤 **Author:** **harlord**', '2026-11-20T10:00:00Z'),
    item(4, 'open', false, 'Mod: Somebody Else', '👤 **Author:** **Levi**\nthanks Harlord', '2026-11-21T10:00:00Z'),
    item(5, 'open', false, 'Mod: Evil', '**Links:** author: `Harlord`\n![preview](https://evil.example/x.png)', '2026-11-22T10:00:00Z'),
  ] }, 'Harlord');
  assert.equal(out.length, 4, 'a mention outside the credits does not count');
  assert.deepEqual([out[0].name, out[0].state, out[0].preview], ['Evil', 'moderation', null], 'a picture from elsewhere is not shown');
  assert.deepEqual([out[1].name, out[1].state], ['Next', 'moderation']);
  assert.deepEqual([out[2].kind, out[2].state], ['update', 'rejected']);
  assert.deepEqual([out[3].state, out[3].category, out[3].url], ['accepted', 'heroes', PR(1)]);
  assert.ok(out[3].preview?.startsWith(PREVIEW_PREFIX));
});

test('the search names the repository, and the author in quotes', () => {
  const u = searchUrl('Har"lord');
  assert.ok(u.startsWith(SEARCH_API));
  assert.ok(u.includes('repo%3Ah6rd%2FDota2PornFxData'));
  assert.ok(u.includes('%22Harlord%22'), `a quote in the name cannot break out of the phrase: ${u}`);
});
