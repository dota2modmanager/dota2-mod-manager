/* Keeping the game folder right (src/game-upkeep.ts): the mod folder follows the audio language,
 * what Steam's file check takes is put back, a Dota patch is repaired or waited out, and the work
 * at start goes on past a step that fails.
 *
 * The game is a throwaway folder shaped like Steam's. The installer and the item table are fakes
 * that record what they were asked, because their own tests cover the files they write; what is
 * tested here is what this module decides and when.
 */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import './helpers/no-steam.ts';
import { createGameUpkeep, dotaIsRunning, runSteps, type PatchRepair } from '../src/game-upkeep.ts';
import { gameStamp } from '../src/patch-watch.ts';

const bootFile = (ui: string, audio: string) => `"boot"\n{\n\t"UILanguage"\t\t"${ui}"\n\t"AudioLanguage"\t\t"${audio}"\n}\n`;

/** A ...\dota 2 beta\game tree: the build number, the boot languages and any folders asked for. */
function fakeGame(t: TestContext, { audio = 'russian', build = '6000', folders = {} as Record<string, string[]> } = {}) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-upkeep-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  const game = path.join(root, 'steamapps', 'common', 'dota 2 beta', 'game');
  fs.mkdirSync(path.join(game, 'dota', 'cfg'), { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'cfg', 'boot.vcfg'), bootFile('english', audio));
  fs.writeFileSync(path.join(game, 'dota', 'steam.inf'), `ClientVersion=${build}\n`);
  for (const [name, files] of Object.entries(folders)) {
    fs.mkdirSync(path.join(game, name), { recursive: true });
    for (const f of files) fs.writeFileSync(path.join(game, name, f), 'x');
  }
  return game;
}

type Rec = { id: string; name: string; files?: string[]; enabled?: boolean; generated?: unknown };

function stand({ game = null as string | null, running = false, stored = {} as Record<string, unknown>, lost = [] as Rec[],
  restore = (_r: Rec): string | null => null, heal = () => ({ healed: [] as string[], error: null as string | null }),
  failLegacy = false, slotsMoved = 0, findGame = async (): Promise<string | null> => null,
  reach = null as (() => { from: string | null; to: string | null; ids: string[] } | null) | null, mods = [] as Rec[],
  rebuild = undefined as ((ids: string[]) => string[]) | undefined, cleared = [] as string[],
  impact = {} as { marked?: () => Map<string, { changed: string[] }>; mapMoved?: () => boolean }, switched = [] as string[], failSwitch = '', particleRuns = null as string[] | null, present = null as ((r: Rec) => boolean) | null, carryOver = undefined as ((r: Rec, changed: readonly string[]) => boolean) | undefined } = {}) {
  const store = new Map<string, unknown>(Object.entries({ dotaGamePath: game, ...stored }));
  const said: string[] = [];
  const sent: PatchRepair[] = [];
  const asked: string[] = [];
  let isRunning = running;
  const upkeep = createGameUpkeep({
    settings: { get: ((k: string) => store.get(k) ?? null) as never, set: ((k: string, v: unknown) => { store.set(k, v); }) as never },
    installer: {
      lostToVerify: () => lost,
      restoreDeployed: (r: Rec) => restore(r),
      migrateLegacyPriorityPaks: () => { asked.push('legacy'); if (failLegacy) throw new Error('boom'); },
      migrateSlotZones: () => { asked.push('slots'); return { moved: slotsMoved }; },
      mergeMultiPartRecords: () => { asked.push('merge'); },
      sweepStaged: () => { asked.push('sweep'); return { restored: 0, dropped: 0 }; },
      setEnabled: (_files: string[], on: boolean, id: string) => { if (id === failSwitch) throw new Error('pak locked'); switched.push(`installer ${id} ${on}`); },
      log: () => {},
      ...(present ? { langPrimaryPresent: present } : {}),
    } as never,
    library: {
      list: () => mods, setEnabled: (id: string, on: boolean) => { switched.push(`library ${id} ${on}`); },
      removeRecord: (id: string) => { switched.push(`dropped ${id}`); mods.splice(mods.findIndex((m) => m.id === id), 1); },
    } as never,
    schemaService: {
      heal: () => { asked.push('heal'); return heal(); },
      migrate: () => ({ changed: 0 }),
      migrateCosmeticSettings: () => { asked.push('cosmetics'); },
      askForBases: () => { asked.push('bases'); },
    } as never,
    updateImpact: reach ? { check: reach, clear: (id: string) => { cleared.push(id); return true; }, ...impact } as never : null,
    rebuildGenerated: rebuild,
    carryOver: carryOver as never,
    reconcileCursors: () => { asked.push('cursors'); },
    wardRings: { reconcile: (on: boolean) => { asked.push(`rings ${on}`); } },
    particleCheck: particleRuns ? { run: async () => { particleRuns.push('run'); } } : null,
    diag: (m) => said.push(m),
    send: (r) => sent.push(r),
    isRunning: async () => isRunning,
    findGame,
    validGame: (p) => typeof p === 'string' && fs.existsSync(path.join(p, 'dota')),
    retryMs: 5,
    now: () => 1000,
  });
  return { upkeep, store, said, sent, asked, setRunning: (v: boolean) => { isRunning = v; } };
}

