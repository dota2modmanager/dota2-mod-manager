/* A catalog sound mod heard before it goes in (main's catalog/mod_sounds.rs): the mod window lists
 * the sounds inside the mod and plays the one clicked (src/ipc-mod-sounds.ts answers, src/vsnd.ts
 * decodes).
 *
 * The archive is the catalog's own download, the one an install would use. Its VPKs are put beside
 * each other in one folder of the app's data, once per version of the archive, and read from
 * there: an index holds only a VPK's tree, so a music pack of 80 MB costs its tree in memory. One
 * mod is kept at a time; opening another replaces it. Nothing is written to the game.
 *
 * Which sounds a mod is heard by: the ones it brings. Many announcer and mega-kill mods bring none
 * and only point the game's events at other sounds of the game's; for those the sounds their events
 * name are listed, to be read out of the game's pak01 when it has them. A mod that brings sounds of
 * its own is not listed by its events, since an events file names every sound of the hero or the
 * announcer, the game's unchanged ones too.
 */
import fs from 'node:fs';
import path from 'node:path';

import { openZip, safeJoin } from './safe-zip.ts';
import { openVpkIndex, type VpkIndex } from './vpk.ts';
import { dataBlock } from './resource.ts';
import { readKv3 } from './kv3.ts';
import { eventFiles, gameSoundStem } from './ability-sounds.ts';

/** The catalog's categories whose mods are sounds. */
export const SOUND_CATEGORIES = ['hero-sounds', 'sounds', 'announcers', 'mega-kill', 'music'] as const;

/** No list is longer than this: an announcer's events name a thousand lines. */
export const MOST_LISTED = 400;

/** What an unpacking leaves last: the mod and the version it is of. Present means it finished. */
const MARK = 'sounds.json';

/** A file name that is a numbered volume of a multi-part VPK, not one to open. */
export function isVolume(name: string): boolean {
  return /_\d{3}\.vpk$/i.test(name);
}

/** Which version of an archive this is: its size and when it was written. */
export function stampOf(zip: string): string {
  try { const st = fs.statSync(zip); return `${st.size}-${Math.floor(st.mtimeMs / 1000)}`; } catch { return '0-0'; }
}

/** A mod's VPKs, opened. */
export interface OpenedSounds {
  /** a file of the mod, from the first of its VPKs that has it */
  read(p: string): Buffer | null;
  /** the compiled sounds the mod brings */
  sounds(): string[];
  /** the compiled sounds its events files name, in the order they name them */
  namedSounds(): string[];
  /** the movie a menu background brings, when it is the one of its shape: exactly one WebM */
  movie(): Buffer | null;
}

/** The mod's archive at `zip` opened for listening, its VPKs in `root`: the ones there when they
 *  are of this mod (`key`) and this version of its archive, put there anew otherwise. */
export function openSounds(zip: string, root: string, key: string): OpenedSounds {
  const mark = JSON.stringify({ key, stamp: stampOf(zip) });
  let held: string | null = null;
  try { held = JSON.stringify(JSON.parse(fs.readFileSync(path.join(root, MARK), 'utf-8'))); } catch { /* none yet */ }
  if (held !== mark) {
    fs.rmSync(root, { recursive: true, force: true });
    fs.mkdirSync(root, { recursive: true });
    for (const f of openZip(zip).files) {
      const name = f.path.split('/').pop()!.toLowerCase();
      // side by side under their own names, so a _dir.vpk finds its volumes
      if (name.endsWith('.vpk')) fs.writeFileSync(safeJoin(root, name), f.read());
    }
    fs.writeFileSync(path.join(root, MARK), mark);
  }
  // the pak with the lower number is the one the game reads first
  const dirs = fs.readdirSync(root).filter((n) => n.toLowerCase().endsWith('.vpk') && !isVolume(n)).sort();
  const indexes: VpkIndex[] = dirs.map((d) => openVpkIndex(path.join(root, d)));
  const paths = () => indexes.flatMap((i) => [...i.paths()]);
  const read = (p: string) => { for (const i of indexes) { const b = i.read(p); if (b) return b; } return null; };
  return {
    read,
    sounds: () => [...new Set(paths().filter((p) => p.endsWith('.vsnd_c')))].sort(),
    namedSounds() {
      const out: string[] = [];
      for (const e of paths().filter((p) => p.endsWith('.vsndevts_c'))) {
        try {
          const file = read(e);
          if (!file) continue;
          for (const files of eventFiles(readKv3(dataBlock(file).data)).values()) out.push(...files.map(compiledSound).filter((f): f is string => f !== null));
        } catch { /* an events file this app cannot read names nothing */ }
      }
      return out;
    },
    movie() {
      const movies = paths().filter((p) => p.endsWith('.webm'));
      return movies.length === 1 ? read(movies[0]) : null;
    },
  };
}

/** The path a sound an events file names is compiled to; null for one that is not a plain path under sounds/. */
export function compiledSound(named: string): string | null {
  const stem = gameSoundStem(named);
  return stem ? `${stem}.vsnd_c` : null;
}

/** One sound of the list, and whether it is read out of the game's pak01 rather than the mod. */
export interface ListedSound { path: string; game: boolean }

/** The sounds a mod is heard by: those it brings, or else those its events name that the game
 *  has; never more than MOST_LISTED, and each once. */
export function soundListing(own: string[], named: string[], gameHas: (p: string) => boolean): ListedSound[] {
  const game = own.length === 0;
  const list = game ? named : own;
  const seen = new Set<string>();
  const out: ListedSound[] = [];
  for (const p of list) {
    if (out.length >= MOST_LISTED) break;
    if (seen.has(p)) continue;
    seen.add(p);
    if (!game || gameHas(p)) out.push({ path: p, game });
  }
  return out;
}
