/* What a card follows from outside itself: the install list and the terrain answer. Both used to
 * reach into the grid and repaint it; a card drawn by React subscribes instead, and the old sweeps
 * skip anything marked data-owned="react". */
import { useSyncExternalStore } from 'react';
import { isQueued, onQueueChange } from '../../ui/queue.ts';
import { terrainMark, onTerrainAges } from '../../core/terrain-age.ts';
import { patchMarkOf, onPatchImpact } from '../../core/patch-impact.ts';
import type { PatchMark } from '../../api/content.ts';
import { downloadsOf, onDownloadCounts } from '../../core/download-counts.ts';
import type { Mod } from '../types.ts';

const subscribeQueue = (fn: () => void) => {
  const off = onQueueChange(fn);
  return () => { off(); };
};
const subscribeTerrain = (fn: () => void) => {
  const off = onTerrainAges(fn);
  return () => { off(); };
};

const subscribeCounts = (fn: () => void) => onDownloadCounts(fn);

/** How many times this mod was downloaded, 0 until the counter answers (core/download-counts.ts). */
export function useDownloads(cat: string, mod: Mod): number {
  return useSyncExternalStore(subscribeCounts, () => downloadsOf(cat, mod));
}

/** Whether the look with this key is in the install list, kept current. */
export function useQueued(key: string | null): boolean {
  return useSyncExternalStore(subscribeQueue, () => (key ? isQueued(key) : false));
}

/** A Dota update that reached the mod after its upload (core/patch-impact.ts), or null. */
export function usePatchMark(cat: string, mod: Mod): PatchMark | null {
  return useSyncExternalStore(onPatchImpact, () => patchMarkOf(cat, mod));
}

/** The old-map mark on a whole-map terrain: 'stale', 'awaiting' the answer, or null. */
export function useTerrainMark(cat: string, mod: Mod): 'stale' | 'awaiting' | null {
  return useSyncExternalStore(subscribeTerrain, () => terrainMark(cat, mod));
}
