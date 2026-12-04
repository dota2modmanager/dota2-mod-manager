/* What the profile exchanges with the account service (renderer/profile/server.ts, person.ts, the
 * event pins of badges.ts). */
import test from 'node:test';
import assert from 'node:assert/strict';

(globalThis as Record<string, unknown>).window = { I18N_LANG: 'ru' };
(globalThis as Record<string, unknown>).L = (strings: TemplateStringsArray | string, ...values: unknown[]) => (typeof strings === 'string'
  ? strings
  : strings.reduce((out, part, i) => out + part + (i < values.length ? String(values[i]) : ''), ''));

const s = await import('../renderer/profile/server.ts');
const person = await import('../renderer/profile/person.ts');
const b = await import('../renderer/profile/badges.ts');
const { DEFAULT_PRIVACY } = await import('../renderer/profile/privacy.ts');

test('the choice is the settings in the worker\'s shape, and compared by value', () => {
  const c = s.toChoice({ ...DEFAULT_PRIVACY, profile: 'public' }, [{ type: 'github', url: 'https://github.com/a' }], ['heroes/X'], ['tenure']);
  assert.equal(c.visibility, 'public');
  assert.equal(c.show.works, true);
  assert.equal(c.show.likes, false);
  assert.deepEqual(c.pinned, { works: ['heroes/X'], badges: ['tenure'] });
  assert.equal(s.sameChoice(structuredClone(c), c), true);
  assert.equal(s.sameChoice({ ...c, visibility: 'private' }, c), false);
  assert.equal(s.sameChoice({ ...c, pinned: { works: [], badges: ['tenure'] } }, c), false);
  assert.equal(s.sameChoice(null, c), false);
});

test('claims split into confirmed, waiting and the refusals nobody has answered with a better one', () => {
  const mk = (author: string, status: 'pending' | 'approved' | 'rejected', reason: string | null = null) => ({ author, status, reason, created: 1, decided: null });
  const v = s.claimView([mk('a', 'approved'), mk('b', 'pending'), mk('c', 'rejected', 'no'), mk('a', 'rejected'), mk('b', 'rejected')]);
  assert.deepEqual(v.confirmed, ['a']);
  assert.deepEqual(v.pending.map((c) => c.author), ['b']);
  assert.deepEqual(v.rejected.map((c) => c.author), ['c']);
});

test('refusal codes have words', () => {
  for (const code of ['author_taken', 'author_claimed', 'too_many_claims', 'not_a_maker']) assert.notEqual(s.accountErrorText(code, 'raw'), 'raw');
  assert.equal(s.accountErrorText('weird', 'raw'), 'raw');
});

test('the picker leaves out taken and own names and filters by a part of the name', () => {
  const cat = [{ name: 'Alpha', count: 2 }, { name: 'Beta', count: 9 }, { name: 'Gamma', count: 5 }, { name: 'alphabet', count: 1 }];
  assert.deepEqual(s.pickable(cat, ['gamma'], ['BETA'], '').map((x) => x.name), ['Alpha', 'alphabet']);
  assert.deepEqual(s.pickable(cat, [], [], 'PHA').map((x) => x.name), ['Alpha', 'alphabet']);
});

test('an event id is lower case letters, digits and dashes', () => {
  assert.equal(s.validEventId('halloween-2026'), true);
  assert.equal(s.validEventId('Bad Id'), false);
});

test('a stamp in seconds or milliseconds is one date', () => {
  assert.equal(s.stampDate(1_700_000_000), s.stampDate(1_700_000_000_000));
  assert.equal(s.stampDate(0), '');
});

test('event badges are picked by the name as event:id, three at most with the tiers', () => {
  const events = [{ id: 'halloween-2026', name: 'H', about: '', icon: '', at: 1 }];
  const none = { tenureDays: null, likes: null, authored: 5, downloads: null, presets: null, presetLikes: null, installed: 0, hours: 0 };
  const states = b.allBadges(none);
  const items = b.featuredItems(states, events, ['event:halloween-2026', 'author', 'event:gone']);
  assert.deepEqual(items.map(b.featuredId), ['event:halloween-2026', 'author']);
  // an event is never shown unpicked
  assert.deepEqual(b.featuredItems(states, events, []).map(b.featuredId), ['author']);
  assert.deepEqual(b.togglePicked(['a', 'b', 'c'], 'd'), ['b', 'c', 'd']);
  assert.deepEqual(b.togglePicked(['a', 'b'], 'a'), ['b']);
});

test('another person\'s profile shows what the reply holds', () => {
  const base = { handle: 'abc0123xyz', name: 'N', avatar: null, frame: null, label: null, authors: [], private: false, pinnedBadges: [], events: [] };
  assert.deepEqual(person.personSections({ ...base, private: true }), []);
  assert.deepEqual(person.personSections({ ...base, pinnedWorks: [], links: [{ type: 'site', url: 'https://x.y' }], presets: [], statsId: 'a'.repeat(24) }),
    ['works', 'links', 'presets', 'stats']);
  assert.deepEqual(person.readPresets([{ name: 'A', likes: 2 }, { likes: 1 }, 5]), [{ name: 'A', likes: 2, dislikes: 0 }]);
  const m = person.personMetrics({ ...base, badges: { tenureDays: 400, presets: 1, presetLikes: 0, events: [] } }, { authored: 3, likes: 1, downloads: 2 }, { hours: 12, installed: 4, at: null });
  assert.deepEqual([m.tenureDays, m.authored, m.hours, m.installed], [400, 3, 12, 4]);
  assert.equal(person.personMetrics(base, null, null).tenureDays, null);
});

test('the Halloween badge is told from the events of the page', () => {
  assert.equal(s.hasPumpkin(undefined), false);
  assert.equal(s.hasPumpkin([{ id: 'beta-2025' }]), false);
  assert.equal(s.hasPumpkin([{ id: 'x' }, { id: 'halloween-2026' }]), true);
});
