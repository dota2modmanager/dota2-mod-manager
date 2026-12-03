// The bench runs with no other mod in the game: four left in the language folder once shared the
// pictures with the mod under test.
const test = require('node:test');
const assert = require('node:assert');

test('the bench counts every pak past pak01, every map and an item table as a mod', async () => {
  const { modsAmong } = await import('../tools/mods/dota-bench/mods.mjs');
  const lang = ['pak01_dir.vpk', 'pak01_000.vpk', 'pak02_dir.vpk', 'pak64_dir.vpk', 'gameinfo.gi', 'panorama_debugger.cfg', 'maps/dota.vpk'];
  assert.deepStrictEqual(modsAmong(lang, ['pak01_dir.vpk']), ['pak02_dir.vpk', 'pak64_dir.vpk', 'maps/dota.vpk', '../dota_mods/pak01_dir.vpk']);
  assert.deepStrictEqual(modsAmong(['pak01_dir.vpk', 'pak01_003.vpk'], []), [], 'the game alone is no mod');
});
