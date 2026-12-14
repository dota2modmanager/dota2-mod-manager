/* The user's own songs as the game's background music, one record in My mods (the events are
 * src/own-music.ts). A song is kept in userData/own-music by its sha1 as the user gave it (MP3) or
 * as the window made it (16-bit PCM WAV), so the record can be built again with nothing asked of the
 * user. A build runs Valve's compiler over the songs and every music pack's events, as a sound of
 * the user's own does (src/ability-sounds-service.ts).
 *
 * Unlike a hero's sounds, the music cannot keep out of the events files: a playlist of any length,
 * played from its start, has no one game file to stand in for. So the pak carries every pack's
 * events, frozen at the build, and the record is built again from the game's current ones after
 * each Dota update that reaches it. From main's looks/own_music_service.rs.
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { musicEvents, packEvents, songKind, songPath } from './own-music.ts';
import { swapPak, writePak, type PakInstaller } from './generated-pak.ts';
import { buildVpk, entryPath, sharedVpkIndex, type VpkEntry } from './vpk.ts';
import { readKv3 } from './kv3.ts';
import { dataBlock } from './resource.ts';
import { errorText } from './error-text.ts';
import { t } from './i18n.ts';
import type { CompileJob, SourceFile } from './resource-compiler.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

/** The most one song may weigh: ten minutes of stereo WAV. */
export const MAX_SONG = 112 * 1024 * 1024;
/** The most songs one record carries. */
export const MAX_SONGS = 60;
/** The build's rule, kept on the record: one built before it was never rebuilt after a Dota update,
 *  so it is owed one at the next. */
export const RULE = 1;

/** A song as the window lists it; `role` 'fight' plays in fights, 'roshan' in Roshan's, the rest
 *  ('calm') where the places say. */
export interface Song { id: string; name: string; seconds: number | null; role: 'calm' | 'fight' | 'roshan' }
/** Where the calm songs play: the menu, and the calm music of a match. */
export interface Places { menu: boolean; game: boolean }
/** What the record keeps. */
export interface MusicGenerated extends Places { music: true; songs: Song[]; rule: number }

const idOk = (id: unknown): id is string => typeof id === 'string' && /^[0-9a-f]{40}$/i.test(id);
const generatedOf = (r: LibRecord) => r.generated as Partial<MusicGenerated> | undefined;

