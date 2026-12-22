/* The models of a hero as the item builder dresses it, for the 3D preview (src/hero-preview.ts):
 * the body out of the hero's script, each slot's pick or its stock item, an arcana's own body,
 * and why there is nothing to show when there is not. */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { buildVpk, entryAt } from '../src/vpk.ts';
import { writeGlb, readGlb } from '../src/glb-embed.ts';
import { createHeroPreview, entityModel, wornSkin, wornExtras } from '../src/hero-preview.ts';

import { arcanaLevel, bodySkinFor, monkeyKingCrown, previewStockHead, previewParticleReader, previewParticleReplacements, previewHeroParticles } from '../src/hero-preview-picks.ts';
import { withStyle } from '../src/item-builder-styles.ts';
import { encodeKv3, resource, rerl, type V } from './helpers/kv3-build.ts';

const jugg = `\t\t\t"used_by_heroes"\n\t\t\t{\n\t\t\t\t"npc_dota_hero_juggernaut"\t\t"1"\n\t\t\t}\n`;
const block = (id: string, fields: [string, string][], visuals = '') =>
  `\t\t"${id}"\n\t\t{\n${fields.map(([k, v]) => `\t\t\t"${k}"\t\t"${v}"\n`).join('')}${jugg}${visuals}\t\t}\n`;
const TABLE = `"items_game"\n{\n\t"items"\n\t{\n${[
  block('811', [['name', 'Juggernaut’s Base'], ['prefab', 'default_item'], ['item_slot', 'hero_base']]),
  block('812', [['name', 'Juggernaut’s Mask'], ['prefab', 'default_item'], ['item_slot', 'head'], ['model_player', 'models/heroes/juggernaut/jugg_mask.vmdl']],
    '\t\t\t"visuals"\n\t\t\t{\n\t\t\t\t"asset_modifier"\n\t\t\t\t{\n\t\t\t\t\t"type"\t\t"particle_create"\n'
    + '\t\t\t\t\t"modifier"\t\t"particles/units/heroes/hero_juggernaut/jugg_mask_glow.vpcf"\n\t\t\t\t}\n\t\t\t}\n'),
  block('5001', [['name', 'Fitting Arms'], ['prefab', 'wearable'], ['item_slot', 'arms'], ['model_player', 'models/items/juggernaut/arms.vmdl']],
    '\t\t\t"visuals"\n\t\t\t{\n\t\t\t\t"asset_modifier"\n\t\t\t\t{\n\t\t\t\t\t"type"\t\t"model"\n\t\t\t\t\t"asset"\t\t"models/items/juggernaut/paid_mask/paid_mask.vmdl"\n\t\t\t\t\t"modifier"\t\t"models/items/juggernaut/paid_mask/paid_mask_fit.vmdl"\n\t\t\t\t}\n\t\t\t}\n'),
  block('5000', [['name', 'Paid Mask'], ['prefab', 'wearable'], ['item_slot', 'head'], ['model_player', 'models/items/juggernaut/paid_mask/paid_mask.vmdl']]),
  block('9059', [['name', 'Bladeform Legacy'], ['prefab', 'wearable'], ['item_rarity', 'arcana'], ['item_slot', 'hero_base']],
    '\t\t\t"visuals"\n\t\t\t{\n\t\t\t\t"asset_modifier"\n\t\t\t\t{\n\t\t\t\t\t"type"\t\t"entity_model"\n\t\t\t\t\t"asset"\t\t"npc_dota_hero_juggernaut"\n'
    + '\t\t\t\t\t"modifier"\t\t"models/heroes/juggernaut/juggernaut_arcana.vmdl"\n\t\t\t\t}\n\t\t\t}\n'),
].join('')}\t}\n}\n`;
const SLOTS = [{ slot: 'item:juggernaut:head', stock: '812' }, { slot: 'item:juggernaut:hero_base', stock: '811' }];