test('Dota is found running by the tool each system has, and a missing tool means not running', async () => {
  const seen: string[] = [];
  const answer = (out: string, err: Error | null = null) => (cmd: string, args: string[], done: (e: Error | null, o: string) => void) => {
    seen.push(`${cmd} ${args.join(' ')}`);
    done(err, out);
  };
  assert.equal(await dotaIsRunning({ platform: 'win32', run: answer('dota2.exe   1234 Console   1   900 K') }), true);
  assert.equal(await dotaIsRunning({ platform: 'win32', run: answer('INFO: No tasks are running which match the specified criteria.') }), false);
  assert.equal(await dotaIsRunning({ platform: 'linux', run: answer('4242\n') }), true);
  assert.equal(await dotaIsRunning({ platform: 'linux', run: answer('', new Error('exit 1')) }), false);
  assert.equal(await dotaIsRunning({ platform: 'linux', run: answer('4242\n', new Error('pgrep: not found')) }), false);
  assert.deepEqual(seen.slice(0, 3), ['tasklist /FI IMAGENAME eq dota2.exe /NH', 'tasklist /FI IMAGENAME eq dota2.exe /NH', 'pgrep -x dota2'],
    'an exact process name on Linux, so a browser tab about Dota is not the game');
});

test('Russian audio keeps its own folder, and nothing is written to the game\'s settings', async (t) => {
  const game = fakeGame(t, { audio: 'russian', folders: { dota_russian: ['gameinfo.gi'] } });
  const boot = fs.readFileSync(path.join(game, 'dota', 'cfg', 'boot.vcfg'), 'utf8');
  const s = stand({ game });
  await s.upkeep.keepModFolder();
  assert.equal(s.upkeep.langFolder(), 'russian');
  assert.equal(s.store.get('langSuffix'), 'russian');
  assert.equal(fs.readFileSync(path.join(game, 'dota', 'cfg', 'boot.vcfg'), 'utf8'), boot);
  assert.equal(s.upkeep.takeLangMigration(), null);
});

test('English audio is pointed at the Russian folder, and the mods follow it there once', async (t) => {
  const game = fakeGame(t, { audio: 'english', folders: { dota_english: ['pak30_dir.vpk'] } });
  const s = stand({ game, stored: { langSuffix: 'english' } });
  await s.upkeep.keepModFolder();
  assert.match(fs.readFileSync(path.join(game, 'dota', 'cfg', 'boot.vcfg'), 'utf8'), /"AudioLanguage"\s+"russian"/);
  assert.ok(fs.existsSync(path.join(game, 'dota_russian', 'gameinfo.gi')), 'the folder English has none of is made, shaped like Valve\'s');
  assert.ok(fs.existsSync(path.join(game, 'dota_russian', 'pak30_dir.vpk')), 'the mod moved with it');
  assert.equal(s.store.get('langSuffix'), 'russian');
  assert.deepEqual(s.upkeep.takeLangMigration(), { from: 'english', to: 'russian', moved: 1 });
  assert.equal(s.upkeep.takeLangMigration(), null, 'told once');
});

