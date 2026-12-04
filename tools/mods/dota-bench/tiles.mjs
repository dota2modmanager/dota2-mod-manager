// The hero tiles the menu's grid lights for a search, from the teal of their borders (tile.ps1).
// A search can light more than one: "axe" lights Axe and Drow Ranger, and the middle of all the
// teal, which the bench once clicked, fell on Clinkz between them.

/** Runs of sorted numbers, split where two neighbours are further apart than gap. */
const runs = (values, gap) => {
  const out = [];
  for (const v of [...new Set(values)].sort((a, b) => a - b)) {
    const last = out[out.length - 1];
    if (last && v - last[1] <= gap) last[1] = v; else out.push([v, v]);
  }
  return out;
};

/**
 * The centre of every lit tile, in reading order (row by row, left to right). A tile is a column
 * run and a row run of teal that hold at least `min` points together; tiles stand apart by more
 * than `gap` pixels.
 */
export function litTiles(points, { gap = 12, min = 40 } = {}) {
  const cols = runs(points.map((p) => p[0]), gap);
  const rows = runs(points.map((p) => p[1]), gap);
  const at = (rs, v) => rs.findIndex(([a, b]) => v >= a && v <= b);
  const count = new Map();
  for (const [x, y] of points) {
    const key = `${at(rows, y)} ${at(cols, x)}`;
    count.set(key, (count.get(key) || 0) + 1);
  }
  return [...count].filter(([, n]) => n >= min)
    .map(([key]) => key.split(' ').map(Number))
    .sort((a, b) => a[0] - b[0] || a[1] - b[1])
    .map(([r, c]) => [Math.round((cols[c][0] + cols[c][1]) / 2), Math.round((rows[r][0] + rows[r][1]) / 2)]);
}

/** Parses tile.ps1's "x,y x,y ..." into points. */
export const tilePoints = (text) => text.trim().split(/\s+/).filter(Boolean).map((p) => p.split(',').map(Number));

/** The tile to open: the only one lit, or the nth (from 1) when the search lit several. */
export function pickTile(tiles, search, nth) {
  if (!tiles.length) throw new Error(`bench: the Heroes page lit no tile for "${search}" (02-grid.png); give the name the game shows with --search`);
  if (nth) {
    if (nth < 1 || nth > tiles.length) throw new Error(`bench: --tile ${nth}, but "${search}" lit ${tiles.length} tiles (02-grid.png)`);
    return tiles[nth - 1];
  }
  if (tiles.length > 1) throw new Error(`bench: "${search}" lit ${tiles.length} tiles (02-grid.png); give a longer --search, or --tile N for the Nth in reading order`);
  return tiles[0];
}
