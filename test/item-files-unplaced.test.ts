/* A pick for a slot whose stock item has no model (Tidehunter's head and back, Brewmaster's head)
 * goes into its hero's body, morphs and all (src/item-files.ts unplacedInto, src/model-merge.ts;
 * main's #872). Reported on Discord on 2026-11-25: Brewmaster without his hat, Tidehunter without
 * Maelrawn's abyssal Guard Head and Back, with the item table off.
 *
 * On the game's own files: MM_TEST_GAME=<the game folder, the one with dota/pak01_dir.vpk>. Without
 * it these tests have nothing to read and pass by doing nothing. */
import test from 'node:test';
import { MeshoptDecoder } from 'meshoptimizer';
import assert from 'node:assert/strict';
import path from 'node:path';
import { itemFilesSteps } from '../src/item-files.ts';
import { itemHeroes } from '../src/item-builder-slots.ts';
import { heroModelPath } from '../src/item-builder-assets.ts';
import { listItems } from '../src/schema-items.ts';
import { readKv3, numberOf, type Kv3Block, type Kv3Node } from '../src/kv3.ts';
import { references, resourceBlock, resourceBlocks } from '../src/resource.ts';
import { modelParticleEntries } from '../src/model-particles.ts';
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
     head with its morph, the shoulders with a second model, and their effects on the body. */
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

/** Every attachment name of every mesh of a model: a mesh carried in brings its own. */
function points(model: Buffer): string[] {
  const n = resourceBlocks(model).filter((b) => b.name === 'MDAT').length;
  return Array.from({ length: n }, (_, i) => items(member(readKv3(resourceBlock(model, 'MDAT', i).data).root, 'm_attachments'))
    .map((a) => { const k = member(a, 'key'); return k?.kind === 'string' ? k.value : ''; })).flat();
}
const listed = (model: Buffer) => modelParticleEntries(model).map((l) => l.path);

test('Morphling’s Blade of Tears goes into his body with its blades', { skip }, () => {
  /* Discord, 2026-12-12 to 2026-12-21: with the item table off Morphling's blades were bare hilts,
     and came whole when the table was turned on. The blades are the item's particle_create, which
     stayed behind when the item went into the body. */
  const index = sharedVpkIndex(path.join(GAME!, 'dota', 'pak01_dir.vpk'));
  const text = (index.read('scripts/items/items_game.txt') as Buffer).toString('utf8');
  const blade = listItems(text).find((i) => i.model === 'models/items/morphling/ethereal_blade/ethereal_blade.vmdl')!;
  const made = drain(itemFilesSteps([{ id: blade.id, block: text.slice(blade.start, blade.end), source: blade.name, own: null, unplaced: true, item: true }], [], GAME!));
  const body = made.entries.find((e) => entryPath(e).toLowerCase() === 'models/heroes/morphling/morphling.vmdl_c')!;
  assert.ok(body, 'the body');
  const stock = index.read('models/heroes/morphling/morphling.vmdl_c') as Buffer;
  for (const own of listed(stock)) assert.ok(listed(body.data).includes(own), `the body keeps ${own}`);
  assert.ok(listed(body.data).includes('particles/econ/items/morphling/morphling_ethereal/morphling_ethereal_ambient.vpcf'), listed(body.data).join());
  assert.ok(references(body.data).includes('particles/econ/items/morphling/morphling_ethereal/morphling_ethereal_ambient.vpcf'));
  // the blades hang on the item's two points, which came along with its mesh
  for (const p of ['attach_blade_r', 'attach_blade_l']) assert.ok(points(body.data).includes(p), points(body.data).join());
  assert.deepEqual(made.left, [], 'nothing said to be left behind');
});

test('an effect picked for Arc Warden’s Orbuculum Equinox spreads over the head inside his body', { skip }, async () => {
  /* Discord, 2026-12-19, item table off: Snowdrift and Frostbloom on the Orbuculum Equinox did not
     show. Arc Warden's stock head has no model, so the head goes into his body. */
  await MeshoptDecoder.ready; // the boxes read the head's compressed vertices, as the app has it ready long before a build
  const index = sharedVpkIndex(path.join(GAME!, 'dota', 'pak01_dir.vpk'));
  const text = (index.read('scripts/items/items_game.txt') as Buffer).toString('utf8');
  const head = listItems(text).find((i) => i.model === 'models/items/arc_warden/arc_warden_frostivus/arc_warden_frostivus_head.vmdl')!;
  const snow = 'particles/econ/seasonal/seasonal_ambient_snow.vpcf';
  const block = text.slice(head.start, head.end).replace(/"visuals"\s*\{/, (m) => `${m}\n\t"asset_modifier"\n\t{\n\t\t"type"\t"particle_create"\n\t\t"modifier"\t"${snow}"\n\t}`);
  const made = drain(itemFilesSteps([{ id: head.id, block, source: head.name, own: null, unplaced: true, item: true, added: [snow] }], [], GAME!));
  const body = made.entries.find((e) => entryPath(e).toLowerCase() === 'models/heroes/arc_warden/arc_warden.vmdl_c')!;
  assert.ok(body, 'the body');
  const list = listed(body.data);
  assert.ok(list.includes('particles/econ/items/arc_warden/arc_warden_frostivus_2023/arc_warden_frostivus_head_ambient.vpcf'), `the head's own effect: ${list}`);
  const copy = list.find((p) => p.startsWith('particles/mm_surface/') && p.endsWith('/econ/seasonal/seasonal_ambient_snow.vpcf'));
  assert.ok(copy, `the picked effect's copy: ${list}`);
  const token = copy.split('/')[2];
  const file = made.entries.find((e) => entryPath(e).toLowerCase() === `${copy}_c`);
  assert.ok(file, 'the copy is in the pak');
  const sets = (m: Buffer, i: number) => items(member(readKv3(resourceBlock(m, 'MDAT', i).data).root, 'm_hitboxsets')).map((s) => { const k = member(s, 'key'); return k?.kind === 'string' ? k.value : ''; });
  assert.ok(sets(body.data, 0).includes(`mm_surface_${token}`), 'the body has the head\'s own boxes');
  const copies = made.entries.filter((e) => entryPath(e).toLowerCase().startsWith(`particles/mm_surface/${token}/`));
  assert.ok(copies.some((e) => e.data.includes(Buffer.from(`mm_surface_${token}`))), 'a system of the copy reads them, not the whole body');
  assert.ok(!copies.some((e) => e.data.includes(Buffer.from('\u0000mm_surface\u0000'))), 'and none the plain set');
  assert.deepEqual(made.left, []);
});