test('with Dota running its settings are left alone, and the move waits for the next start', async (t) => {
  const game = fakeGame(t, { audio: 'english' });
  const s = stand({ game, running: true });
  await s.upkeep.keepModFolder();
  assert.match(fs.readFileSync(path.join(game, 'dota', 'cfg', 'boot.vcfg'), 'utf8'), /"AudioLanguage"\s+"english"/);
  assert.equal(s.store.has('langSuffix'), false);
  assert.match(s.said.join('\n'), /Dota is running - leaving boot\.vcfg alone/);
});

test('what Steam took is put back from what the app holds, and the rest is named', () => {
  const lost = [{ id: 'a', name: 'Cursor' }, { id: 'b', name: 'Font' }, { id: 'c', name: 'Broken' }];
  const s = stand({
    lost,
    restore: (r) => {
      if (r.id === 'c') throw new Error('locked');
      return r.id === 'a' ? 'store' : null;
    },
  });
  assert.equal(s.upkeep.restoreAfterVerify(), 1);
  assert.deepEqual(s.upkeep.verifyStuck(), [{ id: 'b', name: 'Font' }, { id: 'c', name: 'Broken' }]);
  assert.match(s.said.join('\n'), /restore failed for Broken: locked/);
});

test('a patch while Dota runs waits for it to close, then repairs and remembers the new build', async (t) => {
  const game = fakeGame(t, { build: '6001' });
  const s = stand({ game, running: true, lost: [{ id: 'a', name: 'Cursor' }], restore: () => 'store',
    heal: () => ({ healed: ['patch', 'schema'], error: null }) });
  await s.upkeep.repairAfterPatch('steam.inf');
  assert.deepEqual(s.sent, [{ state: 'waiting', reason: 'steam.inf', at: 1000 }]);
  assert.equal(s.store.has('gameStamp'), false, 'nothing written while the game holds its files');

  s.setRunning(false);
  await new Promise((r) => setTimeout(r, 30));
  assert.deepEqual(s.sent.at(-1), { state: 'done', healed: ['patch', 'schema', 'files'], error: null, at: 1000 });
  assert.equal(s.store.get('gameStamp'), gameStamp(game));
  s.upkeep.stop();
});

test("Steam's file check after a crash is waited out: the mods go back once Steam is done", async (t) => {
  const game = fakeGame(t, { build: '6001' });
  const manifest = path.resolve(game, '..', '..', '..', 'appmanifest_570.acf');
  const flags = (n: number) => fs.writeFileSync(manifest, `"AppState"
{
	"appid"		"570"
	"StateFlags"		"${n}"
}
`);
  flags(4 | 131072);
  const s = stand({ game, heal: () => ({ healed: ['patch'], error: null }) });
  await s.upkeep.repairAfterPatch('files-restored');
  assert.deepEqual(s.sent, [{ state: 'waiting', reason: 'files-restored', steam: 'validating', at: 1000 }]);
  assert.equal(s.asked.includes('heal'), false, 'nothing written while Steam writes the same files');

  flags(4);
  await new Promise((r) => setTimeout(r, 30));
  assert.equal(s.sent.at(-1)?.state, 'done');
  assert.equal(s.asked.includes('heal'), true);
  s.upkeep.stop();
});

test('a repair that fails says so, and a patch with no game set does nothing', async (t) => {
  const game = fakeGame(t);
  const s = stand({ game, heal: () => ({ healed: [], error: 'gameinfo is read-only' }) });
  await s.upkeep.repairAfterPatch();
  assert.equal(s.sent[0].state, 'failed');
  assert.equal(s.sent[0].error, 'gameinfo is read-only');

  const none = stand();
  await none.upkeep.repairAfterPatch();
  assert.deepEqual(none.sent, []);
});

