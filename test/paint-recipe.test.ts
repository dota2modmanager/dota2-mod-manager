/* A hero's paint finer than a layer (src/paint-recipe.ts), the player's drawings and the PNG steps
 * beside them (src/paint-art.ts), and a model's parts (src/hero-paint-parts.ts). Ported from main's
 * paint_recipe.rs, png_paint.rs, paint_art.rs and hero_paint_parts.rs tests. */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { Recipe, ZONES, editMask, gradientPixel, paintTexture, parseLook, partOf, splitKey, zoneOf, zoneShares, zoneWeights } from '../src/paint-recipe.ts';
import { allArt, channelPng, composeArt, decodeRgba, loadArt, repaintPng, saveArt, shrinkPng } from '../src/paint-art.ts';
import { partsView } from '../src/hero-paint-parts.ts';
import { encodePng } from '../src/png-strip.ts';
import { parsePaint } from '../src/recolor-modes.ts';

const plain = (rgb: [number, number, number], mode: 'tint' | 'full' = 'tint') => { const r = new Recipe(); r.base.color = { rgb, mode }; return r; };

test('a trio darkens the metal, lights the highlights and colours the rest', () => {
  const look = parseLook('#c8101e:trio;t=f0f0f0;k=101014')!;
  assert.equal(look.color!.mode, 'trio');
  const r = new Recipe();
  r.base = look;
  // grey metal, a white highlight and a blue cloth, one pixel each
  const px = new Uint8Array([90, 90, 92, 255, 245, 245, 245, 255, 40, 80, 220, 255]);
  assert.equal(paintTexture(px, 3, r), 3);
  assert.ok(px[0] < 80 && px[1] < 80 && px[2] < 85, `metal goes darker: ${px}`);
  assert.ok(px[4] > 200 && px[5] > 200, `light stays light: ${px}`);
  assert.ok(px[8] > 150 && px[9] < 60 && px[10] < 60, `colour takes the accent: ${px}`);
});

test('a value carries colour, mode and material', () => {
  const l = parseLook('#ff0000:full;m=100;g=80')!;
  assert.deepEqual(l.color, { rgb: [255, 0, 0], mode: 'full' });
  assert.deepEqual(l.mats, [100, 80, null, null, null]);
  assert.equal(parseLook('keep;d=0')!.mats[4], 0, 'the detail off');
  const keep = parseLook('keep;s=0')!;
  assert.equal(keep.color, null);
  assert.equal(keep.mats[2], 0);
  assert.equal(parseLook('keep'), null, 'nothing to change');
  assert.equal(parseLook('#ff0000;m=101'), null);
  assert.equal(parseLook('#ff0000;x=1'), null);
  assert.equal(parseLook('#ff0000;m'), null);
  assert.equal(parseLook('x'.repeat(81)), null);
  assert.equal(parseLook(7), null);
  assert.equal(parseLook('#00ff00')!.color!.mode, 'tint', 'the old form still reads');
  assert.deepEqual(parsePaint('#ABCDEF:GRAD'), { hex: '#abcdef', mode: 'grad' });
});

test('keys name a part and a zone', () => {
  assert.deepEqual(splitKey('body'), { layer: 'body', part: null, zone: null });
  assert.deepEqual(splitKey('itemModel:4521@helmet_color~light'), { layer: 'itemModel:4521', part: 'helmet_color', zone: 1 });
  assert.equal(splitKey('body~nope'), null);
  assert.equal(splitKey('body@Bad/Part'), null);
  assert.equal(splitKey('@x'), null);
  assert.equal(partOf('materials/models/heroes/knight/helmet_color_tga_72202aee.vtex_c'), 'helmet_color');
  assert.equal(partOf('materials/models/heroes/knight/blade_color_psd_15c5096.vtex_c'), 'blade_color');
});

test('zones follow the pixel\'s own colour, meet softly and weigh to one', () => {
  assert.equal(ZONES[zoneOf([10, 10, 12])], 'dark');
  assert.equal(ZONES[zoneOf([180, 180, 185])], 'light');
  assert.equal(ZONES[zoneOf([200, 20, 20])], 'red');
  assert.equal(ZONES[zoneOf([210, 170, 40])], 'yellow');
  assert.equal(ZONES[zoneOf([40, 60, 200])], 'blue');
  for (const px of [[10, 10, 12], [180, 180, 185], [200, 20, 20], [150, 160, 230], [40, 41, 60]] as [number, number, number][]) {
    const w = zoneWeights(px);
    assert.ok(Math.abs(w.reduce((a, b) => a + b, 0) - 1) < 1e-9, String(px));
    assert.equal(w.indexOf(Math.max(...w)), zoneOf(px), String(px));
  }
  // a pale blue right on the grey border is in both
  const w = zoneWeights([170, 175, 210]);
  assert.ok(w[1] > 0.1 && w[7] > 0.1, String(w));
});

