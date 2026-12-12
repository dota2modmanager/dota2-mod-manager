/* The Match options' builds: the game's default cosmetics on everyone, the default ward and courier
 * (src/item-builder-everyone.ts, src/stock-props.ts, src/stock-files.ts), the budget that keeps the
 * table under the game's limit (src/everyone-budget.ts), and how they are put together
 * (src/schema-extras.ts). The tables are the Tauri build's own test tables, from stock_props.rs,
 * item_builder_everyone.rs and stock_files_tests.rs. */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

import { heroesInTable, stockOnEveryone, everyoneWearsByHero } from '../src/item-builder-everyone.ts';
import { stockCouriers, stockWards, visualsSlice } from '../src/stock-props.ts';
import { stockFiles } from '../src/stock-files.ts';
import { budgetStockPatches, EVERYONE_ENTRY_BUDGET, filterStockProps, heroesByRecency, STOCK_ENTRY_BUDGET, withinBudget } from '../src/everyone-budget.ts';
import { heroesOfTable, safeModeStock, stockLookInputs, tableExtras } from '../src/schema-extras.ts';
import { listItems, type SchemaPatch } from '../src/schema.ts';
import { entryAt, entryPath } from '../src/vpk.ts';

const fixture = (name: string) => fs.readFileSync(path.join(import.meta.dirname, 'fixtures', 'match-options', name), 'latin1').replace(/\r?\n/g, '\r\n');
const PROPS = fixture('stock-props.txt');
const EVERYONE = fixture('stock-everyone.txt');
const FILES = fixture('stock-files.txt');
const reader = (files: Record<string, string>) => (p: string) => (p in files ? Buffer.from(files[p]) : null);
const PROP_FILES = reader({
  'models/props_gameplay/default_ward.vmdl_c': 'DEFAULT-WARD',
  'models/props_gameplay/donkey.vmdl_c': 'DONKEY-RAD',
  'models/props_gameplay/donkey_dire.vmdl_c': 'DONKEY-DIRE',
  'models/props_gameplay/donkey_wings.vmdl_c': 'DONKEY-RAD-FLY',
  'models/props_gameplay/donkey_dire_wings.vmdl_c': 'DONKEY-DIRE-FLY',
});
const byPath = (p: SchemaPatch) => Object.fromEntries((p.assets ?? []).map((e) => [entryPath(e), e.data.toString()]));
const settings = (o: Record<string, unknown>) => ({ get: (k: string) => o[k] });
const trimmed = (s: string | null) => (s ?? '').trim();

test("stock on everyone puts each paid item under the hero's default model, and leaves the persona's and the box", () => {
  const read = reader({ 'models/heroes/axe/axe_weapon.vmdl_c': 'STOCK-AXE-WEAPON', 'models/heroes/lina/lina_head.vmdl_c': 'STOCK-LINA-HEAD' });
  const patches = stockOnEveryone(EVERYONE, read, ['axe']);
  assert.deepEqual(patches.map(([, p]) => p.id), ['200', '201']);
  for (const [hero, p] of patches) {
    assert.equal(hero, 'npc_dota_hero_axe');
    assert.equal(p.source, 'Axe Default Weapon: stock on everyone');
    assert.deepEqual(Object.values(byPath(p)), ['STOCK-AXE-WEAPON']);
  }
  assert.equal(entryPath(patches[0][1].assets![0]), 'models/items/axe/paid_one/paid_one.vmdl_c');
  assert.deepEqual(everyoneWearsByHero(EVERYONE, [], [], read, ['axe']), [], 'with no picks, nothing of mine to wear');
  // the world places the box too: dressed as the hero's weapon, it stood on the map
  const boxed = EVERYONE.replace('models/items/axe/paid_two/paid_two.vmdl', 'models/development/invisiblebox.vmdl');
  assert.deepEqual(stockOnEveryone(boxed, read, ['axe']).flatMap(([, p]) => p.assets!.map(entryPath)), ['models/items/axe/paid_one/paid_one.vmdl_c']);
  assert.deepEqual(heroesInTable(EVERYONE), ['axe', 'lina']);
  assert.equal(heroesOfTable({ text: EVERYONE }), heroesOfTable({ text: EVERYONE }), 'worked out once per table');
  assert.deepEqual(heroesOfTable(null), []);
});

test('the default ward covers every style of a paid one, and its visuals take the default’s', () => {
  const [p, ...rest] = stockWards(PROPS, PROP_FILES);
  assert.equal(rest.length, 0);
  assert.equal(p.id, '11384');
  assert.deepEqual(byPath(p), {
    'models/items/wards/paid/paid_s0.vmdl_c': 'DEFAULT-WARD',
    'models/items/wards/paid/paid_s1.vmdl_c': 'DEFAULT-WARD',
    'models/items/wards/paid/paid_s1_sentry.vmdl_c': 'DEFAULT-WARD',
  });
  for (const gone of ['entity_scale', 'particle_create', 'entity_healthbar_offset']) assert.ok(!p.block.includes(gone), gone);
  const def = listItems(PROPS).find((i) => i.id === '596')!;
  assert.equal(trimmed(visualsSlice(p.block, 0)), trimmed(visualsSlice(PROPS, def.start)));
});

