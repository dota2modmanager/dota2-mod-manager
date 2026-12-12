/* The fix a stale whole-map terrain offers (renderer/core/terrain-age.ts staleFixOf): the
 * catalog's answer on the terrains' ages decides between the author's new build ('update'),
 * a rebuild of one's own map ('rebuild'), and the plain word that nothing new is out yet
 * ('none'). Node runs the TypeScript as it is. */
const test = require('node:test');
const assert = require('node:assert/strict');

globalThis.L = (strings, ...values) => strings.reduce((s, part, i) => s + part + (i < values.length ? values[i] : ''), '');

const load = async () => (await import('../renderer/core/terrain-age.ts')).staleFixOf;

const terrain = (extra = {}) => ({ staleMap: true, categoryId: 'terrains', fileRef: 'T.zip', ...extra });
const ownMap = (names, extra = {}) => terrain({ categoryId: 'terrains', fileRef: null, generated: { map: names }, ...extra });
// the catalog's answer: T.zip rebuilt for the new map, Old.zip still built for the old one
const ages = { mapAt: 2000, ages: { 'T.zip': 1500, 'Old.zip': 900 }, stale: { 'T.zip': false, 'Old.zip': true } };

test('a catalog terrain with a newer build in the catalog is offered the update', async () => {
  const staleFixOf = await load();
  assert.equal(staleFixOf(terrain(), ages), 'update');
});

test('while the author has not rebuilt for the new map, the row says so instead of offering', async () => {
  const staleFixOf = await load();
  assert.equal(staleFixOf(terrain({ fileRef: 'Old.zip' }), ages), 'none');
  // an archive the answer does not know (a fetch failed): no update is on offer either
  assert.equal(staleFixOf(terrain({ fileRef: 'Gone.zip' }), ages), 'none');
});

test('until the catalog answer arrives, the row waits on it', async () => {
  const staleFixOf = await load();
  assert.equal(staleFixOf(terrain(), null), 'awaiting');
});

test('one\'s own map is offered the rebuild, on the game\'s map without waiting for any answer', async () => {
  const staleFixOf = await load();
  // no catalog base: the rebuild is on the game's own current map, the catalog cannot help or hinder
  assert.equal(staleFixOf(ownMap(['base:game:winter', 'weather:snow']), null), 'rebuild');
  assert.equal(staleFixOf(ownMap(['dusk']), ages), 'rebuild');
});

test('one\'s own map on a catalog base follows that base\'s news', async () => {
  const staleFixOf = await load();
  // the author re-uploaded for the new map: the rebuild refreshes the base (owner_studios.rs)
  assert.equal(staleFixOf(ownMap(['base:catalog:T.zip', 'dusk']), ages), 'rebuild');
  // the base's author has not updated: rebuilding would build the same old geometry
  assert.equal(staleFixOf(ownMap(['base:catalog:Old.zip']), ages), 'none');
  // a materials pak has no map of its own to date: it draws on the current default map, so the
  // rebuild is offered even though the answer knows nothing of the archive
  assert.equal(staleFixOf(ownMap(['base:catalog:LowPoly.zip', 'facets:small']), ages), 'rebuild');
});

test('anything else keeps no fix: a stale mark only whole-map records carry', async () => {
  const staleFixOf = await load();
  assert.equal(staleFixOf({ staleMap: false, categoryId: 'terrains', fileRef: 'T.zip' }, ages), null);
  assert.equal(staleFixOf({ staleMap: true, categoryId: 'heroes', fileRef: 'h.vpk' }, ages), null);
  // a MapLooks record's generated.map is a word, not the own map's list of settings
  assert.equal(staleFixOf({ staleMap: true, categoryId: 'terrains', generated: { map: 'trees' } }, ages), null);
});
