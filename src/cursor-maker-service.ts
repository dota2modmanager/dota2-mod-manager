/* The service the cursor:* channels call (src/cursor-maker.ts): the game's cursors to draw over,
 * and the set built from what the window drew. The set is a cursor record like a catalog one
 * (src/cursors.ts): the same loose files over resource\cursor, one set on at a time, packed back to
 * a zip for sharing. The game's own cursors are read from the backup the first write over them
 * kept, or from the folder when nothing was written there: never from a file another set wrote
 * (backups\written.json). From main's looks/cursor_maker.rs.
 */
import crypto from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import AdmZip from 'adm-zip';
import { aniHotspot, parseRes, rgbaFromBmp, type Spot } from './cursor-files.ts';
import { RES, cursorsOf, filesOf, packsIn, pixelsOf, pngUri, setFiles, type Drawn, type GameCursor } from './cursor-maker.ts';
import { encodePng } from './png-strip.ts';
import { FileTx } from './file-tx.ts';
import { t } from './i18n.ts';
import type { Installer } from './installer.ts';
import type { Library } from './library.ts';
import type { LibRecord } from './types.ts';

const sha1 = (b: Buffer) => crypto.createHash('sha1').update(b).digest('hex');
const isMine = (r: LibRecord) => { const c = (r.generated as { cursor?: unknown } | undefined)?.cursor; return !!c && typeof c === 'object' && !Array.isArray(c); };

/** A picture the window drew from, as it sends one: its sha1 and its PNG. */
export interface CursorPicture { id: string; png: Buffer }

