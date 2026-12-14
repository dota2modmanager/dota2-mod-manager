/* Each hero's own pedestal (src/hero-pedestals.ts): which one, the files that sew it on, the game's
 * hidden under it, the picker's list and pictures (src/pedestal-pictures.ts), and the two builds'
 * steps (src/schema-extras.ts). */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {
  cleanModel, defaultItem, hideInTable, itemPedestal, pedestalAsk, pedestalFiles, pedestalOfBlock, pedestalOptions, pedestals,
  previewPedestal, putOver, withBaseHidden, withoutPedestals, wornBlocks,
} from '../src/hero-pedestals.ts';
import { BASE_PEDESTAL, EMPTY_MODEL, PARTICLE_BASE } from '../src/loadout-pedestal.ts';
import { keepPicture, keptPicture } from '../src/pedestal-pictures.ts';
import { pedestalsInTable, safeModePedestals } from '../src/schema-extras.ts';
import { entryAt, entryPath } from '../src/vpk.ts';
import { heroModel, modelParticle } from './helpers/pedestal-fixture.ts';

const ARCANA = `"6996"
		{
			"name"		"Demon Eater"
			"prefab"		"wearable"
			"image_inventory"		"econ/items/sf/arcana"
			"used_by_heroes"
			{
				"npc_dota_hero_nevermore"		"1"
			}
			"visuals"
			{
				"asset_modifier"
				{
					"type"		"portrait_background_model"
					"asset"		"models/heroes/shadow_fiend/shadow_fiend_arcana_pedestal.vmdl"
					"style"		"0"
				}
				"asset_modifier"
				{
					"type"		"portrait_background_model"
					"asset"		"models/heroes/shadow_fiend/shadow_fiend_arcana_pedestal_2.vmdl"
					"style"		"1"
				}
				"asset_modifier"
				{
					"type"		"particle"
					"asset"		"a.vpcf"
					"modifier"		"b.vpcf"
				}
			}
		}`;
const FREE = `"100"
		{
			"name"		"Axe Default Head"
			"prefab"		"default_item"
			"used_by_heroes"
			{
				"npc_dota_hero_axe"		"1"
			}
		}`;
const table = (...blocks: string[]) => `"items_game"\n{\n\t"items"\n\t{\n\t\t${blocks.join('\n\t\t')}\n\t}\n}\n`;
const SF = 'models/heroes/shadow_fiend/shadow_fiend_arcana_pedestal.vmdl';
const ONE = 'models/heroes/pedestal/pedestal_1.vmdl';
const asked = (s: Record<string, unknown>) => ({ get: (k: string) => s[k] });

test('a pick brings its pedestal for its heroes, and the choice wins over it', () => {
  assert.equal(pedestalOfBlock(ARCANA), SF);
  const all = pedestals(new Map([['juggernaut', ONE]]), [ARCANA]);
  assert.equal(all.get('nevermore'), SF);
  assert.equal(all.get('juggernaut'), ONE);
  assert.equal(pedestals(new Map([['nevermore', ONE]]), [ARCANA]).get('nevermore'), ONE);
  assert.equal(pedestalOfBlock('"1" { "name" "x" }'), null);
  assert.equal(pedestalOfBlock('"1" { broken'), null);
});

test("an item of the game's table brings the pedestal of the style worn", () => {
  const text = table(ARCANA);
  assert.equal(itemPedestal(text, '6996', 0), SF);
  assert.equal(itemPedestal(text, '6996', 1), 'models/heroes/shadow_fiend/shadow_fiend_arcana_pedestal_2.vmdl');
  assert.equal(itemPedestal(text, '6996', 2), null);
  assert.equal(itemPedestal(text, '404', 0), null);
});

test('hiding the base puts the empty model in its place, visuals made when there are none', () => {
  const hidden = withBaseHidden(ARCANA);
  assert.ok(hidden.includes(EMPTY_MODEL));
  assert.ok(!hidden.includes(SF));
  assert.ok(hidden.includes('"particle"'));
  assert.equal(pedestalOfBlock(hidden), null);
  const bare = withBaseHidden('"100"\n\t\t{\n\t\t\t"name"\t\t"Axe Default Head"\n\t\t}');
  assert.ok(/"visuals"\s*\{\s*"asset_modifier"[^}]*invisiblebox/.test(bare), bare);
  assert.ok(!withoutPedestals(ARCANA).includes('portrait_background_model'));
});

test('only model paths are taken, and Settings is read as the person left it', () => {
  assert.equal(cleanModel('Models\\Heroes\\Pedestal\\Pedestal_1.vmdl_c'), ONE);
  assert.equal(cleanModel('models/../x.vmdl'), null);
  assert.equal(cleanModel('particles/x.vpcf'), null);
  assert.equal(cleanModel(3), null);
  const ask = pedestalAsk(asked({ heroPedestals: { Juggernaut: ONE, axe: 3, lina: 'x' }, heroPedestalHeights: { juggernaut: 100, lina: -5, axe: 'x' }, pedestalHideBase: true }));
  assert.deepEqual([...ask.chosen], [['juggernaut', ONE]]);
  assert.deepEqual([...ask.lifts], [['juggernaut', 64], ['lina', -5]]);
  assert.equal(ask.hideBase, true);
  assert.deepEqual(pedestalAsk(asked({})), { chosen: new Map(), lifts: new Map(), hideBase: false });
});

