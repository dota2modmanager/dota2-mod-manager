/* A catalog menu background fitted to the game as it is now (src/background-fit.ts): the app's pak
 * above the mod, with the game's current layouts and the mod's movie in them, kept in step by
 * src/background-fit-service.ts. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { buildVpk, entryAt, entryPath, openVpkIndex } from '../src/vpk.ts';
import { LAYOUTS } from '../src/menu-background.ts';
import { fitEntries, layoutHolds, lookAt, syncBackgroundFit } from '../src/background-fit.ts';
import { BACKGROUND_CHANGES, createBackgroundFit } from '../src/background-fit-service.ts';
import { at, GAME_LAYOUTS, layout, panel } from './helpers/menu-layouts.ts';

const HOME = 'panorama/layout/dashboard_page_home.vxml_c';
const PLAY = 'panorama/layout/play.vxml_c';
const MOVIE = 'videos/doll.webm';

/** The game's layouts: the three a background uses, the home page with its right column, the play page. */
const GAME = new Map<string, Buffer>([...GAME_LAYOUTS,
  [HOME, layout(panel('Panel', [at('id', 'HomeRoot'), panel('DOTAFrontpageContents', [panel('Panel', [at('class', 'TodayPages')])]), panel('Panel', [at('class', 'StatLine')])]))],
  [PLAY, layout(panel('Panel', [at('id', 'PlayNow'), at('class', 'EventBanner')]))],
]);

/** A catalog background of the movie shape: the manager pointed at the last match's background. */
const MOD = new Map<string, Buffer>([
  [LAYOUTS.manager, layout(panel('DOTADashboardBackgroundManager', [at('override-background', 'DOTADashboardBackgroundLastMatch')]))],
  [MOVIE, Buffer.from('a webm')],
  [HOME, layout(panel('Panel', [at('id', 'HomeRoot')]))],
  [PLAY, layout(panel('Panel', [at('id', 'PlayNow')]))],
]);
const readOf = (m: Map<string, Buffer>) => (p: string) => m.get(p) ?? null;

test('a movie background pointing the menu at the last match is one this fits; other shapes are not', () => {
  assert.deepEqual(lookAt([...MOD.keys()], readOf(MOD)), { movie: MOVIE, bareHome: true, oldPlay: true });
  const plain = new Map([[LAYOUTS.manager, MOD.get(LAYOUTS.manager)!], [MOVIE, Buffer.from('x')]]);
  assert.deepEqual(lookAt([...plain.keys()], readOf(plain)), { movie: MOVIE, bareHome: false, oldPlay: false });
  assert.equal(lookAt([MOVIE], () => null), null, 'no manager');
  const other = new Map([[LAYOUTS.manager, layout(panel('DOTADashboardBackgroundManager'))]]);
  assert.equal(lookAt([MOVIE], readOf(other)), null, 'a manager left on the event');
  assert.equal(lookAt([MOVIE, 'videos/b.webm'], readOf(MOD)), null, 'two movies: which one is not known');
  assert.equal(layoutHolds(Buffer.from('not a layout'), 'x'), false);
});

test('the pak is the game\'s layouts with the mod\'s movie, its home page without the column, and the game\'s play page', () => {
  const out = new Map(fitEntries(readOf(GAME), { movie: MOVIE, bareHome: true, oldPlay: true }).map((e) => [entryPath(e), e.data]));
  assert.deepEqual([...out.keys()].sort(), [LAYOUTS.dashboard, LAYOUTS.lastMatch, LAYOUTS.manager, HOME, PLAY].sort());
  assert.ok(layoutHolds(out.get(LAYOUTS.lastMatch)!, `s2r://${MOVIE}`), 'the mod\'s movie, where its pak holds it');
  assert.ok(layoutHolds(out.get(LAYOUTS.manager)!, 'DOTADashboardBackgroundLastMatch'));
  assert.ok(layoutHolds(out.get(HOME)!, 'visibility: collapse;'));
  assert.ok(layoutHolds(out.get(HOME)!, 'StatLine'), 'the rest of the home page is the game\'s');
  assert.ok(out.get(PLAY)!.equals(GAME.get(PLAY)!), 'the current play page, with what a patch put on it');
  const lean = fitEntries(readOf(GAME), { movie: MOVIE, bareHome: false, oldPlay: false });
  assert.equal(lean.length, 3);
});

