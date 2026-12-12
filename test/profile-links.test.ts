/* The links on a profile (renderer/profile/links.ts): a nickname becomes its service's address,
 * a link stays on its own service's domain and on https, and the stored list is read only in its
 * shape. */
import test from 'node:test';
import assert from 'node:assert/strict';

import { normalizeLink, readLinks, shortLink, MAX_LINKS } from '../renderer/profile/links.ts';

const url = (r: ReturnType<typeof normalizeLink>) => ('url' in r ? r.url : r.error);

test('a nickname becomes the service address', () => {
  assert.equal(url(normalizeLink('telegram', '@harlord')), 'https://t.me/harlord');
  assert.equal(url(normalizeLink('github', 'HarlordLeg')), 'https://github.com/HarlordLeg');
  assert.equal(url(normalizeLink('steam', '76561198000000000')), 'https://steamcommunity.com/profiles/76561198000000000');
  assert.equal(url(normalizeLink('steam', 'harlord')), 'https://steamcommunity.com/id/harlord');
  assert.equal(url(normalizeLink('youtube', '@channel')), 'https://www.youtube.com/@channel');
  assert.equal(url(normalizeLink('discord', 'harlord')), 'name', 'a Discord name is not an address, only an id or an invite');
});

test('an address stays on its own service and on https', () => {
  assert.equal(url(normalizeLink('github', 'github.com/HarlordLeg')), 'https://github.com/HarlordLeg');
  assert.equal(url(normalizeLink('steam', 'https://steamcommunity.com/id/x/')), 'https://steamcommunity.com/id/x/');
  assert.equal(url(normalizeLink('steam', 'https://steamcommunity.com.evil.example/id/x')), 'host');
  assert.equal(url(normalizeLink('steam', 'https://steamcommunlty.com/id/x')), 'host');
  assert.equal(url(normalizeLink('github', 'http://github.com/x')), 'scheme');
  assert.equal(url(normalizeLink('site', 'javascript:alert(1)')), 'scheme');
  assert.equal(url(normalizeLink('site', 'https://user:pw@example.com')), 'scheme');
  assert.equal(url(normalizeLink('site', 'example.com/me')), 'https://example.com/me');
  assert.equal(url(normalizeLink('youtube', 'https://m.youtube.com/@x')), 'https://m.youtube.com/@x');
  assert.equal(url(normalizeLink('telegram', '  ')), 'empty');
});

test('the stored list keeps known services, no repeats, at most the limit', () => {
  const many = Array.from({ length: 12 }, (_, i) => ({ type: 'site', url: `https://example.com/${i}` }));
  assert.equal(readLinks(many).length, MAX_LINKS);
  assert.deepEqual(readLinks([
    { type: 'github', url: 'https://github.com/a' },
    { type: 'github', url: 'https://github.com/a' },
    { type: 'myspace', url: 'https://myspace.com/a' },
    { type: 'steam', url: 'https://evil.example' },
    'nope',
  ]), [{ type: 'github', url: 'https://github.com/a' }]);
  assert.deepEqual(readLinks(null), []);
});

test('a link as people read it', () => {
  assert.equal(shortLink('https://www.twitch.tv/harlord/'), 'twitch.tv/harlord');
  assert.equal(shortLink('https://t.me/harlord'), 't.me/harlord');
});
