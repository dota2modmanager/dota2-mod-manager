/* Who sees what of the profile (renderer/profile/privacy.ts): a new profile starts closed, a
 * stored value is trusted only in its own shape, and a closed profile shows no section whatever
 * the switches say. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { DEFAULT_PRIVACY, readPrivacy, visibleSections, withSection, withVisibility } from '../renderer/profile/privacy.ts';

test('a new profile starts closed', () => {
  assert.deepEqual(readPrivacy(undefined), DEFAULT_PRIVACY);
  assert.deepEqual(visibleSections(readPrivacy(null)), []);
});

test('a stored value is read only in its own shape', () => {
  const p = readPrivacy({ profile: 'public', show: { likes: true, stats: 'yes', extra: true } });
  assert.equal(p.profile, 'public');
  assert.equal(p.show.likes, true);
  assert.equal(p.show.stats, false, 'a switch that is not a boolean keeps the default');
  assert.ok(!('extra' in p.show));
  assert.equal(readPrivacy({ profile: 'everyone' }).profile, 'private');
});

test('open shows the sections switched on, in the page order; closed shows none', () => {
  const open = withVisibility(DEFAULT_PRIVACY, 'public');
  assert.deepEqual(visibleSections(open), ['works', 'badges', 'links', 'presets']);
  assert.deepEqual(visibleSections(withSection(open, 'likes', true)), ['works', 'badges', 'links', 'presets', 'likes']);
  assert.deepEqual(visibleSections(withSection(DEFAULT_PRIVACY, 'likes', true)), []);
  assert.equal(DEFAULT_PRIVACY.show.likes, false, 'changing a copy leaves the default alone');
});