/** The service the music:* channels call. */
export function createOwnMusic({ gamePath, userDataDir, installer, library, compile, log = () => {} }: {
  gamePath: () => string | null | undefined;
  userDataDir: string;
  installer: PakInstaller;
  library: Pick<Library, 'list' | 'add' | 'update' | 'removeRecord'>;
  compile: (job: CompileJob) => Promise<VpkEntry[]>;
  log?: (msg: string) => void;
}) {
  const store = path.join(userDataDir, 'own-music');
  const recordOf = () => library.list().find((r) => generatedOf(r)?.music === true) ?? null;
  const kept = (id: string) => ['mp3', 'wav'].map((ext) => ({ file: path.join(store, `${id}.${ext}`), ext })).find((k) => fs.existsSync(k.file)) ?? null;

  /** The pak: the songs compiled, and every music pack's events playing them. */
  async function build(list: Song[], places: Places): Promise<Buffer> {
    const g = gamePath();
    if (!g) throw new Error(t('Не указана папка игры'));
    const ix = sharedVpkIndex(path.join(g, 'dota', 'pak01_dir.vpk'));
    const of = (role: Song['role']) => list.filter((s) => s.role === role).map((s) => songPath(s.id));
    const plan = { calm: of('calm'), fights: of('fight'), roshan: of('roshan'), ...places };
    const files: SourceFile[] = list.map((s) => {
      const k = kept(s.id);
      if (!k) throw new Error(t('Файла песни больше нет: добавь её заново'));
      return { path: songPath(s.id).replace(/\.vsnd$/, `.${k.ext}`), data: fs.readFileSync(k.file) };
    });
    const want = list.map((s) => `${songPath(s.id)}_c`);
    for (const ev of packEvents(ix.paths())) {
      const raw = ix.read(ev);
      if (!raw) continue;
      let made;
      try { made = musicEvents(readKv3(dataBlock(raw).data), plan); } catch (err) {
        log(`music: ${ev} left as it is: ${errorText(err)}`);
        continue;
      }
      if (!made.changed) continue;
      files.push({ path: ev.replace(/_c$/, ''), data: Buffer.from(made.text) });
      want.push(ev);
    }
    const out = await compile({ id: 'own_music', files, compile: files.map((f) => f.path) });
    const keep = out.filter((e) => want.includes(entryPath(e)));
    if (keep.length !== want.length) {
      log(`music: compiled ${keep.length} of ${want.length} files`);
      throw new Error(t('resourcecompiler.exe не собрал музыку'));
    }
    log(`music: ${list.length} song(s), ${want.length - list.length} pack(s)`);
    return buildVpk(keep);
  }

  /** Songs no record uses any more. */
  function tidy(keep: string[]): void {
    let names: string[] = [];
    try { names = fs.readdirSync(store); } catch { return; }
    for (const name of names) if (!keep.includes(name.split('.')[0])) fs.rmSync(path.join(store, name), { force: true });
  }

  /**
   * The songs (in the window's order) built and put on: the pak compiled with nothing written, then
   * the record as it is by then swapped or made. Nothing left to play takes the record off.
   * `off` keeps a record that was switched off off.
   */
  async function install(songs: Partial<Song>[], places: Places, off = false): Promise<LibRecord | null> {
    const list: Song[] = [];
    for (const s of songs.slice(0, MAX_SONGS)) {
      if (!idOk(s.id) || list.some((x) => x.id === s.id)) continue;
      const role = s.role === 'fight' || s.role === 'roshan' ? s.role : 'calm';
      list.push({ id: s.id, name: (s.name || s.id).slice(0, 120), seconds: s.seconds ?? null, role });
    }
    const special = list.filter((s) => s.role !== 'calm').length;
    const calmPlays = list.length > special && (places.menu || places.game);
    const vpk = calmPlays || special ? await build(list, places) : null;
    const old = recordOf();
    if (!vpk) {
      if (old) { installer.remove(old.files, { recId: old.id }); library.removeRecord(old.id); }
      log("music: back to the game's");
      return null;
    }
    const name = t('Своя музыка: {0}', list.length);
    const generated: MusicGenerated = { music: true, songs: list, menu: places.menu, game: places.game, rule: RULE };
    let rec: LibRecord;
    if (old) rec = library.update(old.id, { name, files: swapPak(installer, old, vpk, off), generated, enabled: !off, updatedAt: Date.now() }) as LibRecord;
    else {
      const made = library.add({ name, categoryId: 'backgrounds', styleLabel: null, fileRef: null, preview: null, files: writePak(installer, vpk) });
      rec = library.update(made.id, { generated }) as LibRecord;
    }
    tidy(list.map((s) => s.id));
    return rec;
  }

  /** The music record's id when a Dota update leaves it to build again: the update reached it
   *  (`ids`), or it was built before RULE. */
  function due(ids: string[]): string | null {
    const r = recordOf();
    return r && (ids.includes(r.id) || generatedOf(r)?.rule !== RULE) ? r.id : null;
  }

  /** The same songs built again over the game's current events files. A record switched off stays off. */
  async function rebuild(): Promise<LibRecord | null> {
    const r = recordOf();
    if (!r) return null;
    const g = generatedOf(r)!;
    return install(g.songs ?? [], { menu: g.menu !== false, game: g.game !== false }, r.enabled === false);
  }

  return {
    /** A song kept for a build to come; its id. */
    keep(bytes: Buffer): string {
      if (bytes.length > MAX_SONG) throw new Error(t('Песня больше {0} МБ', MAX_SONG / 1024 / 1024));
      const kind = songKind(bytes);
      if (!kind) throw new Error(t('Нужен MP3 или WAV'));
      const id = crypto.createHash('sha1').update(bytes).digest('hex');
      const to = path.join(store, `${id}.${kind}`);
      if (!fs.existsSync(to)) {
        fs.mkdirSync(store, { recursive: true });
        fs.writeFileSync(`${to}.part`, bytes);
        fs.renameSync(`${to}.part`, to);
      }
      return id;
    },
    /** What the window shows: the songs on now and where they play. */
    state() {
      const r = recordOf();
      if (!r) return { songs: [], menu: true, game: true, installed: false, enabled: false };
      const g = generatedOf(r)!;
      return { songs: g.songs ?? [], menu: g.menu, game: g.game, installed: true, enabled: r.enabled !== false };
    },
    install,
    due,
    rebuild,
    /** After a Dota update: the record, when owed, built again once the repair has answered; its id. */
    rebuildLater(ids: string[]): string[] {
      const id = due(ids);
      if (!id) return [];
      void rebuild().catch((err) => log(`music: could not build again: ${errorText(err)}`));
      return [id];
    },
    tidy,
  };
}