test('the default courier takes each team’s donkey, a shared path stays radiant, and a courier with no visuals gets them', () => {
  const patches = stockCouriers(PROPS, PROP_FILES);
  assert.deepEqual(patches.map((p) => p.id), ['10200', '10024', '10019', '12148']);
  assert.deepEqual(byPath(patches[0]), {
    'models/items/courier/split/rad.vmdl_c': 'DONKEY-RAD',
    'models/items/courier/split/dire.vmdl_c': 'DONKEY-DIRE',
    'models/items/courier/split/rad_fly.vmdl_c': 'DONKEY-RAD-FLY',
    'models/items/courier/split/dire_fly.vmdl_c': 'DONKEY-DIRE-FLY',
  });
  assert.ok(!patches[0].block.includes('particle_create'));
  assert.deepEqual(byPath(patches[1]), { 'models/items/courier/shared/one.vmdl_c': 'DONKEY-RAD', 'models/items/courier/shared/one_fly.vmdl_c': 'DONKEY-RAD-FLY' });
  assert.deepEqual(patches[2].assets, [], "the donkey's own path is left, its skin still goes");
  assert.ok(!patches[2].block.includes('"skin"'));
  const def = listItems(PROPS).find((i) => i.id === '595')!;
  assert.equal(trimmed(visualsSlice(patches[3].block, 0)), trimmed(visualsSlice(PROPS, def.start)));
});

test('a default model the game lacks makes no ward or courier at all', () => {
  assert.deepEqual(stockWards(PROPS, () => null), []);
  assert.deepEqual(stockCouriers(PROPS, () => null), []);
  assert.deepEqual(stockCouriers(PROPS, (p) => (p === 'models/props_gameplay/donkey_dire_wings.vmdl_c' ? null : PROP_FILES(p))), []);
});

const FILE_READS = reader({ 'particles/dev/empty_particle.vpcf_c': 'EMPTY', 'particles/units/heroes/hero_axe/axe_glow.vpcf_c': 'GLOW', 'particles/models/heroes/axe/blade.vsnap_c': 'SNAP' });
const files = (heroes: string[], taken: string[] = []) => Object.fromEntries(stockFiles(FILES, FILE_READS, heroes, new Set(taken)).entries.map((e) => [entryPath(e), e.data.toString()]));

test("without the table a paid item's effects go, its swaps take the defaults, and the game's own paths stay", () => {
  const got = files(['axe']);
  assert.equal(got['particles/econ/items/axe/paid_flame.vpcf_c'], 'EMPTY');
  assert.equal(got['particles/units/heroes/hero_axe/axe_glow_workshop.vpcf_c'], 'GLOW');
  assert.equal(got['particles/models/items/axe/paid_blade.vsnap_c'], 'SNAP');
  assert.ok(!('particles/units/heroes/hero_axe/axe_glow.vpcf_c' in got), "the default weapon's glow");
  assert.ok(!('particles/error/null.vpcf_c' in got), 'null is every item’s');
  assert.ok(!files(['axe'], ['particles/econ/items/axe/paid_flame.vpcf_c'])['particles/econ/items/axe/paid_flame.vpcf_c'], 'what the picks fill');
  const lina = files(['lina']);
  assert.equal(lina['particles/econ/items/lina/hair_fire.vpcf_c'], 'EMPTY');
  assert.ok(!Object.keys(lina).some((p) => p.includes('/axe/')));
  assert.deepEqual(files([]), {});
});

const patch = (id: string, paths: string[]): SchemaPatch => ({ id, block: '', assets: paths.map((p) => entryAt(p, Buffer.alloc(0))) });
const hero = (h: string, id: string, paths: string[]): [string, SchemaPatch] => [`npc_dota_hero_${h}`, patch(id, paths)];
const ids = (b: { patches: SchemaPatch[] }) => b.patches.map((p) => p.id);

test('heroes come last picked first, without switched-off picks', () => {
  assert.deepEqual(heroesByRecency([
    { slot: 'item:axe:weapon', installedAt: 10 }, { slot: 'item:skywrath_mage:head', installedAt: 30 }, { slot: 'item:axe:armor', installedAt: 50 },
    { slot: 'item:pudge:weapon', installedAt: 99, enabled: false }, { slot: 'hud', installedAt: 100 }, { slot: 'item:lina:head' },
  ]), ['axe', 'skywrath_mage', 'lina']);
});

