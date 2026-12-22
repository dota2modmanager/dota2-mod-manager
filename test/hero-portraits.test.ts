/* A hero's portrait in the hero picker of the user's own (src/hero-portrait-service.ts): the
 * user's PNG after the header of the game's picture, a block-compressed picture written with the
 * header of a PNG one of its size, the movie at the picker's path, and one record per hero that goes
 * when nothing of it is left. On a game folder made here; ported from main's
 * hero_portrait_service.rs tests. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { buildVpk, entryAt, entryPath, openVpkIndex } from '../src/vpk.ts';
import { encodePng } from '../src/png-strip.ts';
import { pngFromVtex } from '../src/vtex.ts';
import { createHeroPortraits, heroOk, isPng, moviePath, portraitEntries, portraitHeroes, stillPaths, targets } from '../src/hero-portrait-service.ts';
import { resource } from './helpers/kv3-build.ts';

const png = (w: number, h: number, fill = 200) => encodePng(w, h, Buffer.alloc(w * h * 4, fill));
/** A compiled panorama picture of this size: a PNG inside, or (`png` null) pixels of its own. */
function picture(w: number, h: number, inside: Buffer | null): Buffer {
  const data = Buffer.alloc(24);
  data.writeUInt16LE(w, 20);
  data.writeUInt16LE(h, 22);
  const head = resource([['RED2', Buffer.from('editor')], ['DATA', data]]);
  return inside ? Buffer.concat([head, inside]) : Buffer.concat([head, Buffer.alloc(64, 7)]);
}
const WEBM = Buffer.concat([Buffer.from([0x1a, 0x45, 0xdf, 0xa3]), Buffer.from('webm V_VP9 '.padEnd(80, '.'))]);

test('a PNG is known with its size, and a hero id is checked', () => {
  const p = png(142, 188);
  assert.ok(isPng(p));
  assert.deepEqual([p.readUInt32BE(16), p.readUInt32BE(20)], [142, 188]);
  assert.ok(heroOk('abyssal_underlord'));
  assert.ok(!heroOk('../axe'));
  assert.ok(!heroOk('Axe'));
  assert.equal(moviePath('axe'), 'panorama/videos/heroes/npc_dota_hero_axe.webm');
});

test('a picture goes after the header of its target and the movie at the picker\'s path', () => {
  const tg = [{ path: stillPaths('axe')[0], width: 2, height: 3, header: Buffer.from([9, 9, 9]) }];
  const p = png(2, 3);
  const out = portraitEntries(tg, { [tg[0].path]: 'abc' }, (n) => (n === 'abc.png' ? p : null), { path: moviePath('axe'), webm: Buffer.from('webm') });
  assert.deepEqual(out.map(entryPath), [tg[0].path, moviePath('axe')]);
  assert.ok((out[0].data as Buffer).equals(Buffer.concat([Buffer.from([9, 9, 9]), p])));
  assert.equal(portraitEntries(tg, { [tg[0].path]: 'gone' }, () => null, null).length, 0);
});

const GAME = new Map<string, Buffer>([
  [stillPaths('axe')[0], picture(4, 6, png(4, 6, 1))],
  [stillPaths('axe')[1], picture(8, 4, png(8, 4, 1))],
  // a block-compressed picture: written with the header of a PNG one of its size, else any
  [stillPaths('kez')[0], picture(4, 6, null)],
  [stillPaths('kez')[1], picture(16, 16, null)],
  ['panorama/images/heroes/selection/npc_dota_hero_axe_alt_png.vtex_c', picture(4, 6, png(4, 6))],
  ['scripts/npc/heroes/npc_dota_hero_axe.txt', Buffer.from('axe')],
  ['scripts/npc/heroes/npc_dota_hero_kez.txt', Buffer.from('kez')],
]);

test('the heroes are the ones with a script, and a block-compressed picture borrows a PNG\'s header', () => {
  const ix = { read: (p: string) => GAME.get(p) ?? null, has: (p: string) => GAME.has(p), paths: () => GAME.keys() };
  assert.deepEqual(portraitHeroes(ix), ['axe', 'kez']);
  const axe = targets(ix, 'axe');
  assert.deepEqual(axe.map((x) => [x.width, x.height]), [[4, 6], [8, 4]]);
  const kez = targets(ix, 'kez');
  assert.deepEqual(kez.map((x) => [x.path, x.width, x.height]), [[stillPaths('kez')[0], 4, 6], [stillPaths('kez')[1], 8, 4]]);
  assert.deepEqual(targets(ix, 'nobody'), []);
});

