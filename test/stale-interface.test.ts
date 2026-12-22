/* Catalog mods a Dota update reached after their upload (src/patch-impact.ts, with main's tests from
 * patch_impact.rs), and the old interface files of the ones put on after the patch cut out of them
 * (src/stale-interface.ts, src/stale-carry-service.ts). */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { impactStore, patchMarks, type Impact } from '../src/patch-impact.ts';
import { carryStale, markedLayouts } from '../src/stale-interface.ts';
import { createStaleCarry } from '../src/stale-carry-service.ts';
import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { buildVpk, entryAt, openVpkIndex } from '../src/vpk.ts';

const DAY = 86_400;
const BUILD_AT = Date.parse('2026-11-20T12:00:00Z') / 1000;

const impact = (): Impact => ({ format: 1, last: { build: 6990 }, builds: [
  { build: 6990, date: '2026-11-20T12:00:00Z', mods: [
    ['huds', 'Old HUD', null, 14, 2, 0, 0],
    ['heroes', 'Fire Lina', 'Fire', 3, 0, 0, 1],
    ['heroes', 'Fire Lina', 'Ice', 5, 1, 0, 0],
    ['huds', 'Rebuilt HUD', null, 9, 0],
    ['huds', 'Undated', null, 1, 0],
  ] },
  { build: 6950, date: '2026-10-01T12:00:00Z', mods: [['huds', 'Old HUD', null, 4, 0, 3, 0]] },
] });
const catalog = () => ({
  huds: [
    { name: 'Old HUD', meta: { date: BUILD_AT - 90 * DAY } },
    { name: 'Rebuilt HUD', meta: { date: BUILD_AT + DAY } },
    { name: 'Undated' },
    { name: 'Untouched', meta: { date: BUILD_AT - DAY } },
  ],
  heroes: { groups: [{ name: 'Lina', mods: [{ name: 'Fire Lina', meta: { date: BUILD_AT - DAY } }] }] },
});

test('an older mod is marked with the worst build that reached it, and the newest of equals', () => {
  const old = patchMarks(catalog(), impact())['huds|Old HUD|'];
  // 6950 changed three of its layouts; 6990, newer, only its styles: the layouts are the news
  assert.equal(old.level, 'layout');
  assert.equal(old.build, 6950);
  assert.equal(old.changed, 4);
  assert.equal(old.layout, 3);
  assert.equal(old.builds, 2, 'both builds came after its upload');
  assert.equal(old.uploaded, (BUILD_AT - 90 * DAY) * 1000);
  const i = impact();
  (i.builds[1] as { mods: unknown[] }).mods[0] = ['huds', 'Old HUD', null, 4, 0, 0, 0];
  const equal = patchMarks(catalog(), i)['huds|Old HUD|'];
  assert.deepEqual([equal.level, equal.build, equal.changed, equal.removed], ['minor', 6990, 14, 2]);
});

test('a mod uploaded after the build, or with no date, is not marked; looks of one mod join into one mark', () => {
  const m = patchMarks(catalog(), impact());
  for (const k of ['huds|Rebuilt HUD|', 'huds|Untouched|', 'huds|Undated|']) assert.equal(m[k], undefined, k);
  const lina = m['heroes|Fire Lina|'];
  assert.deepEqual([lina.changed, lina.removed, lina.level, lina.looks, lina.builds], [5, 1, 'models', ['Fire', 'Ice'], 1]);
  assert.deepEqual(patchMarks(null, impact()), {});
});

test('rows it cannot read are skipped, and a file of another format is not kept', (t) => {
  const bad: Impact = { format: 1, builds: [
    { build: 'x', date: '2026-11-20T12:00:00Z', mods: [] },
    { build: 6991, date: 'not a date', mods: [['huds', 'Old HUD', null, 1, 0]] },
    { build: 6992, date: '2026-11-21T12:00:00Z', mods: [['huds'], 7, ['huds', 'Old HUD', null, '?', 1]] },
    null,
  ] };
  const m = patchMarks(catalog(), bad)['huds|Old HUD|'];
  assert.deepEqual([m.build, m.changed, m.removed], [6992, 0, 1]);
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-pi-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const store = impactStore(dir);
  assert.throws(() => store.store(JSON.stringify({ ...impact(), format: 2 })));
  assert.equal(store.load(), null, 'nothing was kept');
  assert.deepEqual(store.store(JSON.stringify(impact())), impact());
  assert.deepEqual(store.load(), impact());
});

test('only a layout mark counts, for the look it reached, and never on a menu background', () => {
  const marks = { 'huds|A|': { level: 'layout', layout: 2, looks: ['Gold'] }, 'huds|B|': { level: 'models', layout: 0, looks: [] }, 'backgrounds|C|': { level: 'layout', layout: 1, looks: [] } } as never;
  assert.equal(markedLayouts(marks, { categoryId: 'huds', name: 'A', styleLabel: 'Gold' }), 2);
  assert.equal(markedLayouts(marks, { categoryId: 'huds', name: 'A', styleLabel: 'Blue' }), null);
  assert.equal(markedLayouts(marks, { categoryId: 'huds', name: 'A', styleLabel: null }), 2);
  assert.equal(markedLayouts(marks, { categoryId: 'huds', name: 'B', styleLabel: null }), null);
  assert.equal(markedLayouts(marks, { categoryId: 'backgrounds', name: 'C', styleLabel: null }), null);
});

