/* The main menu's panel switches (src/menu-panels.ts, src/menu-panels-service.ts), on layouts with
 * the shape the game's have: a right column of two tiles, an event whose tile names its background,
 * and that background with its art and its block of buttons. Ported from main's menu_panels_tests.rs. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Installer } from '../src/installer.ts';
import { Library } from '../src/library.ts';
import { buildVpk, entryAt, entryPath, openVpkIndex } from '../src/vpk.ts';
import { readKv3, type Kv3Node } from '../src/kv3.ts';
import { resourceBlock } from '../src/resource.ts';
import { LAYOUTS, children, panels, rewrite } from '../src/menu-background.ts';
import { ART, BLOCK, MENU_FILES, localized, menuEntries, menuItems, withColumn, type Read } from '../src/menu-panels.ts';
import { createMenuPanels } from '../src/menu-panels-service.ts';
import { createBackgroundFit } from '../src/background-fit-service.ts';
import { at, GAME_LAYOUTS, layout, panel } from './helpers/menu-layouts.ts';

const EVENT = 'DOTADashboardBackgroundCrownfall';
const CELL = 'panorama/layout/front_page_cell_crownfall.vxml_c';
const NEWS = 'panorama/layout/front_page_cell_news.vxml_c';
const EVENT_LAYOUT = 'panorama/layout/events/crownfall/background_crownfall.vxml_c';
const contents = (extra: string[] = []) => layout(panel('DOTAFrontpageContents', [
  panel('CustomLayoutPanel', [at('id', 'Crownfall'), at('layout', 's2r://panorama/layout/front_page_cell_crownfall.vxml')]),
  panel('CustomLayoutPanel', [at('layout', 's2r://panorama/layout/front_page_cell_news.vxml')]),
  ...extra.map((id) => panel('Label', [at('id', id)])),
]));
const home = layout(panel('DOTAHomePage', [panel('Panel', [at('id', 'Greeting')]), panel('Panel', [at('id', 'TodayPages'), panel('DOTAFrontpageContents')])]));

const GAME = new Map<string, Buffer>([
  [MENU_FILES.CONTENTS, contents()],
  [CELL, layout(panel('Panel', [panel('Label', [at('text', '#DOTA_Crownfall_Act')]), panel('Label', [at('text', '#DOTA_Crownfall_Title')])]))],
  [NEWS, layout(panel('Panel', [panel('Label', [at('text', '#news_count')]), panel('Label', [at('text', '#news_head')])]))],
  [LAYOUTS.dashboard, layout(panel('DOTADashboard', [panel('DOTADashboardBackgroundManager', [at('override-background', EVENT)])]))],
  [LAYOUTS.manager, layout(panel('DOTADashboardBackgroundManager'))],
  [LAYOUTS.lastMatch, GAME_LAYOUTS.get(LAYOUTS.lastMatch)!],
  [EVENT_LAYOUT, layout(panel(EVENT, [panel('Panel', [at('class', 'ActContainer Wide')]), panel('Panel', [at('class', 'ActUIContainer')])]))],
  [MENU_FILES.HOME, home],
  ['resource/localization/dota_english.txt', Buffer.from('"lang"\n{\n\t"Tokens"\n\t{\n\t\t"news_count"\t"{d:count} new"\n\t\t"news_head"\t"News"\n\t}\n}\n')],
  ['resource/localization/crownfall_english.txt', Buffer.from('\t\t"DOTA_Crownfall_Title"\t"Crownfall"\n\t\t"DOTA_Crownfall_Act"\t"Act IV"\n')],
]);
const TABLE = [...GAME].filter(([p]) => p.endsWith('.txt')).map(([, d]) => d.toString()).join('\n');
const readOf = (m: Map<string, Buffer>): Read => (p) => m.get(p) ?? null;
const tree = (b: Buffer): Kv3Node => readKv3(resourceBlock(b, 'LaCo').data).root;
/** Every value of attribute `name` in a layout. */
function values(b: Buffer, name: string): string[] {
  const out: string[] = [];
  const walk = (n: Kv3Node) => {
    if (n.kind === 'object') {
      const e = n.members.get('eType'); const nm = n.members.get('name'); const c = n.members.get('child');
      if (e?.kind === 'string' && e.value === 'PANEL_ATTRIBUTE' && nm?.kind === 'string' && nm.value === name && c?.kind === 'object') {
        const v = c.members.get('name');
        if (v?.kind === 'string') out.push(v.value);
      }
      n.members.forEach(walk);
    } else if (n.kind === 'array') n.items.forEach(walk);
  };
  walk(tree(b));
  return out;
}

