/* The items inside a hero pack, each switched on or off as one (src/mod-parts.ts, from main's
 * install/mod_parts.rs), on a made-up hero in the game's shape: a stock head and weapon, a paid head
 * sewn into the body, a paid weapon at the stock weapon's path, a paid item whose ability effect the
 * pack carries at the game's path, and an empty box at a slot of its own. */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { heroFolder, isBodyModel, partsOf, trimPack, setModParts, modParts, partsStash, sweepPartsStash, forgetParts } from '../src/mod-parts.ts';
import { materialsDrawn, withoutMaterials } from '../src/model-parts.ts';
import { keyValuesWithMoreParticles, keyValuesWithoutParticles, keyValueParticles } from '../src/model-particles.ts';
import { buildVpk, entryAt } from '../src/vpk-write.ts';
import { entryPath, readVpkEntries, type VpkIndex } from '../src/vpk-read.ts';
import { modelParticleEntries } from '../src/model-particles.ts';
import { encodeKv3, resource, rerl, type V } from './helpers/kv3-build.ts';
import type { LibRecord } from '../src/types.ts';

const call = (m: string): [string, V][] => [['m_material', { str: m }]];
const list = (fx: string[]) => `{\n\tparticle_cfg_list = \n\t[\n${fx.map((p) => `\t\t{\n\t\t\tname = resource:"${p}"\n\t\t\tconfig = "ambient"\n\t\t},\n`).join('')}\t]\n}\n`;
/** A model whose one mesh is its DATA block, drawing these materials, with these particles in its key values. */
const model = (mats: string[], fx: string[] = []) => resource([
  ['RERL', rerl(fx)],
  ['DATA', encodeKv3({ obj: [
    ['m_sceneObjects', { objs: [[['m_drawCalls', { objs: mats.map(call) }]]] }],
    ['m_modelInfo', { obj: [['m_keyValueText', { str: list(fx) }]] }],
  ] })],
]);
const ARCANA = 'materials/models/items/zeus/arcana/zeus_arcana_body.vmat';
const AURA = 'particles/econ/items/zeus/storm/storm_aura.vpcf';

const BODY = 'materials/models/heroes/zeus/zeus_body.vmat';
const HEAD = 'materials/models/items/zeus/storm_head/storm_head.vmat';
const SWORD = 'materials/models/items/zeus/storm_sword/storm_sword.vmat';
const STOCK_HEAD = 'materials/models/heroes/zeus/zeus_head.vmat';
const STOCK_SWORD = 'materials/models/heroes/zeus/zeus_sword.vmat';
const OWN = 'materials/models/authors/thing/thing.vmat';

const item = (id: string, name: string, slot: string, mdl: string, prefab = 'wearable', visuals = '') => `
		"${id}"
		{
			"name"		"${name}"
			"prefab"		"${prefab}"
			"item_slot"		"${slot}"
			"model_player"		"${mdl}"
			"used_by_heroes"
			{
				"npc_dota_hero_zeus"		"1"
			}${visuals}
		}`;
const TABLE = `"items_game"
{
	"items"
	{${item('1', 'Zeus Head', 'head', 'models/heroes/zeus/zeus_head.vmdl', 'default_item')}${item('2', 'Zeus Sword', 'weapon', 'models/heroes/zeus/zeus_sword.vmdl', 'default_item')}${item('3', 'Zeus Cape', 'back', 'models/heroes/zeus/zeus_cape.vmdl', 'default_item')}${item('10', 'Storm Head', 'head', 'models/items/zeus/storm_head.vmdl')}${item('11', 'Storm Sword', 'weapon', 'models/items/zeus/storm_sword.vmdl')}${item('12', 'Storm Bolt', 'arms', '', 'wearable', `
			"visuals"
			{
				"asset_modifier"
				{
					"type"		"particle"
					"asset"		"particles/units/heroes/hero_zuus/zuus_bolt.vpcf"
					"modifier"		"particles/econ/items/zeus/storm/storm_bolt.vpcf"
				}
			}`)}${item('13', 'Storm Aura', 'misc', '', 'wearable', `
			"visuals"
			{
				"asset_modifier"
				{
					"type"		"particle_create"
					"modifier"		"${AURA}"
				}
			}`)}${item('14', 'Thundergod Arcana', 'hero_base', 'models/items/zeus/arcana/zeus_arcana.vmdl')}
	}
}
`;

