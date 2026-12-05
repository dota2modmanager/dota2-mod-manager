/* What the event shows before anybody has played: the example numbers the local source starts
 * from (event/source.ts). Stored at once, so the first round has an end and can finish. */
import type { Saved } from './source.ts';

const MIN = 60_000;

/** The starting state: a road already walked a way, two sides close to each other, a few lines of feed. */
export function seed(now: number, round: number): Saved {
  return {
    v: 1,
    downloads: 12840,
    mine: 0,
    // rounds won so far, and about how many players each side has
    rounds: { keepers: 4, pranksters: 3 },
    members: { keepers: 620, pranksters: 380 },
    games: { day: '', points: 0 },
    decided: false,
    side: null,
    next: 6,
    feed: [
      { id: 5, who: 'frostbyte', side: 'keepers', kind: 'download', title: 'Neon Cursor', at: now - 2 * MIN },
      { id: 4, who: 'kettle_of_tea', side: 'pranksters', kind: 'game', game: 'garland', score: 36, at: now - 7 * MIN },
      { id: 3, who: 'mint_wolf', side: 'keepers', kind: 'game', game: 'catch', score: 41, at: now - 15 * MIN },
      { id: 2, who: 'frostbyte', side: 'keepers', kind: 'join', at: now - 40 * MIN },
      { id: 1, who: 'kettle_of_tea', side: 'pranksters', kind: 'download', title: 'Clean HUD', at: now - 62 * MIN },
    ],
    stashes: [],
    round: { endsAt: now + round, cands: [], myVotes: [], watch: [], myWatch: [] },
  };
}
