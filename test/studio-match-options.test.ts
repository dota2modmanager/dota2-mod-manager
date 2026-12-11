/* Match options split out of Settings into Workshop windows (renderer/studio/match-options.ts,
 * MatchOptionsModal.tsx, GridsModal.tsx, settings/GameFilesBlock.tsx, views/studio.ts). */
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { AppSettings } from '../renderer/api/app.ts';
import { matchLooksOn, matchModel, matchPlusOn, matchWardsOn, needsItemTable, toggleExcluded } from '../renderer/studio/match-options.ts';

const read = (rel: string) => readFileSync(new URL(`../${rel}`, import.meta.url), 'utf8');

test('each match tile reports on when any of its own toggles is on, and off otherwise', () => {
  assert.equal(matchLooksOn(null), false);
  assert.equal(matchWardsOn(null), false);
  assert.equal(matchPlusOn(null), false);

  for (const key of ['everyoneWearsMine', 'stockLookOn', 'heroPortraitsStock'] as const) {
    assert.equal(matchLooksOn({ [key]: true }), true, key);
    assert.equal(matchWardsOn({ [key]: true }), false, key);
    assert.equal(matchPlusOn({ [key]: true }), false, key);
  }
  for (const key of ['stockWards', 'stockCouriers', 'wardRings'] as const) {
    assert.equal(matchWardsOn({ [key]: true }), true, key);
    assert.equal(matchLooksOn({ [key]: true }), false, key);
    assert.equal(matchPlusOn({ [key]: true }), false, key);
  }
  for (const key of ['forceDotaPlus', 'allEmoticons'] as const) {
    assert.equal(matchPlusOn({ [key]: true }), true, key);
    assert.equal(matchLooksOn({ [key]: true }), false, key);
    assert.equal(matchWardsOn({ [key]: true }), false, key);
  }
});

test('only windows with item-table-dependent toggles require the item table notice', () => {
  assert.equal(needsItemTable('match-looks'), true);
  assert.equal(needsItemTable('match-wards'), true);
  assert.equal(needsItemTable('match-plus'), false);
});

test('toggleExcluded adds and removes hero ids without mutating the source list', () => {
  const start = ['pudge', 'axe'];
  assert.deepEqual(toggleExcluded(start, 'luna'), ['pudge', 'axe', 'luna']);
  assert.deepEqual(toggleExcluded(start, 'axe'), ['pudge']);
  assert.deepEqual(start, ['pudge', 'axe']);
});

test('matchModel maps settings into the modal model with safe empty defaults', () => {
  const blank = matchModel('match-looks', null);
  assert.equal(blank.tableOn, false);
  assert.deepEqual(blank.everyone, { on: false, built: [], excluded: [], leftOut: [] });
  assert.deepEqual(blank.stockLook, { on: false, heroes: [], excluded: [], leftOut: [] });
  assert.equal(blank.stockPortraits, false);

  const filled = matchModel('match-wards', {
    schemaPatch: true,
    everyoneWearsMine: true,
    everyoneBuilt: [{ id: 'axe', name: 'Axe' }],
    everyoneExcluded: ['axe'],
    everyoneLeftOut: ['luna'],
    stockLookOn: true,
    stockLookHeroes: [{ id: 'pudge', name: 'Pudge' }],
    stockLookExcluded: ['pudge'],
    stockLookLeftOut: [],
    heroPortraitsStock: true,
    stockWards: true,
    stockCouriers: true,
    wardRings: true,
    forceDotaPlus: true,
    allEmoticons: true,
  } satisfies Partial<AppSettings>);
  assert.equal(filled.kind, 'match-wards');
  assert.equal(filled.tableOn, true);
  assert.equal(filled.everyone.on, true);
  assert.deepEqual(filled.everyone.excluded, ['axe']);
  assert.deepEqual(filled.everyone.leftOut, ['luna']);
  assert.deepEqual(filled.stockLook.heroes, [{ id: 'pudge', name: 'Pudge' }]);
  assert.equal(filled.stockPortraits, true);
  assert.equal(filled.stockWards, true);
  assert.equal(filled.stockCouriers, true);
  assert.equal(filled.wardRings, true);
  assert.equal(filled.forceDotaPlus, true);
  assert.equal(filled.allEmoticons, true);
});

test('moved toggle ids live in the Workshop row exports and not in Settings', () => {
  const settings = read('renderer/settings/SettingsScreen.tsx');
  const gameFiles = read('renderer/settings/GameFilesBlock.tsx');
  const studio = read('renderer/views/studio.ts');

  const movedIds = [
    'everyoneToggle', 'stockLookToggle', 'stockWardsToggle', 'stockCouriersToggle',
    'wardRingsToggle', 'forceDotaPlusToggle', 'allEmoticonsToggle', 'stockPortraitsToggle',
    'gridBlock',
  ];
  for (const id of movedIds) {
    assert.ok(!settings.includes(id), `SettingsScreen should not reference ${id}`);
  }
  assert.ok(!settings.includes('GridRows'), 'SettingsScreen should not render GridRows');

  // GameFilesRows keeps only the item table switch (and mods folder); match toggles moved to their own exports
  const gameFilesRowsBody = gameFiles.slice(
    gameFiles.indexOf('export function GameFilesRows'),
    gameFiles.indexOf('export function MatchLooksRows'),
  );
  assert.ok(gameFilesRowsBody.includes('itemTableSwitch'));
  for (const id of movedIds) {
    assert.ok(!gameFilesRowsBody.includes(id), `GameFilesRows should not contain ${id}`);
  }

  const looksBody = gameFiles.slice(gameFiles.indexOf('export function MatchLooksRows'), gameFiles.indexOf('export function MatchWardsRows'));
  const wardsBody = gameFiles.slice(gameFiles.indexOf('export function MatchWardsRows'), gameFiles.indexOf('export function MatchPlusRows'));
  const plusBody = gameFiles.slice(gameFiles.indexOf('export function MatchPlusRows'), gameFiles.indexOf('function ExcludedHeroes'));
  for (const id of ['everyoneToggle', 'stockLookToggle', 'stockPortraitsToggle']) assert.ok(looksBody.includes(id), id);
  for (const id of ['stockWardsToggle', 'stockCouriersToggle', 'wardRingsToggle']) assert.ok(wardsBody.includes(id), id);
  for (const id of ['forceDotaPlusToggle', 'allEmoticonsToggle']) assert.ok(plusBody.includes(id), id);

  // Workshop places the match group right after hero and opens grids in a window instead of jumping to Settings
  const heroAt = studio.indexOf("id: 'hero'");
  const matchAt = studio.indexOf("id: 'match'");
  const colorsAt = studio.indexOf("id: 'colors'");
  assert.ok(heroAt > 0 && matchAt > heroAt && matchAt < colorsAt, 'match group sits right after hero');
  for (const tileId of ['match-looks', 'match-wards', 'match-plus']) assert.ok(studio.includes(`id: '${tileId}'`), tileId);
  assert.ok(!studio.includes('goGrids'), 'goGrids jump should be removed');
  assert.ok(studio.includes('openGrids'), 'grids tile should open its Workshop window');
});
