/* The settings channels (src/ipc-settings.ts): where the game is, the Discord account, and the
 * language the main process speaks.
 *
 * The folder picker is the part people get wrong. Steam's folder is "dota 2 beta" and the one the
 * app needs is "game" inside it, so a pick of the outer folder is taken to mean the inner one, and
 * a folder with no Dota in it is refused with a sentence rather than saved.
 */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { registerSettingsIpc } from '../src/ipc-settings.ts';
import { getLang, setLang } from '../src/i18n.ts';
import { registerAgainst } from './helpers/fake-electron.ts';

const BETA = path.join('C:', 'Steam', 'steamapps', 'common', 'dota 2 beta');
const GAME = path.join(BETA, 'game');

function stand({ picked = [] as string[], signIn = async () => ({ id: '1', username: 'misha' }) as unknown, running = false, game = undefined as string | undefined } = {}) {
  const store = new Map<string, unknown>(game ? [['dotaGamePath', game]] : []);
  const log: string[] = [];
  const window = { isDestroyed: () => false, show: () => log.push('show'), focus: () => log.push('focus') };
  const channels = registerAgainst(() => registerSettingsIpc({
    applyPresenceSetting: () => log.push('presence setting'),
    applyBackground: () => log.push('background'),
    catalog: { load: async () => ({ mods: { modsData: { heroes: [{ preview: 'a.webp' }] } }, constants: {} }), changedUpstream: async () => { if (store.get('offline')) throw new Error('fetch failed'); return true; } },
    previewStore: { warm: async (rels: string[]) => { log.push(`warm ${rels.length}`); throw new Error('a full disk'); } },
    discordAuth: { signIn },
    findDotaGamePath: async () => GAME,
    library: {},
    moveLangFolder: () => 0,
    presence: {},
    refreshPresence: () => log.push('presence'),
    remoteConfig: { beta: () => null },
    // no account service named: sign-in is the plain Discord one
    social: { signOut: async () => log.push('cloud sign-out') },
    cloudApi: () => null,
    settings: { get: (k: string) => store.get(k), set: (k: string, v: unknown) => { store.set(k, v); } },
    settingsView: () => ({ view: true }),
    validateGamePath: (p: string) => p === GAME,
    langFolder: () => 'dota_russian',
    patchWatcher: () => ({ rearm: () => log.push('rearm') }),
    setPresenceView: (v: string) => log.push(`view ${v}`),
    updater: () => ({ recheck: () => log.push('recheck') }),
    win: () => window,
    dotaIsRunning: async () => running,
    diag: (m: string) => log.push(m),
    schemaService: { refreshInBackground: async () => { log.push('build'); } },
    installer: { masterIsOff: () => false },
    wardRings: { sync: (on: boolean) => { if (store.get('wardRingsFail')) throw new Error('no game folder'); log.push(`rings ${on}`); } },
  } as never), {
    dialog: { showOpenDialog: async () => ({ canceled: picked.length === 0, filePaths: picked }) },
  });
  const call = (channel: string, ...args: unknown[]) => channels.get(channel)!({}, ...args);
  return { call, store, log };
}

test('a loaded catalog starts its pictures coming, and trouble with those is no trouble with the catalog', async () => {
  const s = stand();
  const loaded = await s.call('catalog:load') as { mods?: unknown };
  assert.ok(loaded.mods);
  assert.deepEqual(s.log, ['warm 1']);
});

test('the change check answers changed, or the error instead of throwing at the window', async () => {
  const s = stand();
  assert.deepEqual(await s.call('catalog:changed'), { changed: true });
  s.store.set('offline', true);
  assert.ok((await s.call('catalog:changed') as { error?: string }).error);
});

test('picking the Steam folder instead of game inside it is taken to mean game', async () => {
  const s = stand({ picked: [BETA] });
  assert.deepEqual(await s.call('settings:browseDota'), { path: GAME });
  assert.equal(s.store.get('dotaGamePath'), GAME);
  assert.ok(s.log.includes('rearm'), 'the patch watcher lets go of the old folder');
});

test('a folder with no Dota in it is refused and not saved', async () => {
  const s = stand({ picked: [path.join('C:', 'Games')] });
  assert.ok((await s.call('settings:browseDota')).error);
  assert.equal(s.store.has('dotaGamePath'), false);
});

test('closing the folder picker changes nothing', async () => {
  const s = stand();
  assert.equal(await s.call('settings:browseDota'), null);
  assert.equal(s.store.has('dotaGamePath'), false);
});

test('finding the game by itself saves it and moves the watcher there', async () => {
  const s = stand();
  assert.equal(await s.call('settings:detectDota'), GAME);
  assert.equal(s.store.get('dotaGamePath'), GAME);
  assert.ok(s.log.includes('rearm'));
});

test('signing in keeps the account and brings the window back from behind the browser', async () => {
  const s = stand();
  const r = await s.call('account:signIn');
  assert.equal(r.ok, true);
  assert.deepEqual(s.store.get('account'), { id: '1', username: 'misha' });
  assert.deepEqual(s.log, ['show', 'focus']);
});

