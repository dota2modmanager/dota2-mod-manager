// A menu background over Dota's 20 MB movie limit plays as a black screen (Discord, 2026-12-03),
// so the encoder (renderer/catalog/background/encode.ts) aims the bitrate under it.
import test from 'node:test';
import assert from 'node:assert/strict';
import { bitrateFor, MAX_BYTES, MAX_SECONDS } from '../renderer/catalog/background/encode.ts';

test('the longest 1080p clip is aimed under the menu movie limit', () => {
  const bits = bitrateFor(1920, 1080, true, false, MAX_SECONDS);
  assert.ok((bits * MAX_SECONDS) / 8 < MAX_BYTES * 0.8, `${bits} bit/s for ${MAX_SECONDS} s`);
  assert.ok(MAX_BYTES <= 20 * 1024 * 1024);
});

test('a short clip keeps the full bitrate', () => {
  assert.equal(bitrateFor(1920, 1080, true, false, 5), 4_976_640);
  assert.equal(bitrateFor(1920, 1080, false, false, 2), 2_000_000);
});
