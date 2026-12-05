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
    // days won so far, and about how many players each side has
    days: { keepers: 4, pranksters: 3 },
    members: { keepers: 620, pranksters: 380 },
    games: { day: '', points: 0 },
    today: { day: '', mine: 0 },
    side: null,
    next: 6,
    feed: [
      { id: 5, who: 'mint_wolf', side: 'keepers', kind: 'record', game: 'catch', score: 58, points: 58, at: now - 4 * MIN },
      { id: 4, who: L`Хранители`, side: 'keepers', kind: 'day', tally: [4, 3], avg: [231, 204], at: now - 25 * MIN },
      { id: 3, who: 'frostbyte', side: 'keepers', kind: 'find', title: 'Frostiron Raider', minutes: 52, points: 313, at: now - 26 * MIN },
      { id: 2, who: L`Проказники`, side: 'pranksters', kind: 'hide', titles: ['Frostiron Raider', 'Belt of the Bleak', 'Sylvan Cascade'], at: now - 78 * MIN },
      { id: 1, who: 'kettle_of_tea', side: 'pranksters', kind: 'join', reinforce: true, points: 150, at: now - 90 * MIN },
    ],
    stashes: [],
    round: { endsAt: now + round, cands: [], myVotes: [], watch: [], myWatch: [] },
  };
}
