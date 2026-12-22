// The painted panels behind a hero on the game's hero page (src/hero-backdrop.ts), as main's
// hero_backdrop.rs tests them, and the small copy the window keeps of the picture.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { backdrop, backdropOf, backdropPicture, jpegFromVtex, keepBackdrop, keptPath, STYLE } from '../src/hero-backdrop.ts';

const CSS = '@define teal: #00E0FF;\n@define royalBlue: #0029FF;\n'
  + '#HeroLoadoutBackgroundImageContainer #HeroLoadoutBackgroundImage{opacity-mask: url("x");}'
  + '.tidehunter #HeroLoadoutBackgroundImageContainer #HeroLoadoutBackgroundImage{background-image: url("s2r://panorama/images/loadout_backgrounds/loadout_bg_water_002_jpg.vtex");wash-color: teal&66;}'
  + '.broodmother #HeroLoadoutBackgroundImage{opacity: 0;}'
  + '.tidehunter #HeroLoadoutBackgroundImageContainer{background-color: gradient( linear, 0% 0%, 0% 100%, from( #163b39 ), to( #06120d ) );}'
  + '.lina #HeroLoadoutBackgroundImageContainer #HeroLoadoutBackgroundImage{background-image: url("s2r://materials/elsewhere.vtex");wash-color: #ff000080;opacity: 0.5;}';

test('a hero\'s backdrop comes out of the stylesheet', () => {
  assert.deepEqual(backdrop(CSS, 'npc_dota_hero_tidehunter'), {
    top: [22, 59, 57], bottom: [6, 18, 13],
    image: 'panorama/images/loadout_backgrounds/loadout_bg_water_002_jpg.vtex_c',
    wash: [0, 224, 255, 0.4], opacity: 0.3,
  });
  assert.equal(backdrop(CSS, 'npc_dota_hero_axe'), null);
  // a picture out of panorama/images is never taken, and a sheet's own opacity and alpha win
  assert.deepEqual(backdrop(CSS, 'lina'), null);
  assert.deepEqual(backdropOf((p) => (p === STYLE ? Buffer.from(CSS, 'latin1') : null), 'tidehunter')?.top, [22, 59, 57]);
  assert.equal(backdropOf(() => null, 'tidehunter'), null);
});

test('the JPEG inside a texture, and where its small copy is kept', () => {
  const v = Buffer.from([8, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xd8, 0xff, 1, 2, 0xff, 0xd9]);
  assert.deepEqual(jpegFromVtex(v), v.subarray(8));
  assert.equal(jpegFromVtex(v.subarray(0, 10)), null);
  assert.equal(jpegFromVtex(Buffer.from([1])), null);
  assert.equal(keptPath('u', 'panorama/images/a/x-y.vtex_c'), null);
  assert.equal(keptPath('u', 'panorama/images/a/x.png'), null);
  assert.equal(keptPath('u', 'panorama/images/a/bg_1.vtex_c'), path.join('u', 'preview-backdrops', 'bg_1.webp'));
});

test('the game\'s JPEG goes to the window until it keeps a small copy, which comes back after', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-backdrop-'));
  try {
    const image = 'panorama/images/loadout_backgrounds/bg_1.vtex_c';
    const vtex = Buffer.from([8, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xd8, 0xff, 7, 0xff, 0xd9]);
    const read = (p: string) => (p === image ? vtex : null);
    assert.deepEqual(backdropPicture(dir, image, read), { jpeg: vtex.subarray(8) });
    assert.equal(backdropPicture(dir, 'panorama/images/none.vtex_c', read), null);
    assert.equal(backdropPicture(dir, '../x', read), null);
    assert.throws(() => keepBackdrop(dir, image, new Uint8Array([1, 2, 3, 4])), /not a webp/);
    assert.throws(() => keepBackdrop(dir, 'x/y.png', Buffer.from('RIFF')), /not a backdrop/);
    keepBackdrop(dir, image, Buffer.from('RIFFwebp'));
    assert.deepEqual(backdropPicture(dir, image, read), { kept: `data:image/webp;base64,${Buffer.from('RIFFwebp').toString('base64')}` });
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
