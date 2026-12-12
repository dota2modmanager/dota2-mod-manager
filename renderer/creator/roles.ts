/* The colours of the catalog's server roles, as its site draws an account card (h6rd/Dota2PornFxWeb
 * style.css), keyed by the frame the catalog's service gives the account (catalog/social.rs). The
 * author's window's head (Header.tsx) takes the card's tint and the chip's colour from here; with no
 * frame, or the plain member role, it keeps the window's own accent, which is what the rest of
 * creator.css draws in. Two roles have the site's falling streaks too. Tested in
 * test/creator-roles.test.ts. */

export interface RoleLook {
  /** the card's tint, the avatar's ring; null keeps the window's accent */
  card: string | null;
  /** the role chip's colour; null keeps the window's accent */
  chip: string | null;
  /** a glow of its own, where the site gives the role one */
  glow: string | null;
  /** the colour of the falling streaks, for the two roles the site draws them for */
  rain: string | null;
}

const ROLES: Record<string, Partial<RoleLook>> = {
  owner: { card: '#d4a037', chip: '#d4a037' },
  moderator: { card: '#2f8f4e', chip: '#4caf64' },
  booster: { card: '#f06292', chip: '#f06292' },
  modmaker: { card: '#8a15c4', chip: '#ba44ff', glow: '#a78bfa' },
  contributor: { card: '#d98a1c', chip: '#e0901a' },
  contentcreator: { card: '#0e7490', chip: '#16a394' },
  minify: { card: '#22d3ee', chip: '#22b8d6', rain: '#67e8f9' },
  // the app's own developers
  modmanager: { card: '#8b5cf6', chip: '#8b5cf6', rain: '#b79cff' },
  // everybody on the server: no tint, as on the site, only the chip
  member: { card: null, chip: '#a8906c' },
};

/** A role the site has no colour for yet still reads as a role. */
const UNKNOWN = '#64748b';

export function roleLook(frame: string | null | undefined): RoleLook {
  const key = String(frame || '').trim().toLowerCase();
  if (!key) return { card: null, chip: null, glow: null, rain: null };
  const known = ROLES[key];
  if (!known) return { card: UNKNOWN, chip: UNKNOWN, glow: null, rain: null };
  return { card: known.card ?? null, chip: known.chip ?? null, glow: known.glow ?? null, rain: known.rain ?? null };
}

/** The site's streak tile: thin lines in the role's colour, as a picture CSS can repeat. A colour
 *  cannot reach inside a data URI through a custom property, so the tile is built here. */
export function rainTile(color: string): string {
  const lines = [[12, 0, 34], [47, 40, 22], [83, 12, 40], [118, 64, 28], [140, 96, 30], [30, 98, 26], [66, 118, 24], [101, 130, 18]]
    .map(([x, y, h]) => `<line x1='${x}' y1='${y}' x2='${x}' y2='${y + h}' stroke='${color}' stroke-width='1' stroke-linecap='round' opacity='.7'/>`)
    .join('');
  const svg = `<svg xmlns='http://www.w3.org/2000/svg' width='150' height='150'>${lines}</svg>`;
  return `url("data:image/svg+xml,${encodeURIComponent(svg)}")`;
}
