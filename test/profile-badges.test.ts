/* The profile's badges (renderer/profile/badges.ts): one set of four tiers for every category, a
 * number the window cannot know yet waits instead of counting as zero, presets rise by likes as
 * well as by publications, three are shown by the name, and a tier once reached stays. */
import test from 'node:test';
import assert from 'node:assert/strict';

(globalThis as Record<string, unknown>).window = { I18N_LANG: 'ru' };
(globalThis as Record<string, unknown>).L = (strings: TemplateStringsArray | string, ...values: unknown[]) => (typeof strings === 'string'
  ? strings
  : strings.reduce((out, part, i) => out + part + (i < values.length ? String(values[i]) : ''), ''));

const { BADGES, allBadges, awardTitle, badgeState, effectiveTier, featured, remember, risen, serverBadgeId, splitAwards, tierFor, withLevels } = await import('../renderer/profile/badges.ts');
type Metrics = Parameters<typeof allBadges>[0];

const none: Metrics = { tenureDays: null, likes: null, authored: null, downloads: null, presets: null, presetLikes: null, installed: 0, hours: 0 };
const def = (id: string) => BADGES.find((b) => b.id === id)!;

test('every category has four tiers, lowest first', () => {
  for (const b of BADGES) {
    assert.equal(b.tiers.length, 4, b.id);
    const needs = b.tiers.map((t) => t.need);
    assert.deepEqual([...needs].sort((x, y) => x - y), needs, b.id);
  }
});

test('a value reaches the highest tier it passes, and the progress is towards the next', () => {
  assert.equal(tierFor(0, [1, 5, 15, 50]), 0);
  assert.equal(tierFor(53, [1, 5, 15, 50]), 4);
  // the test profile's real numbers: 53 mods in the catalog, 107 thousand downloads
  const reach = badgeState(def('reach'), { ...none, downloads: 107_000 });
  assert.equal(reach.tier, 3);
  assert.equal(reach.next, 1_000_000);
  assert.ok(Math.abs(reach.progress - 7000 / 900_000) < 1e-9);
  const author = badgeState(def('author'), { ...none, authored: 53 });
  assert.deepEqual([author.tier, author.next, author.progress], [4, null, 1]);
});

test('a number the window cannot know yet waits, it does not count as zero', () => {
  const s = badgeState(def('tenure'), none);
  assert.equal(s.value, null);
  assert.equal(s.tier, 0);
});

test('presets rise by likes as far as by publications', () => {
  assert.equal(badgeState(def('presets'), { ...none, presets: 1, presetLikes: 0 }).tier, 1);
  assert.equal(badgeState(def('presets'), { ...none, presets: 1, presetLikes: 120 }).tier, 3);
  assert.equal(badgeState(def('presets'), { ...none, presets: 0, presetLikes: 24 }).tier, 0, 'likes alone do not open the first tier');
});

test('three by the name: the picked ones while earned, else the highest', () => {
  const states = allBadges({ ...none, authored: 53, downloads: 107_000, installed: 12, hours: 0 });
  assert.deepEqual(featured(states, []).map((s) => s.def.id), ['author', 'reach', 'collector']);
  assert.deepEqual(featured(states, ['collector', 'hours']).map((s) => s.def.id), ['collector'], 'an unearned pick is skipped');
});

test('the first look remembers without a toast; a tier once reached is never lowered', () => {
  const now = allBadges({ ...none, authored: 5 });
  assert.deepEqual(risen(now, null), []);
  const seen = remember(now, null);
  assert.equal(seen.author, 2);
  assert.deepEqual(risen(allBadges({ ...none, authored: 15 }), seen).map((s) => s.def.id), ['author']);
  assert.equal(remember(allBadges({ ...none, authored: 1 }), seen).author, 2);
});

test('a moderator-set level lifts a badge above its numbers and never lowers it', () => {
  assert.deepEqual(effectiveTier(1, 3), { tier: 3, raised: true });
  assert.deepEqual(effectiveTier(3, 2), { tier: 3, raised: false });
  assert.deepEqual(effectiveTier(2, undefined), { tier: 2, raised: false });
  assert.deepEqual(effectiveTier(0, 9), { tier: 4, raised: true }, 'clamped to four');
  assert.deepEqual(effectiveTier(0, 0), { tier: 0, raised: false }, 'zero clears');
});

test('levels are laid over the badges by the service names: the likes badge is "liked"', () => {
  assert.equal(serverBadgeId('loved'), 'liked');
  assert.equal(serverBadgeId('reach'), 'reach');
  const base = allBadges({ ...none, likes: 30, authored: 5 });
  const lifted = withLevels(base, { liked: 4, author: 1, hours: 2 });
  const by = (id: string) => lifted.find((s) => s.def.id === id)!;
  assert.equal(by('loved').tier, 4);
  assert.equal(by('loved').raised, true);
  assert.equal(by('loved').next, null);
  assert.equal(by('author').tier, 2, 'a lower level changes nothing');
  assert.equal(by('author').raised, undefined);
  assert.equal(by('hours').tier, 2);
  assert.equal(by('hours').next, 200);
  assert.equal(withLevels(base, undefined), base);
});

test('awards stand apart from events, and a level name follows the award name', () => {
  const list = [{ id: 'a', kind: 'event' }, { id: 'verified', kind: 'award' }, { id: 'b' }, { id: 'hall-of-fame', kind: 'award' }];
  const { awards, events } = splitAwards(list);
  assert.deepEqual(awards.map((e) => e.id), ['verified', 'hall-of-fame']);
  assert.deepEqual(events.map((e) => e.id), ['a', 'b']);
  assert.equal(awardTitle({ name: 'Зал славы', tierName: 'Легенда' }), 'Зал славы · Легенда');
  assert.equal(awardTitle({ name: 'Проверенный', tierName: null }), 'Проверенный');
});
