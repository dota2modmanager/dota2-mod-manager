/* The gate in front of every channel (src/window-guard.ts, src/channel-args.ts).
 *
 * Three promises, each held here rather than trusted. A channel cannot exist without an argument
 * check: the registry is compared with every channel the source registers and every one the
 * preload bridges send on. A call from anything but the top frame of the app's own page is
 * refused before its handler runs. And the checks refuse what they are there to refuse - another
 * key in the settings, a file: address handed to the browser, an object with keys nobody sends -
 * while letting through a call of every channel the way the window really makes it, so the gate
 * cannot turn into one that refuses the app itself.
 */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import fc from 'fast-check';

import { CHANNEL_ARGS, WINDOW_SETTINGS, checkArgs } from '../src/channel-args.ts';
import { appPages, createIpcGuard, guardTheApp, pageKey } from '../src/window-guard.ts';
import { registerMiscIpc } from '../src/ipc-misc.ts';
import { registerAgainst, type Handler } from './helpers/fake-electron.ts';

const ROOT = path.resolve(import.meta.dirname, '..');
const read = (rel: string) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

function sourceFiles(dir: string): string[] {
  const out: string[] = [];
  for (const e of fs.readdirSync(path.join(ROOT, dir), { withFileTypes: true })) {
    const rel = `${dir}/${e.name}`;
    if (e.isDirectory()) out.push(...sourceFiles(rel));
    else if (/\.tsx?$/.test(e.name)) out.push(rel);
  }
  return out;
}