test('a game patched while the app was closed is repaired at start and reported once the window asks', async (t) => {
  const game = fakeGame(t, { build: '6002' });
  const s = stand({ game, stored: { gameStamp: '6001:?' }, heal: () => ({ healed: ['schema'], error: null }) });
  await s.upkeep.atStart();
  assert.deepEqual(s.upkeep.patchRepair(), { state: 'done', healed: ['schema'], error: null, at: 1000, whileClosed: true },
    'a launch from Steam before this start ran on the old table, and the banner says so');
  assert.equal(s.store.get('gameStamp'), gameStamp(game));
  assert.deepEqual(s.sent, [], 'no window yet: the state waits to be asked for');

  const nothing = stand({ game, stored: { gameStamp: '6001:?' }, heal: () => ({ healed: ['files'], error: null }) });
  await nothing.upkeep.atStart();
  assert.equal('whileClosed' in nothing.upkeep.patchRepair(), false, 'only fonts put back: nothing a launch would have tripped on');

  const same = stand({ game, stored: { gameStamp: gameStamp(game) } });
  await same.upkeep.atStart();
  assert.equal(same.upkeep.patchRepair().state, 'idle', 'the same build is nothing to tell');
});

test('the mods a patch reached are named in the repair, at start and while the app is open', async (t) => {
  const game = fakeGame(t, { build: '6946' });
  const reached = { from: '6944', to: '6946', ids: ['hud', 'removed-since'] };
  const mods = [{ id: 'hud', name: 'Golden HUD' }];

  const start = stand({ game, stored: { gameStamp: gameStamp(game) }, reach: () => reached, mods });
  await start.upkeep.atStart();
  assert.deepEqual(start.upkeep.patchRepair().touched, { build: '6946', mods: ['Golden HUD', 'removed-since'] },
    'told even when the build stamp did not move: the index did');

  const live = stand({ game, reach: () => reached, mods });
  await live.upkeep.repairAfterPatch();
  assert.deepEqual(live.sent.at(-1)?.touched, { build: '6946', mods: ['Golden HUD', 'removed-since'] });

  const quiet = stand({ game, reach: () => null });
  await quiet.upkeep.repairAfterPatch();
  assert.equal('touched' in (quiet.sent.at(-1) || {}), false, 'a patch that reached nothing adds nothing');

  const broken = stand({ game, reach: () => { throw new Error('pak01 unreadable'); } });
  await broken.upkeep.repairAfterPatch();
  assert.equal(broken.sent.at(-1)?.state, 'done', 'the repair stands without it');
  assert.ok(broken.said.some((m) => m.includes('update impact skipped')));
});

test('a mod the app built out of the game files is built again after a patch, and not named as behind it', async (t) => {
  const game = fakeGame(t, { build: '6946' });
  const mods = [{ id: 'hud', name: 'Golden HUD' }, { id: 'arcana', name: 'Fractal Horns of Inner Abysm' }];
  const cleared: string[] = [];
  const asked: string[][] = [];
  const both = stand({ game, mods, cleared, reach: () => ({ from: '6944', to: '6946', ids: ['hud', 'arcana'] }), rebuild: (ids) => { asked.push(ids); return ['arcana']; } });
  await both.upkeep.repairAfterPatch();
  assert.deepEqual(asked, [['hud', 'arcana']]);
  assert.deepEqual(both.sent.at(-1)?.touched, { build: '6946', mods: ['Golden HUD'] });
  assert.deepEqual(cleared, ['arcana'], 'its mark goes: it is not behind the patch any more');
  const only = stand({ game, mods, reach: () => ({ from: '6944', to: '6946', ids: ['arcana'] }), rebuild: () => ['arcana'] });
  await only.upkeep.repairAfterPatch();
  assert.equal('touched' in (only.sent.at(-1) || {}), false, 'nothing left to tell');
});

