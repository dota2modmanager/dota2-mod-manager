// A catalog mod on the mod window's 3D stage (src/mod-look.ts, src/mod-props.ts,
// src/mod-look-service.ts), as main's mod_look.rs and mod_props.rs test them.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import AdmZip from 'adm-zip';

import { buildVpk, entryAt } from '../src/vpk.ts';
import { writeGlb } from '../src/glb-embed.ts';
import { gamePathOf, heroOf, listed, lookAt, lookExporter, overlay, stockSlotsOf, unpack, wanted, LIST } from '../src/mod-look.ts';
import { distinct, effectsFor, groupsOf, MAX_EFFECTS, MAX_MODELS, modelsFor, noEffects, PEDESTAL, sideOf, unitModels, unitsOf } from '../src/mod-props.ts';
import { createModLook } from '../src/mod-look-service.ts';
import { gameInfo, looseTexture, sourceOf } from '../src/model-glb.ts';

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-look-'));

test('a path of the archive is the game\'s from its first game folder, whatever the author packed it in', () => {
  assert.equal(gamePathOf('Pudge/game/dota/models/x.vmdl_c'), 'models/x.vmdl_c');
  assert.equal(gamePathOf('My Mod\\Materials\\A.vmat_c'), 'materials/a.vmat_c');
  assert.equal(gamePathOf('Scripts/Items/items_game.txt'), 'scripts/items/items_game.txt');
  assert.equal(gamePathOf('sounds/x.vsnd_c'), null);
  assert.equal(gamePathOf('readme.txt'), null);
});

test('a VPK keeps its pictures wherever the author put them, and leaves what the stage never draws', () => {
  assert.ok(wanted('qizlik/material/image_1_png.vtex_c'));
  assert.ok(wanted('models/heroes/pudge/pudge.vmdl_c'));
  assert.ok(!wanted('panorama/images/spellicons/x.vtex_c'));
  assert.ok(!wanted('soundevents/game_sounds_heroes/x.vsndevts_c'));
  assert.ok(!wanted('Maps/dota.vpk'));
});

/** A hero script that names its model. */
const script = (model: string) => Buffer.from(`"DOTAHeroes"\n{\n\t"npc_dota_hero_x"\n\t{\n\t\t"Model"\t"${model}"\n\t}\n}\n`);

test('the hero is the one most of the mod\'s files belong to, else the one the catalog\'s name means', () => {
  const game = ['scripts/npc/heroes/npc_dota_hero_shadow_shaman.txt', 'scripts/npc/heroes/npc_dota_hero_pudge.txt', 'scripts/npc/heroes/npc_dota_hero_queenofpain.txt', 'scripts/npc/npc_units.txt'];
  const scripts: Record<string, Buffer> = {
    'scripts/npc/heroes/npc_dota_hero_shadow_shaman.txt': script('models/heroes/shadowshaman/shadowshaman.vmdl'),
    'scripts/npc/heroes/npc_dota_hero_pudge.txt': script('models/heroes/pudge/pudge.vmdl'),
  };
  const read = (p: string) => scripts[p] ?? null;
  // two files by the model's folder, one by the particles' hero_ folder, one of another hero
  const files = ['models/heroes/shadowshaman/head.vmdl_c', 'materials/models/heroes/shadowshaman/x.vtex_c', 'particles/units/heroes/hero_shadow_shaman/a.vpcf_c', 'models/heroes/pudge/hook.vmdl_c', 'models/items/pudge/x.vmdl_c'];
  assert.equal(heroOf(files, game, read, ''), 'npc_dota_hero_shadow_shaman');
  // no file of a hero: the catalog's words from the first on, the longest that names one
  assert.equal(heroOf(['materials/x.vmat_c'], game, read, 'Queen of Pain Purple'), 'npc_dota_hero_queenofpain');
  assert.equal(heroOf([], game, read, 'Pudge'), 'npc_dota_hero_pudge');
  assert.equal(heroOf([], game, read, 'Nothing Here'), null);
});

function zipOf(file: string, entries: Record<string, Buffer>): string {
  const z = new AdmZip();
  for (const [name, body] of Object.entries(entries)) z.addFile(name, body);
  z.writeZip(file);
  return file;
}