test('a gradient takes dark to one colour and light to the other', () => {
  const look = parseLook('#101014:grad;t=ffb020;m=0')!;
  assert.equal(look.color!.mode, 'grad');
  assert.deepEqual(look.to, [255, 176, 32]);
  assert.equal(parseLook('#101014:grad;t=xyz'), null);
  assert.deepEqual(gradientPixel([20, 20, 20], [16, 16, 20], [255, 176, 32], 0.5), [16, 16, 20]);
  assert.deepEqual(gradientPixel([240, 240, 250], [16, 16, 20], [255, 176, 32], 0.5), [255, 176, 32]);
  // the meeting point moved up: a mid grey stays on the dark side
  assert.deepEqual(gradientPixel([128, 128, 128], [0, 0, 0], [255, 255, 255], 0.8), [0, 0, 0]);
  assert.equal(parseLook('#000000:grad;t=ffffff;b=70')!.at, 70);
  const px = new Uint8Array([20, 20, 20, 255, 240, 240, 250, 255]);
  const r = new Recipe();
  r.base = look;
  assert.equal(paintTexture(px, 2, r), 2);
  assert.deepEqual([...px.subarray(4, 7)], [255, 176, 32], 'light to gold');
});

test('the precise key wins', () => {
  const v = { body: '#ff0000;m=10', 'body@helmet_color': '#00ff00', 'body~light': '#0000ff:full;g=90', 'body@blade_color~light': 'keep;m=100', 'body@x~nope': '#ffffff', other: 'bad' };
  const helmet = Recipe.of(v, 'body', 'helmet_color');
  assert.deepEqual(helmet.base.color!.rgb, [0, 255, 0], 'the part over the layer');
  assert.equal(helmet.base.mats[0], 10, 'the layer\'s material where the part has none');
  assert.deepEqual(helmet.lookAt(1).look.color!.rgb, [0, 0, 255]);
  assert.equal(helmet.matAt(1, 1), 90);
  assert.equal(helmet.matAt(4, 0), 10);
  const blade = Recipe.of(v, 'body', 'blade_color');
  assert.equal(blade.matAt(1, 0), 100, 'the part\'s zone over the layer\'s');
  assert.deepEqual(blade.lookAt(1).look.color!.rgb, [0, 0, 255], 'the layer\'s zone colour stays');
  assert.ok(Recipe.of(v, 'itemModel:1', 'x').isEmpty());
  // the order the keys come in does not matter
  const back = Recipe.of(Object.fromEntries(Object.entries(v).reverse()), 'body', 'helmet_color');
  assert.deepEqual(back.base, helmet.base);
});

test('a zone paints its greys too', () => {
  const px = new Uint8Array([150, 150, 150, 255, 200, 30, 30, 255]);
  const r = plain([0, 0, 255]);
  assert.equal(paintTexture(new Uint8Array(px), 2, r), 1, 'the layer\'s tint leaves the grey');
  r.zones[1].color = { rgb: [0, 0, 255], mode: 'tint' };
  assert.equal(paintTexture(px, 2, r), 2, 'the grey zone\'s own colour takes it');
  assert.ok(px[2] > px[0], 'now blue');
  assert.equal(paintTexture(new Uint8Array([1, 2, 3, 255]), 1, new Recipe()), 0, 'no colour: nothing');
});

test('a mask takes the material where its zone says', () => {
  const color = new Uint8Array([150, 150, 150, 255, 200, 30, 30, 255]);
  const mask = new Uint8Array([10, 10, 10, 10, 10, 10, 10, 10]);
  const r = new Recipe();
  r.zones[1].mats = [100, 100, 0, null, null];
  assert.equal(editMask(mask, 2, 2, color, 2, r), 2);
  assert.deepEqual([...mask.subarray(0, 4)], [0, 10, 10, 255], 'shine to 0, gloss to 255, rim as it was');
  assert.deepEqual([...mask.subarray(4)], [10, 10, 10, 10], 'the red pixel keeps its own');
  let m1 = new Uint8Array(8);
  editMask(m1, 2, 1, color, 2, r);
  assert.deepEqual([...m1], [0, 0, 255, 0, 0, 0, 0, 0], 'metalness is masks 1\'s blue');
  r.zones[1].mats[4] = 0;
  m1 = new Uint8Array([200, 0, 0, 0, 200, 0, 0, 0]);
  editMask(m1, 2, 1, color, 2, r);
  assert.deepEqual([m1[0], m1[4]], [0, 200], 'the detail is masks 1\'s red, off where the zone says');
  // a mask of another size reads the colour where its pixel falls
  const small = new Uint8Array(4);
  r.zones[2].mats[0] = 50;
  editMask(small, 1, 1, color, 2, r);
  assert.equal(small[2], 255, 'the first colour pixel is grey: full metal');
});

