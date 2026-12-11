/**
 * The gift game's one simulation: catch the falling snow and candy with a bag, dodge the coal.
 * Snow is +1, candy +3, coal costs a life; three lives, sixty seconds, a field of 640x360.
 *
 * One file, two homes: the worker (src/gift-sim.js) replays a run from its seed and input log to
 * decide the score, and the site (site/src/scripts/gift-sim.js in d2mm-season, a byte-for-byte
 * copy) draws the same run. So nothing here may read a clock or Math.random: every number comes
 * from the mulberry32 PRNG seeded by the run, and time is the fixed 1/60 s tick. The same seed and
 * the same log give the same score in both places, which is the whole point.
 *
 * The bag moves toward the pointer at BAG_SPEED at most, so a log of its positions can never
 * teleport: the worker checks the same limit on the log it is handed (src/gift.js).
 */

export const FIELD_W = 640;
export const FIELD_H = 360;
export const DT = 1 / 60;
export const TICKS = 3600;            // sixty seconds of fixed steps
export const BAG_SPEED = 900;         // px/s, the bag's own top speed
export const BAG_HALF = 38;           // half the bag's mouth
export const CATCH_Y = 322;           // the line an item is caught on
export const CATCH_R = 42;            // how far from the bag's middle a catch still counts
export const LIVES = 3;
export const SNOW = 0;
export const CANDY = 1;
export const COAL = 2;

/** The PRNG both homes share: 32 bits of state, one float in [0, 1) per call. */
export function mulberry32(seed) {
  let a = seed >>> 0;
  return function () {
    a = (a + 0x6D2B79F5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** A run at its first tick: the bag in the middle, nothing falling yet. */
export function createGame(seed) {
  return {
    seed: seed >>> 0,
    rnd: mulberry32(seed),
    tick: 0,
    bagX: FIELD_W / 2,
    score: 0,
    lives: LIVES,
    items: [],                        // {x, y, v, kind}, v in px/s
    next: 20,                         // the tick the first item spawns on
    over: false,
  };
}

/** One fixed step toward `targetX` (the pointer). Mutates the game; a finished run does not move. */
export function step(game, targetX) {
  if (game.over) return game;
  const want = Math.min(FIELD_W - BAG_HALF, Math.max(BAG_HALF, targetX));
  const dx = want - game.bagX;
  const max = BAG_SPEED * DT;
  // whole pixels: the log carries these positions, and a replay must land on the same ones
  game.bagX = Math.round(game.bagX + (Math.abs(dx) <= max ? dx : Math.sign(dx) * max));

  if (game.tick >= game.next) {
    const r = game.rnd;
    const kind = r() < 0.58 ? SNOW : r() < 0.82 ? CANDY : COAL;
    const late = game.tick / TICKS;   // the fall speeds up as the minute runs out
    game.items.push({
      x: 20 + r() * (FIELD_W - 40),
      y: -12,
      v: (130 + 190 * late) * (0.85 + 0.3 * r()),
      kind,
    });
    game.next = game.tick + Math.round(34 - 16 * late);
  }

  const keep = [];
  for (const it of game.items) {
    const was = it.y;
    it.y += it.v * DT;
    if (was < CATCH_Y && it.y >= CATCH_Y && Math.abs(it.x - game.bagX) <= CATCH_R) {
      if (it.kind === COAL) game.lives -= 1;
      else game.score += it.kind === CANDY ? 3 : 1;
    } else if (it.y <= FIELD_H + 16) {
      keep.push(it);
    }
  }
  game.items = keep;
  game.tick += 1;
  if (game.lives <= 0 || game.tick >= TICKS) game.over = true;
  return game;
}

/**
 * Replay a whole run: `log` is the bag's positions as [tick, x] changes, in order. The answer is
 * what the worker decides by: the score, the lives left, and how many ticks were played (a run
 * whose lives ran out stops early).
 */
export function simulate(seed, log) {
  const game = createGame(seed);
  let i = 0;
  let x = FIELD_W / 2;
  while (!game.over) {
    while (i < log.length && log[i][0] <= game.tick) {
      x = log[i][1];
      i += 1;
    }
    step(game, x);
  }
  return { score: game.score, lives: game.lives, ticks: game.tick };
}
