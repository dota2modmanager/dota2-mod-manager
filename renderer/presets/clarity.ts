/* The Clarity profile's card, worked out from what the core answers (api/clarity.ts) and drawn by
 * ClarityCard.tsx. No words here: the card names each state and each setting in the window's
 * language, this only decides which. */
import type { ClarityState } from '../api/clarity.ts';
import type { VideoSettings } from '../api/decor.ts';
import { mapVideo } from '../catalog/decor/map-video.ts';

/** todo: the profile would put it on; on: it is on already, not by the profile; ours: on by the
 * profile, and going back takes it off; kept: the player's own mod of its kind stays instead */
export type RowState = 'todo' | 'on' | 'ours' | 'kept';

export interface ClarityRow {
  kind: 'mod' | 'decor';
  /** the catalog's name for a mod; empty for Optimization, which the card names itself */
  name: string;
  categoryId: string;
  state: RowState;
  /** for kept: the mod that stays */
  by?: string;
}

/** A setting of Dota's own that costs frames, on in the player's video.txt. */
export type VideoCost = 'shadows' | 'ssao' | 'specular' | 'smallLights' | 'treeWind' | 'water' | 'shaders';

export interface ClarityView {
  /** the profile changed something and keeps a note of it: going back is offered */
  applied: boolean;
  /** nothing is left for applying to do */
  complete: boolean;
  rows: ClarityRow[];
  costs: VideoCost[];
}

/** Which of the player's own settings cost the most and are on: none when there is no video.txt,
 * since the game's defaults are a guess about somebody else's computer. */
export function videoCosts(video: VideoSettings | null): VideoCost[] {
  if (!video) return [];
  const v = mapVideo(video);
  const out: VideoCost[] = [];
  if (v.shadows) out.push('shadows');
  if (v.ssao) out.push('ssao');
  if (v.specular) out.push('specular');
  if (v.smallLights) out.push('smallLights');
  if (v.treeWind) out.push('treeWind');
  if (!v.cheapWater) out.push('water');
  if (!v.cheapShaders) out.push('shaders');
  return out;
}

export function clarityView(s: ClarityState): ClarityView {
  const rows: ClarityRow[] = s.mods.map((m) => {
    const there = m.have === 'on' || m.have === 'packed';
    const state: RowState = there ? (m.ours ? 'ours' : 'on') : m.takenBy ? 'kept' : 'todo';
    return { kind: 'mod', name: m.name, categoryId: m.categoryId, state, ...(state === 'kept' ? { by: m.takenBy! } : {}) };
  });
  rows.push({ kind: 'decor', name: '', categoryId: 'optimization', state: s.decor.full ? (s.decor.ours ? 'ours' : 'on') : 'todo' });
  return { applied: !!s.applied, complete: rows.every((r) => r.state !== 'todo'), rows, costs: videoCosts(s.video) };
}
