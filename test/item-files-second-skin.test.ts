/* A pick's second model in the pick's material set, in the picks' pak (src/item-files.ts). Golden
 * Ripper's Reel is Pudge's hook in its gold set with a bracer as its second model, which has the
 * hook's three sets; carried inside the hook, the bracer went in plain (npm run pick-audit,
 * 2026-12-14). On a game tree made here. */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { buildVpk, entryAt, entryPath, type VpkEntry } from '../src/vpk.ts';
import { itemFilesSteps } from '../src/item-files.ts';
import { readKv3, type Kv3Node } from '../src/kv3.ts';
import { resourceBlock, resourceBlocks } from '../src/resource.ts';
import { drain } from '../src/steps.ts';
import { encodeKv3, resource, rerl, type V } from './helpers/kv3-build.ts';

const SETS = ['plain', 'witness', 'gold'];
const strs = (x: string[]): V => ({ arr: x.map((str): V => ({ str })) });
const drawn = (mats: string[]) => encodeKv3({ obj: [['m_sceneObjects', { objs: [[['m_drawCalls', { objs: mats.map((m): [string, V][] => [['m_material', { str: m }]]) }]]] }]] });
const mesh = (name: string): [string, V][] => [
  ['name', { str: name }], ['mesh_index', { int: 0 }], ['data_block', { int: 0 }], ['vbib_block', { int: 1 }], ['morph_block', { int: -1 }], ['morph_texture', { str: '' }],
];
const mat = (part: string, set: string) => `materials/models/items/pudge/${part}_${set}.vmat`;

/** A wearable of one mesh drawn in its first set, with the three sets, on a skeleton the merge can join. */
function wearable(part: string, bones: string[], table: number[]): Buffer {
  const mats = SETS.map((s) => mat(part, s));
  return resource([
    ['MDAT', drawn([mats[0]])], ['MBUF', Buffer.from(`${part}-buffers`)],
    ['CTRL', encodeKv3({ obj: [['embedded_meshes', { objs: [mesh(part)] }], ['pool_size_hint_mesh', { int: 100 }]] })],
    ['RERL', rerl(mats)],
    ['DATA', encodeKv3({ obj: [
      ['m_refMeshGroupMasks', { i32s: [5] }], ['m_refLODGroupMasks', { i32s: [255] }],
      ['m_modelSkeleton', { obj: [['m_boneName', strs(bones)], ['m_nParent', { i32s: bones.map((_, i) => i - 1) }]] }],
      ['m_remappingTable', { i32s: table }], ['m_remappingTableStarts', { i32s: [0] }],
      ['m_materialGroups', { objs: SETS.map((s, i): [string, V][] => [['m_name', { str: s }], ['m_materials', strs([mats[i]])]]) }],
    ] })],
  ]);
}
const HOOK = wearable('hook', ['Root', 'arm'], [1, 0]);
const BRACER = wearable('bracer', ['root', 'skirt', 'tip'], [2, 1, 0]);
const PLAIN_BRACER = resource([['MDAT', drawn(['materials/models/items/pudge/other_bracer.vmat'])], ['DATA', encodeKv3({ obj: [['m_materialGroups', { objs: [[['m_name', { str: 'default' }], ['m_materials', strs(['materials/models/items/pudge/other_bracer.vmat'])]]] }]] })]]);

const PUDGE = 'models/heroes/pudge';
const USED = '"used_by_heroes"\t{ "npc_dota_hero_pudge"\t"1" }';
const second = (at: string) => `"asset_modifier"\n{\n"type"\t"additional_wearable"\n"asset"\t"${at}"\n}\n`;
const item = (id: string, lines: string[]) => [`\t\t"${id}"`, '\t\t{', ...lines.map((l) => `\t\t\t${l}`), '\t\t}'].join('\n');
// the hook has no second model of its own; the chain does, under a path of the game's
const TABLE = ['"items_game"', '{', '\t"items"', '\t{',
  item('100', ['"name"\t"Hook"', '"prefab"\t"default_item"', '"item_slot"\t"weapon"', `"model_player"\t"${PUDGE}/righthook.vmdl"`, USED]),
  item('101', ['"name"\t"Chain"', '"prefab"\t"default_item"', '"item_slot"\t"back"', `"model_player"\t"${PUDGE}/chain.vmdl"`, USED, `"visuals"\t{ ${second(`${PUDGE}/chain_bracer.vmdl`).replace(/\n/g, ' ')} }`]),
  '\t}', '}', ''].join('\n');

/** A pick's block as the builder writes it, worn in set 2 and with the bracer as its second model. */
const block = (id: string, extra: string) => `"${id}"\n{\n\t"name"\t"x"\n\t${USED}\n\t"visuals"\n\t{\n"skin"\t"2"\n${second(extra)}\t}\n}\n`;
const pick = (id: string, own: string, extra = 'models/items/pudge/hook_bracer.vmdl') => ({ id, block: block(id, extra), assets: [entryAt(own, HOOK)], item: true, own });

function game(t: TestContext): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-files-second-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.mkdirSync(path.join(dir, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(dir, 'dota', 'pak01_dir.vpk'), buildVpk([
    entryAt('scripts/items/items_game.txt', Buffer.from(TABLE)), entryAt('models/items/pudge/hook_bracer.vmdl_c', BRACER),
    entryAt('models/items/pudge/other_bracer.vmdl_c', PLAIN_BRACER),
  ]));
  return dir;
}

const strings = (n: Kv3Node | undefined, out: string[] = []): string[] => {
  if (n?.kind === 'object') for (const v of n.members.values()) strings(v, out);
  else if (n?.kind === 'array') for (const v of n.items) strings(v, out);
  else if (n?.kind === 'string') out.push(n.value);
  return out;
};
/** The materials a model's meshes draw with. */
function drawnBy(entries: VpkEntry[], at: string): string[] {
  const e = entries.find((x) => entryPath(x).toLowerCase() === at);
  assert.ok(e, `${at} is in the pak`);
  const meshes = resourceBlocks(e.data).filter((b) => b.name === 'MDAT').length;
  return Array.from({ length: meshes }, (_, k) => strings(readKv3(resourceBlock(e.data, 'MDAT', k).data).root)).flat().sort();
}

test('a second model carried inside the first wears the pick\'s set, as the first does', (t) => {
  const { entries } = drain(itemFilesSteps([pick('100', `${PUDGE}/righthook.vmdl_c`)], [], game(t)));
  assert.deepEqual(drawnBy(entries, `${PUDGE}/righthook.vmdl_c`), [mat('bracer', 'gold'), mat('hook', 'gold')]);
});

test("a second model under the stock one's path wears the pick's set too, and one without that set goes as it is", (t) => {
  const dir = game(t);
  const { entries } = drain(itemFilesSteps([pick('101', `${PUDGE}/chain.vmdl_c`)], [], dir));
  assert.deepEqual(drawnBy(entries, `${PUDGE}/chain_bracer.vmdl_c`), [mat('bracer', 'gold')]);
  const other = drain(itemFilesSteps([pick('101', `${PUDGE}/chain.vmdl_c`, 'models/items/pudge/other_bracer.vmdl')], [], dir));
  assert.deepEqual(drawnBy(other.entries, `${PUDGE}/chain_bracer.vmdl_c`), ['materials/models/items/pudge/other_bracer.vmat']);
});
