/* A cursor set of the user's own (src/cursor-files.ts, src/cursor-maker.ts,
 * src/cursor-maker-service.ts): Valve's cursor files written and read back, the folder grouped into
 * cursors, a drawn cursor written as the files the game has for it, and the set as one record built
 * again in its place, with the game's own cursor back when it goes off. Ported from main's
 * cursor_files.rs and cursor_maker.rs tests. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { createCursors } from '../src/cursors.ts';
import { VSZ, aniFromRgba, aniHotspot, bmpFromRgba, parseRes, rgbaFromBmp, writeRes } from '../src/cursor-files.ts';
import { RES, cursorsOf, drawnOf, filesOf, packsIn, setFiles, type Drawn } from '../src/cursor-maker.ts';
import { createCursorMaker } from '../src/cursor-maker-service.ts';
import { encodePng } from '../src/png-strip.ts';
import { CURSOR_SUBDIR } from '../src/overlays.ts';

const picture = (size: number) => Buffer.from(Array.from({ length: size * size }, (_, i) => [i % 251, i % 13, 200, i % 3 === 0 ? 0 : 255]).flat());
const png = (size: number, fill = 255) => encodePng(size, size, Buffer.alloc(size * size * 4, fill));

test('a BMP reads back what was written, bottom-up BGRA', () => {
  const px = picture(48);
  const bmp = bmpFromRgba(px, 48, 48);
  assert.equal(bmp.length, 54 + 48 * 48 * 4);
  const back = rgbaFromBmp(bmp);
  assert.deepEqual([back.width, back.height], [48, 48]);
  assert.ok(back.rgba.equals(px));
  const two = Buffer.alloc(16);
  two.set([10, 20, 30, 40], 0); // top left
  // the top row is written last: its first pixel is at the start of the second row
  assert.deepEqual([...bmpFromRgba(two, 2, 2).subarray(54 + 8, 54 + 12)], [30, 20, 10, 40]);
  // a 32-bit BMP with nothing in its alpha byte is opaque; one this cannot read is refused
  const flat = bmpFromRgba(Buffer.alloc(16, 0), 2, 2);
  assert.deepEqual([...rgbaFromBmp(flat).rgba.subarray(0, 4)], [0, 0, 0, 255]);
  assert.throws(() => rgbaFromBmp(Buffer.from('PNG nothing')), /not a BMP/);
  const odd = Buffer.from(flat);
  odd.writeUInt16LE(8, 28);
  assert.throws(() => rgbaFromBmp(odd), /cannot read/);
});

test('an .ani carries one frame and its hotspot, as Valve\'s do', () => {
  const ani = aniFromRgba(picture(32), 32, [16, 15]);
  assert.equal(ani.toString('latin1', 0, 4), 'RIFF');
  assert.equal(ani.toString('latin1', 8, 12), 'ACON');
  assert.equal(ani.readUInt32LE(4), ani.length - 8);
  // Valve's own one-frame cursors are 4362 bytes: the same layout
  assert.equal(ani.length, 4362);
  assert.deepEqual(aniHotspot(ani), [16, 15]);
  assert.equal(aniHotspot(Buffer.from('RIFF no frame')), null);
});

test('cursor.res parses and writes back', () => {
  const text = '"resource/cursor/cursor.res"\n{\n\tcursor_buy\n\t{\n\t\t"hotx"\t\t"14"\n\t\t"hoty"\t\t"14"\n\t}\n\n\tcursor_spell_default_vsz3\n\t{\n\t\t"hotx" "48"\n\t\t"hoty" "-2"\n\t}\t\n}\n';
  const spots = parseRes(text);
  assert.deepEqual(spots.get('cursor_buy'), [14, 14]);
  assert.deepEqual(spots.get('cursor_spell_default_vsz3'), [48, 0]);
  assert.deepEqual(parseRes(writeRes(spots)), spots);
});

test('the folder listing groups into cursors', () => {
  const list = cursorsOf(['cursor.res', 'cursor_default.ani', ...[0, 1, 2, 3].map((i) => `cursor_default_vsz${i}.bmp`),
    'cursor_buy.ani', 'cursor_buy.bmp', 'Cursor_DB_ibeam.BMP', 'cursor_test.ani', 'cursor_test.bmp', 'cursor_inivisible.bmp', 'cursor_only.ani']);
  const by = new Map(list.map((c) => [c.name, c]));
  assert.deepEqual([...by.keys()], ['cursor_buy', 'cursor_db_ibeam', 'cursor_default']);
  const def = by.get('cursor_default')!;
  assert.ok(def.ani && def.vsz && !def.single);
  assert.deepEqual(filesOf(by.get('cursor_buy')!), [['cursor_buy.ani', 32], ['cursor_buy.bmp', 32]]);
  assert.equal(filesOf(by.get('cursor_db_ibeam')!).length, 1);
  assert.equal(filesOf(def).length, 5);
});

test('a drawn cursor is written as the game files it and its hotspots, and a wrong picture is refused', () => {
  const game = [{ name: 'cursor_spell_default', ani: true, vsz: true, single: false }, { name: 'cursor_buy', ani: true, single: true, vsz: false }];
  const drawn: Drawn[] = [{ name: 'cursor_spell_default', hot: [0.5, 0.5], pngs: new Map(VSZ.map((s) => [s, png(s)])) }, { name: 'cursor_nobody', hot: [0, 0], pngs: new Map() }];
  const files = setFiles(game, new Map([['cursor_buy', [14, 14]]]), drawn);
  assert.deepEqual(files.map((f) => f[0]), ['cursor_spell_default.ani', ...[0, 1, 2, 3].map((i) => `cursor_spell_default_vsz${i}.bmp`), 'cursor.res']);
  assert.deepEqual(aniHotspot(files[0][1]), [16, 16]);
  const res = parseRes(files[5][1].toString());
  assert.deepEqual(res.get('cursor_spell_default_vsz3'), [48, 48]);
  assert.deepEqual(res.get('cursor_spell_default_vsz2'), [36, 36]);
  // the game's own hotspots stay for the cursors not drawn
  assert.deepEqual(res.get('cursor_buy'), [14, 14]);

  const one = [{ name: 'cursor_buy', ani: false, single: true, vsz: false }];
  assert.throws(() => setFiles(one, new Map(), [{ name: 'cursor_buy', hot: [0, 0], pngs: new Map([[32, png(48)]]) }]), /48x48, not 32x32/);
  assert.throws(() => setFiles(one, new Map(), [{ name: 'cursor_buy', hot: [0, 0], pngs: new Map() }]), /no picture of 32px/);
  assert.throws(() => setFiles(one, new Map(), [{ name: 'cursor_buy', hot: [0, 0], pngs: new Map([[32, Buffer.from('nope')]]) }]), /cannot read/);
  assert.throws(() => setFiles(one, new Map(), []), /курсора|cursor/i);
  // the window's pictures as it sends them, sizes by their names
  assert.deepEqual(drawnOf([{ name: 'cursor_buy', hot: [0.2, 1], pngs: { 32: new Uint8Array(2), x: new Uint8Array(1), 48: null } }]).map((d) => [d.name, d.hot, [...d.pngs.keys()]]), [['cursor_buy', [0.2, 1], [32]]]);
  assert.deepEqual(drawnOf([{ name: 'cursor_buy' }])[0].hot, [0, 0]);
});

/** A throwaway game with one cursor of Valve's and a cosmetic's set, and the app's folder beside it. */
function gameTree(t: TestContext) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-cursor-maker-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const game = path.join(root, 'game');
  const cursor = path.join(game, ...CURSOR_SUBDIR);
  fs.mkdirSync(cursor, { recursive: true });
  fs.mkdirSync(path.join(game, 'dota_russian'), { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), '');
  fs.writeFileSync(path.join(cursor, 'cursor_default.ani'), aniFromRgba(Buffer.alloc(32 * 32 * 4, 9), 32, [0, 0]));
  VSZ.forEach((s, i) => fs.writeFileSync(path.join(cursor, `cursor_default_vsz${i}.bmp`), bmpFromRgba(Buffer.alloc(s * s * 4, 9), s, s)));
  fs.writeFileSync(path.join(cursor, RES), writeRes(new Map([['cursor_default', [0, 0]]])));
  const pack = path.join(cursor, 'valve', 'ti_cursor');
  fs.mkdirSync(pack, { recursive: true });
  fs.writeFileSync(path.join(pack, 'cursor_default.bmp'), bmpFromRgba(Buffer.alloc(32 * 32 * 4, 9), 32, 32));
  fs.writeFileSync(path.join(pack, 'cursor_broken.bmp'), Buffer.from('no'));
  fs.writeFileSync(path.join(pack, RES), writeRes(new Map([['cursor_default', [8, 64]]])));
  fs.mkdirSync(path.join(cursor, 'workshop', 'empty'), { recursive: true });
  const ud = path.join(root, 'ud');
  const installer = new Installer({ userDataDir: ud, getGamePath: () => game, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(ud);
  const cursors = createCursors({ installer, library, settings: { get: () => game } as never });
  const lines: string[] = [];
  const maker = createCursorMaker({ userDataDir: ud, installer, library, cursors, log: (m) => lines.push(m) });
  return { root, ud, cursor, installer, library, maker, lines };
}

test('the set is one record built again in its place, and off puts the game\'s cursor back', (t) => {
  const g = gameTree(t);
  const valve = fs.readFileSync(path.join(g.cursor, 'cursor_default_vsz3.bmp'));
  const drawn = (): Drawn[] => [{ name: 'cursor_default', hot: [0.1, 0.2], pngs: new Map(VSZ.map((s) => [s, png(s)])) }];
  const pic = png(4, 7);
  const id = (b: Buffer) => crypto.createHash('sha1').update(b).digest('hex');
  const first = g.maker.install({ color: '#ffffff' }, drawn(), [{ id: id(pic), png: pic }]);
  assert.deepEqual(first.generated, { cursor: { color: '#ffffff', pictures: [id(pic)] } });
  assert.equal(first.categoryId, 'cursors');
  assert.ok(!fs.readFileSync(path.join(g.cursor, 'cursor_default_vsz3.bmp')).equals(valve));
  assert.deepEqual(parseRes(fs.readFileSync(path.join(g.cursor, RES), 'latin1')).get('cursor_default_vsz3'), [10, 19]);
  assert.deepEqual(g.lines, ['own cursor: 1 cursors, 6 files']);

  // the state reads the game's own cursor from the backup, not the set written over it
  const state = g.maker.state();
  assert.equal(state.installed?.id, first.id);
  assert.deepEqual(Object.keys(state.installed!.pictures), [id(pic)]);
  assert.deepEqual(state.cursors.map((c) => [c.name, c.hot, c.sizes, c.width]), [['cursor_default', [0, 0], [32, 48, 72, 96], 96]]);
  assert.match(state.cursors[0].picture, /^data:image\/png;base64,/);
  assert.deepEqual(state.packs.map((p) => [p.id, Object.keys(p.cursors), p.cursors.cursor_default.hot]), [['valve/ti_cursor', ['cursor_default'], [0.25, 1]]]);

  const second = g.maker.install({ color: '#000000' }, drawn(), []);
  assert.equal(second.id, first.id);
  assert.equal(g.library.list().length, 1);
  assert.deepEqual(second.generated, { cursor: { color: '#000000', pictures: [] } });

  g.installer.setEnabled(second.files, false, second.id);
  assert.ok(fs.readFileSync(path.join(g.cursor, 'cursor_default_vsz3.bmp')).equals(valve));
});

test('a picture that is not what was sent is refused, and a game without cursors is told', (t) => {
  const g = gameTree(t);
  const drawn: Drawn[] = [{ name: 'cursor_default', hot: [0, 0], pngs: new Map(VSZ.map((s) => [s, png(s)])) }];
  assert.throws(() => g.maker.install({}, drawn, [{ id: 'f'.repeat(40), png: png(4) }]), /картинка|picture/i);
  assert.throws(() => g.maker.install({}, drawn, [{ id: 'nope', png: png(4) }]), /картинка|picture/i);
  assert.equal(g.library.list().length, 0);
  for (const f of fs.readdirSync(g.cursor)) if (f.startsWith('cursor')) fs.rmSync(path.join(g.cursor, f));
  assert.throws(() => g.maker.state(), /resource\\cursor/);
});

test('another cursor set gives way to the user\'s own, and with the master switch off the fresh set is swept off too', (t) => {
  const g = gameTree(t);
  const other = g.library.add({ name: 'Catalog cursor', categoryId: 'cursors', files: [{ root: 'cursor', relPath: 'cursor_default.ani' }] } as never);
  const off: string[] = [];
  const swept: boolean[] = [];
  const maker = createCursorMaker({ userDataDir: g.ud, installer: Object.assign(Object.create(g.installer), { masterIsOff: () => true }), library: g.library,
    cursors: { disableOtherCursors: (except) => { off.push(String(except)); return []; }, applyMasterToCursors: (on) => { swept.push(on); } } });
  maker.install({}, [{ name: 'cursor_default', hot: [0, 0], pngs: new Map(VSZ.map((s) => [s, png(s)])) }], []);
  assert.deepEqual(off, ['null']);
  assert.deepEqual(swept, [false]);
  assert.ok(other.id);
});

test('the game\'s own cursors read back (on this machine\'s game, when it is there)', () => {
  const dir = '/mnt/f098bce5-a498-4c2a-a10f-665751e9449a/SteamLibrary/steamapps/common/dota 2 beta/game/dota/resource/cursor';
  if (!fs.existsSync(dir)) return;
  const list = cursorsOf(fs.readdirSync(dir));
  assert.ok(list.length >= 15, String(list.length));
  const packs = packsIn(dir);
  assert.ok(packs.length >= 20, String(packs.length));
  for (const p of packs) {
    assert.ok(p.cursors.cursor_default, p.id);
    for (const c of Object.values(p.cursors)) assert.ok(c.hot[0] <= 1);
  }
  for (const c of list) {
    for (const [file] of filesOf(c)) {
      const data = fs.readFileSync(path.join(dir, file));
      if (file.endsWith('.bmp')) {
        const { rgba, width, height } = rgbaFromBmp(data);
        assert.equal(width, height, file);
        assert.ok(rgbaFromBmp(bmpFromRgba(rgba, width, height)).rgba.equals(rgba), file);
      } else assert.ok(aniHotspot(data), file);
    }
  }
});