function game(extra: ReturnType<typeof entryAt>[] = []): string {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-hero3d-'));
  fs.mkdirSync(path.join(root, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(root, 'dota', 'pak01_dir.vpk'), buildVpk([
    entryAt('scripts/npc/heroes/npc_dota_hero_juggernaut.txt', Buffer.from('"DOTAHeroes"\n{\n\t"Model"\t\t"models/heroes/juggernaut/juggernaut.vmdl"\n\t"LoadoutScale"\t\t"0.85"\n'
      + '\t"RenderablePortrait"\n\t{\n\t\t"Particles"\n\t\t{\n\t\t\t"particles/units/heroes/hero_juggernaut/jugg_loadout.vpcf"\t\t"loadout"\n\t\t}\n\t}\n}\n')),
    entryAt('scripts/npc/portraits_showcase.txt', Buffer.from('"Portraits"\n{\n\t"npc_dota_hero_juggernaut"\n\t{\n\t\t"PortraitBackgroundColor1"\t\t"0.5 0 0.1"\n'
      + '\t\t"PortraitBackgroundModel"\t\t"models/heroes/pedestal/pedestal_1_small.vmdl"\n\t}\n}\n')),
    ...extra,
  ]));
  return root;
}

type Pick = { slot: string; itemId: string; name: string };
type Opts = { gamePath?: string | null; have?: (model: string) => boolean };
function preview(picks: Pick[] = [], { gamePath = game(), have = () => true }: Opts = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-glbs-'));
  const asked: { models: string[]; clips: string[] | 'all' }[] = [];
  const glb = {
    glbs: async (models: string[], clips: string[] | 'all' = []) => {
      asked.push({ models, clips });
      return Object.fromEntries(models.map((m, i) => {
        if (!have(m)) return [m, null];
        const file = path.join(dir, `${asked.length}-${i}.glb`);
        fs.writeFileSync(file, writeGlb({ asset: m } as never, Buffer.alloc(0)));
        return [m, file];
      }));
    },
  };
  const library = { list: () => picks.map((p) => ({ categoryId: 'cosmetic', enabled: true, ...p })) } as never;
  return { hp: createHeroPreview({ glb, library, gamePath: () => gamePath, vanilla: () => TABLE }), asked };
}

test('an item wears the material set of its first style, or of a modifier for that style', () => {
  assert.equal(wornSkin('"visuals"\n{\n"styles"\n{\n"0"\n{\n"name" "a"\n"skin" "2"\n}\n"1"\n{\n"skin" "5"\n}\n}\n}'), 2);
  assert.equal(wornSkin('"visuals"\n{\n"asset_modifier"\n{\n"type" "model_skin"\n"skin" "3"\n}\n}'), 3);
  assert.equal(wornSkin('"visuals"\n{\n"asset_modifier"\n{\n"type" "model_skin"\n"style" "1"\n"skin" "3"\n}\n}'), 0);
  assert.equal(wornSkin('"visuals"\n{\n"asset_modifier"\n{\n"type" "activity"\n"modifier" "x"\n}\n}'), 0);
});

test('a fixed visual skin is used unless the selected style explicitly overrides it', () => {
  assert.equal(wornSkin('"visuals" { "skin" "1" }'), 1);
  assert.equal(wornSkin('"visuals" { "skin" "1" "styles" { "0" { "skin" "0" } } }', 2), 0);
  assert.equal(wornSkin('"visuals" { "skin" "1" "asset_modifier" { "type" "model_skin" "skin" "0" } }', 2), 0);
  assert.equal(wornSkin('"visuals" { "styles" { "1" { "skin" "1" } } }', 2), 2);
});

test('the body comes out of the hero’s script, and each slot wears its stock item until one is picked', () => {
  const { hp } = preview();
  const p = hp.plan('juggernaut', SLOTS)!;
  assert.equal(p.body, 'models/heroes/juggernaut/juggernaut.vmdl');
  assert.deepEqual(p.parts, [{ slot: 'item:juggernaut:head', name: 'Juggernaut’s Mask', model: 'models/heroes/juggernaut/jugg_mask.vmdl', skin: 0, clip: null, hidden: [],
    fx: ['particles/units/heroes/hero_juggernaut/jugg_mask_glow.vpcf'] }]);
});

test('the hero is staged as its script and its showcase entry say, with its own loadout particles', () => {
  const p = preview().hp.plan('juggernaut', SLOTS)!;
  assert.equal(p.stage.scale, 0.85);
  assert.deepEqual(p.stage.background, [0.5, 0, 0.1]);
  assert.equal(p.stage.pedestal, 'models/heroes/pedestal/pedestal_1_small.vmdl');
  assert.deepEqual(p.heroFx, ['particles/units/heroes/hero_juggernaut/jugg_loadout.vpcf']);
  // a body the reader cannot take has no sequences: the window falls back to its idle
  assert.equal(p.clip, null);
});

test('a pick wears its own model, and an arcana that swaps the hero brings its body', () => {
  const { hp } = preview([{ slot: 'item:juggernaut:head', itemId: '5000', name: 'Paid Mask' }, { slot: 'item:juggernaut:hero_base', itemId: '9059', name: 'Bladeform Legacy' }]);
  const p = hp.plan('npc_dota_hero_juggernaut', SLOTS)!;
  assert.equal(p.body, 'models/heroes/juggernaut/juggernaut_arcana.vmdl');
  assert.deepEqual(p.parts.map((x) => x.model), ['models/items/juggernaut/paid_mask/paid_mask.vmdl']);
});

test('the body is exported with its idle, the items without clips, and a model the game lacks is named', async () => {
  const { hp, asked } = preview([], { have: (m) => !m.includes('jugg_mask') });
  const r = await hp.models('juggernaut', SLOTS, true);
  assert.ok(r.ok);
  // the pedestal the showcase names comes with the items
  assert.deepEqual(asked, [{ models: ['models/heroes/juggernaut/juggernaut.vmdl'], clips: ['idle'] },
    { models: ['models/heroes/juggernaut/jugg_mask.vmdl', 'models/heroes/pedestal/pedestal_1_small.vmdl'], clips: [] }]);
  assert.equal((readGlb(Buffer.from(r.body)).json as { asset?: string }).asset, 'models/heroes/juggernaut/juggernaut.vmdl');
  assert.deepEqual(r.parts, []);
  assert.deepEqual(r.missing, ['Juggernaut’s Mask']);
  assert.ok(r.pedestal);
  // particle files the game lacks are left out, not an error
  assert.deepEqual(r.particles, []);
});

test('nothing to show says why: no toolchain, no game, no body', async () => {
  assert.deepEqual(await preview().hp.models('juggernaut', SLOTS, false), { ok: false, reason: 'no-tool' });
  assert.deepEqual(await preview([], { gamePath: null }).hp.models('juggernaut', SLOTS, true), { ok: false, reason: 'no-game' });
  assert.deepEqual(await preview([], { have: () => false }).hp.models('juggernaut', SLOTS, true), { ok: false, reason: 'no-body' });
  assert.deepEqual(await preview().hp.models('nobody', SLOTS, true), { ok: false, reason: 'no-body' });
});

test('a persona puts the hero in the body its "entity_model" names, and only for that hero', () => {
  const block = '"visuals"\n{\n\t"asset_modifier0" { "type" "persona" "persona" "1" }\n'
    + '\t"asset_modifier1" { "type" "entity_model" "asset" "npc_dota_hero_crystal_maiden" "modifier" "models/heroes/crystal_maiden_persona/crystal_maiden_persona.vmdl" }\n}';
  assert.equal(entityModel(block, 'npc_dota_hero_crystal_maiden'), 'models/heroes/crystal_maiden_persona/crystal_maiden_persona.vmdl');
  assert.equal(entityModel(block, 'npc_dota_hero_lina'), null);
  assert.equal(entityModel('"asset_modifier" { "type" "entity_model" "asset" "npc_dota_hero_lina" "modifier" "particles/x.vpcf" }', 'npc_dota_hero_lina'), null, 'a body is a model');
});

test('every clip of a body comes as its file, and a body the game lacks as null', async () => {
  const { hp, asked } = preview([], { have: (m) => m === 'models/heroes/axe/axe.vmdl' });
  const bytes = await hp.motions('models/heroes/axe/axe.vmdl');
  assert.ok(bytes && bytes.length > 0);
  assert.equal(asked.at(-1)?.clips, 'all');
  assert.equal(await hp.motions('models/heroes/nobody/nobody.vmdl'), null);
});

test('an item worn with one that refits it wears the refit', () => {
  const { hp } = preview([{ slot: 'head', itemId: '5000', name: 'Paid Mask' }, { slot: 'arms', itemId: '5001', name: 'Fitting Arms' }]);
  const p = hp.plan('juggernaut', [{ slot: 'head', stock: '812' }, { slot: 'arms', stock: '812' }]);
  assert.equal(p?.parts.find((x) => x.slot === 'head')?.model, 'models/items/juggernaut/paid_mask/paid_mask_fit.vmdl');
  assert.equal(p?.parts.find((x) => x.slot === 'arms')?.model, 'models/items/juggernaut/arms.vmdl');
});

test('what an item wears besides its model, in its first style', () => {
  const visuals = '"visuals"\n{\n"asset_modifier0" { "type" "additional_wearable" "asset" "models/Items/x/fx.vmdl" }\n'
    + '"asset_modifier1" { "type" "bodygroup_visibility" "asset" "models/heroes/lina/lina.vmdl" "modifier" "Upper_Body" "value" "1" }\n'
    + '"asset_modifier2" { "type" "additional_wearable" "style" "1" "asset" "models/items/x/other.vmdl" }\n}';
  assert.deepEqual(wornExtras(visuals), { models: ['models/items/x/fx.vmdl'], groups: [{ model: 'models/heroes/lina/lina.vmdl', group: 'upper_body', value: 1 }], scales: new Map() });
  // the hero's size an item sets: its LoadoutScale, else its ModelScale
  const venge = '"visuals" { "asset_modifier0" { "type" "hero_scale" "asset" "npc_dota_hero_vengefulspirit" "ModelScale" "0.98" "LoadoutScale" "0.9" } }';
  assert.deepEqual(wornExtras(venge).scales, new Map([['npc_dota_hero_vengefulspirit', 0.9]]));
  assert.deepEqual(wornExtras('"visuals" { "asset_modifier0" { "type" "hero_scale" "asset" "npc_dota_hero_tiny" "ModelScale" "1.2" } }').scales, new Map([['npc_dota_hero_tiny', 1.2]]));
});

test('Monkey King arcana has a separate crown, selected only with the arcana', () => {
  const schema = TABLE.replace('"5000"', '"34183"');
  assert.equal(monkeyKingCrown(schema, 'npc_dota_hero_monkey_king', [{ itemId: '9050' }])?.id, '34183');
  assert.equal(monkeyKingCrown(schema, 'npc_dota_hero_monkey_king', []), null);
});

test('the selected arcana style replaces nested particle reads as well as roots', () => {
  const styled = withStyle(`"visuals" {
    "styles" { "0" {} "1" {} "2" {} }
    "asset_modifier0" { "type" "particle_combined" "asset" "particles/blade.vpcf" "modifier" "particles/blade_red.vpcf" "style" "1" }
    "asset_modifier1" { "type" "particle_combined" "asset" "particles/blade.vpcf" "modifier" "particles/blade_gold.vpcf" "style" "2" }
  }`, 2);
  const read = previewParticleReader(file => Buffer.from(file), previewParticleReplacements(styled.visuals));
  assert.equal(read('particles/blade.vpcf_c')?.toString(), 'particles/blade_gold.vpcf_c');
  assert.equal(read('particles/untouched.vpcf_c')?.toString(), 'particles/untouched.vpcf_c');
});

test('the stock head fallback selects only an actual asset for the matching body', () => {
  const model = 'models/heroes/phantom_lancer/phantom_lancer_head.vmdl';
  const body = 'models/heroes/phantom_lancer/phantom_lancer.vmdl';
  const pack = { has: (file: string) => file === model + '_c' };
  assert.equal(previewStockHead(TABLE, 'npc_dota_hero_phantom_lancer', body, pack), model);
  assert.equal(previewStockHead(TABLE, 'npc_dota_hero_phantom_lancer', body, { has: () => false }), null);
  assert.equal(previewStockHead(TABLE, 'npc_dota_hero_phantom_lancer', model, pack), null);
});

test('Phantom Lancer retains his body head under Concord Reversion', () => {
  const hero = 'npc_dota_hero_phantom_lancer';
  const body = 'models/heroes/phantom_lancer/phantom_lancer.vmdl';
  const face = 'models/heroes/phantom_lancer/phantom_lancer_head.vmdl';
  const hat = 'models/items/phantom_lancer/concord_reversion/hat.vmdl';
  const slot = 'item:phantom_lancer:head';
  const table = `"items_game" { "items" {
    ${block('127', [['prefab', 'default_item'], ['item_slot', 'body_head'], ['model_player', face]])}
    ${block('637', [['prefab', 'default_item'], ['item_slot', 'head']])}
    ${block('5000', [['name', 'Concord Reversion'], ['prefab', 'wearable'], ['item_slot', 'head'], ['model_player', hat]])}
  } }`.replaceAll('npc_dota_hero_juggernaut', hero);
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'mm-pl-head-'));
  try {
    fs.mkdirSync(path.join(root, 'dota'));
    fs.writeFileSync(path.join(root, 'dota', 'pak01_dir.vpk'), buildVpk([
      entryAt(`scripts/npc/heroes/${hero}.txt`, Buffer.from(`"DOTAHeroes" {
"Model" "${body}"
}`)),
      entryAt(face + '_c', Buffer.from('model')),
    ]));
    const library = { list: () => [{ categoryId: 'cosmetic', slot, itemId: '5000', name: 'Concord Reversion' }] } as never;
    const hp = createHeroPreview({ glb: { glbs: async () => ({}) }, library, gamePath: () => root, vanilla: () => table });
    assert.deepEqual(hp.plan(hero, [{ slot, stock: '637' }])?.parts.map(part => [part.slot, part.model]), [
      [slot, hat], ['body_head', face],
    ]);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('Primal Beast body material modifiers respect the selected style and do not recolor the wearable', () => {
  const hero = 'npc_dota_hero_primal_beast';
  const body = 'models/heroes/primal_beast/primal_beast.vmdl';
  const visuals = `"visuals" { "styles" { "0" { "name" "Frigid Indigo" } "1" { "name" "Rosy-Cheeked Ravager" } }
    "asset_modifier0" { "type" "model_skin" "asset" "${body}" "style" "0" "skin" "2" }
    "asset_modifier1" { "type" "model_skin" "asset" "${hero}" "style" "1" "skin" "3" }
  }`;
  assert.equal(bodySkinFor(visuals, hero, body), 2);
  assert.equal(bodySkinFor(withStyle(visuals, 1).visuals, hero, body), 3);
  assert.equal(wornSkin(visuals, 0, 'models/items/primal_beast/snowbeast_head.vmdl'), 0);
});

test('Tinker and Faceless Void can restore their stock face independently of the weapon slot', () => {
  for (const name of ['tinker', 'faceless_void']) {
    const body = `models/heroes/${name}/${name}.vmdl`, head = body.replace('.vmdl', '_head.vmdl');
    assert.equal(previewStockHead(TABLE, 'npc_dota_hero_' + name, body, { has: p => p === head + '_c' }), head);
    assert.equal(previewStockHead(TABLE, 'npc_dota_hero_' + name, body, { has: p => p === head + '_c' }, true), null);
  }
});

test('Snowbeast uses separate authored indexes for the head and Primal Beast body', () => {
  const visuals = `"visuals" {
    "asset_modifier" { "type" "model_skin" "skin" "1" "style" "0" }
    "asset_modifier" { "type" "model_skin" "skin" "2" "style" "1" }
    "styles" { "0" { "skin" "0" } "1" { "skin" "1" } }
  }`;
  const body = 'models/heroes/primal_beast/primal_beast_base.vmdl';
  for (const style of [0, 1]) {
    const selected = withStyle(visuals, style).visuals;
    assert.equal(wornSkin(selected), style);
    assert.equal(bodySkinFor(selected, 'npc_dota_hero_primal_beast', body, true), style + 1);
    assert.equal(bodySkinFor(selected, 'npc_dota_hero_primal_beast', body), undefined);
  }
});

test('trying on a wearable or stock only changes the current preview plan', () => {
  const { hp } = preview();
  const worn = { ...SLOTS[0], tryOn: { itemId: '5000', effectId: '' } };
  assert.equal(hp.plan('juggernaut', [worn, SLOTS[1]])?.parts[0].name, 'Paid Mask');
  assert.equal(hp.plan('juggernaut', SLOTS)?.parts[0].name, 'Juggernaut’s Mask');
  const installed = preview([{ slot: SLOTS[0].slot, itemId: '5000', name: 'Paid Mask' }]).hp;
  const stock = { ...SLOTS[0], tryOn: { itemId: '', effectId: '' } };
  assert.equal(installed.plan('juggernaut', [stock, SLOTS[1]])?.parts[0].name, 'Juggernaut’s Mask');
  assert.equal(installed.plan('juggernaut', SLOTS)?.parts[0].name, 'Paid Mask');
});

test('Razor resolves a stock lightning particle even without a weapon model', () => {
  const whip = 'particles/units/heroes/hero_razor/razor_whip_ambient.vpcf';
  const portrait = 'particles/units/heroes/hero_razor/razor_loadout.vpcf';
  const script = `"RenderablePortrait" { "Particles" { "${portrait}" { "0" { "location" "attach_hitloc" } } } }`;
  const index = { has: (path: string) => path === whip + '_c' || path === portrait + '_c' };
  assert.deepEqual(previewHeroParticles(script, 'npc_dota_hero_razor', true, index), [portrait, whip]);
  assert.deepEqual(previewHeroParticles(script, 'npc_dota_hero_razor', false, index), [portrait]);
  assert.deepEqual(previewHeroParticles(null, 'npc_dota_hero_razor', true, { has: () => false }), []);
});

test('Terrorblade arcana uses the native blade effect and its snapshot instead of the stock trail', async () => {
  const { bladeSnapshots, replaceTerrorbladeBladeFx } = await import('../src/hero-particle-styles.ts');
  const arcana = 'models/heroes/terrorblade/terrorblade_arcana.vmdl';
  const stock = 'models/heroes/terrorblade/weapon.vmdl';
  const weapon = 'models/items/terrorblade/marauders_weapon/marauders_weapon.vmdl';
  const trail = 'particles/units/heroes/hero_terrorblade/terrorblade_ambient_sword_l.vpcf';
  const custom = 'particles/econ/items/terrorblade/marauders_weapon/ambient.vpcf';
  const from = 'particles/models/heroes/terrorblade/weapon.vsnap', to = 'particles/models/items/terrorblade/marauders_weapon/weapon.vsnap';
  assert.equal(replaceTerrorbladeBladeFx(arcana, stock, [custom]), false);
  assert.equal(replaceTerrorbladeBladeFx(arcana, weapon, [trail, 'particles/error/null.vpcf']), false);
  assert.equal(replaceTerrorbladeBladeFx(arcana, weapon, [custom]), true);
  const read = previewParticleReader(file => Buffer.from(file), new Map(), undefined, true);
  assert.equal(read(trail + '_c'), null);
  assert.equal(read(custom + '_c')?.toString(), custom + '_c');
  const def = { path:custom, tree:{m_hSnapshot:from+'_c'}, children:[] };
  assert.equal(bladeSnapshots(def, new Map([[from,to]])).tree.m_hSnapshot, to);
  assert.equal(def.tree.m_hSnapshot, from+'_c');
});

test('an arcana\'s level in the style picked shows one style of each worn model, as the game\'s "arcana" body group does', () => {
  const style = (n: number) => `\t\t\t\t\t"${n}"\n\t\t\t\t\t{\n\t\t\t\t\t\t"name"\t\t"#Style${n}"\n\t\t\t\t\t\t"skin"\t\t"${n}"\n\t\t\t\t\t}\n`;
  const level = (n: number) => `\t\t\t\t"asset_modifier"\n\t\t\t\t{\n\t\t\t\t\t"type"\t\t"arcana_level"\n\t\t\t\t\t"level"\t\t"${n + 1}"\n\t\t\t\t\t"style"\t\t"${n}"\n\t\t\t\t}\n`;
  const bracers = 'models/items/juggernaut/arc/bracers.vmdl';
  const table = `"items_game"\n{\n\t"items"\n\t{\n${[
    block('811', [['name', 'Base'], ['prefab', 'default_item'], ['item_slot', 'hero_base']]),
    block('813', [['name', 'Arms'], ['prefab', 'default_item'], ['item_slot', 'arms'], ['model_player', 'models/heroes/juggernaut/arms.vmdl']]),
    // Planetfall's way: the base is level 1 in its first style and 2 in its second, the piece has no styles
    block('9000', [['name', 'Arcana'], ['prefab', 'wearable'], ['item_rarity', 'arcana'], ['item_slot', 'hero_base']],
      `\t\t\t"visuals"\n\t\t\t{\n\t\t\t\t"styles"\n\t\t\t\t{\n${style(0)}${style(1)}\t\t\t\t}\n${level(0)}${level(1)}\t\t\t}\n`),
    block('9001', [['name', 'Arcana Bracers'], ['prefab', 'wearable'], ['item_slot', 'arms'], ['model_player', bracers]]),
  ].join('')}\t}\n}\n`;
  const meshes = ['_dummy', 'arms', 'arms_style1'];
  const model = resource([
    ['CTRL', encodeKv3({ obj: [['embedded_meshes', { objs: meshes.map((name, i) => [['name', { str: name }], ['mesh_index', { int: i }]]) }]] })],
    ['RERL', rerl([])],
    ['DATA', encodeKv3({ obj: [
      ['m_meshGroups', { arr: meshes.map((name, i): V => ({ str: `arcana_@${i}_#&${name}` })) }],
      ['m_nDefaultMeshGroupMask', { i64: 1 }],
      ['m_refMeshGroupMasks', { i32s: [1, 2, 4] }],
    ] })],
  ]);
  const root = game([entryAt(`${bracers}_c`, model)]);
  const arms = (effectId?: string) => {
    const picks = [{ slot: 'item:juggernaut:hero_base', itemId: '9000', name: 'Arcana', ...(effectId ? { effectId } : {}) }, { slot: 'item:juggernaut:arms', itemId: '9001', name: 'Arcana Bracers' }];
    const library = { list: () => picks.map((p) => ({ categoryId: 'cosmetic', enabled: true, ...p })) } as never;
    const hp = createHeroPreview({ glb: { glbs: async () => ({}) }, library, gamePath: () => root, vanilla: () => table });
    return hp.plan('juggernaut', [{ slot: 'item:juggernaut:arms', stock: '813' }, { slot: 'item:juggernaut:hero_base', stock: '811' }])!.parts.find((p) => p.model === bracers);
  };
  assert.deepEqual(arms()?.hidden, ['_dummy', 'arms_style1']);
  assert.deepEqual(arms('style-1')?.hidden, ['_dummy', 'arms']);
  // the piece takes no material set from the base's style: its own meshes carry the style's materials
  assert.equal(arms('style-1')?.skin, 0);
  assert.deepEqual([arcanaLevel(null, 0), arcanaLevel('"visuals" { "asset_modifier" { "type" "arcana_level" "level" "1" } }', 3)], [0, 1]);
});