test('a token is found whatever its case', () => {
  const table = '"lang"\n{\n\t"Tokens"\n\t{\n\t\t"DOTA_Trove_Title"\t\t"Trove of Terror"\n\t}\n}\n';
  assert.equal(localized(table, '#dota_trove_title'), 'Trove of Terror');
  assert.equal(localized(table, '#DOTA_Trove'), null);
});

test('the game\'s menu gives its tiles with their words, and the event its two switches', () => {
  assert.deepEqual(menuItems(readOf(GAME), TABLE), [
    { key: ART, kind: 'art', title: '' },
    { key: BLOCK, kind: 'block', title: '' },
    { key: 'tile:Crownfall', kind: 'tile', title: 'Crownfall' },
    // no title string: the first words whole without the game's values
    { key: 'tile:front_page_cell_news', kind: 'tile', title: 'News' },
  ]);
  // a game without the column has nothing to hide
  assert.deepEqual(menuItems(() => null, TABLE), []);
});

test('the pak comes out with each of them off, and with nothing off over the game\'s own there is nothing to change', () => {
  const read = readOf(GAME);
  const find = (b: ReturnType<typeof menuEntries>, p: string) => b.entries.find((e) => entryPath(e) === p)?.data as Buffer | undefined;
  assert.deepEqual(menuEntries(read, read, TABLE, [], null).entries, []);

  const all = menuEntries(read, read, TABLE, [ART, BLOCK, 'tile:Crownfall', 'tile:front_page_cell_news'], 'd2mm/x.webm');
  assert.deepEqual(all.skipped, []);
  assert.equal(values(find(all, MENU_FILES.CONTENTS)!, 'style').length, 2);
  // both of the event's off with a movie behind the menu: the movie's background is forced
  for (const f of [LAYOUTS.dashboard, LAYOUTS.manager]) assert.deepEqual(values(find(all, f)!, 'override-background'), [MENU_FILES.MOVIE_BACKGROUND]);
  assert.equal(find(all, EVENT_LAYOUT), undefined);

  // the art off and the block on: the event's background, with the movie in its layout under the block
  const art = menuEntries(read, read, TABLE, [ART], 'd2mm/x.webm');
  assert.equal(find(art, LAYOUTS.dashboard), undefined, 'the game\'s already forces the event\'s');
  assert.equal(find(art, LAYOUTS.manager), undefined, 'the game\'s manager forces nothing of its own');
  const ev = find(art, EVENT_LAYOUT)!;
  assert.ok(values(ev, 'src').includes('s2r://d2mm/x.webm'));
  assert.deepEqual(values(ev, 'style').filter((st) => st.includes('collapse')), ['visibility: collapse;']);

  // nothing of one's own behind the menu: the event's, with both of its parts collapsed
  const bare = menuEntries(read, read, TABLE, [ART, BLOCK], null);
  assert.equal(values(find(bare, EVENT_LAYOUT)!, 'style').length, 2);
  assert.ok(!values(find(bare, EVENT_LAYOUT)!, 'src').length);

  // a mod's copy that cannot be read is left as it is
  const broken = menuEntries(read, (p) => (p === MENU_FILES.CONTENTS ? Buffer.from('junk') : read(p)), TABLE, ['tile:Crownfall'], null);
  assert.deepEqual(broken.skipped, [MENU_FILES.CONTENTS]);
});