const BOLT = Buffer.from('the item bolt');
const GAME: Record<string, Buffer> = {
  'models/heroes/zeus/zeus.vmdl_c': model([BODY]),
  'models/items/zeus/arcana/zeus_arcana.vmdl_c': model([]),
  'models/heroes/zeus/zeus_head.vmdl_c': model([STOCK_HEAD]),
  'models/heroes/zeus/zeus_sword.vmdl_c': model([STOCK_SWORD]),
  'models/heroes/zeus/zeus_cape.vmdl_c': model(['materials/models/heroes/zeus/zeus_cape.vmat']),
  'models/items/zeus/storm_head.vmdl_c': model([HEAD]),
  'models/items/zeus/storm_sword.vmdl_c': model([SWORD]),
  'particles/units/heroes/hero_zuus/zuus_bolt.vpcf_c': Buffer.from('the game bolt'),
  'particles/econ/items/zeus/storm/storm_bolt.vpcf_c': BOLT,
};
const pak01: VpkIndex = { size: 0, has: (p) => p in GAME, read: (p) => GAME[p] ?? null, paths: () => Object.keys(GAME) };

/** The pack: the body drawn as the arcana's with the storm head sewn in and the aura listed on it,
 *  the storm sword at the stock sword's path with a piece of the author's own, the item's bolt at
 *  the game's path, and the cape slot emptied. */
const PACK = () => [
  entryAt('models/heroes/zeus/zeus.vmdl_c', model([BODY, HEAD, ARCANA], [AURA])),
  entryAt('models/heroes/zeus/zeus_sword.vmdl_c', model([SWORD, OWN])),
  entryAt('particles/units/heroes/hero_zuus/zuus_bolt.vpcf_c', BOLT),
  entryAt('models/heroes/zeus/zeus_cape.vmdl_c', model([])),
];

test("a body is the model named after its folder, and the folder is the hero's", () => {
  assert.ok(isBodyModel('models/heroes/invoker/invoker.vmdl_c'));
  assert.ok(isBodyModel('models/heroes/invoker_kid/invoker_kid.vmdl'));
  assert.ok(!isBodyModel('models/heroes/invoker/invoker_head.vmdl_c'));
  assert.ok(!isBodyModel('models/items/invoker/magus_apex/magus_apex.vmdl_c'));
  assert.equal(heroFolder('models/heroes/invoker/invoker_cape.vmdl_c'), 'models/heroes/invoker/');
});

test('a cut material is no longer drawn and the rest are, and a model without it is left alone', () => {
  const m = model([BODY, HEAD, SWORD]);
  assert.deepEqual(materialsDrawn(m), [BODY, HEAD, SWORD]);
  const next = withoutMaterials(m, new Set([HEAD]));
  assert.ok(next);
  assert.deepEqual(materialsDrawn(next), [BODY, SWORD]);
  assert.equal(withoutMaterials(next, new Set([HEAD])), null);
});

test("a pack's items are found by their materials, in the body, in a slot, by the files they swap, and a slot only emptied", () => {
  const parts = partsOf(PACK(), TABLE, pak01, new Set(['item:11']));
  const by = Object.fromEntries(parts.map((p) => [p.key, p]));
  assert.deepEqual(Object.keys(by).sort(), ['empty:back', 'item:10', 'item:11', 'item:12', 'item:13', 'item:14', 'mat:thing']);
  assert.equal(by['item:13'].fx, 1, 'the aura listed on the body');
  assert.equal(by['item:14'].inBody, true, "the arcana's own body");
  assert.equal(by['item:10'].inBody, true, 'the head sewn into the body');
  assert.equal(by['item:10'].inSlot, false);
  assert.equal(by['item:11'].inSlot, true, 'the sword at the stock path');
  assert.equal(by['item:11'].on, false, 'off as the record says');
  assert.equal(by['item:12'].fx, 1, "the bolt the item puts at the ability's path");
  assert.equal(by['mat:thing'].slot, 'weapon', "the author's own piece takes the slot of the path it is at");
  assert.equal(by['empty:back'].inSlot, true);
});

test("switched off, an item leaves the body and its slot, and the game's own file is back where nothing is left", () => {
  const all = partsOf(PACK(), TABLE, pak01, new Set()).map((p) => p.key);
  const r = trimPack(PACK(), TABLE, pak01, new Set(all));
  const left = Object.fromEntries(r.entries.map((e) => [entryPath(e), e.data]));
  assert.deepEqual(Object.keys(left), ['models/heroes/zeus/zeus.vmdl_c'], 'the sword path, the bolt and the empty cape go');
  assert.ok(left['models/heroes/zeus/zeus.vmdl_c'].equals(GAME['models/heroes/zeus/zeus.vmdl_c']), "the game's own body");
  // only the head off: the sword with the author's piece stays, the cape stays empty
  const one = trimPack(PACK(), TABLE, pak01, new Set(['item:10', 'nonsense']));
  assert.deepEqual([...one.off], ['item:10'], 'a key the pack has no part for is dropped');
  assert.equal(one.entries.length, 4);
  assert.deepEqual(materialsDrawn(one.entries[0].data), [BODY, ARCANA]);
  assert.deepEqual(materialsDrawn(one.entries[1].data), [SWORD, OWN]);
  // the aura off: its row goes, the body stays the arcana's
  const aura = trimPack(PACK(), TABLE, pak01, new Set(['item:13']));
  assert.deepEqual(modelParticleEntries(aura.entries[0].data), []);
  assert.deepEqual(materialsDrawn(aura.entries[0].data), [BODY, HEAD, ARCANA]);
  // the arcana off and the aura on: the game's body, with the aura listed on it
  const arcana = trimPack(PACK(), TABLE, pak01, new Set(['item:14']));
  assert.deepEqual(materialsDrawn(arcana.entries[0].data), [BODY]);
  assert.deepEqual(modelParticleEntries(arcana.entries[0].data).map((l) => l.path), [AURA]);
});

