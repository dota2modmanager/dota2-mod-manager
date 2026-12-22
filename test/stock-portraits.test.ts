import { test } from 'node:test';
import assert from 'node:assert/strict';
import { isPortrait, keepStockPortraits, withoutPortraitSwaps } from '../src/stock-portraits.ts';
import { blockBounds } from '../src/schema-kv.ts';
import { entryPath, type VpkEntry } from '../src/vpk.ts';

const mod = (n: number, type: string, modifier: string) =>
  `\t\t"asset_modifier${n}"\n\t\t{\n\t\t\t"type" "${type}"\n\t\t\t"asset" "npc_dota_hero_pudge"\n\t\t\t"modifier" "${modifier}"\n\t\t}\n`;

test('the picture swap goes and everything else stays', () => {
  const block = `"9000"\n{\n\t"name" "x"\n\t"visuals"\n\t{\n${mod(0, 'icon_replacement_hero', 'npc_dota_hero_pudge_persona')}${mod(1, 'icon_replacement_hero_minimap', 'npc_dota_hero_pudge_persona')}${mod(2, 'entity_model', 'models/x.vmdl')}\t}\n}\n`;
  const out = withoutPortraitSwaps(block);
  assert.ok(!out.includes('"icon_replacement_hero"'), out);
  assert.ok(out.includes('icon_replacement_hero_minimap'));
  assert.ok(out.includes('entity_model'));
  assert.equal(blockBounds(out, 0)[1] <= out.length, true, 'still one block');
});

test('only the portraits count as portraits', () => {
  assert.ok(isPortrait('panorama/images/heroes/npc_dota_hero_pudge_png.vtex_c'));
  assert.ok(isPortrait('panorama/images/heroes/selection/npc_dota_hero_pudge_png.vtex_c'));
  assert.ok(isPortrait('Panorama\\Images\\Heroes\\npc_dota_hero_pudge_png.vtex_c'));
  assert.ok(!isPortrait('panorama/images/heroes/icons/npc_dota_hero_pudge_png.vtex_c'));
  assert.ok(!isPortrait('panorama/images/spellicons/pudge_meat_hook_png.vtex_c'));
});

const entry = (path: string): VpkEntry => {
  const slash = path.lastIndexOf('/'), file = path.slice(slash + 1), dot = file.lastIndexOf('.');
  return { folder: path.slice(0, slash), name: file.slice(0, dot), ext: file.slice(dot + 1), crc: 0, preload: Buffer.alloc(0), data: Buffer.alloc(0) };
};

test('a build keeps no portrait anywhere and every other file', () => {
  const portrait = 'panorama/images/heroes/npc_dota_hero_juggernaut_png.vtex_c';
  const selection = 'panorama/images/heroes/selection/npc_dota_hero_juggernaut_png.vtex_c';
  const icon = 'panorama/images/heroes/icons/npc_dota_hero_juggernaut_png.vtex_c';
  const model = 'models/heroes/juggernaut/juggernaut_arcana.vmdl_c';
  const block = '"9059"\n{\n\t"visuals"\n\t{\n\t\t"asset_modifier"\n\t\t{\n\t\t\t"type" "icon_replacement_hero"\n\t\t\t"asset" "npc_dota_hero_juggernaut"\n\t\t\t"modifier" "npc_dota_hero_juggernaut_alt1"\n\t\t}\n\t}\n}\n';
  const built = keepStockPortraits({
    list: [{ id: '9059', block, assets: [entry(portrait), entry(selection), entry(icon), entry(model)] }],
    beneath: [entry(portrait), entry(model)],
    filesShared: { paths: [selection, model], entries: [entry(selection), entry(model)] },
  });
  const paths = (v: VpkEntry[]) => v.map(entryPath);
  assert.deepEqual(paths(built.list[0].assets!), [icon, model]);
  assert.deepEqual(paths(built.beneath), [model]);
  assert.deepEqual(paths(built.filesShared!.entries), [model]);
  assert.deepEqual(built.filesShared!.paths, [model]);
  assert.ok(!built.list[0].block.includes('icon_replacement_hero'));
});

test('a block without visuals comes back as it was', () => {
  const block = '"1"\n{\n\t"name" "x"\n}\n';
  assert.equal(withoutPortraitSwaps(block), block);
});

test('the build changes only when Settings asks for the stock pictures', async () => {
  const { portraitsAsAsked } = await import('../src/schema-extras.ts');
  const block = `"9000"\n{\n\t"visuals"\n\t{\n${mod(0, 'icon_replacement_hero', 'npc_dota_hero_pudge_persona')}\t}\n}\n`;
  const built = { list: [{ id: '9000', block }], beneath: [entry('panorama/images/heroes/npc_dota_hero_pudge_png.vtex_c')] };
  const as = (on: unknown) => portraitsAsAsked({ get: (k: string) => (k === 'heroPortraitsStock' ? on : undefined) }, built);
  assert.equal(as(false), built);
  const kept = as(true);
  assert.deepEqual(kept.beneath, []);
  assert.ok(!kept.list[0].block.includes('icon_replacement_hero'));
});