function world(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-portraits-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const game = path.join(dir, 'game');
  const lang = path.join(game, 'dota_russian');
  fs.mkdirSync(path.join(game, 'dota', 'panorama', 'videos', 'heroes'), { recursive: true });
  fs.mkdirSync(lang, { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([...GAME].map(([p, d]) => entryAt(p, d))));
  fs.writeFileSync(path.join(game, 'dota', moviePath('axe')), WEBM);
  const ud = path.join(dir, 'ud');
  const installer = new Installer({ userDataDir: ud, getGamePath: () => game, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(ud);
  const lines: string[] = [];
  let gamePath: string | null = game;
  const svc = createHeroPortraits({ gamePath: () => gamePath, userDataDir: ud, installer, library, log: (m) => lines.push(m) });
  const pakOf = (rec: { files: { relPath: string }[] }) => openVpkIndex(path.join(lang, rec.files[0].relPath));
  return { svc, library, lines, pakOf, noGame: () => { gamePath = null; } };
}

test('a portrait is one record per hero: a picture, then a movie beside it, then both taken off', (t) => {
  const w = world(t);
  assert.deepEqual(w.svc.state(), { heroes: [{ hero: 'axe', name: 'Axe' }, { hero: 'kez', name: 'Kez' }], own: {} });
  const hero = w.svc.hero('axe');
  assert.deepEqual(hero.targets.map((x) => [x.width, x.height]), [[4, 6], [8, 4]]);
  assert.match(hero.gameMovie!, /^data:video\/webm;base64,/);
  assert.equal(hero.ownStill, null);

  const mine = png(4, 6, 99);
  const rec = w.svc.set('axe', { [stillPaths('axe')[0]]: mine, 'not/a/target': mine }, null, [], 'Workshop')!;
  assert.equal(rec.categoryId, 'hero-items');
  assert.ok(pngFromVtex(w.pakOf(rec).read(stillPaths('axe')[0])!)!.equals(mine));
  assert.deepEqual(w.svc.state().own, { axe: { still: true, movie: false, enabled: true } });
  assert.match(w.svc.hero('axe').ownStill!, /^data:image\/png/);
  assert.equal(w.svc.hero('axe').source, 'Workshop');

  // the movie beside it, the picture kept; the same record
  const both = w.svc.set('axe', {}, WEBM, [], '')!;
  assert.equal(both.id, rec.id);
  assert.ok(w.pakOf(both).read(moviePath('axe')));
  assert.ok(w.pakOf(both).read(stillPaths('axe')[0]));
  assert.equal((both.generated as { source: string }).source, 'Workshop', 'the source stays when none is given');
  assert.match(w.svc.hero('axe').ownMovie!, /^data:video\/webm/);

  const movieOnly = w.svc.set('axe', {}, null, ['still'], '')!;
  assert.equal(w.pakOf(movieOnly).read(stillPaths('axe')[0]), null);
  assert.equal(w.svc.set('axe', {}, null, ['movie'], ''), null);
  assert.equal(w.library.list().length, 0);
  assert.ok(w.lines.includes("hero portrait: axe back to the game's"));
});

test('a picture of the wrong kind or size, a bad movie, an unknown hero and no game folder are refused', (t) => {
  const w = world(t);
  const p = stillPaths('axe')[0];
  assert.throws(() => w.svc.set('axe', { [p]: Buffer.from('not a png at all, really') }, null, [], ''), /PNG/);
  assert.throws(() => w.svc.set('axe', { [p]: png(5, 5) }, null, [], ''), /4x6/);
  assert.throws(() => w.svc.set('axe', {}, Buffer.from('nope'), [], ''), /WebM/);
  assert.throws(() => w.svc.hero('../axe'), /axe/);
  assert.throws(() => w.svc.set('Axe', {}, null, [], ''), /Axe/);
  w.noGame();
  assert.throws(() => w.svc.state(), /папка игры|game folder/i);
});

test('the game\'s portraits have a target each (on this machine\'s game, when it is there)', () => {
  const pak = '/mnt/f098bce5-a498-4c2a-a10f-665751e9449a/SteamLibrary/steamapps/common/dota 2 beta/game/dota/pak01_dir.vpk';
  if (!fs.existsSync(pak)) return;
  const ix = openVpkIndex(pak);
  const hs = portraitHeroes(ix);
  assert.ok(hs.includes('axe') && !hs.some((h) => h.endsWith('_alt')));
  for (const h of ['axe', 'kez', 'largo']) {
    const tg = targets(ix, h);
    assert.equal(tg.length, 2, h);
    assert.ok(tg[0].width > 0 && tg[0].height > 0, h);
  }
});
