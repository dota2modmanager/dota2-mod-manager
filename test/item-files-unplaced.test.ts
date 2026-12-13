/* A pick for a slot whose stock item has no model (Tidehunter's head and back, Brewmaster's head)
 * goes into its hero's body, morphs and all (src/item-files.ts unplacedInto, src/model-merge.ts;
 * main's #872). Reported on Discord on 2026-11-25: Brewmaster without his hat, Tidehunter without
 * Maelrawn's abyssal Guard Head and Back, with the item table off.
 *
 * On the game's own files: MM_TEST_GAME=<the game folder, the one with dota/pak01_dir.vpk>. Without
 * it these tests have nothing to read and pass by doing nothing. */
import test from 'node:test';
import assert from 'node:assert/strict';
import path from 'node:path';
import { itemFilesSteps } from '../src/item-files.ts';
import { itemHeroes } from '../src/item-builder-slots.ts';
import { heroModelPath } from '../src/item-builder-assets.ts';
import { listItems } from '../src/schema-items.ts';
import { readKv3, numberOf, type Kv3Block, type Kv3Node } from '../src/kv3.ts';
import { resourceBlock, resourceBlocks } from '../src/resource.ts';
import { sharedVpkIndex, entryPath } from '../src/vpk.ts';
import { drain } from '../src/steps.ts';

const GAME = process.env.MM_TEST_GAME;
const skip = GAME ? false : 'MM_TEST_GAME names no game folder';

const member = (n: Kv3Node | undefined, k: string) => (n?.kind === 'object' ? n.members.get(k) : undefined);
const items = (n: Kv3Node | undefined) => (n?.kind === 'array' ? n.items : []);
const meshes = (model: Buffer) => items(member(readKv3(resourceBlock(model, 'CTRL').data).root, 'embedded_meshes')).length;

/** A joined model reads back: every block a mesh row names is there and of its kind, and every
 *  morph rule reads a controller that exists. */
function whole(model: Buffer): void {
  const blocks = resourceBlocks(model);
  const ctrl = readKv3(resourceBlock(model, 'CTRL').data);
  readKv3(resourceBlock(model, 'DATA').data);
  const refs: [string, number][] = [];
  const walk = (kv: Kv3Block, n: Kv3Node) => {
    if (n.kind === 'object') for (const [k, v] of n.members) {
      if (v.kind === 'number' && (k.endsWith('Block') || k.endsWith('_block') || k === 'm_nBlockIndex')) refs.push([k, numberOf(kv, v)]);
      else walk(kv, v);
    } else if (n.kind === 'array') n.items.forEach((x) => walk(kv, x));
  };
  for (const row of items(member(ctrl.root, 'embedded_meshes'))) walk(ctrl, row);
  for (const [k, at] of refs.filter(([, at]) => at >= 0)) {
    const b = blocks[at];
    const want = k === 'm_nDataBlock' || k === 'data_block' ? ['MDAT'] : k === 'm_nMorphBlock' || k === 'morph_block' ? ['MRPH'] : k === 'vbib_block' || k === 'm_nVBIBBlock' ? ['VBIB', 'MBUF'] : ['MVTX', 'MIDX', 'MBUF', 'VBIB', 'MADJ', 'MSLT', 'TBUF'];
    assert.ok(b && want.includes(b.name), `${k} names ${b?.name}`);
    if (b.name !== 'MRPH') continue;
    const m = readKv3(model.subarray(b.at, b.at + b.size));
    const n = items(member(m.root, 'm_FlexControllers')).length;
    for (const rule of items(member(m.root, 'm_FlexRules'))) for (const op of items(member(rule, 'm_FlexOps'))) {
      const code = member(op, 'm_OpCode');
      const data = member(op, 'm_Data');
      if (code?.kind === 'string' && code.value === 'FLEX_OP_FETCH1' && data?.kind === 'number') assert.ok(numberOf(m, data) < n);
    }
  }
}

test('every head and back pick of Tidehunter and head pick of Brewmaster goes into the hero’s body', { skip }, () => {
  const index = sharedVpkIndex(path.join(GAME!, 'dota', 'pak01_dir.vpk'));
  const text = (index.read('scripts/items/items_game.txt') as Buffer).toString('utf8');
  const all = listItems(text);
  for (const [hero, slot, floor] of [['npc_dota_hero_tidehunter', 'head', 19], ['npc_dota_hero_tidehunter', 'back', 16], ['npc_dota_hero_brewmaster', 'head', 10]] as const) {
    const bodyAt = `${heroModelPath(index, hero).replace(/_c$/, '')}_c`.toLowerCase();
    const stock = index.read(bodyAt) as Buffer;
    const picks = all.filter((i) => i.prefab === 'wearable' && i.slot.toLowerCase() === slot && i.model && itemHeroes(text, i).join() === hero);
    const placed: string[] = [];
    for (const i of picks) {
      const block = text.slice(i.start, i.end);
      const made = drain(itemFilesSteps([{ id: i.id, block, source: i.name, own: null, unplaced: true, item: true }], [], GAME!));
      const body = made.entries.find((e) => entryPath(e).toLowerCase() === bodyAt);
      const lost = made.left.some((l) => l.what.includes('its model'));
      assert.equal(!!body, !lost, `${i.name}: in the body, or said to be left out`);
      if (!body) continue;
      assert.ok(meshes(body.data) > meshes(stock), i.name);
      whole(body.data);
      placed.push(i.name);
    }
    console.log(`${hero} ${slot}: ${placed.length} of ${picks.length} placed`);
    assert.ok(placed.length >= floor, `${hero} ${slot}: ${placed.length} of ${picks.length}`);
    if (hero === 'npc_dota_hero_tidehunter') assert.ok(placed.some((n) => n.startsWith("Maelrawn's abyssal Guard")), placed.join(', '));
  }
});

test('the whole of Fluid Frenzy goes into Morphling’s body together, the shoulders with their water', { skip }, () => {
  /* Morphling's stock items have no models of their own: all five picks go into his body, the
     head with its morph, the shoulders with a second model. Nothing is left out but the effects. */
  const index = sharedVpkIndex(path.join(GAME!, 'dota', 'pak01_dir.vpk'));
  const text = (index.read('scripts/items/items_game.txt') as Buffer).toString('utf8');
  const picks = listItems(text).filter((i) => i.model.includes('/tritons_revenge_'))
    .map((i) => ({ id: i.id, block: text.slice(i.start, i.end), source: i.name, own: null, unplaced: true, item: true }));
  assert.equal(picks.length, 5, 'head, arms, misc, back, shoulders');
  const made = drain(itemFilesSteps(picks, [], GAME!));
  const lost = made.left.filter((l) => l.what.includes('its model') || l.what.includes('a second model'));
  assert.deepEqual(lost, []);
  const bodyAt = 'models/heroes/morphling/morphling.vmdl_c';
  const body = made.entries.find((e) => entryPath(e).toLowerCase() === bodyAt);
  assert.ok(body, 'the body');
  assert.ok(meshes(body.data) > meshes(index.read(bodyAt) as Buffer) + 5);
  whole(body.data);
});
