// A sound mod heard in its window before it goes in (renderer/catalog/modal/sounds.ts): which mods
// get the list, and how a sound inside one is named on its row.
import test from 'node:test';
import assert from 'node:assert/strict';
import { modSounds, soundLabel, clock } from '../renderer/catalog/modal/sounds.ts';
import { SOUND_CATEGORIES } from '../src/mod-sounds.ts';

test('the sound categories get a list of the mod\'s sounds, the rest of the catalog does not', () => {
  for (const c of ['hero-sounds', 'sounds', 'announcers', 'mega-kill', 'music']) {
    assert.deepEqual(modSounds(c, 'Meepo.zip'), { category: c, file: 'Meepo.zip' });
  }
  assert.equal(modSounds('heroes', 'IO Purple.zip'), null);
  assert.equal(modSounds('cursors', 'x.zip'), null);
  // a mod that is a link and not an archive has nothing to read
  assert.equal(modSounds('sounds', null), null);
});

test('the window asks for sounds in exactly the categories the backend answers for', () => {
  for (const c of SOUND_CATEGORIES) assert.ok(modSounds(c, 'x.zip'), c);
  // and catalog:modSounds refuses the rest (src/mod-sounds-service.ts), so the window must not offer them
  assert.equal(modSounds('backgrounds', 'x.zip'), null);
});

test('a sound is named by its file, with the folder it is in under sounds/', () => {
  assert.deepEqual(soundLabel('sounds/items/blink_arcane.vsnd_c'), { name: 'blink_arcane', folder: 'items' });
  assert.deepEqual(soundLabel('sounds/vo/announcer_killing_spree/announcer_kill_dominate_01.vsnd_c'),
    { name: 'announcer_kill_dominate_01', folder: 'vo/announcer_killing_spree' });
  assert.deepEqual(soundLabel('sounds/null.vsnd_c'), { name: 'null', folder: '' });
});

test('a length is shown as a clock, and an unknown one not at all', () => {
  assert.equal(clock(4.2), '0:04');
  assert.equal(clock(207), '3:27');
  assert.equal(clock(0.25), '0:01');
  assert.equal(clock(0), '');
  assert.equal(clock(undefined), '');
  assert.equal(clock(Number.NaN), '');
});
