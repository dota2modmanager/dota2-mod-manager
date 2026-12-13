/* A hero's portrait in the hero picker of the user's own: the picture the grid shows and the movie
 * it plays while the pointer is on the hero. One record in My mods per hero.
 *
 * Neither needs Valve's compiler. A panorama picture is a small resource header with a PNG appended
 * (src/vtex.ts), so the user's PNG goes after the header of the game's own file, cut by the window
 * to that file's size. The few portraits the game keeps block-compressed take the header of a PNG
 * portrait of the same size in the same folder. The picker's movie is a plain WebM the game keeps as
 * a loose file under panorama/videos/heroes, and the pak carries it at that path.
 *
 * The files the user gave are kept in userData/hero-portraits by their sha1, so a record can be
 * built again with nothing asked of the user. From main's looks/hero_portrait_service.rs.
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { pngFromVtex } from './vtex.ts';
import { textureSize } from './panorama-files.ts';
import { webmProblem } from './menu-background.ts';
import { swapPak, writePak, type PakInstaller } from './generated-pak.ts';
import { buildVpk, entryAt, sharedVpkIndex, type VpkEntry, type VpkIndex } from './vpk.ts';
import { heroDisplayName } from './hero-names.ts';
import { t } from './i18n.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

/** The most a picker movie may weigh; the game's own are 0.5 to 4.5 MB. */
export const MAX_MOVIE = 16 * 1024 * 1024;
/** The most one picture may weigh. */
export const MAX_STILL = 4 * 1024 * 1024;

/** A hero id as the game names its files after npc_dota_hero_. */
export const heroOk = (hero: unknown): hero is string => typeof hero === 'string' && /^[a-z0-9_]{2,40}$/.test(hero);

/** The pictures of a hero the picker draws: the tall one of the grid first, then the wide one. */
export const stillPaths = (hero: string): [string, string] => [
  `panorama/images/heroes/selection/npc_dota_hero_${hero}_png.vtex_c`,
  `panorama/images/heroes/npc_dota_hero_${hero}_png.vtex_c`,
];

/** The movie the picker plays for a hero. */
export const moviePath = (hero: string): string => `panorama/videos/heroes/npc_dota_hero_${hero}.webm`;

/** A picture a portrait is written over: its path, its size, and the header the PNG goes after. */
export interface Target { path: string; width: number; height: number; header: Buffer }

/** The header of a PNG panorama picture, and its size; null for one that is not a PNG inside. */
function pngHeader(file: Buffer): Omit<Target, 'path'> | null {
  const png = pngFromVtex(file);
  if (!png) return null;
  try {
    const { width, height } = textureSize(file);
    return { header: file.subarray(0, file.length - png.length), width, height };
  } catch { return null; }
}

/** Where the hero's portraits go and what each is written with. A block-compressed picture takes
 *  the header of a PNG picture of the same folder, of its size when there is one. */
export function targets(ix: Pick<VpkIndex, 'read' | 'paths'>, hero: string): Target[] {
  const out: Target[] = [];
  for (const p of stillPaths(hero)) {
    const file = ix.read(p);
    if (!file) continue;
    const own = pngHeader(file);
    if (own) { out.push({ path: p, ...own }); continue; }
    let want: { width: number; height: number } | null = null;
    try { want = textureSize(file); } catch { /* any size will do */ }
    const dir = p.slice(0, p.lastIndexOf('/') + 1);
    let any: Omit<Target, 'path'> | null = null;
    let same: Omit<Target, 'path'> | null = null;
    for (const q of ix.paths()) {
      if (!q.startsWith(dir) || q.slice(dir.length).includes('/') || !q.endsWith('_png.vtex_c')) continue;
      const raw = ix.read(q);
      const h = raw && pngHeader(raw);
      if (!h) continue;
      if (want && want.width === h.width && want.height === h.height) { same = h; break; }
      any ??= h;
    }
    const pick = same ?? any;
    if (pick) out.push({ path: p, ...pick });
  }
  return out;
}

/** The heroes the picker has a portrait for, by id: the ones with a script of their own, so the
 *  personas and the event looks stay out. */
export function portraitHeroes(ix: Pick<VpkIndex, 'has' | 'paths'>): string[] {
  const out = new Set<string>();
  for (const p of ix.paths()) {
    const m = /^panorama\/images\/heroes\/selection\/npc_dota_hero_([a-z0-9_]+)_png\.vtex_c$/.exec(p);
    if (m && ix.has(`scripts/npc/heroes/npc_dota_hero_${m[1]}.txt`)) out.add(m[1]);
  }
  return [...out].sort();
}

/** The files of the pak: each picture after its header, and the movie at the picker's path. */
export function portraitEntries(tg: Target[], stills: Record<string, string>, read: (name: string) => Buffer | null, movie: { path: string; webm: Buffer } | null): VpkEntry[] {
  const out: VpkEntry[] = [];
  for (const target of tg) {
    const sha = stills[target.path];
    const png = sha ? read(`${sha}.png`) : null;
    if (png) out.push(entryAt(target.path, Buffer.concat([target.header, png])));
  }
  if (movie) out.push(entryAt(movie.path, movie.webm));
  return out;
}

const PNG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
/** Whether these bytes are a PNG; and its width and height from its header. */
export const isPng = (b: Buffer): boolean => b.length > 24 && b.subarray(0, 8).equals(PNG);
const pngSize = (b: Buffer): [number, number] => [b.readUInt32BE(16), b.readUInt32BE(20)];

interface PortraitGenerated { heroPortrait: string; stills: Record<string, string>; movie: string | null; source: string }
const generatedOf = (r: LibRecord) => r.generated as Partial<PortraitGenerated> | undefined;

