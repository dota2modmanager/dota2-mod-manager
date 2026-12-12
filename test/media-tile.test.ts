/* A category tile asks for the app's 480-wide copy of its picture (renderer/ui/media.ts, tileSized;
 * crates/mm-core/src/catalog/preview_cache.rs, get_small); a clip or a sound is left as it is. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { THUMB_WIDTH, TILE_WIDTH, cardSrcset, thumbSized, tileSized } from '../renderer/ui/media.ts';
import { RAW_BASE } from '../renderer/core/constants.ts';

const P = `${RAW_BASE}/assets/previews`;

test('a catalog picture asks for its smaller copy, a clip and a sound do not', () => {
  assert.equal(tileSized(`${P}/categories/shaders.webp`), `${P}/categories/shaders.webp?w=${TILE_WIDTH}`);
  assert.equal(thumbSized(`${P}/heroes/a.png?v=2`), `${P}/heroes/a.png?v=2&w=${THUMB_WIDTH}`);
  assert.equal(tileSized(`${P}/heroes/clip.mp4`), `${P}/heroes/clip.mp4`);
  assert.equal(thumbSized(`${P}/sounds/hit.mp3`), `${P}/sounds/hit.mp3`);
  assert.equal(tileSized(null), null);
});

test('a picture from outside the catalog is left as it is: only the catalog store shrinks', () => {
  assert.equal(thumbSized('https://example.com/a.png'), 'https://example.com/a.png');
  assert.equal(thumbSized('data:image/png;base64,AAAA'), 'data:image/png;base64,AAAA');
});

test('the widths asked for are the ones the app makes', () => {
  // preview_cache.rs WIDTHS: any other width is served full size
  assert.deepEqual([THUMB_WIDTH, TILE_WIDTH], [160, 480]);
});

test('a card offers its picture at the widths a card needs, then whole', () => {
  const url = `${RAW_BASE}/assets/previews/heroes/Some%20Mod.webp`;
  assert.equal(cardSrcset(url), `${url}?w=480 480w, ${url}?w=720 720w, ${url} 1920w`);
  assert.equal(cardSrcset(`${RAW_BASE}/assets/previews/heroes/clip.mp4`), null, 'a clip has one size');
  assert.equal(cardSrcset('https://example.com/a.png'), null, 'only the catalog shrinks its pictures');
  assert.equal(cardSrcset(null), null);
  // at 143% the card is drawn larger than sizes="auto" measures it: the widths are told as smaller
  assert.equal(cardSrcset(url, 1.43), `${url}?w=480 336w, ${url}?w=720 503w, ${url} 1343w`);
});