test("the options are the items' pedestals, each style its own, then the plain ones", () => {
  const paths = [`${ONE}_c`, `${BASE_PEDESTAL}_c`, 'models/heroes/pedestal/mesh/effigy_zeus_arcana.vmdl_c', `${SF}_c`, 'models/heroes/pedestal/pedestal_1.vmdl'];
  const o = pedestalOptions(table(ARCANA, FREE), paths);
  assert.deepEqual(o.map((p) => p.model), [SF, 'models/heroes/shadow_fiend/shadow_fiend_arcana_pedestal_2.vmdl', ONE]);
  assert.deepEqual(o.map((p) => p.name), ['Demon Eater', 'Demon Eater 2', 'pedestal 1']);
  assert.equal(o[0].itemId, '6996');
  assert.equal(o[0].image, 'econ/items/sf/arcana');
  assert.equal(o[2].itemId, null);
});

test("the hero's free item is the one every account wears", () => {
  assert.equal(defaultItem(table(ARCANA, FREE), 'axe')?.id, '100');
  assert.equal(defaultItem(table(ARCANA, FREE), 'lina'), null);
});

/** The game's files a pedestal is sewn from: two heroes' scripts and models, the particle, the empty model. */
function game(extra: Record<string, Buffer | null> = {}) {
  const files: Record<string, Buffer | null> = {
    'scripts/npc/heroes/npc_dota_hero_nevermore.txt': Buffer.from('"npc_dota_hero_nevermore"\n{\n\t"Model"\t\t"models/heroes/shadow_fiend/shadow_fiend.vmdl"\n}\n'),
    'scripts/npc/heroes/npc_dota_hero_axe.txt': Buffer.from('"npc_dota_hero_axe"\n{\n\t"Model"\t\t"models/heroes/axe/axe.vmdl"\n}\n'),
    'models/heroes/shadow_fiend/shadow_fiend.vmdl_c': heroModel(),
    'models/heroes/axe/axe.vmdl_c': heroModel(),
    [PARTICLE_BASE]: modelParticle(),
    [`${EMPTY_MODEL}_c`]: Buffer.from('nothing to draw'),
    ...extra,
  };
  return (p: string) => files[p] ?? null;
}
const paths = (e: { folder: string; name: string; ext: string }[]) => e.map(entryPath);

test("the files sew each hero's pedestal into its model, one particle a clip length, and hide the base when asked", () => {
  const lines: string[] = [];
  const all = new Map([['nevermore', SF], ['axe', ONE], ['lina', ONE]]);
  const made = pedestalFiles(all, new Map([['axe', 12]]), () => null, game(), true, (m) => lines.push(m));
  assert.deepEqual(made.heroes, ['nevermore', 'axe']);
  assert.deepEqual(paths(made.entries), [
    'particles/mm_pedestal/nevermore_shadow_fiend_arcana_pedestal_40.vpcf_c', 'models/heroes/shadow_fiend/shadow_fiend.vmdl_c',
    'particles/mm_pedestal/axe_pedestal_1_40.vpcf_c', 'models/heroes/axe/axe.vmdl_c', `${BASE_PEDESTAL}_c`,
  ]);
  assert.equal(made.entries.at(-1)!.data.toString(), 'nothing to draw');
  assert.ok(lines.some((l) => l.startsWith("pedestal: lina left on the game's own: ")), lines.join('\n'));
});

test('the model the picks leave is the one sewn, and a game short of a file says which', () => {
  const lines: string[] = [];
  const own = heroModel();
  let asked = '';
  pedestalFiles(new Map([['axe', ONE]]), new Map(), (p) => { asked = p; return own; }, game(), false, (m) => lines.push(m));
  assert.equal(asked, 'models/heroes/axe/axe.vmdl_c');
  const none = pedestalFiles(new Map([['axe', ONE]]), new Map(), () => null, game({ [PARTICLE_BASE]: null }), true, (m) => lines.push(m));
  assert.deepEqual(none.entries, [], 'no particle: nothing, not even the base hidden');
  assert.ok(lines.some((l) => l.includes('the pedestal is made from is not there')));
  const flat = pedestalFiles(new Map([['axe', ONE]]), new Map(), () => null, game({ 'models/heroes/axe/axe.vmdl_c': Buffer.from('x') }), false, (m) => lines.push(m));
  assert.deepEqual(flat.heroes, []);
  const noEmpty = pedestalFiles(new Map([['axe', ONE]]), new Map(), () => null, game({ [`${EMPTY_MODEL}_c`]: null }), true, (m) => lines.push(m));
  assert.equal(noEmpty.heroes.length, 1);
  assert.ok(lines.includes("pedestal: the empty model is not in the game, the game's pedestal stays"));
});