test('an archive is unpacked loose with a gameinfo.gi, a loose file over a VPK\'s, and again for a new version', () => {
  const dir = tmp();
  const zip = zipOf(path.join(dir, 'mod.zip'), {
    'pak40_dir.vpk': buildVpk([entryAt('models/a.vmdl_c', Buffer.from('vpk')), entryAt('materials/b.vmat_c', Buffer.from('mat')), entryAt('sounds/c.vsnd_c', Buffer.from('snd'))]),
    'Author/game/dota/models/a.vmdl_c': Buffer.from('loose'),
    'readme.txt': Buffer.from('hi'),
  });
  const root = path.join(dir, 'root');
  const files = unpack(zip, root, '/game/dota');
  assert.deepEqual(files, ['materials/b.vmat_c', 'models/a.vmdl_c']);
  assert.equal(fs.readFileSync(path.join(sourceOf(root), 'models', 'a.vmdl_c'), 'utf-8'), 'loose');
  assert.match(fs.readFileSync(path.join(sourceOf(root), 'gameinfo.gi'), 'utf-8'), /Game\t".*source\/game\/mm"\n\t\t\tGame\t"\/game\/dota"/);
  assert.ok(!fs.existsSync(path.join(root, 'vpk')), 'the VPKs go once read');
  const { stamp } = JSON.parse(fs.readFileSync(path.join(root, LIST), 'utf-8'));
  assert.deepEqual(listed(root, stamp), files);
  assert.equal(listed(root, '1-3'), null);
  assert.equal(listed(path.join(dir, 'none'), stamp), null);

  // read first by any spelling, the game's under it
  const look = lookAt(root, files);
  assert.ok(look.has('Materials\\B.vmat_c'));
  assert.equal(look.read('materials/b.vmat_c')?.toString(), 'mat');
  assert.equal(look.read('materials/none.vmat_c'), null);
  assert.equal(look.itemsGame(), null);
  const game = { size: 1, has: (p: string) => p === 'models/g.vmdl_c', read: (p: string) => (p === 'models/g.vmdl_c' ? Buffer.from('game') : null), *paths() { yield 'models/g.vmdl_c'; yield 'models/a.vmdl_c'; } };
  const both = overlay(look, game);
  assert.equal(both.read('models/a.vmdl_c')?.toString(), 'loose');
  assert.equal(both.read('models/g.vmdl_c')?.toString(), 'game');
  assert.ok(both.has('models/g.vmdl_c') && both.has('models/a.vmdl_c') && !both.has('x'));
  assert.deepEqual([...both.paths()], ['materials/b.vmat_c', 'models/a.vmdl_c', 'models/g.vmdl_c']);
});

test('the exporter takes the mod\'s own models and pictures from its folder and the rest from the game', async () => {
  const look = { root: '/r', has: (p: string) => ['models/mine.vmdl_c', 'materials/mine.vtex_c'].includes(p), read: () => null, paths: () => [], itemsGame: () => null };
  const calls: string[] = [];
  const glb = {
    glbs: async (models: string[]) => { calls.push(`game:${models}`); return Object.fromEntries(models.map((m) => [m, `/g/${m}`])); },
    looseGlb: async (root: string, m: string, clips: string[] | 'all') => { calls.push(`mod:${m}:${clips}`); return `/m/${m}`; },
    sprites: async (t: string[]) => Object.fromEntries(t.map((x) => [x, Buffer.from('g')])),
    looseSprites: async (root: string, t: string[]) => Object.fromEntries(t.map((x) => [x, Buffer.from('m')])),
    skinned: async () => '/skin',
  };
  const ex = lookExporter(glb, look);
  assert.deepEqual(await ex.glbs(['models/mine.vmdl', 'models/theirs.vmdl'], ['idle']), { 'models/mine.vmdl': '/m/models/mine.vmdl', 'models/theirs.vmdl': '/g/models/theirs.vmdl' });
  // every clip without pictures is a body's motions list: the game's answers it
  calls.length = 0;
  await ex.glbs(['models/mine.vmdl'], 'all');
  assert.deepEqual(calls, ['game:models/mine.vmdl']);
  const pics = await ex.sprites(['materials/mine.vtex', 'materials/theirs.vtex']);
  assert.deepEqual([pics['materials/mine.vtex']?.toString(), pics['materials/theirs.vtex']?.toString()], ['m', 'g']);
  // the skins' cache is the game's: never the mod's model under its name
  assert.equal(await ex.skinned('models/mine.vmdl', 1, Buffer.from('x')), null);
  assert.equal(await ex.skinned('models/theirs.vmdl', 1, Buffer.from('x')), '/skin');
});

