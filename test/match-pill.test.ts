/* The match mode pill in the status bar (renderer/shell/match-pill.ts) and the Hero builder's
 * pause marks (renderer/shell/match-state.ts): what they say for each state Rust tells
 * (crates/mm-core/src/owner/owner_match.rs), and which slots they hold back. */
import test from 'node:test';
import assert from 'node:assert/strict';
import type { MatchState } from '../renderer/api/app.ts';

const g = globalThis as unknown as Record<string, unknown>;
g.window = { I18N_LANG: 'ru' };
g.L = (strings: TemplateStringsArray | string, ...values: unknown[]) => (typeof strings === 'string'
  ? strings
  : strings.reduce((out, part, i) => out + part + (i < values.length ? String(values[i]) : ''), ''));

const { pillModel } = await import('../renderer/shell/match-pill.ts');
const { slotHeroes, heldSlot } = await import('../renderer/shell/match-state.ts');

const state = (over: Partial<MatchState> = {}): MatchState => ({ on: false, pending: false, seen: false, ...over });

test('off and never turned on, the pill is the switch alone, and its click opens the dialog', () => {
  for (const s of [null, state()]) {
    const m = pillModel(s);
    assert.equal(m.on, false);
    assert.equal(m.text, '');
    assert.equal(m.chevron, false);
    assert.equal(m.explain, true);
    assert.match(m.title, /подробности/);
  }
});

test('off after it has been turned on once, the switch just turns it on, and says so', () => {
  const m = pillModel(state({ seen: true }));
  assert.equal(m.explain, false);
  assert.equal(m.title, 'Матч-режим: нажми, чтобы включить.');
  // on, the dialog is never what the switch opens
  assert.equal(pillModel(state({ on: true, seen: true })).explain, false);
  assert.equal(pillModel(state({ on: true })).explain, false);
});

test('on, the words say the looks are paused, with a pause beside them and an arrow to the dialog', () => {
  const m = pillModel(state({ on: true }));
  assert.equal(m.on, true);
  assert.equal(m.text, 'Образы героев на паузе');
  assert.equal(m.paused, true);
  assert.equal(m.chevron, true);
  assert.equal(m.pending, false);
});

test('on with Dota running, the words say the pause comes after it closes, and no pause icon yet', () => {
  const m = pillModel(state({ on: true, pending: true }));
  assert.equal(m.text, 'Пауза после закрытия Dota');
  assert.equal(m.pending, true);
  assert.equal(m.paused, false);
  assert.match(m.title, /когда ты её закроешь/);
});

test('a slot names its heroes as the Rust hold does (schema/match_hold.rs)', () => {
  assert.deepEqual(slotHeroes('item:luna:head'), ['luna']);
  assert.deepEqual(slotHeroes('item:axe+lina:weapon'), ['axe', 'lina']);
  assert.deepEqual(slotHeroes('item:npc_dota_hero_axe:head'), ['axe']);
  assert.deepEqual(slotHeroes('item::courier'), []);
  assert.deepEqual(slotHeroes('hud'), []);
});

test('a hero look is held while match mode is on, and a look of no hero never is', () => {
  const on = state({ on: true });
  assert.equal(heldSlot('item:axe:head', null), false);
  assert.equal(heldSlot('item:axe:head', state()), false);
  assert.equal(heldSlot('item:axe:head', on), true);
  assert.equal(heldSlot('item:luna+axe:weapon', on), true);
  assert.equal(heldSlot('item::courier', on), false);
  assert.equal(heldSlot('hud', on), false);
});
