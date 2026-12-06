/* A hero's portrait for the match mode pill and its dialog (shell/MatchPill.tsx, shell/MatchDialog.tsx):
 * read out of the installed game once per hero and kept, so the two never ask twice. */
import { useEffect, useState } from 'react';

/** Portraits already asked for, by hero id (luna): null when the game has none. */
const asked = new Map<string, string | null>();

/** The portrait of the hero match mode names by `id`, or null before it is read, with no hero, or when the game has none. */
export function useHeroPortrait(id: string | null): string | null {
  const [picture, setPicture] = useState<string | null>(id ? (asked.get(id) ?? null) : null);
  useEffect(() => {
    if (!id) { setPicture(null); return; }
    if (asked.has(id)) { setPicture(asked.get(id) ?? null); return; }
    let live = true;
    void window.api.cosmetics.heroPortraits([id], false)
      .then((got) => got[id] || null, () => null)
      .then((src) => { asked.set(id, src); if (live) setPicture(src); });
    return () => { live = false; };
  }, [id]);
  return picture;
}
