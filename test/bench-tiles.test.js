// The bench opens the hero page by clicking the tile the grid lights for a search. "axe" lights
// Axe and Drow Ranger; the middle of both borders fell on Clinkz, and the pictures said "Axe".
const test = require('node:test');
const assert = require('node:assert');

/** The teal border of a tile, sampled every 2 px as tile.ps1 samples the shot. */
const border = (x0, y0, w = 60, h = 76) => {
  const out = [];
  for (let x = x0; x <= x0 + w; x += 2) out.push([x, y0], [x, y0 + h]);
  for (let y = y0; y <= y0 + h; y += 2) out.push([x0, y], [x0 + w, y]);
  return out;
};

test('the bench finds each lit tile, in reading order', async () => {
  const { litTiles } = await import('../tools/mods/dota-bench/tiles.mjs');
  assert.deepStrictEqual(litTiles(border(332, 200)), [[362, 238]]);
  assert.deepStrictEqual(litTiles([...border(936, 200), ...border(332, 200)]), [[362, 238], [966, 238]], 'Axe, then Drow Ranger');
  assert.deepStrictEqual(litTiles([...border(332, 400), ...border(936, 200)]), [[966, 238], [362, 438]], 'the upper row first');
  assert.deepStrictEqual(litTiles([[500, 500], [502, 500]]), [], 'a few teal pixels are no tile');
});

test('the bench opens one tile and stops on several', async () => {
  const { pickTile, tilePoints } = await import('../tools/mods/dota-bench/tiles.mjs');
  const two = [[362, 238], [966, 238]];
  assert.deepStrictEqual(pickTile([[362, 238]], 'pugna'), [362, 238]);
  assert.throws(() => pickTile(two, 'axe'), /"axe" lit 2 tiles.*--tile N/);
  assert.deepStrictEqual(pickTile(two, 'axe', 1), [362, 238]);
  assert.throws(() => pickTile(two, 'axe', 3), /--tile 3, but "axe" lit 2/);
  assert.throws(() => pickTile([], 'life stealer'), /lit no tile for "life stealer"/);
  assert.deepStrictEqual(tilePoints('1,2 3,4\n'), [[1, 2], [3, 4]]);
  assert.deepStrictEqual(tilePoints(''), []);
});
