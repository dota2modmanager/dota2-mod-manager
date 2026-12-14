/* A catalog sound mod heard before it goes in, and a menu background's movie seen before it goes in
 * (main's owner/owner_mod_sounds.rs). The mod window asks for the list of a mod's sounds once the
 * player clicks to hear them, and for one sound at a time as each is played. Nothing is written to
 * the game; its pak01 is only read, for the sounds of a mod that brings none of its own and only
 * points events at the game's.
 */
import fs from 'node:fs';
import path from 'node:path';

import { t } from './i18n.ts';
import { errorText } from './error-text.ts';
import { folderSize } from './folder-size.ts';
import { sharedVpkIndex, type VpkIndex } from './vpk.ts';
import { openSounds, soundListing, SOUND_CATEGORIES, type ListedSound, type OpenedSounds } from './mod-sounds.ts';
import { playable } from './vsnd.ts';
import type { AppProgress } from './app-context.ts';

/** The longest track of the catalog's music packs is under 20 MB. */
const MOST_BYTES = 64 << 20;
const FOLDER = 'mod-sounds';
/** A menu background's movie, shown in its window in place of the catalog's picture. */
const MOVIE_FOLDER = 'mod-movie';

/** The sounds and movies of catalog mods, heard and seen from their archives. */
export function createModSounds({ userData, gamePath, download, progress, log }: {
  userData: string;
  gamePath: () => string | null;
  /** the catalog's archive, the one an install would use */
  download: (category: string, file: string) => Promise<string>;
  progress: (evt: AppProgress) => void;
  log: (msg: string) => void;
}) {
  /** The mod open now, by its key; the list and its sounds are asked for one after the other. */
  let open: { key: string; sounds: OpenedSounds } | null = null;
  /** One unpacking at a time: two would write the same folder. */
  let unpacking: Promise<unknown> = Promise.resolve();
  const oneAtATime = <T>(job: () => Promise<T>): Promise<T> => {
    const run = unpacking.then(job, job);
    unpacking = run.catch(() => {});
    return run;
  };

  /** The archive, fetched with the download's bar closed after it: only an install closes it otherwise. */
  async function fetched(category: string, file: string): Promise<string> {
    try {
      const zip = await download(category, file);
      progress({ type: 'done', label: file });
      return zip;
    } catch (err) {
      progress({ type: 'error', label: file, message: errorText(err) });
      throw err;
    }
  }

  async function opened(category: string, file: string): Promise<OpenedSounds> {
    if (!(SOUND_CATEGORIES as readonly string[]).includes(category)) throw new Error(`no sounds for ${category}`);
    const key = `${category}/${file}`;
    if (open?.key === key) return open.sounds;
    return oneAtATime(async () => {
      // another call may have opened it while this one waited
      if (open?.key === key) return open.sounds;
      const zip = await fetched(category, file);
      // the folder is about to be replaced: a failed unpacking must not leave the window hearing a
      // half-written folder as the old mod
      open = null;
      let sounds: OpenedSounds;
      try { sounds = openSounds(zip, path.join(userData, FOLDER), key); } catch (err) {
        throw new Error(t('Не удалось открыть архив мода: {0}', errorText(err)));
      }
      open = { key, sounds };
      return sounds;
    });
  }

  function pak01(): VpkIndex | null {
    const game = gamePath();
    if (!game) return null;
    try { return sharedVpkIndex(path.join(game, 'dota', 'pak01_dir.vpk')); } catch { return null; }
  }

  return {
    /** `{sounds: [{path, game}]}`, or `{error}` when the archive did not come. */
    async list(category: string, file: string): Promise<{ sounds: ListedSound[] } | { error: string }> {
      try {
        const mod = await opened(category, file);
        const own = mod.sounds();
        // the game's index only for a mod that needs it: it is 90 MB to read the first time
        const named = own.length ? [] : mod.namedSounds();
        const ix = named.length ? pak01() : null;
        return { sounds: soundListing(own, named, (p) => ix?.has(p) ?? false) };
      } catch (err) {
        log(`mod sounds: ${errorText(err)}`);
        return { error: errorText(err) };
      }
    },

    /** `{mime, seconds, silent, bytes}`, or `{error}`; `{error: 'ADPCM'}` for a sound the window cannot play. */
    async sound(category: string, file: string, at: string): Promise<{ mime: string; seconds: number; silent: boolean; bytes: Buffer } | { error: string }> {
      if (!at.endsWith('.vsnd_c')) return { error: 'not a sound' };
      let bytes: Buffer | null;
      try {
        const mod = await opened(category, file);
        // the game's own copy only stands in for a mod that brings no sounds: for one that brings
        // its own, the game's file at that path is the sound it replaces
        bytes = mod.read(at) ?? (mod.sounds().length ? null : pak01()?.read(at) ?? null);
      } catch (err) {
        return { error: errorText(err) };
      }
      if (!bytes) return { error: t('Звука нет ни в моде, ни в папке игры') };
      // a whole album in one file would be several copies of itself on its way to the window
      if (bytes.length > MOST_BYTES) return { error: t('Звук слишком большой, чтобы его послушать здесь') };
      try {
        const p = playable(bytes);
        return { mime: p.mime, seconds: p.seconds, silent: p.silent, bytes: p.bytes };
      } catch (err) {
        log(`mod sound ${at}: ${errorText(err)}`);
        return { error: errorText(err) };
      }
    },

    /** `{bytes}` of a menu background's WebM, `{}` when it has none, `{error}` when the archive did not come. */
    movie(file: string): Promise<{ bytes?: Buffer; error?: string }> {
      return oneAtATime(async () => {
        try {
          const zip = await fetched('backgrounds', file);
          const movie = openSounds(zip, path.join(userData, MOVIE_FOLDER), file).movie();
          return movie && movie.length <= MOST_BYTES ? { bytes: movie } : {};
        } catch (err) {
          log(`mod movie: ${errorText(err)}`);
          return { error: errorText(err) };
        }
      });
    },

    /** Bytes the last mod heard and the last movie seen keep in the app's data; counted with the download cache. */
    folderSize: () => folderSize(path.join(userData, FOLDER)) + folderSize(path.join(userData, MOVIE_FOLDER)),

    /** Close the mod and take its VPKs away, as clearing the download cache does. */
    forget(): void {
      open = null;
      fs.rmSync(path.join(userData, FOLDER), { recursive: true, force: true });
      fs.rmSync(path.join(userData, MOVIE_FOLDER), { recursive: true, force: true });
    },
  };
}

/** What createModSounds gives. */
export type ModSounds = ReturnType<typeof createModSounds>;
