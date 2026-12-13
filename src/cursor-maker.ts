/* A cursor set of the user's own (the Workshop's "Own cursor"): every cursor of the game drawn by the
 * window, from one picture or one picture per cursor, and written here as Valve's files
 * (src/cursor-files.ts). This half is what a set is made of; src/cursor-maker-service.ts puts it in
 * My mods as a cursor record like a catalog one. From main's looks/cursor_maker.rs.
 */
import fs from 'node:fs';
import path from 'node:path';
import { VSZ, aniFromRgba, bmpFromRgba, parseRes, rgbaFromBmp, writeRes, type Spot } from './cursor-files.ts';
import { decodePng, encodePng } from './png-strip.ts';
import { t } from './i18n.ts';

/** The cursors' hotspot file. */
export const RES = 'cursor.res';

/** The files one cursor of the game is made of. */
export interface GameCursor { name: string; ani: boolean; single: boolean; vsz: boolean }

/** A cursor drawn by the window: its hotspot as a share of the picture, and a PNG per size. */
export interface Drawn { name: string; hot: [number, number]; pngs: Map<number, Buffer> }

/** A drawn cursor as the window sends it. */
export type SentCursor = { name: string; hot?: number[]; pngs?: Record<string, Uint8Array | null | undefined> };

/** [{ name, hot: [x, y], pngs: { "32": bytes, ... } }] as the window sends them. */
export const drawnOf = (list: SentCursor[]): Drawn[] => list.map((d) => ({
  name: String(d.name), hot: [Number(d.hot?.[0] ?? 0), Number(d.hot?.[1] ?? 0)],
  pngs: new Map(Object.entries(d.pngs ?? {}).filter((e): e is [string, Uint8Array] => !!e[1] && /^\d+$/.test(e[0])).map(([k, v]) => [Number(k), Buffer.from(v)])),
}));

/** The files a cursor is written as, each with the size of its picture. */
export function filesOf(c: GameCursor): [string, number][] {
  const out: [string, number][] = [];
  if (c.ani) out.push([`${c.name}.ani`, 32]);
  if (c.single) out.push([`${c.name}.bmp`, 32]);
  if (c.vsz) VSZ.forEach((s, i) => out.push([`${c.name}_vsz${i}.bmp`, s]));
  return out;
}

/** The cursors a folder listing holds, by the names of their files. */
export function cursorsOf(names: Iterable<string>): GameCursor[] {
  const by = new Map<string, GameCursor>();
  const entry = (name: string) => by.get(name) ?? by.set(name, { name, ani: false, single: false, vsz: false }).get(name)!;
  for (const raw of names) {
    const n = raw.toLowerCase();
    const vsz = /^(cursor_[a-z0-9_]+)_vsz[0-3]\.bmp$/.exec(n);
    if (vsz) entry(vsz[1]).vsz = true;
    else if (n.startsWith('cursor_') && n.endsWith('.ani')) entry(n.slice(0, -4)).ani = true;
    else if (n.startsWith('cursor_') && n.endsWith('.bmp')) entry(n.slice(0, -4)).single = true;
  }
  // a cursor of only an .ani never shows on SDL, and Valve's test cursor is no cursor
  return [...by.values()].filter((c) => (c.single || c.vsz) && c.name !== 'cursor_test' && !c.name.includes('inivisible'))
    .sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
}

/** A PNG's pixels, or an error in words. */
export function pixelsOf(png: Buffer): { rgba: Buffer; width: number; height: number } {
  const got = decodePng(png);
  if (!got) throw new Error('a PNG this app cannot read');
  return got;
}

/** The files of a set: every drawn cursor in the files its game cursor is made of, and cursor.res
 *  with the drawn hotspots over the game's. */
export function setFiles(game: GameCursor[], gameRes: Map<string, Spot>, drawn: Drawn[]): [string, Buffer][] {
  const res = new Map(gameRes);
  const out: [string, Buffer][] = [];
  for (const d of drawn) {
    const g = game.find((c) => c.name === d.name);
    if (!g) continue;
    const spot = (size: number): Spot => {
      const at = (v: number) => Math.min(Math.round(Math.min(Math.max(v, 0), 1) * size), size - 1);
      return [at(d.hot[0]), at(d.hot[1])];
    };
    for (const [file, size] of filesOf(g)) {
      const png = d.pngs.get(size);
      if (!png) throw new Error(`${d.name}: no picture of ${size}px`);
      const { rgba, width, height } = pixelsOf(png);
      if (width !== size || height !== size) throw new Error(`${d.name}: the picture is ${width}x${height}, not ${size}x${size}`);
      out.push([file, file.endsWith('.ani') ? aniFromRgba(rgba, size, spot(size)) : bmpFromRgba(rgba, size, size)]);
      if (file.endsWith('.bmp') && file.includes('_vsz')) res.set(file.slice(0, -4), spot(size));
    }
    res.set(d.name, spot(32));
  }
  if (!out.length) throw new Error(t('Нет ни одного своего курсора'));
  out.push([RES, Buffer.from(writeRes(res))]);
  return out;
}

/** A PNG as a data URI, the way the window shows pictures. */
export const pngUri = (png: Buffer): string => `data:image/png;base64,${png.toString('base64')}`;
const uri = pngUri;
const dirsIn = (dir: string): string[] => {
  try { return fs.readdirSync(dir, { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => path.join(dir, e.name)).sort(); } catch { return []; }
};

/** A cosmetic's cursor set as the window lists it: each cursor's picture and hotspot (a share). */
export interface CursorPack { id: string; cursors: Record<string, { picture: string; hot: [number, number] }> }

/** The cursor sets the game ships for its cosmetics (resource\cursor\valve\* and workshop\*): a BMP
 *  per cursor and a cursor.res of their own. */
export function packsIn(cursorDir: string): CursorPack[] {
  const out: CursorPack[] = [];
  for (const group of ['valve', 'workshop']) {
    for (const dir of dirsIn(path.join(cursorDir, group))) {
      let names: string[] = [];
      try { names = fs.readdirSync(dir); } catch { continue; }
      let res = new Map<string, Spot>();
      try { res = parseRes(fs.readFileSync(path.join(dir, RES), 'latin1')); } catch { /* no hotspots: the corner */ }
      const cursors: CursorPack['cursors'] = {};
      for (const c of cursorsOf(names).filter((x) => x.single)) {
        try {
          const { rgba, width, height } = rgbaFromBmp(fs.readFileSync(path.join(dir, `${c.name}.bmp`)));
          const [hx, hy] = res.get(c.name) ?? [0, 0];
          const share = (v: number, of: number) => Math.min(v / Math.max(of, 1), 1);
          cursors[c.name] = { picture: uri(encodePng(width, height, rgba)), hot: [share(hx, width), share(hy, height)] };
        } catch { /* a picture this cannot read is left out */ }
      }
      if (Object.keys(cursors).length) out.push({ id: `${group}/${path.basename(dir)}`, cursors });
    }
  }
  return out;
}