test('a mod whose home page lost the column gets it back, the rest of its page kept', () => {
  const bareHome = rewrite(home, (kv) => {
    const page = panels(kv.root, 'DOTAHomePage')[0];
    const list = children(page);
    list.splice(1, 1);
  });
  assert.equal(panels(tree(bareHome), 'DOTAFrontpageContents').length, 0);
  const back = withColumn(bareHome, home)!;
  assert.equal(panels(tree(back), 'DOTAFrontpageContents').length, 1);
  assert.deepEqual(values(back, 'id'), ['Greeting', 'TodayPages']);
  assert.equal(withColumn(home, home), null, 'it has one already');
  // a mod's home with the column in it keeps a home page of its own: nothing hidden still writes it
  const read = readOf(GAME);
  const built = menuEntries(read, (p) => (p === MENU_FILES.HOME ? bareHome : read(p)), TABLE, [], null);
  assert.deepEqual(built.entries.map((e) => entryPath(e)), [MENU_FILES.HOME]);
});

function stand(t: TestContext) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-menupanels-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const game = path.join(dir, 'game');
  const lang = path.join(game, 'dota_russian');
  fs.mkdirSync(lang, { recursive: true });
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk([...GAME].map(([p, d]) => entryAt(p, d))));
  const installer = new Installer({ userDataDir: path.join(dir, 'userdata'), getGamePath: () => game, getLangSuffix: () => 'russian', onProgress: () => {} });
  const library = new Library(path.join(dir, 'userdata'));
  const lines: string[] = [];
  let gamePath: string | null = game;
  const svc = createMenuPanels({ gamePath: () => gamePath, installer, library, lang: () => 'en', log: (m) => lines.push(m) });
  const mod = (slot: string, files: Map<string, Buffer>) => {
    fs.writeFileSync(path.join(lang, `${slot}_dir.vpk`), buildVpk([...files].map(([p, d]) => entryAt(p, d))));
    return library.add({ name: slot, categoryId: 'interface', fileRef: slot, files: [{ root: 'lang', relPath: `${slot}_dir.vpk` }] } as never);
  };
  const pakOf = (rec: { files: { relPath: string }[] }) => openVpkIndex(installer.langFileOnDisk(rec.files[0].relPath));
  return { game, installer, library, svc, mod, pakOf, lines, noGame: () => { gamePath = null; } };
}

test('the service lists what is shown, builds over a mod\'s copy before that mod, and the record goes with nothing hidden', (t) => {
  const s = stand(t);
  assert.deepEqual(s.svc.state().items.map((i) => [i.key, i.shown]), [[ART, true], [BLOCK, true], ['tile:Crownfall', true], ['tile:front_page_cell_news', true]]);
  assert.equal(s.svc.state().installed, false);
  assert.equal(s.svc.install([]), null, 'nothing to change: no record');

  // a mod of the column: the pak starts from its copy and goes before it
  const theirs = s.mod('pak40', new Map([[MENU_FILES.CONTENTS, contents(['ModBanner'])]]));
  const rec = s.svc.install(['tile:Crownfall'])!;
  assert.deepEqual(rec.generated, { menuPanels: ['tile:Crownfall'] });
  assert.ok(s.installer.slotNumber(rec)! < s.installer.slotNumber(s.library.find(theirs.id)!)!, 'the first copy of a file wins');
  const column = s.pakOf(rec).read(MENU_FILES.CONTENTS)!;
  assert.ok(values(column, 'id').includes('ModBanner'), 'the mod\'s copy, not the game\'s');
  assert.equal(values(column, 'style').length, 1);
  assert.deepEqual(s.svc.state().items.find((i) => i.key === 'tile:Crownfall')?.shown, false);
  assert.equal(s.svc.state().installed, true);

  // the same pick again is the same pak; another swaps it in the same record
  const files = rec.files;
  assert.deepEqual(s.svc.install(['tile:Crownfall'])!.files, files);
  const again = s.svc.install([ART])!;
  assert.equal(again.id, rec.id);
  assert.ok(s.pakOf(again).read(EVENT_LAYOUT));
  assert.equal(s.library.list().filter((r) => r.generated).length, 1);

  // after a Dota update, built again by id; then nothing hidden takes it away
  assert.deepEqual(s.svc.rebuild(['someone']), []);
  assert.deepEqual(s.svc.rebuild([rec.id]), [rec.id]);
  assert.equal(s.svc.install([]), null);
  assert.equal(s.library.list().filter((r) => r.generated).length, 0);
  assert.equal(s.svc.refresh(), false, 'no record: nothing to build');
});