test('after a patch, a mod with the old interface layouts or scripts is switched off and named; one with old styles stays on', async (t) => {
  const game = fakeGame(t, { build: '6946' });
  const mods: Rec[] = [
    { id: 'hud', name: 'Golden HUD', files: ['pak30_dir.vpk'] },
    { id: 'look', name: 'Timer colours', files: ['pak31_dir.vpk'] },
    { id: 'gone', name: 'Old HUD, off', files: ['pak32_dir.vpk'], enabled: false },
    { id: 'locked', name: 'Locked HUD', files: ['pak33_dir.vpk'] },
  ];
  const marks = new Map([
    ['hud', { changed: ['panorama/layout/hud/hud_reborn.vxml_c'] }],
    ['look', { changed: ['panorama/styles/dota_hud_roshan_timer.vcss_c', 'panorama/images/hud/x.vtex_c'] }],
    ['gone', { changed: ['panorama/scripts/hud.vjs_c'] }],
    ['locked', { changed: ['PANORAMA/layout/hud/hud_reborn.vxml_c'] }],
  ]);
  const switched: string[] = [];
  const s = stand({ game, mods, switched, failSwitch: 'locked', impact: { marked: () => marks },
    reach: () => ({ from: '6944', to: '6946', ids: ['hud', 'look', 'gone', 'locked'] }) });
  await s.upkeep.repairAfterPatch();
  assert.deepEqual(s.sent.at(-1)?.touched, { build: '6946', mods: ['Golden HUD', 'Timer colours', 'Old HUD, off', 'Locked HUD'], off: ['Golden HUD'] });
  assert.deepEqual(switched, ['installer hud false', 'library hud false'], 'one file transaction each; a mod already off is left');
  assert.ok(s.said.includes('update impact: could not switch off locked: pak locked'));
  assert.ok(s.said.includes('update impact: switched off 1 mod(s) with pre-patch interface files'));
});

test('after a patch, a HUD is carried over to the new interface first, and switched off only with nothing left (#808)', async (t) => {
  const game = fakeGame(t, { build: '6946' });
  const mods: Rec[] = [
    { id: 'hud', name: 'Golden HUD', files: ['pak30_dir.vpk'] },
    { id: 'bare', name: 'Layout only', files: ['pak31_dir.vpk'] },
    { id: 'odd', name: 'Odd HUD', files: ['pak32_dir.vpk'] },
  ];
  const changed = ['panorama/layout/hud/hud_reborn.vxml_c'];
  const marks = new Map(mods.map((m) => [m.id, { changed }]));
  const switched: string[] = [];
  const asked: string[] = [];
  const s = stand({ game, mods, switched, impact: { marked: () => marks }, reach: () => ({ from: '6944', to: '6946', ids: ['hud', 'bare', 'odd'] }),
    carryOver: (r, c) => { asked.push(`${r.id} ${c.join()}`); if (r.id === 'odd') throw new Error('unreadable pak'); return r.id === 'hud'; } });
  await s.upkeep.repairAfterPatch();
  assert.deepEqual(asked, ['hud panorama/layout/hud/hud_reborn.vxml_c', 'bare panorama/layout/hud/hud_reborn.vxml_c', 'odd panorama/layout/hud/hud_reborn.vxml_c']);
  assert.deepEqual(s.sent.at(-1)?.touched, { build: '6946', mods: ['Golden HUD', 'Layout only', 'Odd HUD'], off: ['Layout only', 'Odd HUD'], carried: ['Golden HUD'] });
  assert.ok(!switched.includes('installer hud false'), 'the carried HUD stays on');
  assert.ok(s.said.includes('update impact: could not carry odd over to the patched game: unreadable pak'));
  assert.ok(s.said.includes('update impact: carried 1 mod(s) over to the patched game\'s interface'));
});

test('a patch that moves the game\'s map builds the own map again on it, even when no CRC moved', async (t) => {
  const game = fakeGame(t, { build: '6946' });
  const mods: Rec[] = [{ id: 'hud', name: 'Golden HUD' }, { id: 'map', name: 'Own map', generated: { map: 'terrain', radiant: 'x', dire: null } }];
  const asked: string[][] = [];
  const moved = stand({ game, mods, impact: { mapMoved: () => true }, reach: () => null, rebuild: (ids) => { asked.push([...ids]); return ids; } });
  await moved.upkeep.repairAfterPatch();
  assert.deepEqual(asked, [['map']]);
  assert.ok(moved.said.includes('update impact: the game\'s map changed, map is built again on it'));
  assert.equal('touched' in (moved.sent.at(-1) || {}), false, 'built again, so nothing to tell');

  const both = stand({ game, mods, impact: { mapMoved: () => true }, reach: () => ({ from: '6944', to: '6946', ids: ['map'] }), rebuild: (ids) => { asked.push([...ids]); return []; } });
  await both.upkeep.repairAfterPatch();
  assert.deepEqual(asked.at(-1), ['map'], 'a map the CRCs already reached is asked for once');
  assert.deepEqual(both.sent.at(-1)?.touched, { build: '6946', mods: ['Own map'] });

  const still = stand({ game, mods, impact: { mapMoved: () => false }, reach: () => null });
  await still.upkeep.repairAfterPatch();
  assert.equal('touched' in (still.sent.at(-1) || {}), false);

  const broken = stand({ game, mods, impact: { mapMoved: () => { throw new Error('maps unreadable'); } }, reach: () => null });
  await broken.upkeep.repairAfterPatch();
  assert.ok(broken.said.includes('update impact: map check skipped: maps unreadable'));
});

