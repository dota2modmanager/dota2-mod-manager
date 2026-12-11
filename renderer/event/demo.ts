/* What the event shows before anybody has played: the empty state the local source starts from
 * (event/source.ts). Stored at once, so the first round has an end and can finish. */
import type { Saved } from './source.ts';

/** The starting state: nothing walked, nobody on a side, no feed. The road's count comes from the
 *  event's Worker (event/source.ts); until it answers the road stands at zero. */
export function seed(now: number, round: number): Saved {
  return {
    v: 1,
    downloads: 0,
    mine: 0,
    // days won so far, and about how many players each side has
    days: { keepers: 0, pranksters: 0 },
    members: { keepers: 0, pranksters: 0 },
    games: { day: '', points: 0 },
    today: { day: '', mine: 0 },
    side: null,
    next: 6,
    feed: [],
    stashes: [],
    round: { endsAt: now + round, cands: [], myVotes: [], watch: [], myWatch: [] },
  };
}
