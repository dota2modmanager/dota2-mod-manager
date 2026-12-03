// The Clarity profile's card (renderer/presets/clarity.ts); what it changes and how it goes back is
// crates/mm-core/src/presets/clarity.rs, tested there.
import test from 'node:test';
import assert from 'node:assert/strict';
import { clarityView, videoCosts } from '../renderer/presets/clarity.ts';
import type { ClarityMod, ClarityState } from '../renderer/api/clarity.ts';

const mod = (name: string, have: ClarityMod['have'], extra: Partial<ClarityMod> = {}): ClarityMod =>
  ({ categoryId: 'optimization', name, have, ours: false, takenBy: null, ...extra });

const state = (mods: ClarityMod[], decor: Partial<ClarityState['decor']> = {}, applied = false): ClarityState => ({
  applied: applied ? { at: 1 } : null,
  mods,
  decor: { groups: null, enabled: false, full: false, ours: false, ...decor },
  groups: ['grass'],
  video: null,
});

test('a fresh game: every row is left to do, and nothing to go back on', () => {
  const v = clarityView(state([mod('A', 'absent'), mod('B', 'off')]));
  assert.deepEqual(v.rows.map((r) => r.state), ['todo', 'todo', 'todo']);
  assert.equal(v.rows.at(-1)!.kind, 'decor', 'Optimization comes last');
  assert.equal(v.applied, false);
  assert.equal(v.complete, false);
});

test('on by the profile, on already, or left for the shader the player has on', () => {
  const v = clarityView(state([
    mod('A', 'on', { ours: true }),
    mod('B', 'packed'),
    mod('Simple Minify Shader', 'absent', { categoryId: 'shaders', takenBy: 'Wave Purple' }),
  ], { full: true, ours: true }, true));
  assert.deepEqual(v.rows.map((r) => r.state), ['ours', 'on', 'kept', 'ours']);
  assert.equal(v.rows[2].by, 'Wave Purple');
  assert.equal(v.complete, true, 'a kept row is not work left to do');
  assert.equal(v.applied, true);
});

test("Optimization counts only with all of the profile's groups in and on", () => {
  assert.equal(clarityView(state([], { groups: ['grass'], enabled: true, full: false })).rows[0].state, 'todo');
  assert.equal(clarityView(state([], { full: true })).rows[0].state, 'on');
});

test("Dota's own settings that cost frames, only from the player's video.txt", () => {
  assert.deepEqual(videoCosts(null), [], 'no file: no guess');
  const all = { cl_globallight_shadow_mode: 2, r_ssao: true, r_deferred_specular: true, r_deferred_additive_pass: true,
    r_deferred_simple_light: true, r_dota_allow_wind_on_trees: true, dota_cheap_water: false, shaderquality: 1 };
  assert.deepEqual(videoCosts(all), ['shadows', 'ssao', 'specular', 'smallLights', 'treeWind', 'water', 'shaders']);
  const low = { cl_globallight_shadow_mode: 0, r_ssao: false, r_deferred_specular: 'false', r_deferred_additive_pass: 0,
    r_deferred_simple_light: 1, r_dota_allow_wind_on_trees: '0', dota_cheap_water: true, shaderquality: 0 };
  assert.deepEqual(videoCosts(low), []);
});
