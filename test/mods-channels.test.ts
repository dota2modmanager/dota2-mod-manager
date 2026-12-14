/* The two channels My mods and the catalog lean on most (src/ipc-mods.ts): mods:list, which every
 * screen calls after anything changes, and mods:install.
 *
 * mods:list does more than list. It drops a mod whose files were deleted from the game folder,
 * names a foreign file that is a leftover copy of a library mod, recognises catalog mods, gives
 * an import still called "pakNN" a real name, works out which switched-on mod hides another's
 * files, keeps the item blocks in the main process and rewrites the ownership note. One test
 * looked at it before these, and only at the load-order part.
 */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import AdmZip from 'adm-zip';
import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { registerModsIpc } from '../src/ipc-mods.ts';
import { buildVpk, fingerprintVpk, readVpkIndexFile } from '../src/vpk.ts';
import type { CatalogIdentity } from '../src/fingerprints.ts';
import type { LibFile, LibRecord } from '../src/types.ts';
import { entry } from './helpers/vpk-entry.ts';
import { registerAgainst } from './helpers/fake-electron.ts';

type Row = Record<string, unknown> & { id?: string; key?: string; name: string };

function stand(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-mods-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const game = path.join(dir, 'game');
  const lang = path.join(game, 'dota_russian');
  fs.mkdirSync(lang, { recursive: true });
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  const installer = new Installer({ userDataDir: path.join(dir, 'userdata'), getGamePath: () => game, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(path.join(dir, 'userdata'));
  const matches = new Map<string, CatalogIdentity[]>();
  const prints = new Map<string, Set<string>>();
  const fingerprints = {
    hasData: () => true, match: (fp?: string | null) => (fp && matches.get(fp)) || null, fonts: [], matchFonts: () => [],
    printsOf: (id: { categoryId: string; name: string; styleLabel?: string | null }) => prints.get(`${id.categoryId}/${id.name}`) || null,
  };
  let schemaOn = false;
  let harvest: { deltas: number } | null = null;
  let refreshed = 0;
  const progress: { type: string; label: string }[] = [];
  const calls: string[] = [];
  let blockedWith: { error: string } | null = null;
  let staleNote: object | null = null;
  const reached = new Map<string, { since: string | null; changed: string[]; removed: string[]; sig: string }>();
  const channels = registerAgainst(() => registerModsIpc({
    applyMasterToCursors: (on: boolean) => calls.push(`cursors ${on}`), blocked: () => blockedWith, catalog: {},
    diag: () => {}, disableOtherCursors: () => { calls.push('other cursors off'); return ['Old cursors']; }, fingerprints,
    importVpkBuffers: () => {}, importVpkPaths: () => {}, installer, isCursorRecord: () => false, library,
    countInstall: (cat: string, name: string) => calls.push(`counted ${cat}/${name}`), downloadStats: { get: async () => ({}) },
    refreshPresence: () => calls.push('presence'),
    schemaService: { state: () => ({ enabled: schemaOn }), harvest: () => harvest, refresh: () => { refreshed++; } },
    sendProgress: (p: { type: string; label: string }) => progress.push(p), verifyStuck: () => [], win: () => null,
    updateImpact: { marked: () => reached, clear: (id: string) => reached.delete(id) },
    staleCarry: { afterInstall: async () => { calls.push('stale carry'); return staleNote; }, marks: async () => ({ marks: { 'huds|x|': {} } }) },
    setPatchRepair: (n: unknown) => { calls.push(`repair ${JSON.stringify(n)}`); },
  } as never));
  const call = (ch: string, ...args: unknown[]) => channels.get(ch)!({}, ...args);
  const noteStale = (n: object | null) => { staleNote = n; };
  /** A pak in the language folder holding these files, and (unless `foreign`) the record that owns it. */
  const pak = (slot: string, files: [string, string][], rec: Partial<LibRecord> = {}) => {
    fs.writeFileSync(path.join(lang, `${slot}_dir.vpk`), buildVpk(files.map(([p, b]) => entry(p, b))));
    if (rec === null) return null;
    return library.add({ name: `${slot} mod`, categoryId: 'heroes', fileRef: slot, files: [{ root: 'lang', relPath: `${slot}_dir.vpk` }], ...rec } as never);
  };
  const fpOf = (slot: string) => fingerprintVpk(readVpkIndexFile(path.join(lang, `${slot}_dir.vpk`)));
  const list = async () => (await call('mods:list')) as { installed: Row[]; external: Row[]; slots: number };
  return {
    game, lang, installer, library, matches, call, pak, fpOf, list, progress, calls, noteStale,
    schema: (on: boolean) => { schemaOn = on; },
    harvestGives: (h: typeof harvest) => { harvest = h; },
    refreshed: () => refreshed,
    block: (b: typeof blockedWith) => { blockedWith = b; },
    reached,
    prints,
  };
}

const PUDGE: [string, string][] = [['models/heroes/pudge/pudge.vmdl_c', 'a pudge model']];

test('a mod whose files were deleted from the game folder drops out of the list and the library', async (t) => {
  const s = stand(t);
  const kept = s.pak('pak30', PUDGE)!;
  const gone = s.pak('pak31', [['models/heroes/axe/axe.vmdl_c', 'an axe model']])!;
  fs.rmSync(path.join(s.lang, 'pak31_dir.vpk'));
  const pack = s.library.add({ kind: 'pack', name: 'A pack', categoryId: 'pack', fileRef: 'p', files: [{ root: 'lang', relPath: 'pak40_dir.vpk' }] } as never);
  const packsRemoved: string[] = [];
  s.installer.removePackFully = ((rec: LibRecord) => { packsRemoved.push(rec.id); }) as never;

  const { installed } = await s.list();
  assert.deepEqual(installed.map((r) => r.id), [kept.id]);
  assert.equal(s.library.find(gone.id), null);
  assert.equal(s.library.find(pack.id), null);
  assert.deepEqual(packsRemoved, [pack.id], 'a pack whose files are gone has its leftovers cleared too');
});

test('a file somebody left in the folder that is byte for byte a library mod is called a copy of it', async (t) => {
  const s = stand(t);
  s.pak('pak30', PUDGE, { name: 'Arcana Pudge' });
  fs.copyFileSync(path.join(s.lang, 'pak30_dir.vpk'), path.join(s.lang, 'pak50_dir.vpk'));
  s.pak('pak51', [['models/heroes/axe/axe.vmdl_c', 'nobody knows this one']], null as never);

  const { external } = await s.list();
  const copy = external.find((f) => f.key === 'pak50_dir.vpk' || String(f.name).includes('pak50'));
  assert.ok(copy, JSON.stringify(external.map((f) => f.key)));
  assert.equal(copy.duplicateOf, 'Arcana Pudge');
  const stranger = external.find((f) => f !== copy);
  assert.ok(stranger, 'a file nobody recognises is still listed: it is in the folder the game mounts');
  assert.equal(stranger.duplicateOf, undefined);
});

test('a foreign file the catalog knows is listed with the catalog mod it is', async (t) => {
  const s = stand(t);
  s.pak('pak50', PUDGE, null as never);
  s.matches.set(s.fpOf('pak50'), [{ name: 'Arcana Pudge', categoryId: 'heroes' }]);
  const { external } = await s.list();
  assert.deepEqual(external.map((f) => (f.match as CatalogIdentity[] | null)?.[0]?.name), ['Arcana Pudge']);
});

test('an import still called pakNN gets the catalog name if the catalog knows it, otherwise the name its content gives', async (t) => {
  const s = stand(t);
  const known = s.pak('pak30', PUDGE, { name: 'pak30', categoryId: 'imported' })!;
  s.matches.set(s.fpOf('pak30'), [{ name: 'Arcana Pudge', categoryId: 'heroes' }]);
  const unknown = s.pak('pak31', [['models/heroes/axe/axe.vmdl_c', 'an axe']], { name: 'pak31', categoryId: 'imported' })!;
  s.installer.displayNameForFile = (() => 'Axe: a set') as never;
  const named = s.pak('pak32', [['models/heroes/lina/lina.vmdl_c', 'lina']], { name: 'My own name', categoryId: 'imported' })!;

  const { installed } = await s.list();
  const nameOf = (id: string) => installed.find((r) => r.id === id)!.name;
  assert.equal(nameOf(known.id), 'Arcana Pudge');
  assert.equal(nameOf(unknown.id), 'Axe: a set');
  assert.equal(nameOf(named.id), 'My own name', 'a name somebody gave it is kept');
  assert.equal(s.library.find(known.id)!.name, 'Arcana Pudge', 'and the new name is saved, so it happens once');
  assert.deepEqual((installed.find((r) => r.id === known.id)!.match as CatalogIdentity[])[0].name, 'Arcana Pudge');
});

test('a switched-on mod that hides another one\'s files is named on that row, and a switched-off one hides nothing', async (t) => {
  const s = stand(t);
  const first = s.pak('pak30', [['models/heroes/pudge/pudge.vmdl_c', 'version one']], { name: 'First' })!;
  const second = s.pak('pak31', [['models/heroes/pudge/pudge.vmdl_c', 'version two']], { name: 'Second' })!;
  let { installed } = await s.list();
  assert.deepEqual(installed.find((r) => r.id === second.id)!.coveredBy,
    [{ key: first.id, name: 'First', files: 1, paths: ['models/heroes/pudge/pudge.vmdl_c'] }]);
  assert.equal(installed.find((r) => r.id === first.id)!.coveredBy, undefined, 'the game mounts the lower slot first, so it wins');

  s.installer.setEnabled(first.files, false, first.id);
  s.library.setEnabled(first.id, false);
  ({ installed } = await s.list());
  assert.equal(installed.find((r) => r.id === second.id)!.coveredBy, undefined);
});

test('the item blocks stay in the main process: the row says how many there are and whether the patch is on', async (t) => {
  const s = stand(t);
  const rec = s.pak('pak30', PUDGE)!;
  // the blocks are stored the way the schema service stores them after lifting
  s.library.update(rec.id, { schema: ['"1" { }', '"2" { }'] } as never);
  s.schema(true);
  const { installed } = await s.list();
  const row = installed.find((r) => r.id === rec.id)!;
  assert.equal(row.schema, undefined);
  assert.equal(row.schemaCount, 2);
  assert.equal(row.schemaLive, true);
  assert.equal((s.library.find(rec.id) as unknown as { schema: string[] }).schema.length, 2, 'the stored record keeps them');
});

test('a mod a Dota update reached carries how many of its files changed and how many are gone', async (t) => {
  const s = stand(t);
  const hud = s.pak('pak30', [['panorama/layout/hud/dota_hud.vxml_c', 'old hud']])!;
  const axe = s.pak('pak31', [['models/heroes/axe/axe.vmdl_c', 'an axe model']])!;
  s.reached.set(hud.id, { since: '6946', changed: ['a', 'b'], removed: ['c'], sig: 'x' });
  const rows = (await s.list()).installed;
  assert.deepEqual(rows.find((r) => r.id === hud.id)?.prePatch, { since: '6946', changed: 2, removed: 1, changedPaths: ['a', 'b'], removedPaths: ['c'] });
  assert.equal('prePatch' in (rows.find((r) => r.id === axe.id) || {}), false);
});

test('the pre-patch mark comes off one mod by hand, and an unknown id is refused', async (t) => {
  const s = stand(t);
  const hud = s.pak('pak30', [['panorama/layout/hud/dota_hud.vxml_c', 'old hud']])!;
  s.reached.set(hud.id, { since: '6946', changed: ['a'], removed: [], sig: 'x' });
  assert.deepEqual(await s.call('mods:clearPrePatch', hud.id), { ok: true });
  assert.equal('prePatch' in ((await s.list()).installed.find((r) => r.id === hud.id) || {}), false);
  assert.ok(((await s.call('mods:clearPrePatch', 'nobody')) as { error?: string }).error);
});

test('a catalog mod the catalog has replaced says so, and the update keeps its slot', async (t) => {
  const s = stand(t);
  const hud = s.pak('pak34', [['panorama/layout/hud/dota_hud.vxml_c', 'hud for 6944']], { categoryId: 'huds', name: 'Gotohouse Hud', fileRef: 'Gotohouse Hud.vpk' })!;
  const axe = s.pak('pak35', [['models/heroes/axe/axe.vmdl_c', 'an axe model']], { categoryId: 'heroes', name: 'Axe', fileRef: 'Axe.vpk' })!;
  s.prints.set('huds/Gotohouse Hud', new Set(['a print the installed file does not have']));
  s.prints.set('heroes/Axe', new Set([s.fpOf('pak35')]));
  const rows = (await s.list()).installed;
  assert.equal(rows.find((r) => r.id === hud.id)?.updateAvailable, true);
  assert.equal('updateAvailable' in (rows.find((r) => r.id === axe.id) || {}), false, 'a file the same as the catalog one is current');

  const newer = path.join(path.dirname(s.lang), 'newer.vpk');
  fs.writeFileSync(newer, buildVpk([entry('panorama/layout/hud/dota_hud.vxml_c', 'hud for 6952')]));
  // an install asks that the folder is a game
  fs.writeFileSync(path.join(path.dirname(s.lang), 'dota', 'pak01_dir.vpk'), buildVpk([entry('scripts/items/items_game.txt', 'the game')]));
  s.installer.download = async () => newer;
  const r = await s.call('mods:update', hud.id) as { ok?: boolean; record?: { files: unknown[] } };
  assert.equal(r.ok, true, JSON.stringify(r));
  assert.deepEqual(r.record?.files, [{ root: 'lang', relPath: 'pak34_dir.vpk' }]);
  assert.ok(((await s.call('mods:update', 'nobody')) as { error?: string }).error);
});

test('item pictures taken out of a mod stay out of its update', async (t) => {
  const s = stand(t);
  fs.writeFileSync(path.join(path.dirname(s.lang), 'dota', 'pak01_dir.vpk'), buildVpk([entry('scripts/items/items_game.txt', 'the game')]));
  const tiny = s.pak('pak36', [['models/heroes/tiny/tiny.vmdl_c', 'tiny']], { categoryId: 'heroes', name: 'Tiny Arcana', fileRef: 'Tiny Arcana.vpk' })!;
  s.library.update(tiny.id, { noItemIcons: true });
  const newer = path.join(path.dirname(s.lang), 'newer.vpk');
  fs.writeFileSync(newer, buildVpk([entry('models/heroes/tiny/tiny.vmdl_c', 'tiny 2'), entry('panorama/images/items/blink_png.vtex_c', 'blink')]));
  s.installer.download = async () => newer;
  assert.equal(((await s.call('mods:update', tiny.id)) as { ok?: boolean }).ok, true);
  const { listVpkPathsFile } = await import('../src/vpk.ts');
  assert.deepEqual(listVpkPathsFile(path.join(s.lang, 'pak36_dir.vpk')), ['models/heroes/tiny/tiny.vmdl_c']);
  assert.equal(s.library.find(tiny.id)?.noItemIcons, true);
});

test('an update rebuilds the item table the old file fed, and a failed download says so and keeps the mod', async (t) => {
  const s = stand(t);
  fs.writeFileSync(path.join(path.dirname(s.lang), 'dota', 'pak01_dir.vpk'), buildVpk([entry('scripts/items/items_game.txt', 'the game')]));
  const hud = s.pak('pak34', [['panorama/layout/hud/dota_hud.vxml_c', 'hud for 6944']], { categoryId: 'huds', name: 'Gotohouse Hud', fileRef: 'Gotohouse Hud.vpk' })!;
  s.library.update(hud.id, { schema: [{ id: '587', name: 'Default Hud Skin', block: '"587" {}' }] });

  s.block({ error: 'switched off remotely' });
  assert.deepEqual(await s.call('mods:update', hud.id), { error: 'switched off remotely' }, 'the install switch covers updates too');
  s.block(null);

  s.installer.download = async () => { throw new Error('offline'); };
  const failed = await s.call('mods:update', hud.id) as { error?: string };
  assert.match(failed.error || '', /offline/);
  assert.equal(s.progress.at(-1)?.type, 'error', 'the bar hears it failed');
  assert.equal(s.refreshed(), 0, 'nothing was rebuilt for an update that did not happen');

  const newer = path.join(path.dirname(s.lang), 'newer.vpk');
  fs.writeFileSync(newer, buildVpk([entry('panorama/layout/hud/dota_hud.vxml_c', 'hud for 6952')]));
  s.installer.download = async () => newer;
  // with every mod switched off, the new file goes off with them
  let masterOff = 0;
  s.installer.masterIsOff = () => true;
  s.installer.setMasterEnabled = () => { masterOff++; return { changed: 1 }; };
  assert.equal(((await s.call('mods:update', hud.id)) as { ok?: boolean }).ok, true);
  assert.equal(masterOff, 1);
  assert.equal(s.refreshed(), 1, 'the item blocks of the old file leave the table');
});

test('listing rewrites the ownership note with exactly the library\'s files, and the status line hears about it', async (t) => {
  const s = stand(t);
  s.pak('pak30', PUDGE);
  s.pak('pak50', [['models/heroes/axe/axe.vmdl_c', 'foreign']], null as never);
  const { slots } = await s.list();
  const note = JSON.parse(fs.readFileSync(path.join(s.lang, 'dota2modmanager.json'), 'utf8'));
  assert.deepEqual(note.files, ['pak30_dir.vpk']);
  assert.ok(slots >= 1);
  assert.ok(s.calls.includes('presence'));
});

test('the app\'s own pak deleted by hand keeps its record for the repair; a pak whose record was lost is listed as the app\'s', async (t) => {
  const s = stand(t);
  s.pak('pak30', PUDGE);
  const own = s.library.add({ name: 'Own map', categoryId: 'map', files: [{ root: 'lang', relPath: 'pak31_dir.vpk' }] } as never);
  s.library.update(own.id, { generated: { map: 'terrain' } });
  s.pak('pak50', [['models/heroes/axe/axe.vmdl_c', 'built by the app']], null as never);
  s.installer.writeOwnership(['pak30_dir.vpk', 'pak50_dir.vpk']);

  const { installed, external } = await s.list();
  assert.ok(s.library.find(own.id), 'built again at the next start, not dropped');
  assert.ok(installed.some((r) => r.id === own.id));
  assert.deepEqual(external.map((r) => [r.fileName, r.own]), [['pak50_dir.vpk', true]], 'the notes beside the paks are not mods');
  const readme = fs.readFileSync(path.join(s.lang, 'dota2modmanager-readme.txt'), 'utf8');
  assert.match(readme, /PLEASE DO NOT DELETE THESE FILES BY HAND/);
  await s.list();
  assert.equal(fs.readFileSync(path.join(s.lang, 'dota2modmanager-readme.txt'), 'utf8'), readme);
});

test('install refuses while the feature is switched off remotely, and downloads nothing', async (t) => {
  const s = stand(t);
  let asked = 0;
  s.installer.install = (async () => { asked++; return []; }) as never;
  s.block({ error: 'switched off today' });
  assert.deepEqual(await s.call('mods:install', { categoryId: 'heroes', name: 'X', fileRef: 'x.vpk' }), { error: 'switched off today' });
  assert.equal(asked, 0);
});

test('installing what is already installed says so, and downloads nothing', async (t) => {
  const s = stand(t);
  s.library.add({ name: 'Arcana Pudge', categoryId: 'heroes', styleLabel: null, fileRef: 'a.vpk', files: [] } as never);
  let asked = 0;
  s.installer.install = (async () => { asked++; return []; }) as never;
  const r = await s.call('mods:install', { categoryId: 'heroes', name: 'Arcana Pudge', styleLabel: null, fileRef: 'a.vpk' });
  assert.equal(r.already, true);
  assert.equal(asked, 0);
});

test('a cursor set steps the one that is on aside first, and keeps a copy of itself', async (t) => {
  const s = stand(t);
  const files: LibFile[] = [{ root: 'cursor', relPath: 'arrow.cur' }];
  s.installer.install = (async () => files) as never;
  let stored: string | null = null;
  s.installer.ensureCursorStore = ((id: string) => { stored = id; }) as never;
  const r = await s.call('mods:install', { categoryId: 'cursors', name: 'Gold', fileRef: 'gold.zip' });
  assert.equal(r.ok, true, JSON.stringify(r));
  assert.deepEqual(r.replaced, ['Old cursors']);
  assert.ok(s.calls.includes('counted cursors/Gold'), 'a catalog install reaches the download counter');
  assert.equal(s.calls[0], 'other cursors off', 'before the new set is written over it');
  assert.equal(stored, r.record.id);
  assert.deepEqual(s.progress.at(-1), { type: 'done', label: 'Gold' });
});

test("an install looks for old interface files after it, and tells the window as a patch's repair does", async (t) => {
  const s = stand(t);
  s.installer.install = (async () => [{ root: 'lang', relPath: 'pak30_dir.vpk' }]) as never;
  s.noteStale({ state: 'done', touched: { mods: ['X'] } });
  await s.call('mods:install', { categoryId: 'parts', name: 'X', fileRef: 'x.vpk' });
  await new Promise((r) => setImmediate(r));
  assert.ok(s.calls.includes('stale carry'));
  assert.ok(s.calls.some((c) => c.startsWith('repair ') && c.includes('"X"')));
  assert.deepEqual(await s.call('catalog:patchImpact'), { marks: { 'huds|x|': {} } });
});

test('a mod installed while the master switch is off goes off with the rest', async (t) => {
  const s = stand(t);
  s.installer.install = (async () => [{ root: 'lang', relPath: 'pak30_dir.vpk' }]) as never;
  s.installer.masterIsOff = (() => true) as never;
  const masters: boolean[] = [];
  s.installer.setMasterEnabled = ((on: boolean) => { masters.push(on); }) as never;
  await s.call('mods:install', { categoryId: 'heroes', name: 'X', fileRef: 'x.vpk' });
  assert.deepEqual(masters, [false]);
  assert.ok(s.calls.includes('cursors false'));
});

test('item blocks lifted at install rebuild the table once; a failed install adds nothing and says why', async (t) => {
  const s = stand(t);
  s.installer.install = (async () => [{ root: 'lang', relPath: 'pak30_dir.vpk' }]) as never;
  s.harvestGives({ deltas: 3 });
  await s.call('mods:install', { categoryId: 'heroes', name: 'With effects', fileRef: 'e.vpk' });
  assert.equal(s.refreshed(), 1);

  s.installer.install = (async () => { throw new Error('the mirror said no'); }) as never;
  const r = await s.call('mods:install', { categoryId: 'heroes', name: 'Broken', fileRef: 'b.vpk' });
  assert.match(r.error, /the mirror said no/);
  assert.equal(s.library.list().some((x) => x.name === 'Broken'), false);
  assert.deepEqual(s.progress.at(-1), { type: 'error', label: 'Broken', message: 'the mirror said no' });
});

test('a whole-map terrain built for an older map than the game\'s goes in switched off, and says so', async (t) => {
  const s = stand(t);
  fs.mkdirSync(path.join(s.game, 'dota', 'maps'), { recursive: true });
  fs.writeFileSync(path.join(s.game, 'dota', 'maps', 'dota.vpk'), 'valve map');
  const dl = path.join(String(s.installer.downloadsDir), 'terrains');
  fs.mkdirSync(dl, { recursive: true });
  const archive = (name: string, at: number) => {
    const zip = new AdmZip();
    zip.addFile('maps/dota.vpk', Buffer.alloc(64, 7));
    zip.getEntry('maps/dota.vpk')!.header.time = new Date(at);
    fs.writeFileSync(path.join(dl, name), zip.toBuffer());
  };
  archive('Old.zip', Date.now() - 40 * 24 * 60 * 60 * 1000);
  archive('New.zip', Date.now() + 2 * 24 * 60 * 60 * 1000);
  s.installer.install = (async () => {
    fs.mkdirSync(path.join(s.lang, 'maps'), { recursive: true });
    fs.writeFileSync(path.join(s.lang, 'maps', 'dota.vpk'), 'a terrain');
    return [{ root: 'lang', relPath: 'maps/dota.vpk' }];
  }) as never;

  const old = await s.call('mods:install', { categoryId: 'terrains', name: 'Dota+ Autumn', fileRef: 'Old.zip' });
  assert.deepEqual(old.staleOff, ['Dota+ Autumn']);
  assert.equal(old.record.enabled, false);
  assert.ok(fs.existsSync(path.join(s.lang, 'maps', 'dota.vpk.off')), 'the old map is not served');

  const fresh = await s.call('mods:install', { categoryId: 'terrains', name: 'Dota+ Winter', fileRef: 'New.zip' });
  assert.deepEqual(fresh.staleOff, []);
  assert.equal(fresh.record.enabled, true);
});

test('an updated terrain carries its new map\'s date, and an upload still built for the old map stays off', async (t) => {
  const s = stand(t);
  fs.mkdirSync(path.join(s.game, 'dota', 'maps'), { recursive: true });
  fs.writeFileSync(path.join(s.game, 'dota', 'maps', 'dota.vpk'), 'valve map');
  fs.writeFileSync(path.join(s.game, 'dota', 'pak01_dir.vpk'), buildVpk([entry('scripts/items/items_game.txt', 'the game')]));
  fs.mkdirSync(path.join(s.lang, 'maps'));
  fs.writeFileSync(path.join(s.lang, 'maps', 'dota.vpk.off'), 'the old terrain');
  const DAY = 24 * 60 * 60 * 1000;
  const rec = s.library.add({ name: 'Dota+ Autumn', categoryId: 'terrains', fileRef: 'Autumn.zip', files: [{ root: 'lang', relPath: 'maps/dota.vpk' }] } as never);
  s.library.setEnabled(rec.id, false);
  s.library.update(rec.id, { mapBuiltAt: Date.now() - 40 * DAY } as never);
  let at = Date.now() + 2 * DAY;
  s.installer.download = (async (cat: string, file: string) => {
    const zip = new AdmZip();
    zip.addFile('maps/dota.vpk', Buffer.alloc(64, 7));
    zip.getEntry('maps/dota.vpk')!.header.time = new Date(at);
    const out = path.join(String(s.installer.downloadsDir), cat, file);
    fs.mkdirSync(path.dirname(out), { recursive: true });
    fs.writeFileSync(out, zip.toBuffer());
    return out;
  }) as never;

  const fresh = await s.call('mods:update', rec.id) as { ok?: boolean; staleOff?: string[]; record?: { mapBuiltAt?: number } };
  assert.equal(fresh.ok, true, JSON.stringify(fresh));
  assert.deepEqual(fresh.staleOff, []);
  assert.ok(Math.abs(Number(fresh.record?.mapBuiltAt) - at) < 2000, 'the new date, not the one the old file had');

  s.library.setEnabled(rec.id, true);
  at = Date.now() - 30 * DAY; // the author's upload is still built for the old map
  const old = await s.call('mods:update', rec.id) as { staleOff?: string[]; record?: { enabled?: boolean } };
  assert.deepEqual(old.staleOff, ['Dota+ Autumn']);
  assert.equal(old.record?.enabled, false);
});

test('a menu background installed from the catalog switches the one that was on off, and names it', async (t) => {
  const s = stand(t);
  const layout = 'panorama/layout/dashboard_background_manager.vxml_c';
  const old = s.pak('pak30', [[layout, 'old']], { categoryId: 'backgrounds', name: 'Old background' })!;
  s.installer.install = (async () => {
    fs.writeFileSync(path.join(s.lang, 'pak31_dir.vpk'), buildVpk([entry(layout, 'new')]));
    return [{ root: 'lang', relPath: 'pak31_dir.vpk' }];
  }) as never;
  const r = await s.call('mods:install', { categoryId: 'backgrounds', name: 'New background', fileRef: 'new.vpk' });
  assert.deepEqual(r.replacedBackgrounds, ['Old background']);
  assert.equal(s.library.find(old.id)!.enabled, false);
  assert.equal(r.record.enabled, true);
});