test('a mod\'s folder is searched before the game, and a texture path never leaves it', () => {
  assert.match(gameInfo('/d', '/m'), /Game\t"\/m"\n\t\t\tGame\t"\/d"/);
  assert.doesNotMatch(gameInfo('/d'), /\/m/);
  assert.ok(looseTexture('qizlik/material/body_color_psd(2)_png.vtex'));
  for (const bad of ['../x.vtex', '/abs.vtex', 'a//b.vtex', 'a/./b.vtex', 'a\\b.vtex', 'a.png']) assert.ok(!looseTexture(bad), bad);
});

const UNITS = `"DOTAUnits"
{
  "npc_dota_roshan" { "Model" "models/creeps/roshan/roshan.vmdl" "Inner" { "Model" "models/no.vmdl" } }
  "npc_dota_observer_wards" { "Model" "models/props_gameplay/default_ward.vmdl" }
  "npc_dota_sentry_wards" { "Model" "models/props_gameplay/default_ward.vmdl" }
}`;

test('a unit\'s model is read from its own block, once', () => {
  assert.deepEqual(unitModels(UNITS, ['npc_dota_roshan']), ['models/creeps/roshan/roshan.vmdl']);
  assert.deepEqual(unitModels(UNITS, unitsOf('wards')), ['models/props_gameplay/default_ward.vmdl']);
  assert.deepEqual(unitModels(UNITS, ['npc_dota_nobody']), []);
  assert.deepEqual(unitsOf('nothing'), []);
});

test('a mod\'s own models come first, its pieces left out; a recolour shows the game\'s of its category', () => {
  const paths = ['models/props_structures/tower.vmdl_c', 'models/props_structures/tower_destruction.vmdl_c', 'models/props_structures/tower_fx.vmdl_c', 'materials/x.vmat_c'];
  assert.deepEqual(modelsFor('towers', paths, UNITS), ['models/props_structures/tower.vmdl']);
  assert.deepEqual(modelsFor('roshan', ['materials/x.vmat_c'], UNITS), ['models/creeps/roshan/roshan.vmdl']);
  assert.deepEqual(modelsFor('ancient', [], null), ['models/props_structures/dire_ancient_base001.vmdl']);
  assert.deepEqual(modelsFor('pedestal', [], null), [PEDESTAL]);
});

test('one model under several paths is shown once, and a big mod is cut to the stage\'s room', () => {
  const models = Array.from({ length: 20 }, (_, i) => `models/creeps/c${String(i).padStart(2, '0')}.vmdl`);
  // c01..c09 are the same file as c00
  const read = (p: string) => { const n = Number(/c(\d+)/.exec(p)![1]); return n === 19 ? null : Buffer.from(n < 10 ? 'same' : `own${n}`); };
  const shown = distinct(models, read);
  assert.equal(shown.length, MAX_MODELS);
  assert.deepEqual(shown.slice(0, 3), ['models/creeps/c00.vmdl', 'models/creeps/c10.vmdl', 'models/creeps/c11.vmdl']);
});

test('an ancient\'s side stands together, its ancient first, and the rest stand alone', () => {
  const models = ['models/dire_ancient_base.vmdl', 'models/radiant_ancient.vmdl', 'models/bad_ancient.vmdl', 'models/radiant_ancient_base.vmdl', 'models/neutral.vmdl'];
  assert.deepEqual(groupsOf('ancient', models), [
    ['models/radiant_ancient.vmdl', 'models/radiant_ancient_base.vmdl'],
    ['models/bad_ancient.vmdl', 'models/dire_ancient_base.vmdl'],
    ['models/neutral.vmdl'],
  ]);
  assert.equal(groupsOf('creeps', models).length, 5);
  assert.deepEqual([sideOf('x/good_one.vmdl'), sideOf('x/bad_one.vmdl'), sideOf('x/plain.vmdl')], ['radiant', 'dire', null]);
});