test('shares list the zones a texture has', () => {
  const s = zoneShares(new Uint8Array([150, 150, 150, 255, 200, 30, 30, 255, 200, 30, 30, 255, 0, 0, 0, 0]));
  assert.deepEqual(s.map((x) => x[0]), [1, 2]);
  assert.ok(Math.abs(s[1][1] - 0.667) < 0.001);
  assert.equal(s[1][2], '#c81e1e');
  assert.deepEqual(zoneShares(new Uint8Array(8)), []);
});

test('a repaint keeps size and alpha, a channel comes out grey, a big picture is halved until it fits', () => {
  const png = encodePng(2, 1, Buffer.from([200, 10, 10, 255, 0, 0, 0, 0]));
  const painted = decodeRgba(repaintPng(png, plain([0, 0, 255])));
  assert.deepEqual([painted.width, painted.height, painted.rgba[7]], [2, 1, 0], 'a clear pixel stays clear');
  const grey = decodeRgba(channelPng(Buffer.from([200, 10, 10, 255, 0, 0, 0, 0]), 2, 1, 0));
  assert.deepEqual([grey.rgba[0], grey.rgba[4], grey.rgba[3]], [200, 0, 255]);
  const px = Buffer.from(Array.from({ length: 8 * 4 * 4 }, (_, i) => (i % 4 === 3 ? 255 : i % 200)));
  const big = encodePng(8, 4, px);
  assert.equal(shrinkPng(big, 8), null, 'one that fits stays as it is');
  const small = decodeRgba(shrinkPng(big, 3)!);
  assert.deepEqual([small.width, small.height, small.rgba.length, small.rgba[3]], [2, 1, 8, 255]);
  assert.throws(() => decodeRgba(Buffer.from('nope')), /cannot read/);
});

test('a drawing is kept per part and laid over the texture', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-art-'));
  try {
    // two pixels: the left one drawn on, the right one left alone
    const art = encodePng(2, 1, Buffer.from([200, 0, 0, 255, 0, 0, 0, 0]));
    saveArt(dir, 'tinker', 'itemModel:12@gun_color', art);
    assert.ok(loadArt(dir, 'tinker', 'itemModel:12@gun_color'));
    assert.deepEqual(Object.keys(allArt(dir, 'tinker')), ['itemModel:12@gun_color']);
    assert.deepEqual(allArt(dir, '../x'), {});
    assert.deepEqual(allArt(dir, 'nobody'), {});
    const base = encodePng(2, 1, Buffer.from([10, 20, 30, 40, 50, 60, 70, 80]));
    assert.deepEqual([...decodeRgba(composeArt(base, art)).rgba], [200, 0, 0, 40, 50, 60, 70, 80]);
    // a drawing of another size is stretched to the texture
    const wide = encodePng(4, 2, Buffer.alloc(32, 255));
    assert.deepEqual([...decodeRgba(composeArt(base, wide)).rgba.subarray(0, 4)], [255, 255, 255, 40]);
    saveArt(dir, 'tinker', 'itemModel:12@gun_color', null);
    assert.equal(loadArt(dir, 'tinker', 'itemModel:12@gun_color'), null);
    for (const bad of ['body', 'body@a~red', 'body@../x', 'portrait@a', 'itemModel:x@a']) assert.throws(() => saveArt(dir, 'tinker', bad, art), /part/, bad);
    assert.throws(() => saveArt(dir, '../x', 'body@a', art), /part/);
    assert.throws(() => saveArt(dir, 'tinker', 'body@a', encodePng(5000, 1, Buffer.alloc(20000))), /too large/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('a part lists its materials and masks, and one name is one part', () => {
  const mats = new Map([['materials/x/helmet_color_tga_1.vtex_c', [{ vmat: 'materials/x/helmet.vmat', masks1: 'materials/x/helmet_detailmask_tga_2.vtex_c', masks2: null }]]]);
  const v = partsView(['materials/x/helmet_color_tga_1.vtex_c', 'materials/x/belt_color_tga_3.vtex_c'], mats);
  assert.deepEqual(v[0], { id: 'helmet_color', file: 'materials/x/helmet_color_tga_1.vtex_c', materials: ['materials/x/helmet.vmat'], masks: true });
  assert.equal(v[1].masks, false, 'no material found: nothing to change');
  assert.equal(partsView(['materials/x/blade_color_psd_1.vtex_c', 'materials/x/blade_color_psd_2.vtex_c'], mats).length, 1);
});
