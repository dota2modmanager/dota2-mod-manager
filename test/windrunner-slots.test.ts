import test from 'node:test';
import assert from 'node:assert/strict';
import { ARCANA_BASES, readyBase, withoutBaseFiles } from '../src/arcana-bases.ts';
import { entryAt, entryPath } from '../src/vpk.ts';
import { resource } from './helpers/kv3-build.ts';

const wind = ARCANA_BASES.filter((b) => b.item === '13806');
const stock = (slot: string) => 'models/heroes/windrunner/windrunner_' + slot + '.vmdl_c';
const part = (slot: string) => 'models/items/windrunner/windrunner_arcana/wr_arcana_' + slot + '.vmdl_c';
const empty = resource([['RED2', Buffer.from('editor')], ['DATA', Buffer.from('empty')]]);
const mesh = (name: string) => resource([['MDAT', Buffer.from(name)], ['DATA', Buffer.from('model')]]);

test('both Rising Gale styles supply meshes at the three stock paths used in a match', () => {
  assert.equal(wind.length, 2);
  for (const base of wind) {
    const slots = [['head', 'head'], ['cape', 'cape'], ['shoulderpads', 'shoulder']] as const;
    const files = slots.flatMap(([slot, name]) => [entryAt(stock(slot), empty), entryAt(part(name), mesh(name))]);
    const ready = readyBase(base, files);
    assert.deepEqual(ready.entries.map(entryPath), files.map(entryPath));
    for (const [slot, name] of slots) {
      const expected = entryAt(stock(slot), mesh(name));
      assert.deepEqual(ready.entries.find((e) => entryPath(e) === stock(slot)), expected);
      assert.equal(files.find((e) => entryPath(e) === stock(slot))!.data, empty);
    }
    const bird = [entryAt(stock('shoulderpads'), mesh('Sylvan Vedette'))];
    assert.deepEqual(withoutBaseFiles('35990', bird, [ready]), bird);
    assert.deepEqual(withoutBaseFiles('13807', bird, [ready]), []);
  }
});

test('keep real slots, absent or invalid replacements, and other heroes untouched', () => {
  const files = [entryAt(stock('head'), mesh('fixed')), entryAt(part('head'), mesh('hair')),
    entryAt(stock('cape'), empty), entryAt(stock('shoulderpads'), empty), entryAt(part('shoulder'), Buffer.alloc(0))];
  assert.deepEqual(readyBase(wind[0], files).entries, files);
  const pair = [entryAt(stock('head'), empty), entryAt(part('head'), mesh('hair'))];
  assert.deepEqual(readyBase(ARCANA_BASES.find((b) => b.hero === 'axe')!, pair).entries, pair);
});
