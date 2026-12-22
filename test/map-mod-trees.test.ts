// A catalog Trees mod on the Optimization window's map before it goes in (src/map-mod-trees.ts, and
// its channels' service in src/mod-look-service.ts), as main's map_mod_trees.rs tests it.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import AdmZip from 'adm-zip';

import { buildVpk, entryAt } from '../src/vpk.ts';
import { writeGlb } from '../src/glb-embed.ts';
import { listedTrees, loosePath, treeModels, unpackTrees, wanted, LIST } from '../src/map-mod-trees.ts';
import { sourceOf } from '../src/model-glb.ts';
import { createModLook } from '../src/mod-look-service.ts';

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-trees-'));

test('the mod\'s tree models, without the stumps and close-up copies the map never stands', () => {
  assert.deepEqual(treeModels(['Models/props_tree/Tree_Pine_01.vmdl_c', 'models/props_tree/tree_pine_01.vmdl_c', 'models/props_tree/tree_pine_01_stump.vmdl_c',
    'models/props_tree/tree_oak_inspector.vmdl_c', 'models/props_rocks/rock.vmdl_c', 'materials/tree.vmat_c']), ['models/props_tree/tree_pine_01.vmdl']);
});

test('a loose file is a game path from its models or materials folder on; particles and the rest stay out', () => {
  assert.equal(loosePath('My Trees/game/dota/models/props_tree/x.vmdl_c'), 'models/props_tree/x.vmdl_c');
  assert.equal(loosePath('Materials\\Cone.vmat_c'), 'materials/cone.vmat_c');
  assert.equal(loosePath('readme.txt'), null);
  assert.ok(wanted('dota2pornfx/materials/cone_tree.vmat_c'));
  assert.ok(!wanted('particles/tree_fx.vpcf_c') && !wanted('scripts/x.txt'));
});

function zipOf(file: string, entries: Record<string, Buffer>): string {
  const z = new AdmZip();
  for (const [name, body] of Object.entries(entries)) z.addFile(name, body);
  z.writeZip(file);
  return file;
}

test('an archive is unpacked loose with its list written last, and that list is taken after', () => {
  const dir = tmp();
  const zip = zipOf(path.join(dir, 'trees.zip'), {
    'pak40_dir.vpk': buildVpk([entryAt('models/props_tree/tree_a.vmdl_c', Buffer.from('a')), entryAt('dota2pornfx/materials/cone.vmat_c', Buffer.from('m')), entryAt('particles/x.vpcf_c', Buffer.from('p'))]),
    'Author/models/props_tree/tree_b.vmdl_c': Buffer.from('b'),
  });
  const root = path.join(dir, 'root');
  assert.equal(listedTrees(root), null);
  assert.deepEqual(unpackTrees(zip, root, '/game/dota'), ['models/props_tree/tree_a.vmdl', 'models/props_tree/tree_b.vmdl']);
  assert.ok(fs.existsSync(path.join(sourceOf(root), 'dota2pornfx', 'materials', 'cone.vmat_c')));
  assert.ok(!fs.existsSync(path.join(sourceOf(root), 'particles')));
  assert.match(fs.readFileSync(path.join(sourceOf(root), 'gameinfo.gi'), 'utf-8'), /source\/game\/mm"\n\t\t\tGame\t"\/game\/dota"/);
  assert.deepEqual(listedTrees(root), ['models/props_tree/tree_a.vmdl', 'models/props_tree/tree_b.vmdl']);
  fs.writeFileSync(path.join(root, LIST), '{"not":"a list"}');
  assert.equal(listedTrees(root), null);
});

test('the map\'s channels: the mod\'s trees once, a model of it as GLB bytes, and why not', async () => {
  const dir = tmp();
  const zip = zipOf(path.join(dir, 'trees.zip'), { 'pak40_dir.vpk': buildVpk([entryAt('models/props_tree/tree_a.vmdl_c', Buffer.from('a'))]) });
  const glbFile = path.join(dir, 'a.glb');
  fs.writeFileSync(glbFile, writeGlb({ asset: { version: '2.0' } } as never, Buffer.alloc(0)));
  let downloads = 0;
  const events: { type: string }[] = [];
  const make = (game: string | null) => createModLook({
    glb: {
      looseRoot: (key: string) => (game ? path.join(dir, 'loose', key.replace(/[^\w]/g, '_')) : null),
      looseGlb: async (root: string, model: string) => (model.includes('tree_a') ? glbFile : null),
      glbs: async () => ({}), sprites: async () => ({}), looseSprites: async () => ({}), skinned: async () => null,
    },
    gamePath: () => game, vanilla: () => '', hasTool: () => true,
    download: async (c, f) => { downloads++; if (f !== 'Trees.zip') throw new Error('gone'); return zip; },
    progress: (e) => events.push(e as { type: string }), log: () => {},
  });
  const ml = make(path.join(dir, 'game'));
  assert.deepEqual(await ml.trees('Trees.zip'), { models: ['models/props_tree/tree_a.vmdl'] });
  assert.deepEqual(await ml.trees('Trees.zip'), { models: ['models/props_tree/tree_a.vmdl'] });
  assert.equal(downloads, 1, 'the second ask is the unpacking already there');
  assert.ok((await ml.treeModel('Trees.zip', 'models/props_tree/tree_a.vmdl'))?.subarray(0, 4).equals(Buffer.from('glTF')));
  assert.equal(await ml.treeModel('Trees.zip', 'models/props_tree/none.vmdl'), null);
  assert.deepEqual(await ml.trees('Gone.zip'), { error: 'gone' });
  assert.equal(events.at(-1)?.type, 'error');
  assert.equal(await make(null).trees('Trees.zip'), null);
  assert.equal(await make(null).treeModel('Trees.zip', 'models/props_tree/tree_a.vmdl'), null);
});