test('a particle list loses only the rows named, and gains rows after its own', () => {
  const text = '{\n\tparticle_cfg_list = \n\t[\n\t\t{\n\t\t\tname = resource:"particles/a.vpcf"\n\t\t\tconfig = "ambient"\n\t\t},\n\t\t{\n\t\t\tname = resource:"particles/b.vpcf"\n\t\t\tconfig = "preview"\n\t\t}\n\t]\n\tother = 1\n}\n';
  const less = keyValuesWithoutParticles(text, ['particles/b.vpcf']);
  assert.deepEqual(keyValueParticles(less), [{ path: 'particles/a.vpcf', config: 'ambient' }]);
  assert.match(less, /other = 1/);
  const more = keyValuesWithMoreParticles(text, ['particles/c.vpcf', 'particles/a.vpcf']);
  assert.deepEqual(keyValueParticles(more).map((l) => l.path), ['particles/a.vpcf', 'particles/b.vpcf', 'particles/c.vpcf']);
});

test('the pack is written without its parts, the copy as installed is kept, and all on puts it back byte for byte', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-parts-'));
  const lang = path.join(root, 'lang');
  fs.mkdirSync(lang);
  const bytes = buildVpk(PACK());
  fs.writeFileSync(path.join(lang, 'pak05_dir.vpk'), bytes);
  const recs: LibRecord[] = [{ id: 'm1', name: 'Storm', files: [{ root: 'lang', relPath: 'pak05_dir.vpk' }] } as unknown as LibRecord];
  const library = { list: () => recs, update: (id: string, f: Partial<LibRecord>) => Object.assign(recs.find((r) => r.id === id)!, f) };
  const d = { userData: root, langFolder: () => lang, table: () => TABLE, pak01: () => pak01, library };
  try {
    const parts = setModParts(d, recs[0], new Set(['item:10']));
    assert.equal(parts.find((p) => p.key === 'item:10')?.on, false);
    assert.deepEqual(recs[0].partsOff, ['item:10']);
    assert.ok(fs.readFileSync(partsStash(root, recs[0])).equals(bytes), 'the copy as installed');
    const now = fs.readFileSync(path.join(lang, 'pak05_dir.vpk'));
    const body = readVpkEntries(now, path.join(lang, 'pak05_dir.vpk')).find((e) => entryPath(e) === 'models/heroes/zeus/zeus.vmdl_c')!;
    assert.deepEqual(materialsDrawn(body.data), [BODY, ARCANA]);
    assert.equal(modParts(d, recs[0]).find((p) => p.key === 'item:10')?.on, false, 'read back from the kept copy');
    setModParts(d, recs[0], new Set());
    assert.ok(fs.readFileSync(path.join(lang, 'pak05_dir.vpk')).equals(bytes), 'everything on is the pack as installed');
    // a mod put back by hand is the pack as installed again, with every part on
    fs.writeFileSync(path.join(lang, 'pak05_dir.vpk'), buildVpk(PACK().slice(0, 3)));
    assert.ok(modParts(d, recs[0]).every((p) => p.on));
    // the copy goes once its record does
    recs.length = 0;
    sweepPartsStash(d);
    assert.equal(fs.existsSync(partsStash(root, { id: 'm1' })), false);
    recs.push({ id: 'm2', name: 'Storm', files: [{ root: 'lang', relPath: 'pak05_dir.vpk' }] } as unknown as LibRecord);
    setModParts(d, recs[0], new Set(['item:10']));
    assert.ok(fs.existsSync(partsStash(root, { id: 'm2' })));
    forgetParts(() => root, { id: 'm2' });
    assert.equal(fs.existsSync(partsStash(root, { id: 'm2' })), false);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('a pack that is not one pak of its own is refused with the reason', () => {
  const d = { userData: os.tmpdir(), langFolder: () => os.tmpdir(), table: () => TABLE, pak01: () => pak01, library: { list: () => [], update: () => null } };
  const rec = (r: object) => ({ id: 'x', name: 'x', files: [], ...r }) as unknown as LibRecord;
  assert.throws(() => modParts(d, rec({ kind: 'pack' })), /shared pack|общий пак/);
  assert.throws(() => modParts(d, rec({ files: [] })), /one pak|не один пак/);
  assert.throws(() => modParts(d, rec({ files: [{ root: 'lang', relPath: 'pak77_dir_missing_dir.vpk' }] })), /not found|не найден/);
});
