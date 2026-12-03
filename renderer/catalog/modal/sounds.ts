/* What the mod window's sound list decides (SoundList.tsx draws it): which mods it is for, and how
 * a sound inside a mod is named and timed on its row. The list itself comes from
 * crates/mm-core/src/catalog/mod_sounds.rs. */

/** The catalog's categories whose mods are sounds (mod_sounds.rs CATEGORIES). */
export const SOUND_CATEGORIES = ['hero-sounds', 'sounds', 'announcers', 'mega-kill', 'music'];

/** The mod's archive the list is read from, when its window has one; null for every other mod. */
export function modSounds(categoryId: string, target: string | null): { category: string; file: string } | null {
  return target && SOUND_CATEGORIES.includes(categoryId) ? { category: categoryId, file: target } : null;
}

/** A compiled sound's path as its row shows it: the file's name, and the folder under sounds/ it is in. */
export function soundLabel(path: string): { name: string; folder: string } {
  const parts = path.replace(/\.vsnd_c$/i, '').split('/');
  const name = parts.pop() || path;
  if (parts[0] === 'sounds') parts.shift();
  return { name, folder: parts.join('/') };
}

/** Seconds as the clock shows them: 0:04, 3:27; nothing for a length nobody knows. */
export function clock(seconds: number | undefined): string {
  if (!seconds || !Number.isFinite(seconds) || seconds <= 0) return '';
  const s = Math.max(1, Math.round(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}