test('the sewn files go over the ones of the same path, first', () => {
  const out = putOver([entryAt('a/b.txt', Buffer.from('old')), entryAt('c/d.txt', Buffer.from('keep'))], [entryAt('A/B.txt', Buffer.from('new'))]);
  assert.deepEqual(out.map((e) => e.data.toString()), ['new', 'keep']);
});

test("in the table the base is hidden on the hero's own pick, else its free item, and the others lose theirs", () => {
  const text = table(ARCANA, FREE);
  const both = '"7000" { "used_by_heroes" { "npc_dota_hero_nevermore" "1" "npc_dota_hero_axe" "1" } "visuals" { "asset_modifier" { "type" "portrait_background_model" "asset" "models/x.vmdl" } } }';
  const list = hideInTable([{ id: '7000', block: both }, { id: '6996', block: ARCANA }], text, ['nevermore', 'axe']);
  assert.ok(!list[0].block.includes('portrait_background_model'), 'a shared item loses its pedestal');
  assert.ok(list[1].block.includes(EMPTY_MODEL) && !list[1].block.includes(SF), "the hero's own pick hides the base");
  assert.equal(list[2].id, '100');
  assert.equal(list[2].source, 'pedestal');
  assert.ok(list[2].block.includes(EMPTY_MODEL));
  assert.throws(() => hideInTable([], text, ['lina']), /lina has no free item/);
});

test('the preview stands the hero on the chosen, else the worn, else the showcase, unless hidden', () => {
  const ask = pedestalAsk(asked({ heroPedestals: { axe: ONE }, heroPedestalHeights: { axe: 6 } }));
  assert.deepEqual(previewPedestal(ask, 'npc_dota_hero_axe', () => SF, 'models/stage.vmdl'), { model: ONE, lift: 6 });
  assert.deepEqual(previewPedestal(ask, 'npc_dota_hero_nevermore', () => SF, 'models/stage.vmdl'), { model: SF, lift: 0 });
  assert.deepEqual(previewPedestal(ask, 'lina', () => null, 'models/stage.vmdl'), { model: 'models/stage.vmdl', lift: 0 });
  assert.deepEqual(previewPedestal(ask, 'lina', () => null, null), { model: BASE_PEDESTAL, lift: 0 });
  assert.deepEqual(previewPedestal({ ...ask, hideBase: true }, 'lina', () => null, 'models/stage.vmdl'), { model: null, lift: 0 });
});

test('a picture is kept for its model alone, and only a WebP', (t: TestContext) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-pedestal-pictures-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const webp = Buffer.from('RIFF\x10\0\0\0WEBPVP8 data', 'latin1');
  assert.equal(keptPicture(dir, ONE), null);
  keepPicture(dir, ONE, webp);
  assert.deepEqual(keptPicture(dir, ONE), webp);
  assert.equal(keptPicture(dir, 'models/heroes/pedestal/pedestal_1_large.vmdl'), null);
  assert.equal(keptPicture(dir, '../../x'), null);
  assert.throws(() => keepPicture(dir, '../../x.vmdl', webp), /not a model/);
  assert.throws(() => keepPicture(dir, ONE, Buffer.from('<html>')), /not a picture/);
});

test('with the table the pedestals are sewn over the build and the base hidden in it; with none asked or worn, the build is as it was', () => {
  const built = { list: [{ id: '6996', block: ARCANA, item: true, assets: [entryAt('models/heroes/shadow_fiend/shadow_fiend.vmdl_c', heroModel()), entryAt('x/y.txt', Buffer.from('y'))] }], beneath: [entryAt('a/b.txt', Buffer.from('b'))] };
  const out = pedestalsInTable(asked({}), built, table(ARCANA, FREE), game(), () => {});
  assert.deepEqual(paths(out.list[0].assets!), ['x/y.txt'], "the picks' copy of the model gives way to the sewn one");
  assert.deepEqual(paths(out.beneath), ['a/b.txt', 'particles/mm_pedestal/nevermore_shadow_fiend_arcana_pedestal_40.vpcf_c', 'models/heroes/shadow_fiend/shadow_fiend.vmdl_c']);
  assert.ok(out.list[0].block.includes(EMPTY_MODEL));
  const plain = { list: [{ id: '100', block: FREE, item: true }], beneath: [] };
  assert.equal(pedestalsInTable(asked({}), plain, table(FREE), game(), () => {}), plain);
  assert.deepEqual(wornBlocks([{ id: 1, block: 'a', item: true }, { id: 2, block: 'b' }]), ['a']);
});

test('without the table a chosen pedestal builds the pak by itself, and the base goes for all when asked', () => {
  const none = safeModePedestals(asked({}), game(), () => {});
  assert.equal(none.chosen, false);
  const entries = [entryAt('x/y.txt', Buffer.from('y'))];
  assert.equal(none.sew([], entries), entries);
  const some = safeModePedestals(asked({ heroPedestals: { axe: ONE }, pedestalHideBase: true }), game(), () => {});
  assert.equal(some.chosen, true);
  assert.deepEqual(paths(some.sew([], entries)), ['particles/mm_pedestal/axe_pedestal_1_40.vpcf_c', 'models/heroes/axe/axe.vmdl_c', `${BASE_PEDESTAL}_c`, 'x/y.txt']);
});