test('the particle check runs at start and after the repair a patch starts', async (t) => {
  const game = fakeGame(t, { build: '6946' });
  const particleRuns: string[] = [];
  const s = stand({ game, stored: { gameStamp: gameStamp(game) }, particleRuns });
  await s.upkeep.atStart();
  assert.deepEqual(particleRuns, ['run']);
  await s.upkeep.repairAfterPatch();
  assert.deepEqual(particleRuns, ['run', 'run']);
});

test('the app\'s own pak deleted by hand is built again at start, noted for the report, and dropped when nothing can build it', async (t) => {
  const game = fakeGame(t, { build: '6946' });
  const mods: Rec[] = [
    { id: 'map', name: 'Own map', generated: { map: 'terrain' } },
    { id: 'music', name: 'Old music', generated: { music: true } },
    { id: 'here', name: 'Built and there', generated: { hud: 1 } },
    { id: 'skin', name: 'A skin' },
  ];
  const asked: string[][] = [];
  const switched: string[] = [];
  const s = stand({ game, stored: { gameStamp: gameStamp(game) }, mods, switched, present: (r) => r.id === 'here' || r.id === 'skin',
    reach: () => null, rebuild: (ids) => { asked.push([...ids]); return ids.filter((id) => id === 'map'); } });
  await s.upkeep.atStart();
  assert.deepEqual(asked, [['map', 'music']], 'the user\'s own mods are not the app\'s to build again');
  assert.deepEqual(s.store.get('ownPaksMissing'), { at: new Date(1000).toISOString(), names: ['Own map', 'Old music'] });
  assert.ok(s.said.includes('own pak missing from the mods folder: Own map, Old music; built again'));
  assert.deepEqual(switched, ['dropped music'], 'what no generator built goes the way a deleted mod always went');
  assert.equal('touched' in s.upkeep.patchRepair(), false, 'not the patch\'s: nothing on the banner');
});

test('a step that fails at start is logged and the ones after it still run', async (t) => {
  const s = stand({ game: fakeGame(t), failLegacy: true, slotsMoved: 3 });
  await s.upkeep.atStart();
  assert.ok(s.said.includes('legacy pak migration skipped: boom'));
  assert.deepEqual(s.asked, ['legacy', 'slots', 'merge', 'cursors', 'sweep', 'cosmetics', 'heal', 'rings false', 'bases']);
  assert.equal(s.store.get('slotZones'), 1);
  assert.deepEqual(s.upkeep.takeSlotMigration(), { moved: 3 });
  assert.equal(s.upkeep.takeSlotMigration(), null);
});

test('the load order is laid out once, and not while Dota holds the files', async (t) => {
  const running = stand({ game: fakeGame(t), running: true });
  await running.upkeep.atStart();
  assert.ok(!running.asked.includes('slots'));
  assert.equal(running.store.has('slotZones'), false, 'tried again at the next start');

  const done = stand({ game: fakeGame(t), stored: { slotZones: 1 } });
  await done.upkeep.atStart();
  assert.ok(!done.asked.includes('slots'));
});

test('a saved game path that stopped being a game is replaced, or forgotten when there is none', async (t) => {
  const moved = fakeGame(t);
  const s = stand({ game: path.join(os.tmpdir(), 'd2mm-gone-drive'), findGame: async () => moved });
  await s.upkeep.atStart();
  assert.equal(s.store.get('dotaGamePath'), moved);
  assert.match(s.said[0], /is no longer an install, moved to/);

  const lost = stand({ game: path.join(os.tmpdir(), 'd2mm-gone-drive') });
  await lost.upkeep.atStart();
  assert.equal(lost.store.get('dotaGamePath'), null);

  let looked = false;
  const fine = stand({ game: fakeGame(t), findGame: async () => { looked = true; return null; } });
  await fine.upkeep.atStart();
  assert.equal(looked, false, 'a path that is still a game is not searched for again');
});