test('a hero goes in whole or not at all, in the order asked, and paths already in cost nothing', () => {
  const roomy = withinBudget([hero('axe', '1', ['a/1']), hero('lina', '2', ['l/1'])], [], [], ['lina', 'axe'], 100);
  assert.deepEqual([ids(roomy), roomy.left], [['2', '1'], []]);
  const all = [hero('axe', '1', ['a/1', 'a/2']), hero('lina', '2', ['l/1']), hero('axe', '3', ['a/3']), hero('pudge', '4', ['p/1'])];
  const tight = withinBudget(all, [patch('own', ['own/1'])], [], ['lina', 'axe', 'pudge'], 5);
  assert.deepEqual([ids(tight), tight.left], [['2', '4'], ['axe']]);
  const free = withinBudget([hero('axe', '1', ['Own/1', 'under/b'])], [patch('own', ['own/1'])], [entryAt('under/b', Buffer.alloc(0))], [], 3);
  assert.deepEqual(ids(free), ['1']);
  const unnamed = withinBudget([hero('pudge', '1', ['p']), hero('axe', '2', ['a']), hero('lina', '3', ['l'])], [], [], ['lina'], 3);
  assert.deepEqual([ids(unnamed), unnamed.left], [['3', '1'], ['axe']], 'the unnamed go last, in the table’s order');
  assert.ok(STOCK_ENTRY_BUDGET > EVERYONE_ENTRY_BUDGET);
});

test('the stock look yields to what is already in, and wards and couriers keep their visuals-only patches', () => {
  const own = [patch('pick', ['pick/1']), patch('ev', ['ev/1', 'ev/2'])];
  const all = [hero('pudge', '30', ['s/p1']), hero('axe', '10', ['s/a1', 's/a2']), hero('lina', '20', ['s/l1', 's/l2']), hero('sven', 'pick', ['x']), hero('zeus', '40', ['ev/1'])];
  const b = budgetStockPatches(all, own, [], ['axe', 'lina', 'pudge'], 7);
  assert.deepEqual([ids(b), b.left], [['10', '30'], ['lina']]);
  const f = filterStockProps([patch('w', ['m/1', 'pick/1']), patch('c', ['m/1']), patch('pick', ['y'])], 1, own, []);
  assert.deepEqual(f.kept.map((p) => [p.id, p.assets!.map(entryPath)]), [['w', ['m/1']], ['c', []]]);
  assert.deepEqual([f.wards, f.couriers], [1, 1]);
});

test('a plan with "everyone else in stock looks" leaves only the planned heroes out of the stock look', () => {
  assert.deepEqual(stockLookInputs(settings({ stockLookOn: true, stockLookExcluded: ['axe', 3] })), { on: true, excluded: new Set(['axe']) });
  const plan = { matchMode: true, matchPlanned: true, matchPlanStockOthers: true, matchPlanHeroes: ['luna'], stockLookExcluded: ['axe'] };
  assert.deepEqual(stockLookInputs(settings(plan)), { on: true, excluded: new Set(['luna']) });
  assert.equal(stockLookInputs(settings({ ...plan, matchPlanStockOthers: false })).on, false);
  assert.equal(stockLookInputs(settings({ ...plan, matchMode: false })).on, false);
});

test('the table carries the picks, then the stock look and the props, and says whom it left out', () => {
  const read = (p: string) => PROP_FILES(p) ?? (p === 'models/heroes/axe/axe_weapon.vmdl_c' ? Buffer.from('AXE') : null);
  const log: string[] = [];
  const text = EVERYONE;
  const off = tableExtras({ settings: settings({}), records: [], text, own: [patch('own', ['o'])], beneath: [], read, log: (m) => log.push(m) });
  assert.deepEqual([off.list.map((p) => p.id), off.everyoneLeft, off.stockLeft], [['own'], null, null]);
  const on = tableExtras({ settings: settings({ stockLookOn: true, stockLookExcluded: ['lina'], everyoneWearsMine: true, everyoneExcluded: ['axe'] }),
    records: [{ slot: 'item:axe:weapon' }], text, own: [], beneath: [], read, log: (m) => log.push(m) });
  assert.deepEqual([on.list.map((p) => p.id), on.everyoneLeft, on.stockLeft], [['200', '201'], [], []]);
  const props = tableExtras({ settings: settings({ stockWards: true, stockCouriers: true }), records: [], text: PROPS, own: [], beneath: [], read, log: (m) => log.push(m) });
  assert.deepEqual(props.list.map((p) => p.id), ['11384', '10200', '10024', '10019', '12148']);
  assert.ok(log.some((l) => l.startsWith('schema: default props added 1 ward(s), 4 courier(s)')));
});

test('without the table the stock look is files for the picks’ pak, and nothing when it is off', () => {
  assert.equal(safeModeStock(settings({}), () => FILES, FILE_READS, () => {}), null);
  const log: string[] = [];
  const more = safeModeStock(settings({ stockLookOn: true, stockLookExcluded: ['lina'] }), () => FILES, FILE_READS, (m) => log.push(m))!;
  const paths = more(new Set()).map(entryPath);
  assert.ok(paths.includes('particles/econ/items/axe/paid_flame.vpcf_c'));
  assert.ok(!paths.some((p) => p.includes('lina')));
  assert.ok(log[0].startsWith('item files: default cosmetics on 1 heroes'));
});
