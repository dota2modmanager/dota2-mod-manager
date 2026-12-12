import test from 'node:test';
import assert from 'node:assert/strict';

import { rainTile, roleLook } from '../renderer/creator/roles.ts';

test('a role the site knows has its colours, a member only the chip, nobody the accent', () => {
  assert.deepEqual(roleLook('moderator'), { card: '#2f8f4e', chip: '#4caf64', glow: null, rain: null });
  assert.equal(roleLook('ModManager').rain, '#b79cff');
  assert.equal(roleLook('modmaker').glow, '#a78bfa');
  assert.deepEqual(roleLook('member'), { card: null, chip: '#a8906c', glow: null, rain: null });
  assert.deepEqual(roleLook(null), { card: null, chip: null, glow: null, rain: null });
  assert.deepEqual(roleLook(''), { card: null, chip: null, glow: null, rain: null });
});

test('a role the site has no colour for still reads as one, in grey', () => {
  assert.deepEqual(roleLook('somethingnew'), { card: '#64748b', chip: '#64748b', glow: null, rain: null });
});

test('the streak tile carries its colour inside the picture', () => {
  const tile = rainTile('#67e8f9');
  assert.match(tile, /^url\("data:image\/svg\+xml,/);
  assert.ok(tile.includes(encodeURIComponent('#67e8f9')));
});