test('runSteps goes on past a step that throws and awaits one that is slow', async () => {
  const order: string[] = [];
  const said: string[] = [];
  await runSteps([
    { name: 'first', run: async () => { await new Promise((r) => setTimeout(r, 5)); order.push('first'); } },
    { name: 'second', run: () => { throw new Error('no'); } },
    { name: 'third', run: () => { order.push('third'); } },
  ], (m) => said.push(m));
  assert.deepEqual(order, ['first', 'third']);
  assert.deepEqual(said, ['second skipped: no']);
});

/* Steam beside the fake game, one account signed in with these launch options (as test/gamelang.test.ts). */
function launchWith(game: string, options: string) {
  const root = path.resolve(game, '..', '..', '..', '..');
  fs.mkdirSync(path.join(root, 'config'), { recursive: true });
  fs.writeFileSync(path.join(root, 'config', 'loginusers.vdf'), `"users"\n{\n\t"76561197960265729"\n\t{\n\t\t"Timestamp"\t\t"1"\n\t\t"MostRecent"\t\t"1"\n\t}\n}\n`);
  const dir = path.join(root, 'userdata', '1', 'config');
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'localconfig.vdf'),
    `"UserLocalConfigStore"\n{\n\t"Software"\n\t{\n\t\t"Valve"\n\t\t{\n\t\t\t"Steam"\n\t\t\t{\n\t\t\t\t"apps"\n\t\t\t\t{\n\t\t\t\t\t"570"\n\t\t\t\t\t{\n\t\t\t\t\t\t"LaunchOptions"\t\t"${options}"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n`);
}

test('a mods folder kept in Settings stays put under a -language launch option, which moves them otherwise', async (t) => {
  // somebody who sets English there for the Workshop Tools and plays in Russian had every mod moved
  // into dota_english, renumbered, on each start
  const kept = fakeGame(t, { folders: { dota_russian: ['pak30_dir.vpk'], dota_english: ['their_own.txt'] } });
  launchWith(kept, '-language english -novid');
  const boot = fs.readFileSync(path.join(kept, 'dota', 'cfg', 'boot.vcfg'), 'utf8');
  const s = stand({ game: kept, stored: { langSuffix: 'russian', langFolderLock: 'russian' } });
  await s.upkeep.keepModFolder();
  assert.ok(fs.existsSync(path.join(kept, 'dota_russian', 'pak30_dir.vpk')), 'the mod where it was');
  assert.ok(!fs.existsSync(path.join(kept, 'dota_russian', 'their_own.txt')), "the launch option's folder is not ours to empty");
  assert.equal(s.store.get('langSuffix'), 'russian');
  assert.equal(s.upkeep.takeLangMigration(), null);
  assert.equal(fs.readFileSync(path.join(kept, 'dota', 'cfg', 'boot.vcfg'), 'utf8'), boot, "the game's settings as they were");

  const followed = fakeGame(t, { folders: { dota_russian: ['pak30_dir.vpk'] } });
  launchWith(followed, '-language english');
  const f = stand({ game: followed, stored: { langSuffix: 'russian' } });
  await f.upkeep.keepModFolder();
  assert.ok(fs.existsSync(path.join(followed, 'dota_english', 'pak30_dir.vpk')), 'without one the mods follow the launch option, as before');
});

test('a mods folder kept takes back the mods an earlier start moved to the launch option', async (t) => {
  const game = fakeGame(t, { folders: { dota_english: ['pak30_dir.vpk'] } });
  launchWith(game, '-language english');
  const s = stand({ game, stored: { langSuffix: 'english', langFolderLock: 'russian' } });
  await s.upkeep.keepModFolder();
  assert.ok(fs.existsSync(path.join(game, 'dota_russian', 'pak30_dir.vpk')));
  assert.equal(s.store.get('langSuffix'), 'russian');
});
