import test from 'node:test';
import assert from 'node:assert/strict';
import {
  DEFAULT_LINE_STYLE,
  LINE_OPACITY_MAX,
  LINE_OPACITY_MIN,
  LINE_WIDTH_MAX,
  LINE_WIDTH_MIN,
  MAP_MARK_KEYS,
  MARK_DEFAULT_COLORS,
  isDefaultLineStyle,
  markColorHex,
  markPresets,
  normalizeHex,
  normalizeLineStyle,
  sameLineStyle,
  withMarkColor,
} from '../renderer/catalog/decor/line-style.ts';

test('normalizeLineStyle clamps bounds and drops unknown marks or invalid hex', () => {
  assert.deepEqual(normalizeLineStyle(null), DEFAULT_LINE_STYLE);
  const clamped = normalizeLineStyle({
    opacity: 9,
    width: 0.1,
    colors: {
      'terrain:camp-borders': '#ABCDEF',
      'terrain:unknown': '#112233',
      'terrain:rune-spots': 'cyan',
    },
  });
  assert.equal(clamped.opacity, LINE_OPACITY_MAX);
  assert.equal(clamped.width, LINE_WIDTH_MIN);
  assert.deepEqual(clamped.colors, { 'terrain:camp-borders': '#abcdef' });

  const low = normalizeLineStyle({ opacity: -5, width: 99 });
  assert.equal(low.opacity, LINE_OPACITY_MIN);
  assert.equal(low.width, LINE_WIDTH_MAX);
});

test('markPresets yields 8 unique swatches starting with stock colour and including red', () => {
  for (const mark of MAP_MARK_KEYS) {
    const presets = markPresets(mark);
    assert.equal(presets.length, 8, mark);
    assert.equal(new Set(presets).size, 8, `${mark} presets must be unique`);
    assert.equal(presets[0], MARK_DEFAULT_COLORS[mark], `${mark} stock colour must be first`);
    assert.ok(presets.includes('#eb2438') || presets.includes('#f2291f'), `${mark} must include red`);
  }
});

test('withMarkColor sets custom overrides and clears back to stock on null or stock hex', () => {
  const s1 = withMarkColor(DEFAULT_LINE_STYLE, 'terrain:camp-borders', '#112233');
  assert.equal(markColorHex(s1, 'terrain:camp-borders'), '#112233');
  assert.equal(isDefaultLineStyle(s1), false);
  assert.equal(sameLineStyle(s1, DEFAULT_LINE_STYLE), false);

  const s2 = withMarkColor(s1, 'terrain:camp-borders', MARK_DEFAULT_COLORS['terrain:camp-borders']);
  assert.deepEqual(s2.colors, {});
  assert.equal(isDefaultLineStyle(s2), true);

  const s3 = withMarkColor(s1, 'terrain:camp-borders', null);
  assert.deepEqual(s3.colors, {});
  assert.equal(normalizeHex('112233'), '#112233');
  assert.equal(normalizeHex('#xyz123'), null);
});