const registered = new Set<string>();
for (const file of sourceFiles('src')) {
  for (const m of read(file).matchAll(/ipcMain\.(?:handle|on)\('([^']+)'/g)) registered.add(m[1]);
}
const sent = new Set<string>();
// the main window's bridge is src/page/api.js on window.__mm (preload.js runs it in the page)
for (const m of read('src/page/api.js').matchAll(/mm\.(?:invoke|send)\('([^']+)'/g)) sent.add(m[1]);
for (const m of read('preload-uninstall.js').matchAll(/ipcRenderer\.(?:invoke|send)\('([^']+)'/g)) sent.add(m[1]);

const PAGE = pathToFileURL(path.join(ROOT, 'out', 'renderer', 'index.html')).href;
const REMOVAL = pathToFileURL(path.join(ROOT, 'renderer', 'uninstall.html')).href;
const top = (url: string) => ({ senderFrame: { url, parent: null } });

test('every channel the app registers has an argument check, and the registry names no other', () => {
  assert.ok(registered.size > 90, `found ${registered.size} channels in src/, so the scan still works`);
  const missing = [...registered].filter((c) => !Object.hasOwn(CHANNEL_ARGS, c));
  const stale = Object.keys(CHANNEL_ARGS).filter((c) => !registered.has(c));
  assert.deepEqual(missing, [], `add these to src/channel-args.ts: ${missing.join(', ')}`);
  assert.deepEqual(stale, [], `these are in src/channel-args.ts but nothing registers them: ${stale.join(', ')}`);
});

test('every channel the preload bridges send on is one with a check', () => {
  assert.ok(sent.size > 90);
  assert.deepEqual([...sent].filter((c) => !Object.hasOwn(CHANNEL_ARGS, c)), []);
});

test('a channel registered through the guard without a check is refused at start, not at the first call', () => {
  const guard = createIpcGuard({ pages: [PAGE], log: () => {} });
  const fake = { handle: () => {}, on: () => {} };
  guard.install(fake as never);
  assert.throws(() => (fake as unknown as { handle: (c: string, f: Handler) => void }).handle('mods:secret', () => 1), /no argument check/);
  assert.throws(() => (fake as unknown as { on: (c: string, f: Handler) => void }).on('mods:secret', () => 1), /no argument check/);
});

test('only the top frame of one of the app\'s pages may call', () => {
  const guard = createIpcGuard({ pages: [PAGE, REMOVAL], log: () => {} });
  assert.equal(guard.refuse(top(PAGE)), null);
  assert.equal(guard.refuse(top(`${PAGE}?x=1#/library`)), null, 'a query or a fragment is the same page');
  assert.equal(guard.refuse(top(REMOVAL)), null);
  assert.match(String(guard.refuse({ senderFrame: { url: PAGE, parent: {} } })), /frame inside/);
  assert.match(String(guard.refuse({ senderFrame: null })), /gone/);
  assert.match(String(guard.refuse({})), /gone/);
  for (const foreign of [
    'https://dota2modmanager.com/',
    'http://localhost:5173/',
    pathToFileURL(path.join(os.tmpdir(), 'index.html')).href,
    pathToFileURL(path.join(ROOT, 'out', 'renderer', 'other.html')).href,
    'data:text/html,<script>window.api</script>',
    'about:blank',
    'not an address',
  ]) assert.match(String(guard.refuse(top(foreign))), /not the app's/, foreign);
});

test('the dev server is the app\'s page only when it is the page the window loads', () => {
  const dev = createIpcGuard({ pages: ['http://localhost:5173/', REMOVAL], log: () => {} });
  assert.equal(dev.refuse(top('http://localhost:5173/')), null);
  assert.match(String(dev.refuse(top('http://localhost:5174/'))), /not the app's/);
  assert.match(String(dev.refuse(top(PAGE))), /not the app's/, 'the built page is not the dev page');
});

test('a file page is compared as Windows compares paths', { skip: process.platform !== 'win32' }, () => {
  const guard = createIpcGuard({ pages: [PAGE], log: () => {} });
  assert.equal(guard.refuse(top(PAGE.toUpperCase().replace('FILE:', 'file:'))), null);
  // the same file reached as an address with a space escaped differently is the same page
  assert.equal(pageKey(PAGE), pageKey(PAGE.replace(/%20/g, ' ')));
});

test('a refused call never reaches its handler, and says why in the log', async () => {
  const logged: string[] = [];
  const guard = createIpcGuard({ pages: [PAGE], log: (m) => logged.push(m) });
  const channels = new Map<string, Handler>();
  const fake = { handle: (c: string, f: Handler) => channels.set(c, f), on: (c: string, f: Handler) => channels.set(c, f) };
  guard.install(fake as never);
  let ran = 0;
  (fake as unknown as { handle: (c: string, f: Handler) => void }).handle('mods:remove', () => { ran++; return { ok: true }; });
  (fake as unknown as { on: (c: string, f: Handler) => void }).on('diag:rendererError', () => { ran++; });
  const remove = channels.get('mods:remove') as Handler;
  const report = channels.get('diag:rendererError') as Handler;

  assert.deepEqual(await remove(top(PAGE), 'some-id'), { ok: true });
  assert.equal(ran, 1);
  assert.throws(() => remove(top('https://evil.example/'), 'some-id'), /refused/);
  assert.throws(() => remove(top(PAGE), { id: 'x' }), /refused/);
  assert.throws(() => remove(top(PAGE), 'some-id', 'extra'), /refused/);
  report(top('https://evil.example/'), 'boom');
  report(top(PAGE), 42);
  assert.equal(ran, 1, 'none of the refused calls ran');
  assert.equal(logged.length, 5);
  assert.ok(logged.every((l) => l.startsWith('ipc: refused ')));
});

/* One call of every channel, made the way the window makes it. The gate must let each through:
   a check stricter than the window is a button that stopped working. */
const BYTES = new Uint8Array([1, 2, 3]);
const ID = '3b241101-e2bb-4255-8caf-4136c566a962';
const VALID: Record<string, unknown[][]> = {
  'win:minimize': [[]], 'win:maximize': [[]], 'win:close': [[]], 'win:isMaximized': [[]],
  'app:version': [[]], 'app:notes': [['ru'], ['en']], 'app:notesSeen': [[]], 'app:stars': [[]],
  'update:install': [[]], 'update:fetchPortable': [[]], 'update:revealPortable': [['C:\\Games\\Dota-2-Mod-Manager-Portable.exe']],
  'beta:state': [[]], 'beta:set': [[true]], 'game:launch': [[]], 'game:steamDownloads': [[]], 'game:steamProperties': [[]], 'grid:state': [[]], 'grid:apply': [[['winrate']]], 'grid:remove': [[]], 'grid:all': [[true], [false]], 'ui:setZoom': [[1.25]],
  'settings:get': [[]], 'settings:testProxy': [['']], 'settings:detectDota': [[]], 'settings:browseDota': [[]],
  'settings:set': [['discordPresence', false], ['favorites', ['heroes|Arcana|']], ['langPromptSeen', true],
    ['modLabels', { 'rec:3b241101': 'Pudge, the red one', 'file:pak33_dir.vpk': 'Old Ursa' }], ['modLabels', {}],
    ['panels', { library: { width: 320 } }], ['panels', null], ['showAdult', true], ['theme', 'ursa'],
    ['toolsPromptSeen', true], ['downloadProxy', 'http://127.0.0.1:8080'], ['uiLang', 'en'], ['uiLang', 'ru']],
  'settings:moveLangFiles': [['russian'], [undefined], []],
  'presence:view': [['catalog']], 'support:state': [[]], 'support:choose': [['later'], ['done']], 'account:signIn': [[]], 'account:signOut': [[]],
  'catalog:load': [[false], [true], [undefined], []], 'catalog:changed': [[]], 'catalog:terrainAges': [[]], 'catalog:downloadCounts': [[]],
  'mods:install': [[{ categoryId: 'heroes', name: 'Arcana', styleLabel: null, fileRef: 'heroes/arcana.zip', preview: 'https://example.org/a.jpg' }],
    [{ categoryId: 'heroes', name: 'Arcana', styleLabel: undefined, fileRef: undefined, preview: undefined }]],
  'mods:list': [[]], 'mods:update': [[ID]], 'mods:switchOffStaleTerrains': [[]], 'mods:clearPrePatch': [[ID]],
  'mods:importDialog': [[]], 'mods:importFolderDialog': [[]],
  'mods:importPaths': [[['C:\\Users\\me\\Downloads\\mod.zip', 'D:\\mods\\pak01_dir.vpk']]],
  'mods:importBuffers': [[[{ name: 'mod.vpk', data: BYTES }, { name: 'other.zip', data: BYTES.buffer }]]],
  'mods:exportSingle': [[ID]], 'mods:unpackToFolder': [[ID]], 'mods:masterState': [[]], 'mods:setMaster': [[false]],
  'mods:setEnabled': [[ID, true]], 'mods:setEnabledMany': [[[ID, ID], false]], 'mods:remove': [[ID]], 'mods:removeMany': [[[ID]]], 'mods:removeEverything': [[]],
  'mods:move': [[ID, -1], [ID, 1]], 'mods:reorder': [[ID, 0], [ID, 41]], 'mods:mapsOwner': [[]],
  'mods:externalSetEnabled': [['pak90_dir.vpk', true]], 'mods:externalRemove': [['pak90_dir.vpk']],
  'mods:splitMod': [[ID]], 'mods:dropItemIcons': [[ID]], 'mods:parts': [[ID]], 'game:bisectStart': [[]], 'game:bisectRestore': [[]], 'game:bisectState': [[]], 'cosmetics:dressAll': [[true], [false], []], 'cosmetics:undressAll': [[]], 'cosmetics:effects': [[['item:axe:head']]], 'catalog:patchImpact': [[]], 'catalog:modSounds': [['announcers', 'Mod.zip']], 'catalog:modMovie': [['Bg.zip']], 'catalog:modSound': [['music', 'Pack.zip', 'sounds/music/a.vsnd_c']], 'preview3d:modHero': [['heroes', 'Axe Red.zip', 'Axe Red'], ['hero-items', 'X.zip', '']], 'preview3d:modProps': [['wards', 'Ward.zip', 2], ['towers', 'T.zip']], 'preview3d:modModels': [['heroes', 'Axe Red.zip', 'axe', [{ slot: 'item:axe:weapon', stock: '1' }]]], 'menupanels:state': [[]], 'menupanels:apply': [[['tile:x', 'event:art']], [[]]], 'music:state': [[]], 'portraits:state': [[]], 'portraits:hero': [['axe']], 'portraits:set': [['axe', [{ path: 'panorama/images/heroes/npc_dota_hero_axe_png.vtex_c', png: new Uint8Array(8) }], null, ['movie'], 'workshop'], ['axe', [], new Uint8Array(8), [], null]], 'cursor:state': [[]], 'cursor:install': [[{ color: '#fff' }, [{ name: 'cursor_default', hot: [0.1, 0.2], pngs: { 32: new Uint8Array(8) } }], [{ id: 'a'.repeat(40), png: new Uint8Array(8) }]]], 'music:keep': [[new Uint8Array(8)]],
  'music:install': [[[{ id: 'a'.repeat(40), name: 'Song', seconds: 200, role: 'fight' }, { id: 'b'.repeat(40), name: '' }], true, false]], 'mods:setParts': [[ID, ['item:4233', 'empty:back']]], 'mods:splitExternal': [['pak90_dir.vpk']],
  'mods:adoptMod': [[ID, null], [ID, 'data:image/png;base64,AAAA']], 'mods:adoptExternal': [['pak90_dir.vpk', null]],
  'mods:adoptFont': [['Radiance', null]], 'mods:adoptCursor': [[null]],
  'packs:combine': [[{ name: 'My pack', modIds: [ID, ID] }]], 'packs:addMembers': [[ID, [ID]]],
  'packs:setMemberEnabled': [[ID, ID, false]], 'packs:removeMember': [[ID, ID]], 'packs:extractMembers': [[ID, [ID]]], 'packs:disband': [[ID]],
  'presets:list': [[]], 'presets:save': [['Tournament']], 'presets:update': [[ID]], 'presets:rename': [[ID, 'New name']],
  'presets:delete': [[ID]], 'presets:apply': [[ID]], 'presets:resolve': [[ID]], 'presets:exportPlan': [[ID]], 'presets:shareLink': [[ID]],
  'presets:export': [[ID, { skip: [ID], author: 'me', note: 'gg' }]], 'presets:importDialog': [[]],
  'presets:importFile': [['C:\\Users\\me\\Downloads\\build.d2mm']],
  'creator:list': [[]], 'creator:save': [[null, { name: 'Glow' }], ['00000000-0000-0000-0000-000000000000', { subcategory: 'weapons', authorMode: 'skip', extraMode: 'source', extraOrigin: 'new', extraName: 'x', video: 'https://youtu.be/x', tags: { weapon: true }, styles: [{ label: 'Day', colors: ['#112233'] }] }]], 'creator:accept': [[]], 'creator:fromRecord': [['00000000-0000-0000-0000-000000000000']], 'creator:upload': [['00000000-0000-0000-0000-000000000000']], 'creator:history': [[]],
  'event:giftRedeem': [['ABCD-EFGH-JKLM-NPQR']], 'event:road': [[]], 'event:download': [['heroes/Pudge Red']], 'event:state': [[]],
  'event:act': [['side', { side: 'radiant' }]], 'event:rewardsManifest': [[]], 'event:rewardInstall': [[{ id: 'reward-one' }]], 'creator:attach': [['00000000-0000-0000-0000-000000000000', 0, 'vpk']], 'creator:remove': [['00000000-0000-0000-0000-000000000000']], 'creator:export': [['00000000-0000-0000-0000-000000000000']],
  'pumpkin:redeem': [['K7QX-M2PA-9HRT-WZ4N']],
  'profile:stats': [[]], 'profile:submissions': [['Harlord']],
  'authors:list': [[]], 'authors:mine': [[]], 'authors:pending': [[]], 'authors:claim': [['Harlord']], 'authors:unclaim': [['Harlord']],
  'authors:decide': [['Harlord', true], ['Harlord', false, 'not the author'], ['Harlord', true, null]],
  'people:mine': [[]], 'people:get': [['abc0123xyz'], ['Harlord']],
  'people:save': [[{ visibility: 'public', show: { works: true, stats: false }, links: [{ type: 'github', url: 'https://github.com/h6rd' }], pinned: { works: ['heroes/Axe'], badges: ['verified'] } }], [{}]],
  'badges:events': [[]], 'badges:claimPumpkin': [[]], 'badges:claimEvent': [['season-2-road']],
  'badges:saveEvent': [[{ id: 'verified', kind: 'award', name: 'Проверенный', tiers: ['A', 'B'] }]],
  'badges:grant': [['verified', { handles: ['abc123'] }], ['hall-of-fame', { ids: ['123456789012345678'], authors: ['Name'] }, 3]],
  'badges:revoke': [['verified', { handle: 'abc123' }]], 'badges:setLevel': [['reach', 0, { authors: ['Name'] }], ['liked', 4, { authors: ['Name'] }]],
  'profile:syncStats': [[], [true]], 'profile:readStats': [['0123456789abcdef01234567']],
  'community:list': [[], [true]], 'community:publish': [[ID], [ID, 'gg']], 'community:unpublish': [['abc123def456']], 'community:vote': [['abc123def456', 1], ['abc123def456', 0], ['abc123def456', -1]], 'community:take': [['abc123def456']],
  'telemetry:preview': [[]], 'telemetry:newId': [[]],
  'diag:send': [[{ note: 'the arcana is gone', shots: ['data:image/png;base64,iVBORw0K'], discord: true }], [{ note: 'it crashed' }]],
  'diag:sent': [[]], 'diag:forget': [['123456']],
  'crash:unseen': [[]], 'crash:seen': [[]], 'crash:send': [[]],
  'social:state': [[]], 'social:mark': [['like', 'heroes/Juggernaut/Bare', true], ['follow', 'hrdq', false]],
  'config:state': [[]], 'config:noticeSeen': [['notice-2026-10']],
  'patch:state': [[]], 'patch:repairState': [[]], 'patch:repairNow': [[]], 'patch:repairApp': [[]], 'patch:repairSeen': [[]], 'patch:setEnabled': [[true]],
  'schema:refresh': [[]], 'schema:cancel': [[]], 'cosmetics:slots': [[]], 'cosmetics:pedestals': [[]], 'preview3d:pedestalPicture': [['models/heroes/pedestal/pedestal_1.vmdl']], 'preview3d:keepPedestalPicture': [['models/heroes/pedestal/pedestal_1.vmdl', new Uint8Array(16)]], 'preview3d:backdrop': [['panorama/images/loadout_backgrounds/loadout_bg_water_002_jpg.vtex_c']], 'preview3d:keepBackdrop': [['panorama/images/loadout_backgrounds/x_jpg.vtex_c', new Uint8Array(16)]], 'preview3d:slice': [[1, 0]], 'preview3d:warm': [['magnataur', [{ slot: 'item:magnataur:head', stock: '9490' }]]], 'preview3d:prefetch': [['magnataur', [{ slot: 'item:magnataur:head', stock: '9490' }], 'item:magnataur:head', ['9491', '9492']]], 'preview3d:models': [['magnataur', [{ slot: 'item:magnataur:head', stock: '9490' }]]], 'preview3d:motions': [['models/heroes/axe/axe.vmdl']], 'preview3d:effect': [['unusual-4'], ['frostbloom']], 'preview3d:model': [['models/props_tree/tree_pine_01.vmdl']],
  'cosmetics:heroPortraits': [[['1', '2']], [[1, 2]], [['axe'], true]], 'cosmetics:heroPortraitsByName': [[['npc_dota_hero_axe']]],
  'cosmetics:icons': [[['Shade of the Abyss']]],
  'cosmetics:pick': [['weather', '5810', 'Weather: Ash', ''], ['hero_axe_weapon', 4520, 'Axe', '1,2']],
  'cosmetics:pickSet': [['20510'], [20510], ['20510', 1]],
  'cosmetics:wearLook': [['item:axe:', [{ slot: 'item:axe:head', itemId: '7365', name: 'Helm', effectId: 'fire' }]], ['item:axe:', []]],
  'cosmetics:pickMany': [['item:axe:', [{ slot: 'item:axe:head', itemId: '7365', name: 'Helm', effectId: 'fire,style-1', targetItemId: '7364' }, { slot: 'item:axe:weapon', itemId: '' }]], ['item:axe:', []]],
  'preview:video': [['heroes|Arcana']], 'preview:frame': [['heroes|Arcana', BYTES]],
  'tools:state': [[]], 'tools:install': [['Source2Viewer']], 'tools:remove': [['Source2Viewer']],
  'compiler:state': [[]], 'compiler:browse': [[]], 'compiler:forget': [[]], 'compiler:prepare': [[]], 'compiler:check': [[]], 'compiler:keep': [[]], 'compiler:removeKept': [[]],
  'sounds:heroes': [[]], 'sounds:hero': [['lion']], 'sounds:remove': [['lion', 'Hero_Lion.Voodoo']],
  'sounds:add': [['lion', 'Hero_Lion.Voodoo', 'layer', 0.8, new Uint8Array(44), 'ring.mp3']],
  'fx:search': [['axe']], 'fx:heroes': [[]], 'fx:hero': [['axe']], 'fx:load': [['particles/a.vpcf']], 'fx:preview': [['particles/a.vpcf', {}]], 'fx:install': [['particles/a.vpcf', {}], ['particles/a.vpcf', {}, true]],
  'match:state': [[], [true]], 'match:setEnabled': [[true]], 'match:setNotify': [[false]], 'match:setPlanStock': [[true]], 'match:restart': [[], [true]], 'match:plan': [[], ['luna'], [['luna', 'axe']]],
  'shuffle:state': [[]], 'shuffle:roll': [[], ['slot:courier']], 'shuffle:member': [['slot:courier', '10888', true], ['slot:courier', ['10888', '10889'], false]], 'shuffle:setSwitch': [['slot:weather', false], ['slot:weather', true, ['10888', '10889']]],
  'hud:state': [[]], 'hud:install': [[[{ id: 'lower_hud', scale: 85 }]]],
  'decor:state': [[]], 'decor:scene': [[], ['winter']], 'decor:map': [[]], 'decor:paint': [['LowPoly.zip']], 'decor:ground': [[], ['winter', 'small']], 'decor:modTrees': [['Wooden Trees.zip']], 'decor:modModel': [['Wooden Trees.zip', 'models/props_tree/tree_pine_01.vmdl']], 'decor:install': [[['plants', 'debris']], [['base:game:winter', 'dark'], 'ff8800', 'small', 'map']],
  'rank:state': [[]], 'rank:pictures': [[]], 'rank:install': [[{ medal: null, levels: { axe: 30 }, every: null }]],
  'background:state': [[]], 'background:install': [[new Uint8Array(64), 'sunset.mp4', 0.2, 4], [null, null, 0.5, 0]],
  'paint:state': [['juggernaut'], ['juggernaut', ['4242', '4243']]], 'paint:icons': [[['juggernaut_blade_fury']], [[]]], 'paint:install': [['juggernaut', { 'ability:juggernaut_blade_fury': '#00ff00' }, 'Juggernaut'], ['axe', {}, null], ['axe', { 'itemModel:4242': '#00ff00:keep' }, 'Axe', ['4242']]],
  'paint:parts': [[['materials/x/helmet_color_tga_1.vtex_c'], 'axe', 'body'], [[], null, null]], 'paint:art': [['axe']], 'paint:art:base': [['materials/x/helmet_color_tga_1.vtex_c']], 'paint:art:save': [['axe', 'body@helmet_color', 'data:image/png;base64,AAAA'], ['axe', 'body@helmet_color', null]],
  'icons:heroes': [[]], 'icons:hero': [['earthshaker']], 'icons:pictures': [[['earthshaker_fissure', 'earthshaker/earthshaker_arcana/earthshaker_fissure']], [[]]],
  'icons:set': [['earthshaker', 'earthshaker_fissure', 'earthshaker_fissure_alt_gold'], ['earthshaker', 'earthshaker_fissure', null]], 'icons:clear': [['earthshaker']],
  'map:state': [[]], 'map:install': [['towers', '17538', null], ['trees', null, 'winter']],
  'arcana:state': [[]], 'arcana:install': [['terrorblade-arcana', [255, 0, 128], 'mod'], ['techies-arcana', [1, 2, 3], 'recolor']],
  'misc:openLangFolder': [[]], 'misc:openCacheFolder': [[]], 'misc:openToolsFolder': [[], ['Compiler']],
  'misc:openExternal': [['https://dota2modmanager.com/docs/'], ['http://example.org'], [undefined]],
  'misc:cacheSize': [[]], 'misc:clearCache': [[]], 'misc:cacheList': [[]], 'misc:cacheRemove': [['huds/Big HUD.zip']], 'misc:runTool': [['Compiler']],
  'render3d:ready': [[]], 'render3d:prepare': [[]], 'render3d:open': [['axe', [{ slot: 'item:axe:weapon', stock: '1' }, { slot: 'item:axe:head', stock: '2', tryOn: { itemId: '3', effectId: '' } }]]], 'render3d:pose': [[1, { clip: 'idle', seconds: 2.5, turn: 0.3, width: 640, height: 640 }], [1, {}]], 'render3d:frame': [[1, { position: [0, 0, 100], angles: [10, 180, 0] }]], 'render3d:close': [[1]],
  'diag:export': [[]], 'diag:rendererError': [['TypeError: x is undefined']],
  'uninstall:plan': [[]], 'uninstall:run': [[{ revert: true, mods: false, data: false }], [{ revert: true, mods: true, data: true }], [null]], 'uninstall:done': [[true]], 'uninstall:cancel': [[]],
};

test('a call of every channel, as the window makes it, gets through', () => {
  assert.deepEqual(Object.keys(CHANNEL_ARGS).filter((c) => !VALID[c]), [], 'every channel has an example of a real call here');
  for (const [channel, calls] of Object.entries(VALID)) {
    for (const args of calls) assert.equal(checkArgs(channel, args), null, `${channel}(${JSON.stringify(args)})`);
  }
});

/* What a script in the page could try, and the gate refuses. */
const HOSTILE: [string, unknown[], RegExp][] = [
  ['grid:apply', [['winrate', '../../etc']], /one of/],
  ['grid:all', ['yes'], /true or false/],
  ['social:mark', ['dislike', 'hrdq', true], /one of/],
  ['badges:grant', ['verified', { nick: ['x'] }], /unexpected key/],
  ['badges:grant', ['verified', {}, 7], /whole number/],
  ['badges:grant', ['verified', {}, 1.5], /whole number/],
  ['badges:revoke', ['verified', {}], /exactly one/],
  ['badges:revoke', ['verified', { id: '123456789012345678', handle: 'x' }], /exactly one/],
  ['badges:setLevel', ['verified', 1, { authors: ['Name'] }], /one of/],
  ['badges:setLevel', ['reach', 5, { authors: ['Name'] }], /whole number/],
  ['badges:saveEvent', [{ id: 'verified', kind: 'award', name: 'X', tiers: [] }], /level names/],
  ['badges:saveEvent', [{ id: 'verified', kind: 'medal', name: 'X' }], /one of/],
  ['badges:claimEvent', ['Season 2'], /event id/],
  ['people:save', [{ links: [{ type: 'site', url: 'http://example.org/x' }] }], /https/],
  ['people:save', [{ links: [{ type: 'site', url: 'https://user@evil.example/' }] }], /https/],
  ['settings:set', ['dotaGamePath', 'C:\\Windows'], /may not set dotaGamePath/],
  ['settings:set', ['account', { id: '1', username: 'beta tester' }], /may not set account/],
  ['settings:set', ['schemaStamp', null], /may not set/],
  ['settings:set', ['__proto__', {}], /may not set/],
  ['settings:set', ['constructor', {}], /may not set/],
  ['settings:set', ['showAdult', 'yes'], /showAdult/],
  ['settings:set', ['modLabels', { 'path:C:\Windows': 'x' }], /label key/],
  ['settings:set', ['modLabels', { 'rec:1': 'x'.repeat(81) }], /label rec:1/],
  ['settings:set', ['modLabels', ['rec:1']], /an object/],
  ['settings:set', ['downloadProxy', 'ftp://proxy.example:21'], /адрес/],
  ['settings:testProxy', ['http://user:pass@proxy.example:8080'], /формате/],
  ['settings:set', ['uiLang', '../../etc'], /language code/],
  ['settings:set', ['favorites', 'all'], /list/],
  ['misc:openExternal', ['file:///C:/Windows/System32/calc.exe'], /http or https/],
  ['misc:openExternal', ['javascript:alert(1)'], /http or https/],
  ['misc:openExternal', ['ms-settings:'], /http or https/],
  ['misc:openExternal', ['\\\\server\\share\\run.exe'], /address/],
  ['misc:openToolsFolder', [{ toString: () => '../..' }], /string/],
  ['misc:runTool', [''], /string/],
  ['misc:cacheRemove', [{ key: '../x' }], /string/],
  ['mods:install', [{ categoryId: 'heroes', name: 'x', styleLabel: null, fileRef: 'a', preview: null, dest: 'C:\\' }], /unexpected key dest/],
  ['mods:install', [{ categoryId: 42, name: 'x' }], /categoryId/],
  ['mods:install', ['heroes'], /object/],
  ['mods:remove', [ID, 'extra'], /takes 1/],
  ['mods:remove', [42], /string/],
  ['mods:remove', [''], /string/],
  ['mods:removeMany', [Array.from({ length: 10001 }, () => ID)], /at most/],
  ['mods:importBuffers', [[{ name: 'x.vpk', data: 'not bytes' }]], /bytes/],
  ['mods:importBuffers', [Array.from({ length: 1001 }, () => ({ name: 'x', data: BYTES }))], /at most/],
  ['mods:importPaths', ['C:\\one.zip'], /list/],
  ['mods:move', [ID, 7], /number from -1 to 1/],
  ['mods:reorder', [ID, Number.NaN], /number/],
  ['ui:setZoom', [Infinity], /number/],
  ['arcana:install', ['techies-arcana', [255, 0, 0], 'everything'], /one of/],
  ['arcana:install', ['pudge-arcana', [255, 0, 0], 'mod'], /one of/],
  ['sounds:add', ['lion', 'Hero_Lion.Voodoo', 'loud', 1, new Uint8Array(4), ''], /one of/],
  ['sounds:add', ['lion', 'Hero_Lion.Voodoo', 'replace', 1, new Uint8Array(9 * 1024 * 1024), ''], /bytes/],
  ['map:install', ['roshan', 'a', 'b'], /one of/],
  ['map:install', ['trees', 'x'.repeat(41), null], /characters/],
  ['arcana:install', ['techies-arcana', [255, 0, 0, 9], 'mod'], /at most 3/],
  ['preview:frame', ['k', 'not bytes'], /bytes/],
  ['presets:export', [ID, { skip: [], author: 'me', note: '', path: 'C:\\' }], /unexpected key path/],
  ['uninstall:run', [{ revert: 'yes' }], /revert/],
  ['diag:rendererError', ['x'.repeat(4 * 1024 * 1024 + 1)], /string/],
  ['nonexistent:channel', [], /no argument check/],
];

test('what a script in the page could try is refused before any handler runs', () => {
  for (const [channel, args, why] of HOSTILE) {
    assert.match(String(checkArgs(channel, args)), why, `${channel}(${JSON.stringify(args).slice(0, 80)})`);
  }
});

test('the window may set the keys it has a control for, and no others', () => {
  const settingsFile = read('src/settings.ts');
  for (const key of Object.keys(WINDOW_SETTINGS)) assert.match(settingsFile, new RegExp(`\\b${key}:`), `${key} is a real setting`);
  const set = new Set<string>();
  for (const file of sourceFiles('renderer')) {
    for (const m of read(file).matchAll(/api\.settings\.set\(\s*'([^']+)'/g)) set.add(m[1]);
    // the Workshop's match options save through a helper (renderer/views/studio-options.ts)
    if (file.endsWith('studio-options.ts')) for (const m of read(file).matchAll(/\bsave\('([^']+)'/g)) set.add(m[1]);
  }
  assert.deepEqual([...set].sort(), Object.keys(WINDOW_SETTINGS).sort(), 'the list is exactly what the window sets');
});

test('no check throws, whatever it is handed', () => {
  const channels = Object.keys(CHANNEL_ARGS);
  fc.assert(fc.property(fc.constantFrom(...channels), fc.array(fc.anything({ withBigInt: true, withTypedArray: true, withMap: true }), { maxLength: 5 }), (channel, args) => {
    const out = checkArgs(channel, args);
    return out === null || typeof out === 'string';
  }), { numRuns: 3000 });
  const loop: Record<string, unknown> = {};
  loop.self = loop;
  assert.match(String(checkArgs('settings:set', ['panels', loop])), /JSON/);
  // fast-check found it: String() throws on an object whose toString is not a function
  assert.equal(checkArgs('settings:set', [{ toString: '' }]), 'settings:set argument 1: the window may not set [object Object]');
  assert.equal(checkArgs('settings:set', [Object.create(null)]), 'settings:set argument 1: the window may not set [object Object]');
  assert.match(String(checkArgs('fx:install', [' ', { a: 0n }])), /JSON/, 'a value JSON cannot write is refused, not thrown');
  assert.match(String(checkArgs('fx:install', [' ', loop])), /JSON/);
});

test('the browser is asked for two permissions at most, and only by the app\'s pages', () => {
  const guard = createIpcGuard({ pages: [PAGE], log: () => {} });
  let request: ((wc: unknown, p: string, cb: (ok: boolean) => void, d: unknown) => void) | null = null;
  let check: ((wc: unknown, p: string, o: string, d: unknown) => boolean) | null = null;
  guard.permissions({
    setPermissionRequestHandler: (fn: typeof request) => { request = fn; },
    setPermissionCheckHandler: (fn: typeof check) => { check = fn; },
  } as never);
  const ask = (permission: string, url: string) => {
    let answer: boolean | null = null;
    request!({ getURL: () => url }, permission, (ok) => { answer = ok; }, { requestingUrl: url });
    return answer;
  };
  assert.equal(ask('clipboard-sanitized-write', PAGE), true);
  assert.equal(ask('fullscreen', PAGE), true);
  for (const p of ['media', 'geolocation', 'notifications', 'openExternal', 'hid', 'serial', 'usb', 'clipboard-read']) {
    assert.equal(ask(p, PAGE), false, p);
  }
  assert.equal(ask('fullscreen', 'https://evil.example/'), false);
  assert.equal(check!({ getURL: () => PAGE }, 'clipboard-sanitized-write', 'file://', { requestingUrl: PAGE }), true);
  assert.equal(check!({ getURL: () => PAGE }, 'media', 'file://', { requestingUrl: PAGE }), false);
  assert.equal(check!(null, 'fullscreen', '', {}), false);
});

test('every web contents is locked: no webview, no new window, no page but the app\'s', () => {
  const guard = createIpcGuard({ pages: [PAGE], log: () => {} });
  const on = new Map<string, (e: { preventDefault: () => void }, url: string) => void>();
  let opener: (() => { action: string }) | null = null;
  guard.lock({ on: (ev: string, fn: never) => { on.set(ev, fn); }, setWindowOpenHandler: (fn: never) => { opener = fn; } } as never);
  const prevented = (event: string, url = '') => {
    let p = false;
    on.get(event)!({ preventDefault: () => { p = true; } }, url);
    return p;
  };
  assert.equal(prevented('will-attach-webview'), true);
  assert.equal(prevented('will-navigate', 'https://evil.example/'), true);
  assert.equal(prevented('will-navigate', 'file:///C:/Windows/'), true);
  assert.equal(prevented('will-navigate', PAGE), false, 'a reload of the app\'s page goes through');
  assert.deepEqual(opener!(), { action: 'deny' });
});

test('every window the app opens isolates its page and runs it in the sandbox', () => {
  let windows = 0;
  for (const file of sourceFiles('src')) {
    const text = read(file);
    for (const m of text.matchAll(/new BrowserWindow\(\{/g)) {
      windows++;
      const block = text.slice(m.index, text.indexOf('});', m.index));
      assert.match(block, /contextIsolation: true/, file);
      assert.match(block, /nodeIntegration: false/, file);
      assert.match(block, /sandbox: true/, file);
      assert.doesNotMatch(block, /webSecurity: false|webviewTag: true|allowRunningInsecureContent: true|nodeIntegrationInSubFrames: true/, file);
    }
  }
  assert.equal(windows, 3, 'the main window, the removal window and the hidden one that draws a catalog preview');
});

test('the guard is in place before any channel is registered or any window opened', () => {
  const main = read('src/main.ts');
  const start = main.indexOf('async function start()');
  const at = (s: string) => { const i = main.indexOf(s, start); assert.ok(i > 0, s); return i; };
  const installed = at('guardTheApp({ app, ipcMain, session,');
  assert.ok(installed < at('uninstallFlow('), 'before the removal window registers its channels');
  assert.ok(installed < at('registerIpc(ctx)'));
  assert.ok(installed < at('createMainWindow('));
});

test('put up whole, the guard wraps the channels, answers permissions and locks new web contents', () => {
  const calls: string[] = [];
  const fake = { handle: () => {}, on: () => {} };
  let created: ((e: unknown, c: unknown) => void) | null = null;
  const guard = guardTheApp({
    app: { isPackaged: true, on: (ev: string, fn: never) => { calls.push(ev); created = fn; } } as never,
    ipcMain: fake as never,
    session: { defaultSession: { setPermissionRequestHandler: () => calls.push('request'), setPermissionCheckHandler: () => calls.push('check') } } as never,
    appRoot: ROOT,
    devUrl: 'http://localhost:5173/',
    log: () => {},
  });
  assert.throws(() => (fake as unknown as { handle: (c: string, f: Handler) => void }).handle('nope', () => 1), /no argument check/);
  assert.deepEqual(calls, ['request', 'check', 'web-contents-created']);
  let locked = 0;
  created!({}, { on: () => { locked++; }, setWindowOpenHandler: () => { locked++; } });
  assert.equal(locked, 3);
  assert.equal(guard.refuse(top(PAGE)), null, 'a packaged app has the built page');
  assert.match(String(guard.refuse(top('http://localhost:5173/'))), /not the app's/, 'and never the dev server');
  assert.deepEqual(appPages({ appRoot: ROOT, isPackaged: false, devUrl: 'http://localhost:5173/' }), ['http://localhost:5173/', REMOVAL]);
});

test('a tool folder opens only when the library installed it, and the browser gets web addresses only', async () => {
  const toolsDir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-tools-'));
  const opened: string[] = [];
  const external: string[] = [];
  const channels = registerAgainst(() => registerMiscIpc({
    installer: { toolsDir, langFolder: () => toolsDir } as never,
    library: { list: () => [{ files: [{ root: 'tools', relPath: 'Compiler' }] }] } as never, modSounds: {} as never,
  }), { shell: { openPath: (p: string) => { opened.push(p); return Promise.resolve(''); }, openExternal: (u: string) => { external.push(u); } } });
  try {
    const open = channels.get('misc:openToolsFolder') as Handler;
    assert.deepEqual(await open({}, 'Compiler'), { ok: true });
    assert.equal(opened.pop(), path.join(toolsDir, 'Compiler'));
    for (const hostile of ['..', '../..', '..\\..\\Windows\\System32\\calc.exe', 'Compiler/../../x', 'Other']) {
      const r = await open({}, hostile);
      assert.ok(r.error, hostile);
    }
    assert.deepEqual(opened, [], 'nothing outside the installed tool was opened');
    assert.deepEqual(await open({}), { ok: true });
    assert.equal(opened.pop(), toolsDir);

    const ext = channels.get('misc:openExternal') as Handler;
    for (const url of ['https://dota2modmanager.com/', 'file:///C:/Windows/System32/calc.exe', 'javascript:alert(1)', 'HTTPS://EXAMPLE.ORG/x', 'not a url']) await ext({}, url);
    assert.deepEqual(external, ['https://dota2modmanager.com/', 'HTTPS://EXAMPLE.ORG/x']);
  } finally {
    fs.rmSync(toolsDir, { recursive: true, force: true });
  }
});

test('the objects the window sends fit their checks: every key it puts in one is a key the check knows', () => {
  /* On 2026-10-11 the removal window's OK button was refused by the gate: renderer/uninstall.js
     sends { revert, mods, data } and the check, written from the handler's type, knew only revert
     and mods. Nothing above caught it, because the examples were written the same way. So the keys
     are read from the code that sends them. */
  const removal = read('renderer/uninstall.js');
  const boxes = removal.slice(removal.indexOf('const boxes = () => ({'), removal.indexOf('});', removal.indexOf('const boxes = () => ({')));
  const keys = [...boxes.matchAll(/^\s*(\w+): !!/gm)].map((m) => m[1]);
  assert.deepEqual(keys.sort(), ['data', 'mods', 'revert'], 'the removal window still sends its boxes the way this reads them');
  assert.equal(checkArgs('uninstall:run', [Object.fromEntries(keys.map((k) => [k, true]))]), null);

  const install = read('renderer/views/catalog/install.ts');
  const sent = /window\.api\.mods\.install\(\{([^}]*)\}\)/.exec(install)?.[1] || '';
  const fields = sent.split(',').map((f) => f.trim().split(':')[0].trim()).filter(Boolean);
  assert.ok(fields.length >= 4, `read ${fields.join(', ')} from the install call`);
  assert.equal(checkArgs('mods:install', [Object.fromEntries(fields.map((k) => [k, k === 'categoryId' ? 'heroes' : 'x']))]), null, fields.join(', '));
});