function stand(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-bgfit-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const game = path.join(dir, 'game');
  const lang = path.join(game, 'dota_russian');
  fs.mkdirSync(lang, { recursive: true });
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([...GAME].map(([p, d]) => entryAt(p, d))));
  const installer = new Installer({ userDataDir: path.join(dir, 'userdata'), getGamePath: () => game, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(path.join(dir, 'userdata'));
  const mod = (slot: string, files: Map<string, Buffer>, extra: Record<string, unknown> = {}) => {
    fs.writeFileSync(path.join(lang, `${slot}_dir.vpk`), buildVpk([...files].map(([p, d]) => entryAt(p, d))));
    return library.add({ name: `${slot} background`, categoryId: 'backgrounds', fileRef: slot, files: [{ root: 'lang', relPath: `${slot}_dir.vpk` }], ...extra } as never);
  };
  const sync = () => syncBackgroundFit({ installer, library, game, readFile: (f) => fs.readFileSync(f) });
  const fit = () => library.list().find((r) => (r.generated as { backgroundFit?: string } | undefined)?.backgroundFit) ?? null;
  return { dir, game, lang, installer, library, mod, sync, fit };
}

test('the pak goes before the background it is built over, a second pass changes nothing, and it goes with the mod', (t) => {
  const s = stand(t);
  assert.equal(s.sync(), false, 'no background on: nothing written');
  const doll = s.mod('pak40', MOD);
  assert.equal(s.sync(), true);
  const ours = s.fit()!;
  assert.equal((ours.generated as { backgroundFit: string }).backgroundFit, doll.id);
  assert.ok(s.installer.slotNumber(ours)! < s.installer.slotNumber(s.library.find(doll.id)!)!, 'the first copy of a file wins');
  const pak = openVpkIndex(s.installer.langFileOnDisk(ours.files[0].relPath));
  assert.ok(layoutHolds(pak.read(LAYOUTS.lastMatch)!, `s2r://${MOVIE}`));
  assert.equal(s.sync(), false, 'nothing to do the second time');

  s.installer.setEnabled(doll.files, false, doll.id);
  s.library.setEnabled(doll.id, false);
  assert.equal(s.sync(), true);
  assert.equal(s.fit(), null);
  assert.equal(fs.readdirSync(s.lang).filter((f) => !f.startsWith('pak40')).length, 0, 'the pak went with its record');
});

test('a fit switched off by the player stays off, and the player\'s own background needs none', (t) => {
  const s = stand(t);
  s.mod('pak40', MOD);
  s.sync();
  const ours = s.fit()!;
  s.installer.setEnabled(ours.files, false, ours.id);
  s.library.setEnabled(ours.id, false);
  assert.equal(s.sync(), false);
  assert.equal(s.fit()!.enabled, false);
  s.library.removeRecord(ours.id);

  // the player's own background, first in the load order, is the one in force
  const own = s.mod('pak05', new Map([[LAYOUTS.manager, MOD.get(LAYOUTS.manager)!]]));
  s.library.update(own.id, { generated: { background: { dim: 0 } } } as never);
  assert.equal(s.sync(), false);
  assert.equal(s.fit(), null);
});

test('the pass waits for Dota, Steam and the master switch, says what it did, and follows the channels that change backgrounds', async (t) => {
  const s = stand(t);
  s.mod('pak40', MOD);
  const lines: string[] = [];
  let blocked: unknown = { error: 'Dota open' };
  let steam: unknown = null;
  let masterOff = false;
  const installer = Object.assign(Object.create(s.installer), { masterIsOff: () => masterOff });
  const fit = createBackgroundFit({ installer, library: s.library, settings: { get: () => s.game } as never, steamBusy: () => steam, diag: (m) => lines.push(m) });
  fit.gateWith(() => blocked);
  assert.equal(fit.sync(), false, 'Dota holds the files');
  blocked = null; steam = 'updating';
  assert.equal(fit.sync(), false, 'Steam is writing the game');
  steam = null; masterOff = true;
  assert.equal(fit.sync(), false, 'every mod is off');
  masterOff = false;
  assert.equal(fit.sync(), true);
  assert.deepEqual(lines, ['menu background: fitted to the game as it is now']);
  assert.deepEqual(fit.rebuild(['nobody']), []);
  assert.deepEqual(fit.rebuild([s.fit()!.id]), [s.fit()!.id], 'the repair after a patch asks for it by id');

  // a channel that changes backgrounds is followed by a pass, even when it throws; others are not
  const handlers = new Map<string, (e: unknown, ...a: never[]) => unknown>();
  const ipc = { handle: (c: string, fn: (e: unknown, ...a: never[]) => unknown) => { handlers.set(c, fn); } };
  fit.follow(ipc);
  let passes = 0;
  const counted = createBackgroundFit({ installer, library: s.library, settings: { get: () => { passes++; return null; } } as never, steamBusy: () => null, diag: () => {} });
  counted.follow(ipc);
  ipc.handle('mods:setEnabled', async () => 'switched');
  ipc.handle('mods:list', async () => 'listed');
  ipc.handle('mods:remove', async () => { throw new Error('held'); });
  assert.equal(await handlers.get('mods:setEnabled')!({}), 'switched');
  assert.equal(await handlers.get('mods:list')!({}), 'listed');
  await assert.rejects(async () => handlers.get('mods:remove')!({}), /held/);
  assert.equal(passes, 2);
  assert.ok(BACKGROUND_CHANGES.has('presets:apply'));

  // a game folder that will not read is a line in the log, not a failure of the channel
  fs.rmSync(path.join(s.game, 'dota', 'pak01_dir.vpk'));
  fs.writeFileSync(path.join(s.lang, 'pak40_dir.vpk'), buildVpk([...MOD].map(([p, d]) => entryAt(p, d === MOD.get(MOVIE) ? Buffer.from('another webm') : d))));
  s.library.removeRecord(s.fit()!.id);
  assert.equal(fit.sync(), false);
  assert.match(lines.at(-1)!, /could not fit it to the game/);
});