test('a sign-in that fails says why and keeps no account', async () => {
  const s = stand({ signIn: async () => { throw new Error('the browser was closed'); } });
  assert.deepEqual(await s.call('account:signIn'), { error: 'the browser was closed' });
  assert.equal(s.store.has('account'), false);
});

test('signing out asks the updater again, since the beta list no longer applies', async () => {
  const s = stand();
  s.store.set('account', { id: '1', username: 'misha' });
  assert.deepEqual(await s.call('account:signOut'), { ok: true });
  assert.equal(s.store.get('account'), null);
  assert.ok(s.log.includes('recheck'));
});

test('changing the interface language changes the main process\'s too, and redraws the status', async (t) => {
  const before = getLang();
  t.after(() => setLang(before));
  const s = stand();
  assert.deepEqual(await s.call('settings:set', 'uiLang', 'en'), { view: true }, 'answers with the whole view');
  assert.equal(getLang(), 'en');
  assert.ok(s.log.includes('presence setting'));
  await s.call('settings:set', 'theme', 'dark');
  assert.equal(s.log.filter((l) => l === 'presence setting').length, 1, 'other keys leave the status alone');
});

test('saving a download proxy updates the setting without changing presence', async () => {
  const s = stand();
  assert.deepEqual(await s.call('settings:set', 'downloadProxy', 'http://127.0.0.1:8080'), { view: true });
  assert.equal(s.store.get('downloadProxy'), 'http://127.0.0.1:8080');
  assert.equal(s.log.includes('presence setting'), false);
});

test('testing a blank proxy confirms direct downloads without a network request', async () => {
  const s = stand();
  assert.deepEqual(await s.call('settings:testProxy', ''), { ok: true });
  assert.deepEqual(await s.call('settings:testProxy', 'ftp://proxy.example:21'), { error: 'Неверный адрес прокси' });
});

test('the tab the window reports is passed on, and a nonsense one reads as the catalog', async () => {
  const s = stand();
  await s.call('presence:view', 'library');
  await s.call('presence:view', 42);
  assert.deepEqual(s.log, ['view library', 'presence', 'view catalog', 'presence']);
});

test('the support window counts a launch once per run, however often the window asks', async () => {
  const s = stand();
  s.store.set('supportPrompt', { launches: 2, state: 'new', until: 0, later: 0 });
  assert.deepEqual(await s.call('support:state'), { due: true }, 'this run is the third launch');
  assert.deepEqual(await s.call('support:state'), { due: true }, 'a reload of the window is not a fourth');
  assert.equal((s.store.get('supportPrompt') as { launches: number }).launches, 3);
  assert.deepEqual(await s.call('support:choose', 'done'), { ok: true });
  assert.deepEqual(await s.call('support:state'), { due: false });
});

test('the ConVars switches write gameinfo.gi with Dota closed, and wait for the next start with it open', async () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-settings-convars-'));
  try {
    fs.mkdirSync(path.join(root, 'dota'));
    fs.writeFileSync(path.join(root, 'dota', 'gameinfo.gi'), '"GameInfo"\n{\n\tConVars\n\t{\n\t}\n}\n');
    const open = stand({ running: true, game: root });
    assert.deepEqual(await open.call('settings:set', 'allEmoticons', true), { view: true });
    assert.ok(open.log.some((l) => l.includes('Dota is running')));
    assert.ok(!fs.readFileSync(path.join(root, 'dota', 'gameinfo.gi'), 'latin1').includes('emoticons'));
    const closed = stand({ game: root });
    await closed.call('settings:set', 'allEmoticons', true);
    assert.ok(fs.readFileSync(path.join(root, 'dota', 'gameinfo.gi'), 'latin1').includes('dota_hud_chat_enable_all_emoticons'));
    fs.writeFileSync(path.join(root, 'dota', 'gameinfo.gi'), 'no brace');
    await closed.call('settings:set', 'forceDotaPlus', true);
    assert.ok(closed.log.some((l) => l.startsWith('gameinfo convars: gameinfo.gi')), 'a file it cannot edit is said in the log');
  } finally { fs.rmSync(root, { recursive: true, force: true }); }
});

test("the heroes left out of everybody's look build the table again", async () => {
  const s = stand();
  await s.call('settings:set', 'everyoneExcluded', ['axe']);
  assert.ok(s.log.includes('build'));
});

test('the ward rings follow their switch with Dota closed, wait for the next start with it open, and say what stopped them', async () => {
  const open = stand({ running: true });
  assert.deepEqual(await open.call('settings:set', 'wardRings', true), { view: true });
  assert.ok(open.log.includes('ward rings: Dota is running, applying on next start'));
  assert.ok(!open.log.some((l) => l.startsWith('rings ')));
  const closed = stand();
  await closed.call('settings:set', 'wardRings', true);
  await closed.call('settings:set', 'wardRings', false);
  assert.deepEqual(closed.log.filter((l) => l.startsWith('rings ')), ['rings true', 'rings false']);
  closed.store.set('wardRingsFail', true);
  await closed.call('settings:set', 'wardRings', true);
  assert.ok(closed.log.includes('ward rings: no game folder'));
});