test('a movie behind the menu hides the event\'s parts until the player picks, a failed rebuild is told, and no game folder is an error', (t) => {
  const s = stand(t);
  const own = s.mod('pak05', new Map([[LAYOUTS.manager, GAME.get(LAYOUTS.manager)!]]));
  s.library.update(own.id, { generated: { background: 'own.webm' } } as never);
  assert.deepEqual(s.svc.state().items.filter((i) => !i.shown).map((i) => i.key), [ART, BLOCK]);
  const rec = s.svc.install([ART, BLOCK])!;
  // the player's own movie is behind the menu: the menu shows it
  assert.deepEqual(values(s.pakOf(rec).read(LAYOUTS.dashboard)!, 'override-background'), [MENU_FILES.MOVIE_BACKGROUND]);

  const gone = t.mock.method(s.installer, 'langFolder', () => { throw new Error('gone'); });
  assert.equal(s.svc.refresh(), false);
  assert.deepEqual(s.lines, ['menu panels: could not build again: gone']);
  gone.mock.restore();

  s.noGame();
  assert.equal(s.svc.refresh(), false);
  assert.throws(() => s.svc.state(), /папка игры|game folder/i);
});

test('the background\'s pass is followed by the panels\' rebuild, even when it fails', () => {
  let after = 0;
  const fit = createBackgroundFit({
    installer: { masterIsOff: () => false } as never, library: { list: () => [] } as never,
    settings: { get: () => path.join(os.tmpdir(), 'd2mm-no-game-here') } as never, steamBusy: () => null,
    diag: () => {}, after: () => { after++; },
  });
  fit.sync();
  assert.equal(after, 1);
});

test('a catalog background keeps its movie through every later pass, with the panels\' pak over it', (t) => {
  const s = stand(t);
  const doll = s.mod('pak40', new Map([
    [LAYOUTS.manager, layout(panel('DOTADashboardBackgroundManager', [at('override-background', MENU_FILES.MOVIE_BACKGROUND)]))],
    ['videos/doll.webm', Buffer.from('a webm')],
  ]));
  const fit = createBackgroundFit({
    installer: s.installer, library: s.library, settings: { get: () => s.game } as never, steamBusy: () => null, diag: (m) => s.lines.push(m), after: () => s.svc.refresh(),
  });
  const ofKind = (key: string) => s.library.list().find((r) => (r.generated as Record<string, unknown> | undefined)?.[key] !== undefined);
  assert.equal(fit.sync(), true);

  // each pick of the window, then what installing or removing any other mod does: a pass
  for (const hidden of [[ART], [ART, BLOCK]]) {
    s.svc.install(hidden);
    for (let pass = 0; pass < 3; pass++) {
      assert.equal(fit.sync(), false, `nothing to change on pass ${pass} with ${hidden.join(', ')} off`);
      assert.deepEqual(ofKind('backgroundFit')?.generated, { backgroundFit: doll.id }, 'the fitted pak stays');
    }
    const [panelsRec, fitRec] = [ofKind('menuPanels')!, ofKind('backgroundFit')!];
    const order = [panelsRec, fitRec, s.library.find(doll.id)!].map((r) => s.installer.slotNumber(r)!);
    assert.deepEqual(order, [...order].sort((a, b) => a - b), 'the panels, the fitted pak, the mod');
    // the movie is in the layout the menu is told to show
    const shown = hidden.includes(BLOCK) ? s.pakOf(fitRec).read(LAYOUTS.lastMatch)! : s.pakOf(panelsRec).read(EVENT_LAYOUT)!;
    assert.ok(values(shown, 'src').includes('s2r://videos/doll.webm'), 'the movie is still behind the menu');
  }
  assert.deepEqual(s.lines.filter((l) => l.includes('could not')), []);
});
