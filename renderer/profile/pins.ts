/* The works pinned to the top of the profile, worked out without the DOM (test/profile-pins.test.ts).
 * A mod is pinned by its catalog key, category and name; at most six, in the order pinned. Kept in
 * the app's settings (`profilePinned`) for the catalog's service to show to others. A pin whose mod
 * the catalog no longer lists is kept but not drawn, so it comes back if the mod does. */
import type { Mod } from '../catalog/types.ts';

export const MAX_PINS = 6;

export const pinKey = (m: Pick<Mod, 'name' | '_cat'>): string => `${m._cat || ''}/${m.name}`;

/** The stored list, kept only in its shape: strings, no repeats, at most MAX_PINS. */
export function readPins(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  const out: string[] = [];
  for (const k of raw) {
    if (typeof k === 'string' && k.includes('/') && k.length <= 300 && !out.includes(k)) out.push(k);
    if (out.length === MAX_PINS) break;
  }
  return out;
}

/** Pin or unpin; a seventh pin is refused rather than pushing the oldest out unseen. */
export function togglePin(pins: string[], key: string): { pins: string[]; full: boolean } {
  if (pins.includes(key)) return { pins: pins.filter((k) => k !== key), full: false };
  if (pins.length >= MAX_PINS) return { pins, full: true };
  return { pins: [...pins, key], full: false };
}

/** The pinned mods in the order pinned, and the rest as they were. */
export function pinnedFirst(mods: Mod[], pins: string[]): { pinned: Mod[]; rest: Mod[] } {
  const byKey = new Map(mods.map((m) => [pinKey(m), m]));
  const pinned = pins.map((k) => byKey.get(k)).filter((m): m is Mod => !!m);
  const set = new Set(pinned);
  return { pinned, rest: mods.filter((m) => !set.has(m)) };
}
