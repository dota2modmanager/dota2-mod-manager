/* The credits in the mod window (renderer/ui/credit-chips.ts): where the app can open people, a
 * name opens the person in the app and their page is the small button beside it; a sender, who
 * has no page in the app, and a window that cannot open people keep the name as the link. */
import test from 'node:test';
import assert from 'node:assert/strict';

(globalThis as Record<string, unknown>).window = { I18N_LANG: 'ru' };
(globalThis as Record<string, unknown>).L = (strings: TemplateStringsArray | string, ...values: unknown[]) => (typeof strings === 'string'
  ? strings
  : strings.reduce((out, part, i) => out + part + (i < values.length ? String(values[i]) : ''), ''));

const { creditChipsHtml } = await import('../renderer/ui/credit-chips.ts');

const author = { role: 'author' as const, name: 'Harlord', href: 'https://t.me/harlord' };
const sender = { role: 'sender' as const, name: 'Bot', href: 'https://example.com/bot' };

test('in the app a name opens the person, and the page is the button beside it', () => {
  const html = creditChipsHtml([author], true);
  assert.match(html, /data-credit="0"/);
  assert.match(html, /data-credit-link="0"/);
  assert.doesNotMatch(html.slice(0, html.indexOf('data-credit-link')), /open_in_new<\/span><\/button>/, 'the name itself does not say it leaves the app');
});

test('a sender and a window without people keep the name as the link', () => {
  for (const html of [creditChipsHtml([sender], true), creditChipsHtml([author])]) {
    assert.doesNotMatch(html, /data-credit-link/);
    assert.match(html, /open_in_new/);
  }
});

test('a person with no page and no app is not a button that does nothing', () => {
  assert.match(creditChipsHtml([{ role: 'author', name: 'Nobody', href: null }]), /disabled/);
  assert.doesNotMatch(creditChipsHtml([{ role: 'author', name: 'Nobody', href: null }], true), /disabled/);
});