/** The service the cursor:* channels call. */
export function createCursorMaker({ userDataDir, installer, library, cursors, log = () => {} }: {
  userDataDir: string;
  installer: Pick<Installer, 'backupsDir' | 'overlays' | 'requireGameFolder' | 'remove' | 'ensureCursorStore' | 'masterIsOff'>;
  library: Pick<Library, 'list' | 'add' | 'update'>;
  /** the cursor sets' rules: one on at a time, and the master switch over them (src/cursors.ts) */
  cursors: { disableOtherCursors(exceptId: string | null | undefined): string[]; applyMasterToCursors(enabled: boolean): void };
  log?: (msg: string) => void;
}) {
  const pictures = path.join(userDataDir, 'cursor-maker');
  const mine = () => library.list().find(isMine) ?? null;
  const live = () => installer.overlays.liveDir('cursor');
  const picturePath = (id: string) => (/^[0-9a-f]{40}$/i.test(id) ? path.join(pictures, `${id}.png`) : null);

  /** The game's own copy of a file in resource\cursor, if the game has one. */
  function gameFile(written: Record<string, string>, rel: string): Buffer | null {
    try { return fs.readFileSync(path.join(installer.backupsDir, 'cursor', rel)); } catch { /* none kept: the folder's */ }
    let b: Buffer;
    try { b = fs.readFileSync(path.join(live(), rel)); } catch { return null; }
    // a file a set wrote where the game had none
    return written[`cursor/${rel.toLowerCase()}`] === sha1(b) ? null : b;
  }

  function gameCursors(written: Record<string, string>): { list: GameCursor[]; res: Map<string, Spot> } {
    const names = new Set<string>();
    for (const dir of [live(), path.join(installer.backupsDir, 'cursor')]) {
      try { for (const e of fs.readdirSync(dir, { withFileTypes: true })) if (e.isFile()) names.add(e.name); } catch { /* not there */ }
    }
    const theirs = [...names].filter((n) => gameFile(written, n));
    const resFile = gameFile(written, RES);
    const res = resFile ? parseRes(resFile.toString('latin1')) : new Map<string, Spot>();
    const list = cursorsOf(theirs);
    if (!list.length) throw new Error(t('В папке игры нет курсоров (resource\\cursor)'));
    return { list, res };
  }

  return {
    /** What the window shows: the game's cursors, each with its largest picture and its hotspot as a
     *  share of the picture, the cosmetics' sets, and the set of the user's own, if one was made. */
    state() {
      const written = installer.overlays.written();
      const { list, res } = gameCursors(written);
      const shown = list.flatMap((g) => {
        const bmps = filesOf(g).filter(([f]) => f.endsWith('.bmp'));
        const [file, size] = bmps.reduce((a, b) => (b[1] > a[1] ? b : a));
        const raw = gameFile(written, file);
        if (!raw) return [];
        let picture;
        try { picture = rgbaFromBmp(raw); } catch { return []; }
        const stem = file.slice(0, -4);
        const ani = gameFile(written, `${g.name}.ani`);
        const fromAni = ani ? aniHotspot(ani) : null;
        const [hx, hy, of] = res.has(stem) ? [...res.get(stem)!, size] : res.has(g.name) ? [...res.get(g.name)!, 32] : fromAni ? [...fromAni, 32] : [0, 0, 32];
        return [{ name: g.name, sizes: [...new Set(filesOf(g).map(([, s]) => s))].sort((a, b) => a - b),
          picture: pngUri(encodePng(picture.width, picture.height, picture.rgba)), width: picture.width, hot: [hx / of, hy / of] }];
      });
      const rec = mine();
      const installed = rec && (() => {
        const design = (rec.generated as { cursor: Record<string, unknown> }).cursor;
        const kept: Record<string, string> = {};
        for (const id of Array.isArray(design.pictures) ? design.pictures : []) {
          const p = typeof id === 'string' ? picturePath(id) : null;
          if (p) { try { kept[id] = pngUri(fs.readFileSync(p)); } catch { /* gone */ } }
        }
        return { id: rec.id, design, pictures: kept, enabled: rec.enabled !== false };
      })();
      let packs: ReturnType<typeof packsIn> = [];
      try { packs = packsIn(live()); } catch { /* no game folder */ }
      return { cursors: shown, packs, installed: installed || null };
    },

    /** The set built and put in My mods, in the place of the one made before; the other sets go off. */
    install(design: Record<string, unknown>, drawn: Drawn[], pics: CursorPicture[]): LibRecord {
      installer.requireGameFolder();
      const { list, res } = gameCursors(installer.overlays.written());
      const files = setFiles(list, res, drawn);
      for (const { id, png } of pics) {
        const p = picturePath(id);
        if (!p || sha1(png) !== id.toLowerCase()) throw new Error(t('Не та картинка'));
        pixelsOf(png);
        fs.mkdirSync(pictures, { recursive: true });
        // named by its own sha1: one already there is this picture, so it is left as it is
        try { fs.writeFileSync(p, png, { flag: 'wx' }); } catch (err) { if ((err as NodeJS.ErrnoException).code !== 'EEXIST') throw err; }
      }
      const name = t('Свой курсор');
      const zip = new AdmZip();
      for (const [f, b] of files) zip.addFile(`own_cursor/cursor/${f}`, b);
      const old = mine();
      cursors.disableOtherCursors(old?.id ?? null);
      if (old) installer.remove(old.files, { recId: old.id, deployed: old.enabled !== false });
      const generated = { cursor: { ...design, pictures: pics.map((p) => p.id) } };
      const rec = FileTx.run((tx) => {
        const written = installer.overlays.installCursor(zip.toBuffer(), name, tx);
        if (old) return library.update(old.id, { name, files: written, generated, enabled: true, updatedAt: Date.now() }) as LibRecord;
        const made = library.add({ name, categoryId: 'cursors', styleLabel: null, fileRef: null, preview: null, files: written });
        return library.update(made.id, { generated }) as LibRecord;
      });
      try { installer.ensureCursorStore(rec.id, rec.files); } catch { /* kept at the next start */ }
      if (installer.masterIsOff()) cursors.applyMasterToCursors(false);
      log(`own cursor: ${drawn.length} cursors, ${files.length} files`);
      return rec;
    },
  };
}