const LAYOUT = 'panorama/layout/play.vxml_c';

function stand(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-stale-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const game = path.join(dir, 'game');
  const lang = path.join(game, 'dota_russian');
  fs.mkdirSync(lang, { recursive: true });
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([entryAt(LAYOUT, Buffer.from('the game now')), entryAt('panorama/scripts/play.vjs_c', Buffer.from('js'))]));
  const userData = path.join(dir, 'userdata');
  const installer = new Installer({ userDataDir: userData, getGamePath: () => game, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(userData);
  const add = (name: string, pak: string, entries: ReturnType<typeof entryAt>[], more: object = {}) => {
    fs.writeFileSync(path.join(lang, pak), buildVpk(entries));
    return library.add({ name, categoryId: 'parts', fileRef: name, files: [{ root: 'lang', relPath: pak }], ...more } as never);
  };
  return { dir, game, lang, userData, installer, library, add };
}

const mark = (layout: number) => ({ level: 'layout', layout, looks: [] }) as never;

test("a marked mod loses the old layouts it has as many of as the build changed; one of nothing else goes off; one with more stays", (t) => {
  const s = stand(t);
  const button = s.add('Pink Play Button', 'pak30_dir.vpk', [entryAt(LAYOUT, Buffer.from('old')), entryAt('panorama/images/pink_png.vtex_c', Buffer.from('a picture'))]);
  const bare = s.add('Bare Button', 'pak31_dir.vpk', [entryAt(LAYOUT, Buffer.from('old'))]);
  const many = s.add('Many', 'pak32_dir.vpk', [entryAt(LAYOUT, Buffer.from('old')), entryAt('panorama/scripts/play.vjs_c', Buffer.from('old js'))]);
  s.add('Unmarked', 'pak33_dir.vpk', [entryAt(LAYOUT, Buffer.from('old'))]);
  const marks = { 'parts|Pink Play Button|': mark(1), 'parts|Bare Button|': mark(1), 'parts|Many|': mark(1) };
  const lines: string[] = [];
  const done = carryStale({ installer: s.installer, library: s.library, game: s.game, marks, diag: (l) => lines.push(l) });
  assert.deepEqual(done, { carried: ['Pink Play Button'], off: ['Bare Button'] });
  const pak = openVpkIndex(path.join(s.lang, s.library.find(button.id)!.files[0].relPath));
  assert.equal(pak.has(LAYOUT), false);
  assert.ok(pak.has('panorama/images/pink_png.vtex_c'));
  assert.ok(s.library.find(button.id)!.fpOriginal, 'the catalog still knows it by the file it gave');
  assert.equal(s.library.find(bare.id)!.enabled, false);
  assert.notEqual(s.library.find(many.id)!.enabled, false);
  assert.match(lines.join('\n'), /taken out of 1 mod\(s\), 1 switched off/);
  assert.deepEqual(carryStale({ installer: s.installer, library: s.library, game: s.game, marks, diag: () => {} }), { carried: [], off: [] }, 'a second pass finds nothing');
});

test('the service fetches the comparison once a session, keeps it, cuts at start, and waits while Dota or Steam holds the game', async (t) => {
  const s = stand(t);
  s.add('Bare Button', 'pak31_dir.vpk', [entryAt(LAYOUT, Buffer.from('old'))]);
  const published: Impact = { format: 1, last: { build: 7020 }, builds: [{ build: 7020, date: '2026-12-01T00:00:00Z', mods: [['parts', 'Bare Button', null, 1, 0, 1, 0]] }] };
  let fetches = 0, running = false, steam: string | null = null;
  const make = (fetch: () => Promise<string>) => createStaleCarry({
    userData: s.userData, installer: s.installer, library: s.library, diag: () => {},
    catalog: { load: async () => ({ mods: { modsData: { parts: [{ name: 'Bare Button', meta: { date: Date.parse('2026-11-01') / 1000 } }] } } }) } as never,
    settings: { get: () => s.game } as never,
    isRunning: async () => running, steamBusy: () => steam, now: () => 5,
    fetch: async () => { fetches++; return fetch(); },
  });
  const svc = make(async () => JSON.stringify(published));
  const answer = await svc.marks(true);
  assert.equal(answer.last, 7020);
  assert.equal(answer.marks['parts|Bare Button|'].level, 'layout');
  await svc.marks(true);
  assert.equal(fetches, 1, 'once a session');
  running = true;
  assert.equal(await svc.atStart(), null, 'Dota holds the game');
  running = false; steam = 'updating';
  assert.equal(await svc.afterInstall(), null, 'Steam holds the game');
  steam = null;
  const note = await svc.afterInstall();
  assert.deepEqual(note?.touched?.off, ['Bare Button']);
  assert.equal(note?.state, 'done');
  // offline: the copy kept answers, with the reason
  const offline = make(async () => { throw new Error('offline'); });
  const kept = await offline.marks(true);
  assert.equal(kept.error, 'offline');
  assert.equal(kept.marks['parts|Bare Button|'].layout, 1);
  assert.equal(await offline.afterInstall(), null, 'nothing left to cut');
});
