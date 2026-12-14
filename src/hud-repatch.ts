/**
 * A HUD mod carried over to a patched Dota, where it was switched off before (src/game-repair.ts),
 * from main's #808.
 *
 * After 7.42 a catalog HUD stopped the game at start ("Unable to load layout file
 * hud/hud_reborn.xml"): the mod puts back the layout and scripts of the game it was made on. Being
 * switched off is safe but takes the HUD away, and in Discord the ask was to have it on the new game.
 * So the mod's pak is built again on the patched game's files:
 *  - a layout (.vxml_c) or script (.vjs_c) the patch changed goes out of the mod, and the game's new
 *    one loads: those are what fail the start, and there is no telling a mod's edit of them from the
 *    layout of an older game;
 *  - a style (.vcss_c) the patch changed is the game's new one with the mod's own rules carried into
 *    it (`mergeCss`): the look of a HUD is in its styles, and a style a little off never stops the game;
 *  - everything else the mod carries (its pictures, its fonts) stays as it is.
 */
import fs from 'node:fs';
import path from 'node:path';
import { imagesOf, readStyle, writeStyle } from './panorama-files.ts';
import { swapPak, type PakInstaller } from './generated-pak.ts';
import { buildVpk, entryAt, entryPath, readVpkEntries, sharedVpkIndex, type VpkEntry } from './vpk.ts';
import type { Installer } from './installer.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

const withoutComments = (css: string) => css.replace(/\/\*[\s\S]*?(\*\/|$)/g, '');
const squash = (s: string) => s.split(/\s+/).filter(Boolean).join(' ');

/** A style's top-level statements in order, each keyed by its selector (or @-line) and its count,
 *  so the second `.Foo` of a file pairs with the second of another. */
function statements(css: string): { key: string; text: string }[] {
  const src = withoutComments(css);
  const out: { key: string; text: string }[] = [];
  const seen = new Map<string, number>();
  let at = 0;
  while (at < src.length) {
    while (at < src.length && /\s/.test(src[at])) at++;
    if (at >= src.length) break;
    const start = at;
    // an @-line (`@define x: 1px;`) ends at its semicolon; anything else at its block's close
    let depth = 0;
    for (; at < src.length; at++) {
      const c = src[at];
      if (c === '{') depth++;
      else if (c === '}') { depth = Math.max(0, depth - 1); if (depth === 0) { at++; break; } }
      else if (c === ';' && depth === 0) { at++; break; }
    }
    const text = src.slice(start, at).trim();
    const head = squash(text.split(/[{:;]/)[0]);
    const n = (seen.get(head) ?? 0) + 1;
    seen.set(head, n);
    out.push({ key: `${head}#${n}`, text });
  }
  return out;
}

/**
 * The game's new style with the mod's rules in it: a rule the mod writes otherwise than `base` (the
 * style the mod was made on, when known) or else than the new game takes the mod's text; a rule only
 * the mod has goes at the end; the rest is the new game's.
 */
export function mergeCss(newGame: string, mods: string, base?: string): string {
  const baseOf = base === undefined ? null : new Map(statements(base).map((s) => [s.key, squash(s.text)]));
  const game = statements(newGame);
  const gameOf = new Map(game.map((s) => [s.key, s.text]));
  const edits = new Map<string, string>();
  for (const s of statements(mods)) {
    const g = gameOf.get(s.key);
    const edited = baseOf ? baseOf.get(s.key) !== squash(s.text) : g === undefined || squash(g) !== squash(s.text);
    if (edited) edits.set(s.key, s.text);
  }
  let out = '';
  for (const s of game) {
    out += `${edits.get(s.key) ?? s.text}\n`;
    edits.delete(s.key);
  }
  for (const text of edits.values()) out += `${text}\n`;
  return out;
}

const isPanorama = (p: string, ext: string) => p.toLowerCase().startsWith('panorama/') && p.toLowerCase().endsWith(ext);

/**
 * The mod's files on the patched game, for the `changed` paths: layouts and scripts left out, styles
 * merged into the game's new ones (`game` reads the patched pak01). A style that cannot be read
 * either way is left out too, so the game's loads.
 */
export function repatchEntries(entries: VpkEntry[], changed: readonly string[], game: (p: string) => Buffer | null): { kept: VpkEntry[]; dropped: string[]; merged: string[] } {
  const touched = new Set(changed.map((p) => p.toLowerCase()));
  const kept: VpkEntry[] = [];
  const dropped: string[] = [];
  const merged: string[] = [];
  for (const e of entries) {
    const p = entryPath(e);
    if (!touched.has(p.toLowerCase())) { kept.push(e); continue; }
    if (isPanorama(p, '.vxml_c') || isPanorama(p, '.vjs_c')) { dropped.push(p); continue; }
    if (!isPanorama(p, '.vcss_c')) { kept.push(e); continue; }
    const own = Buffer.concat([e.preload, e.data]);
    let file: Buffer | null = null;
    try {
      const fresh = game(p);
      if (fresh) file = writeStyle(fresh, mergeCss(readStyle(fresh).css, readStyle(own).css), imagesOf([own, fresh]), game);
    } catch { file = null; }
    if (file) { kept.push(entryAt(p, file)); merged.push(p); } else dropped.push(p);
  }
  return { kept, dropped, merged };
}

/** Builds a record's pak again on the patched game and puts it in its place: true when something of
 *  the mod is left to keep on, false when nothing is. */
export type CarryOver = (rec: LibRecord, changed: readonly string[]) => boolean;

/** The repair's carry-over, over the app's installer, library and game. */
export function carryOverFor({ installer, library, gamePath }: {
  installer: PakInstaller & Pick<Installer, 'langFileOnDisk'>;
  library: Pick<Library, 'update'>;
  gamePath: () => string | null | undefined;
}): CarryOver {
  return (rec, changed) => {
    const game = gamePath();
    if (!game) throw new Error('no game folder');
    const pak = rec.files.find((f) => f.root === 'lang' && /_dir\.vpk$/i.test(f.relPath));
    if (!pak) throw new Error('the mod has no pak of its own');
    const pak01 = sharedVpkIndex(path.join(game, 'dota', 'pak01_dir.vpk'));
    const dir = installer.langFileOnDisk(pak.relPath);
    const { kept } = repatchEntries(readVpkEntries(fs.readFileSync(dir), dir), changed, (p) => pak01.read(p));
    if (!kept.length) return false;
    library.update(rec.id, { files: swapPak(installer, rec, buildVpk(kept), false) });
    return true;
  };
}