test('a body plays its side\'s effects and the roots the mod brings, no reactions, at most eight', () => {
  const has = (p: string) => !p.includes('new_');
  const named = (p: string) => (p.includes('root') ? ['particles/dire_fx/child.vpcf'] : []);
  const brought = ['particles/dire_fx/root.vpcf_c', 'particles/dire_fx/child.vpcf_c', 'particles/dire_fx/new_one.vpcf_c', 'particles/good_fx/good_glow.vpcf_c', 'particles/dire_fx/bad_hit.vpcf_c'];
  const dire = effectsFor('ancient', 'models/dire_ancient.vmdl', brought, has, named);
  assert.deepEqual(dire, ['particles/dire_fx/bad_ancient_ambient.vpcf', 'particles/dire_fx/root.vpcf']);
  const many = Array.from({ length: 20 }, (_, i) => `particles/x/fx${i}.vpcf_c`);
  assert.equal(effectsFor('towers', 'models/tower.vmdl', many, () => true, () => []).length, MAX_EFFECTS);
  // a body of no side stands on Radiant's
  assert.deepEqual(effectsFor('ancient', 'models/plain.vmdl', [], has, named), ['particles/radiant_fx2/good_ancient001_ambient.vpcf']);
  assert.ok(noEffects('tormentor') && !noEffects('roshan'));
});

/** An item table with Axe's stock items and one of Largo's, who has no paid item. */
const ITEMS = `"items_game"
{
  "items"
  {
    "1" { "name" "Axe's Weapon" "prefab" "default_item" "item_slot" "weapon" "model_player" "models/heroes/axe/axe_weapon.vmdl" "used_by_heroes" { "npc_dota_hero_axe" "1" } }
    "2" { "name" "Axe's Belt" "prefab" "default_item" "item_slot" "belt" "used_by_heroes" { "npc_dota_hero_axe" "1" } }
    "3" { "name" "Largo's Back" "prefab" "default_item" "item_slot" "back" "used_by_heroes" { "npc_dota_hero_largo" "1" } }
    "4" { "name" "Paid" "prefab" "wearable" "item_slot" "weapon" "used_by_heroes" { "npc_dota_hero_axe" "1" } }
  }
}`;

test('the stage dresses the hero in every stock slot, a hero with nothing to buy too', () => {
  assert.deepEqual(stockSlotsOf(ITEMS, 'axe')?.map((s) => s.stock), ['1', '2']);
  assert.deepEqual(stockSlotsOf(ITEMS, 'npc_dota_hero_largo')?.map((s) => s.stock), ['3']);
  assert.equal(stockSlotsOf(ITEMS, 'pudge'), null);
});

/** A GLB of one empty scene, which the loadout's dressing passes through. */
const EMPTY_GLB = writeGlb({ asset: { version: '2.0' }, scenes: [{ nodes: [] }], scene: 0 } as never, Buffer.alloc(0));

