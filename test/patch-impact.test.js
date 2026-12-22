/* The catalog's patch marks: tools/patch-impact.mjs, which keeps per Dota build the catalog mods it
 * reached. What a mod's window makes of them is mm-core's (catalog/patch_impact.rs). */
const test = require('node:test');
const assert = require('node:assert/strict');

const tool = () => import('../tools/patch-impact.mjs');

const catalog = new Map([
  ['huds/Old HUD', { name: 'Old HUD', categoryId: 'huds', styleLabel: null, paths: ['panorama/layout/hud.vxml_c', 'panorama/styles/hud.vcss_c', 'panorama/images/a.vtex_c'] }],
  ['heroes/Lina [Fire]', { name: 'Lina', categoryId: 'heroes', styleLabel: 'Fire', paths: ['models/heroes/lina/lina.vmdl_c', 'particles/lina/x.vpcf_c'] }],
  ['other/Untouched', { name: 'Untouched', categoryId: 'other', styleLabel: null, paths: ['sounds/x.vsnd_c'] }],
]);

test('a build reaches a mod by its files, and says which were layouts and which models', async () => {
  const { reach } = await tool();
  const diff = {
    modified: ['panorama/layout/hud.vxml_c', 'panorama/styles/hud.vcss_c', 'models/heroes/lina/lina.vmdl_c'],
    added: ['particles/lina/x.vpcf_c'],
    removed: ['panorama/images/a.vtex_c'],
  };
  const r = reach(catalog, diff);
  assert.deepEqual(r.map((m) => m.name), ['Old HUD', 'Lina']);
  assert.deepEqual(r[0], { categoryId: 'huds', name: 'Old HUD', styleLabel: null, changed: 2, removed: 1, layout: 1, models: 0 });
  assert.deepEqual(r[1], { categoryId: 'heroes', name: 'Lina', styleLabel: 'Fire', changed: 2, removed: 0, layout: 0, models: 1 },
    'a file Valve ships for the first time under the mod counts as changed');
});

test('a layout outside panorama is not an interface file', async () => {
  const { reach } = await tool();
  const odd = new Map([['x', { name: 'X', categoryId: 'other', styleLabel: null, paths: ['maps/thing.vxml_c'] }]]);
  assert.equal(reach(odd, { modified: ['maps/thing.vxml_c'], added: [], removed: [] })[0].layout, 0);
});

test('pending: every build after the last one compared, oldest first, each against the one before', async () => {
  const { pending } = await tool();
  const commits = [
    { sha: 'e', build: 6997, date: 'd5' },
    { sha: 'd', build: 6996, date: 'd4' },
    { sha: 'd0', build: 6996, date: 'd4-older' }, // the same build committed twice: the newest commit is the build
    { sha: 'c', build: 6995, date: 'd3' },
    { sha: 'n', build: null, date: 'x' },
    { sha: 'b', build: 6993, date: 'd2' },
  ];
  assert.deepEqual(pending(commits, { build: 6995, sha: 'c' }, 12).map((p) => [p.from.sha, p.to.sha]), [['c', 'd'], ['d', 'e']]);
  assert.deepEqual(pending(commits, { build: 6997, sha: 'e' }, 12), [], 'nothing new');
  assert.deepEqual(pending(commits, null, 2).map((p) => [p.from.build, p.to.build]), [[6995, 6996], [6996, 6997]], 'no file yet: the newest few');
  assert.deepEqual(pending(commits, { build: 6000, sha: 'z' }, 2).map((p) => p.to.build), [6995, 6996, 6997],
    'a last build older than the listing: from the oldest it has');
});

test('the state keeps builds that reached a mod, newest first, and always moves its last build on', async () => {
  const { addBuild, readState, render, FORMAT } = await tool();
  let s = readState(null);
  s = addBuild(s, { build: 6995, sha: 'c', date: '2026-11-24T00:00:00Z' }, [{ categoryId: 'huds', name: 'Old HUD', styleLabel: null, changed: 2, removed: 1, layout: 1, models: 0 }], 60);
  s = addBuild(s, { build: 6996, sha: 'd', date: '2026-11-25T00:00:00Z' }, [], 60);
  assert.deepEqual(s.last, { build: 6996, sha: 'd' });
  assert.deepEqual(s.builds.map((b) => b.build), [6995], 'a build that reached nothing is not kept');
  assert.deepEqual(s.builds[0].mods, [['huds', 'Old HUD', null, 2, 1, 1, 0]]);
  s = addBuild(s, { build: 6997, sha: 'e', date: '2026-11-26T00:00:00Z' }, [{ categoryId: 'b', name: 'B', changed: 1, removed: 0 }, { categoryId: 'a', name: 'A', changed: 1, removed: 0 }], 1);
  assert.deepEqual(s.builds.map((b) => b.build), [6997], 'only the newest `keep`');
  assert.deepEqual(s.builds[0].mods.map((m) => m[0]), ['a', 'b'], 'sorted, so a rerun commits nothing');
  const back = readState(JSON.parse(render(s)));
  assert.deepEqual(back, s, 'what it writes it reads back');
  assert.equal(back.format, FORMAT);
  assert.deepEqual(readState({ format: 99, builds: [] }).builds, [], 'another format starts over');
});
