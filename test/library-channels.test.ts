/* The channels that switch, remove and inspect mods already installed (src/ipc-library.ts), against
 * a real Installer and Library over a temp game folder.
 *
 * The load order had its tests (test/load-order.test.ts); the rest of the module had almost none,
 * and its branches were 62% covered. These hold what a click there promises: one cursor set and one
 * look per cosmetic slot live at a time, a selection that touches the item table rebuilding it once
 * and not once per mod, a failed mod named while the others still go, and the map archive's owner
 * named before a terrain replaces it.
 */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { registerLibraryIpc } from '../src/ipc-library.ts';
import { buildVpk } from '../src/vpk.ts';
import { t as say } from '../src/i18n.ts';
import type { LibRecord } from '../src/types.ts';
import { entry } from './helpers/vpk-entry.ts';
import { registerAgainst } from './helpers/fake-electron.ts';

function stand(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-libch-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const game = path.join(dir, 'game');
  const lang = path.join(game, 'dota_russian');
  fs.mkdirSync(lang, { recursive: true });
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  const installer = new Installer({ userDataDir: path.join(dir, 'userdata'), getGamePath: () => game, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(path.join(dir, 'userdata'));
  const calls: string[] = [];
  let refreshed = 0;
  let gameOpen = false;
  let build: () => Promise<unknown> = async () => ({ ok: true });
  const stored = new Map<string, unknown>();
  const channels = registerAgainst(() => registerLibraryIpc({
    usage: { count: () => {} },
    applyMasterToCursors: (on: boolean) => calls.push(`master cursors ${on}`), blocked: (name: string) => (gameOpen ? { error: `blocked ${name}` } : null),
    disableOtherCosmetics: (rec: LibRecord) => { calls.push(`other looks off for ${rec.name}`); return ['Old look']; },
    disableOtherCursors: (id: string) => { calls.push(`other cursors off for ${id}`); return ['Old cursors']; },
    installer, isCursorRecord: (rec: LibRecord) => rec.categoryId === 'cursors', library,
    refreshPresence: () => calls.push('presence'),
    schemaService: { refreshInBackground: () => { refreshed++; return build(); } },
    settings: { get: (k: string) => stored.get(k), set: (k: string, v: unknown) => { stored.set(k, v); } },
  } as never));
  const call = (ch: string, ...args: unknown[]) => channels.get(ch)!({}, ...args);
  /** A mod of ours in the language folder. */
  const mod = (slot: string, extra: Partial<LibRecord> = {}) => {
    fs.writeFileSync(path.join(lang, `${slot}_dir.vpk`), buildVpk([entry(`models/${slot}.vmdl_c`, slot)]));
    return library.add({ name: `${slot} mod`, categoryId: 'heroes', fileRef: slot, files: [{ root: 'lang', relPath: `${slot}_dir.vpk` }], ...extra } as never);
  };
  /** A record whose item blocks reach the table, so changing it means a rebuild. */
  const withBlocks = (rec: LibRecord) => { library.update(rec.id, { schema: ['"1" { }'] } as never); return library.find(rec.id)!; };
  const files = () => fs.readdirSync(lang).sort();
  const refreshWith = (b: () => Promise<unknown>) => { build = b; };
  return { stored, lang, installer, library, call, mod, withBlocks, files, calls, refreshed: () => refreshed, refreshWith, openGame: () => { gameOpen = true; } };
}

test('with the game open no switch, removal or master change touches a file, and the answer says why', async (t) => {
  const s = stand(t);
  const rec = s.mod('pak30');
  s.openGame();
  assert.deepEqual(await s.call('mods:setEnabled', rec.id, false), { error: 'blocked toggle' });
  assert.deepEqual(await s.call('mods:setEnabledMany', [rec.id], false), { error: 'blocked toggle' });
  assert.deepEqual(await s.call('mods:remove', rec.id), { error: 'blocked toggle' });
  assert.deepEqual(await s.call('mods:removeMany', [rec.id]), { error: 'blocked toggle' });
  assert.deepEqual(await s.call('mods:setMaster', false), { error: 'blocked toggle' });
  assert.deepEqual(s.files(), ['pak30_dir.vpk']);
  assert.equal(s.library.find(rec.id)!.enabled, true);
});

test('switching a mod off renames it, switching it on puts it back, and a mod nobody has is an error', async (t) => {
  const s = stand(t);
  const rec = s.mod('pak30');
  assert.deepEqual(await s.call('mods:setEnabled', rec.id, false), { ok: true, replaced: [], replacedBackgrounds: [] });
  assert.deepEqual(s.files(), ['pak30_dir.vpk.off']);
  assert.equal(s.library.find(rec.id)!.enabled, false);
  await s.call('mods:setEnabled', rec.id, true);
  assert.deepEqual(s.files(), ['pak30_dir.vpk']);
  assert.equal(s.refreshed(), 0, 'a mod without item blocks leaves the table alone');
  assert.deepEqual(await s.call('mods:setEnabled', 'no-such-id', true), { error: say('Мод не найден') });
});

test('a cursor set or a cosmetic look switched on takes the place of the one that was on, and says which', async (t) => {
  const s = stand(t);
  const cursor = s.library.add({ name: 'Gold', categoryId: 'cursors', fileRef: 'g', files: [] } as never);
  const look = s.library.add({ name: 'Blue sword', categoryId: 'cosmetic', fileRef: 'c', files: [] } as never);
  assert.deepEqual((await s.call('mods:setEnabled', cursor.id, true)).replaced, ['Old cursors']);
  assert.deepEqual((await s.call('mods:setEnabled', look.id, true)).replaced, ['Old look']);
  assert.deepEqual(s.calls, [`other cursors off for ${cursor.id}`, 'other looks off for Blue sword']);
  assert.equal(s.refreshed(), 1, 'a cosmetic look lives in the item table');
  // switching off replaces nothing
  assert.deepEqual((await s.call('mods:setEnabled', cursor.id, false)).replaced, []);
});

test('a switch that fails comes back as the reason, and the record keeps its state', async (t) => {
  const s = stand(t);
  const rec = s.mod('pak30');
  s.installer.setEnabled = (() => { throw new Error('Dota holds the file'); }) as never;
  assert.deepEqual(await s.call('mods:setEnabled', rec.id, false), { error: 'Dota holds the file' });
  assert.equal(s.library.find(rec.id)!.enabled, true);
});

test('removing a selection rebuilds the item table once, skips ids it does not know, and names a failure while the rest go', async (t) => {
  const s = stand(t);
  const a = s.withBlocks(s.mod('pak30'));
  const b = s.withBlocks(s.mod('pak31'));
  const c = s.mod('pak32');
  const stuck = s.mod('pak33');
  const remove = s.installer.remove.bind(s.installer);
  s.installer.remove = ((files: { relPath: string }[], opts: unknown) => {
    if (files[0]?.relPath === 'pak33_dir.vpk') throw new Error('in use');
    return remove(files as never, opts as never);
  }) as never;

  const r = await s.call('mods:removeMany', [a.id, b.id, 'no-such-id', c.id, stuck.id]);
  assert.deepEqual(r, { ok: true, removed: 3, errors: ['pak33 mod: in use'] });
  assert.equal(s.refreshed(), 1, 'one rebuild for the batch');
  assert.deepEqual(s.files(), ['pak33_dir.vpk']);
  assert.deepEqual(s.library.list().map((x) => x.id), [stuck.id], 'the one that failed stays listed');
  assert.deepEqual(await s.call('mods:removeMany', 'not a list'), { ok: true, removed: 0, errors: [] });
});

test('switching a selection skips what is already there, rebuilds once, and names a failure', async (t) => {
  const s = stand(t);
  const a = s.withBlocks(s.mod('pak30'));
  const b = s.mod('pak31');
  s.library.setEnabled(b.id, false);
  fs.renameSync(path.join(s.lang, 'pak31_dir.vpk'), path.join(s.lang, 'pak31_dir.vpk.off'));
  const stuck = s.mod('pak32');
  const setEnabled = s.installer.setEnabled.bind(s.installer);
  s.installer.setEnabled = ((files: { relPath: string }[], on: boolean, id: string) => {
    if (files[0]?.relPath === 'pak32_dir.vpk') throw new Error('in use');
    return setEnabled(files as never, on, id);
  }) as never;

  const r = await s.call('mods:setEnabledMany', [a.id, b.id, stuck.id, 'no-such-id'], false);
  assert.deepEqual(r, { ok: true, changed: 1, errors: ['pak32 mod: in use'] }, 'b was off already');
  assert.equal(s.refreshed(), 1);
  assert.deepEqual(s.files(), ['pak30_dir.vpk.off', 'pak31_dir.vpk.off', 'pak32_dir.vpk']);
});

test('removing one mod takes its files and its record; a pack goes whole; a failure is the reason', async (t) => {
  const s = stand(t);
  const rec = s.withBlocks(s.mod('pak30'));
  assert.deepEqual(await s.call('mods:remove', rec.id), { ok: true });
  assert.deepEqual(s.files(), []);
  assert.equal(s.refreshed(), 1);

  const pack = s.library.add({ kind: 'pack', name: 'Pack', categoryId: 'combined', fileRef: null, files: [] } as never);
  const packs: string[] = [];
  s.installer.removePackFully = ((p: LibRecord) => { packs.push(p.id); }) as never;
  assert.deepEqual(await s.call('mods:remove', pack.id), { ok: true });
  assert.deepEqual(packs, [pack.id]);

  const stuck = s.mod('pak31');
  s.installer.remove = (() => { throw new Error('in use'); }) as never;
  assert.deepEqual(await s.call('mods:remove', stuck.id), { error: 'in use' });
  assert.ok(s.library.find(stuck.id), 'still listed');
  assert.deepEqual(await s.call('mods:remove', 'no-such-id'), { error: say('Мод не найден') });
});

test('before a terrain goes in, the map archive already there is named as ours, Minify\'s or somebody else\'s', async (t) => {
  const s = stand(t);
  assert.deepEqual(await s.call('mods:mapsOwner'), { present: false }, 'no maps folder');
  const maps = path.join(s.lang, 'maps');
  fs.mkdirSync(maps);
  fs.writeFileSync(path.join(maps, 'readme.txt'), 'not a pak');
  assert.deepEqual(await s.call('mods:mapsOwner'), { present: false });

  fs.writeFileSync(path.join(maps, 'dota.vpk'), buildVpk([entry('maps/dota.vpk_c', 'a terrain')]));
  s.library.add({ name: 'Our terrain', categoryId: 'terrains', fileRef: 'x', files: [{ root: 'lang', relPath: 'maps\\dota.vpk' }] } as never);
  assert.deepEqual(await s.call('mods:mapsOwner'), { present: false }, 'ours, by the library, whatever its slashes');

  fs.writeFileSync(path.join(maps, 'other.vpk'), buildVpk([entry('maps/other.vmap_c', 'somebody\'s')]));
  assert.deepEqual(await s.call('mods:mapsOwner'), { present: true, owner: 'unknown', file: 'other.vpk' });

  fs.writeFileSync(path.join(maps, 'minify.vpk'), buildVpk([entry('minify_version.txt', '1.0'), entry('maps/dota.vmap_c', 'x')]));
  assert.deepEqual(await s.call('mods:mapsOwner'), { present: true, owner: 'minify', file: 'minify.vpk' }, 'Minify is named over an unknown file');

  s.installer.langFolder = (() => { throw new Error('no game path'); }) as never;
  assert.deepEqual(await s.call('mods:mapsOwner'), { present: false });
});

test('the master switch takes the item table along: off and on each rebuild it, which drops it or puts it back', async (t) => {
  const s = stand(t);
  s.mod('pak30');
  assert.equal((await s.call('mods:setMaster', false) as { ok?: boolean }).ok, true);
  assert.deepEqual(s.files(), ['dota2modmanager.moff', 'pak30_dir.vpk.moff']);
  assert.equal(s.refreshed(), 1, "the picked cosmetics are in the table, which the language folder's sweep never reached");
  await s.call('mods:setMaster', true);
  assert.deepEqual(s.files(), ['pak30_dir.vpk']);
  assert.equal(s.refreshed(), 2);
});

test('the master switch takes Dota Plus and the emoticons out of gameinfo.gi, and puts them back', async (t) => {
  const s = stand(t);
  const game = path.dirname(s.lang);
  const gi = path.join(game, 'dota', 'gameinfo.gi');
  const valve = '"GameInfo"\n{\n\tConVars\n\t{\n\t}\n}\n';
  fs.writeFileSync(gi, valve);
  s.stored.set('dotaGamePath', game).set('forceDotaPlus', true);
  s.mod('pak30');
  await s.call('mods:setMaster', true);
  assert.match(fs.readFileSync(gi, 'utf8'), /dota_force_plus/);
  await s.call('mods:setMaster', false);
  assert.equal(fs.readFileSync(gi, 'utf8'), valve, "the game's warning names this switch, so off has to be Valve's own file");
  assert.equal(s.stored.get('forceDotaPlus'), true, 'the setting waits for the mods');
  await s.call('mods:setMaster', true);
  assert.match(fs.readFileSync(gi, 'utf8'), /dota_force_plus/);
});

test('the master switch stays off with nothing to rename, and on leaves no marker behind', async (t) => {
  const s = stand(t);
  const rec = s.mod('pak30');
  await s.call('mods:setEnabled', rec.id, false);
  assert.deepEqual(s.files(), ['pak30_dir.vpk.off'], 'the only mod, switched off by hand: a folder of looks only');
  await s.call('mods:setMaster', false);
  assert.deepEqual(await s.call('mods:masterState'), { off: true }, 'it said on, so the switch flipped back and the table stayed');
  assert.deepEqual(s.files(), ['dota2modmanager.moff', 'pak30_dir.vpk.off']);
  await s.call('mods:setMaster', true);
  assert.deepEqual(await s.call('mods:masterState'), { off: false });
  assert.deepEqual(s.files(), ['pak30_dir.vpk.off'], 'the hand-switched mod stays off, and the marker is gone, not renamed');
});

test("a look's switch answers at once, not after the item table is written", async (t) => {
  const s = stand(t);
  const look = s.library.add({ name: 'Weather Snow', categoryId: 'cosmetic', files: [] } as never);
  s.library.update(look.id, { slot: 'weather', itemId: '4000' } as never);
  let wrote: () => void = () => {};
  s.refreshWith(() => new Promise((r) => { wrote = () => r({ ok: true }); }));
  const answer = await Promise.race([s.call('mods:setEnabled', look.id, false), new Promise((r) => setTimeout(() => r('waited'), 200))]);
  assert.deepEqual(answer, { ok: true, replaced: [], replacedBackgrounds: [] }, 'it waited for a 200 MB pak, and the switch looked stuck');
  assert.equal(s.library.find(look.id)?.enabled, false);
  wrote();
});

test('a mod with its item pictures taken out keeps the rest, says how many went, and remembers it', async (t) => {
  const s = stand(t);
  const rec = s.mod('pak31');
  fs.writeFileSync(path.join(s.lang, 'pak31_dir.vpk'), buildVpk([entry('models/pak31.vmdl_c', 'x'), entry('panorama/images/items/blink_png.vtex_c', 'b')]));
  assert.deepEqual(await s.call('mods:dropItemIcons', rec.id), { ok: true, dropped: 1 });
  assert.equal(s.library.find(rec.id)!.noItemIcons, true);
  assert.deepEqual(await s.call('mods:dropItemIcons', rec.id), { ok: true, dropped: 0 }, 'nothing left: the window says so');
  assert.ok(((await s.call('mods:dropItemIcons', 'nobody')) as { error?: string }).error);
  t.mock.method(s.installer, 'dropItemIcons', () => { throw new Error('disk full'); });
  assert.deepEqual(await s.call('mods:dropItemIcons', rec.id), { error: 'disk full' });
  s.openGame();
  assert.deepEqual(await s.call('mods:dropItemIcons', rec.id), { error: 'blocked toggle' });
});

test("the ward rings' setting follows their record: switched here, switched there; removed, off", async (t) => {
  const s = stand(t);
  const rings = s.mod('pak31');
  s.library.update(rings.id, { generated: { wardRings: true } } as never);
  const other = s.mod('pak32');
  await s.call('mods:setEnabled', other.id, false);
  assert.equal(s.stored.has('wardRings'), false, 'another mod leaves the setting alone');
  await s.call('mods:setEnabled', rings.id, false);
  assert.equal(s.stored.get('wardRings'), false);
  await s.call('mods:setEnabledMany', [rings.id], true);
  assert.equal(s.stored.get('wardRings'), true);
  await s.call('mods:remove', rings.id);
  assert.equal(s.stored.get('wardRings'), false);
});

test('a whole-map terrain older than the game\'s map will not go back on, one at a time or in a selection', async (t) => {
  const s = stand(t);
  const gameMap = path.join(s.lang, '..', 'dota', 'maps', 'dota.vpk');
  fs.mkdirSync(path.dirname(gameMap), { recursive: true });
  fs.writeFileSync(gameMap, 'valve map');
  fs.mkdirSync(path.join(s.lang, 'maps'));
  fs.writeFileSync(path.join(s.lang, 'maps', 'dota.vpk.off'), 'old map');
  const old = s.library.add({ name: 'Dota+ Autumn', categoryId: 'terrains', fileRef: 'Autumn.zip', files: [{ root: 'lang', relPath: 'maps/dota.vpk' }] } as never);
  s.library.setEnabled(old.id, false);
  s.library.update(old.id, { mapBuiltAt: Date.now() - 30 * 24 * 60 * 60 * 1000 } as never);
  const refusal = say('Ландшафт собран под карту старше той, что сейчас в игре. С ним могут пропасть деревья, упасть FPS и заблокироваться поиск матча, пока автор его не обновит.');

  assert.deepEqual(await s.call('mods:setEnabled', old.id, true), { error: refusal });
  assert.deepEqual(await s.call('mods:setEnabledMany', [old.id], true), { ok: true, changed: 0, errors: [`Dota+ Autumn: ${refusal}`] });
  assert.equal(s.library.find(old.id)!.enabled, false);
  assert.ok(fs.existsSync(path.join(s.lang, 'maps', 'dota.vpk.off')), 'the old map stays off');

  // rebuilt for the current map, it goes on as before
  s.library.update(old.id, { mapBuiltAt: Date.now() + 60_000 } as never);
  assert.equal((await s.call('mods:setEnabled', old.id, true) as { ok?: boolean }).ok, true);
});

test('a menu background switched on takes the place of the one that was on, and says which', async (t) => {
  const s = stand(t);
  const layout = 'panorama/layout/dashboard_background_manager.vxml_c';
  const bg = (slot: string) => {
    fs.writeFileSync(path.join(s.lang, `${slot}_dir.vpk`), buildVpk([entry(layout, slot)]));
    return s.library.add({ name: `${slot} background`, categoryId: 'backgrounds', fileRef: slot, files: [{ root: 'lang', relPath: `${slot}_dir.vpk` }] } as never);
  };
  const old = bg('pak30');
  const chosen = bg('pak31');
  s.library.setEnabled(chosen.id, false);
  fs.renameSync(path.join(s.lang, 'pak31_dir.vpk'), path.join(s.lang, 'pak31_dir.vpk.off'));
  assert.deepEqual(await s.call('mods:setEnabled', chosen.id, true), { ok: true, replaced: [], replacedBackgrounds: ['pak30 background'] });
  assert.equal(s.library.find(old.id)!.enabled, false);
  assert.deepEqual(s.files(), ['pak30_dir.vpk.off', 'pak31_dir.vpk']);
});