function service(dir: string, { tool = true, game = true }: { tool?: boolean; game?: boolean } = {}) {
  const gameDir = path.join(dir, 'game');
  fs.mkdirSync(path.join(gameDir, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(gameDir, 'dota', 'pak01_dir.vpk'), buildVpk([
    entryAt('scripts/npc/npc_units.txt', Buffer.from(UNITS)),
    entryAt('scripts/npc/heroes/npc_dota_hero_axe.txt', script('models/heroes/axe/axe.vmdl')),
  ]));
  const glbFile = path.join(dir, 'a.glb');
  fs.writeFileSync(glbFile, EMPTY_GLB);
  const zips: Record<string, string> = {
    'wards/Ward.zip': zipOf(path.join(dir, 'ward.zip'), { 'pak40_dir.vpk': buildVpk([entryAt('models/props_gameplay/my_ward.vmdl_c', Buffer.from('w1')), entryAt('models/props_gameplay/my_ward_b.vmdl_c', Buffer.from('w2'))]) }),
    'roshan/Paint.zip': zipOf(path.join(dir, 'paint.zip'), { 'pak40_dir.vpk': buildVpk([entryAt('materials/rosh.vmat_c', Buffer.from('m'))]) }),
    'heroes/Axe.zip': zipOf(path.join(dir, 'axe.zip'), { 'pak40_dir.vpk': buildVpk([entryAt('models/heroes/axe/axe_weapon.vmdl_c', Buffer.from('w'))]) }),
  };
  const events: unknown[] = [];
  const lines: string[] = [];
  const looseRoots = path.join(dir, 'loose');
  const glb = {
    looseRoot: (key: string) => (game ? path.join(looseRoots, key.replace(/[^\w]/g, '_')) : null),
    glbs: async (models: string[]) => Object.fromEntries(models.map((m) => [m, glbFile])),
    looseGlb: async () => glbFile,
    sprites: async (t: string[]) => Object.fromEntries(t.map((x) => [x, null])),
    looseSprites: async (r: string, t: string[]) => Object.fromEntries(t.map((x) => [x, null])),
    skinned: async () => null,
  };
  const ml = createModLook({
    glb, gamePath: () => (game ? gameDir : null), vanilla: () => ITEMS, hasTool: () => tool,
    download: async (c, f) => { const z = zips[`${c}/${f}`]; if (!z) throw new Error('not in the catalog'); return z; },
    progress: (e) => events.push(e), log: (m) => lines.push(m),
  });
  return { ml, events, lines };
}

test('a mod of the world stands its own models, one as the body and the rest beside it', async () => {
  const { ml, events } = service(tmp());
  const got = await ml.props('wards', 'Ward.zip', 1);
  assert.ok(got.ok);
  if (!got.ok) return;
  assert.deepEqual(got.models, ['models/props_gameplay/my_ward.vmdl', 'models/props_gameplay/my_ward_b.vmdl']);
  assert.equal(got.index, 1);
  assert.equal(got.model, 'models/props_gameplay/my_ward_b.vmdl');
  assert.equal(got.companions.length, 1);
  assert.deepEqual(events.at(-1), { type: 'done', label: 'Ward.zip' });
  // a recolour stands the game's model of its category; an index past the end is the last
  const paint = await ml.props('roshan', 'Paint.zip', 40);
  assert.ok(paint.ok && paint.model === 'models/creeps/roshan/roshan.vmdl' && paint.index === 0);
});

test('the stage says why it has nothing: no tool, no game, no such category, no archive', async () => {
  assert.deepEqual(await service(tmp(), { tool: false }).ml.props('wards', 'Ward.zip', 0), { ok: false, reason: 'no-tool' });
  assert.deepEqual(await service(tmp(), { tool: false }).ml.models('heroes', 'Axe.zip', 'axe', []), { ok: false, reason: 'no-tool' });
  assert.equal((await service(tmp()).ml.props('heroes', 'Axe.zip', 0)).ok, false);
  const { ml, events } = service(tmp());
  const gone = await ml.props('wards', 'Gone.zip', 0);
  assert.deepEqual(gone, { ok: false, reason: 'no-mod', error: 'not in the catalog' });
  assert.equal((events.at(-1) as { type: string }).type, 'error');
  assert.equal((await ml.models('heroes', 'Gone.zip', 'axe', [])).ok, false);
  assert.match(String((await ml.hero('music', 'X.zip', '')).error), /no 3D for music/);
  const noGame = await service(tmp(), { game: false }).ml.props('wards', 'Ward.zip', 0);
  assert.equal(noGame.ok, false);
});

test('a hero mod names its hero by its files, and the same unpacking serves the next ask', async () => {
  const { ml } = service(tmp());
  assert.deepEqual(await ml.hero('heroes', 'Axe.zip', 'Something Else'), { hero: 'axe' });
  const again = await Promise.all([ml.hero('heroes', 'Axe.zip', ''), ml.hero('heroes', 'Axe.zip', '')]);
  assert.deepEqual(again, [{ hero: 'axe' }, { hero: 'axe' }]);
});