/** The service the portraits:* channels call. */
export function createHeroPortraits({ gamePath, userDataDir, installer, library, log = () => {} }: {
  gamePath: () => string | null | undefined;
  userDataDir: string;
  installer: PakInstaller;
  library: Pick<Library, 'list' | 'add' | 'update' | 'removeRecord'>;
  log?: (msg: string) => void;
}) {
  const store = path.join(userDataDir, 'hero-portraits');
  const game = () => {
    const g = gamePath();
    if (!g) throw new Error(t('Не указана папка игры'));
    return g;
  };
  const pak01 = () => sharedVpkIndex(path.join(game(), 'dota', 'pak01_dir.vpk'));
  const recordOf = (hero: string) => library.list().find((r) => generatedOf(r)?.heroPortrait === hero) ?? null;
  const readKept = (name: string): Buffer | null => { try { return fs.readFileSync(path.join(store, name)); } catch { return null; } };
  const uri = (kind: string, b: Buffer) => `data:${kind};base64,${b.toString('base64')}`;
  function keep(bytes: Buffer, ext: string): string {
    const sha = crypto.createHash('sha1').update(bytes).digest('hex');
    const to = path.join(store, `${sha}.${ext}`);
    if (!fs.existsSync(to)) {
      fs.mkdirSync(store, { recursive: true });
      fs.writeFileSync(`${to}.part`, bytes);
      fs.renameSync(`${to}.part`, to);
    }
    return sha;
  }
  const checked = (hero: string) => { if (!heroOk(hero)) throw new Error(t('Нет такого героя: {0}', String(hero))); };

  return {
    /** Every hero with his name, and what of his is on now. */
    state() {
      const heroes = portraitHeroes(pak01()).map((hero) => ({ hero, name: heroDisplayName(hero) }));
      const own: Record<string, { still: boolean; movie: boolean; enabled: boolean }> = {};
      for (const r of library.list()) {
        const g = generatedOf(r);
        if (!g?.heroPortrait) continue;
        own[g.heroPortrait] = { still: Object.keys(g.stills ?? {}).length > 0, movie: !!g.movie, enabled: r.enabled !== false };
      }
      return { heroes, own };
    },

    /** One hero for the window: the sizes his pictures are cut to, the game's movie and the user's
     *  own picture and movie, each as a data URI. */
    hero(hero: string) {
      checked(hero);
      const tg = targets(pak01(), hero).map(({ path: p, width, height }) => ({ path: p, width, height }));
      let gameMovie: Buffer | null = null;
      try { gameMovie = fs.readFileSync(path.join(game(), 'dota', moviePath(hero))); } catch { /* none */ }
      const rec = recordOf(hero);
      const g = rec ? generatedOf(rec)! : null;
      const still = g?.stills?.[stillPaths(hero)[0]];
      const ownStill = still ? readKept(`${still}.png`) : null;
      const ownMovie = g?.movie ? readKept(`${g.movie}.webm`) : null;
      return {
        hero, name: heroDisplayName(hero), targets: tg,
        gameMovie: gameMovie && uri('video/webm', gameMovie), ownStill: ownStill && uri('image/png', ownStill),
        ownMovie: ownMovie && uri('video/webm', ownMovie), source: g?.source ?? null,
      };
    },

    /** The user's pictures (one PNG per target path, cut to its size) and movie on the hero; a part
     *  left out stays as it is, `drop` takes the named parts ('still', 'movie') off. */
    set(hero: string, stills: Record<string, Buffer>, movie: Buffer | null, drop: string[], source: string): LibRecord | null {
      checked(hero);
      const tg = targets(pak01(), hero);
      const old = recordOf(hero);
      const had = old ? generatedOf(old)! : null;
      let kept: Record<string, string> = drop.includes('still') ? {} : { ...(had?.stills ?? {}) };
      let movieSha = drop.includes('movie') ? null : had?.movie || null;
      for (const [p, png] of Object.entries(stills)) {
        const target = tg.find((x) => x.path === p);
        if (!target) continue;
        if (!isPng(png) || png.length > MAX_STILL) throw new Error(t('Картинка должна быть PNG до 4 МБ'));
        const [w, h] = pngSize(png);
        if (w !== target.width || h !== target.height) throw new Error(t('Картинка не того размера: нужно {0}x{1}', target.width, target.height));
        kept = { ...kept, [p]: keep(png, 'png') };
      }
      if (movie) {
        const why = webmProblem(movie, MAX_MOVIE);
        if (why) throw new Error(why);
        movieSha = keep(movie, 'webm');
      }
      const webm = movieSha ? readKept(`${movieSha}.webm`) : null;
      const list = portraitEntries(tg, kept, readKept, webm ? { path: moviePath(hero), webm } : null);
      if (!list.length) {
        if (old) { installer.remove(old.files, { recId: old.id }); library.removeRecord(old.id); }
        log(`hero portrait: ${hero} back to the game's`);
        return null;
      }
      const vpk = buildVpk(list);
      const generated: PortraitGenerated = { heroPortrait: hero, stills: kept, movie: movieSha, source: (source || had?.source || '').slice(0, 120) };
      const name = t('Портрет в выборе героя: {0}', heroDisplayName(hero));
      log(`hero portrait: ${hero}, ${list.length} file(s)`);
      if (old) return library.update(old.id, { name, files: swapPak(installer, old, vpk, false), generated, enabled: true, updatedAt: Date.now() }) as LibRecord;
      const made = library.add({ name, categoryId: 'hero-items', styleLabel: null, fileRef: null, preview: null, files: writePak(installer, vpk) });
      return library.update(made.id, { generated }) as LibRecord;
    },
  };
}
