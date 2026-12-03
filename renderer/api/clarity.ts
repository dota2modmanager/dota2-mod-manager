/* The Clarity profile's channels (crates/mm-core/src/owner/owner_clarity.rs, presets/clarity.rs). */
import type { DecorGroup, VideoSettings } from './decor.ts';
import type { Reply } from './reply.ts';

/** A catalog mod the profile puts on, as My mods has it now. */
export interface ClarityMod {
  categoryId: string;
  name: string;
  /** packed: inside the shared pack, there and not the profile's to touch */
  have: 'absent' | 'off' | 'on' | 'packed';
  /** installed or switched on by the profile: going back undoes it */
  ours: boolean;
  /** another mod of a one-at-a-time category that is on (a shader): the profile leaves it */
  takenBy: string | null;
}

export interface ClarityState {
  /** what the profile did is kept in a note; null when it is not on */
  applied: { at: number } | null;
  mods: ClarityMod[];
  /** Optimization's record: its groups (null: there is none), on, all the profile's groups in, changed by the profile */
  decor: { groups: DecorGroup[] | null; enabled: boolean; full: boolean; ours: boolean };
  /** the groups the profile asks Optimization for */
  groups: DecorGroup[];
  /** the player's Dota video settings (video.txt), read only */
  video: VideoSettings | null;
}

export interface ClarityApi {
  state: () => Promise<ClarityState>;
  /** errors: each step that failed, the rest done; kept: a bundled mod left for the player's own */
  apply: () => Promise<Reply<{ errors: string[]; kept: { name: string; by: string }[]; state: ClarityState }>>;
  /** left: what the player changed since and is left as they set it ("decor") */
  revert: () => Promise<Reply<{ errors: string[]; left: string[]; state: ClarityState }>>;
}
