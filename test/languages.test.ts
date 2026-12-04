/// <reference lib="dom" />
/// <reference path="../renderer/globals.d.ts" />
/* The languages in renderer/locales/<code>.json and crates/mm-core/data/i18n-<code>.json.
 *
 * What is held here is that what a language has is right: every value fills the same {n} as its
 * Russian key, keeps the same tags, and is not left in Russian. What is not held is that it has
 * everything: a string added later shows in English until somebody translates it, as Chinese does
 * (DECISIONS.md), so no pull request has to be written in seven languages. */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { render as uninstallLangs, LANGS, OUT as UNINSTALL_LANGS } from '../tools/dev/uninstall-langs.mjs';

const read = (file: string) => fs.readFileSync(new URL('../' + file, import.meta.url), 'utf8');
const placeholders = (value: string) => (value.match(/\{\d+\}/g) || []).sort().join(',');
const tags = (value: string) => (value.match(/<\/?[a-z][a-z0-9]*/gi) || []).map((t) => t.toLowerCase()).sort().join(',');
type Table = { strings: Record<string, string>; plural: Record<string, Record<string, string>> };
const table = (lang: string): Table => JSON.parse(read(`renderer/locales/${lang}.json`));

function renderer(lang: string) {
  const context = vm.createContext({ window: {}, console, Intl, localStorage: { getItem: () => lang } });
  vm.runInContext(`{\n${read('renderer/locales/en-more.js')}\n}`, context);
  vm.runInContext(read('renderer/i18n.js'), context);
  for (const code of LANGS) context.window.L10N[code] = table(code);
  return context;
}

test('the window, the core and the removal tool name the same languages', () => {
  const window = renderer('en').window;
  const ui: string[] = window.UI_LANGS.map((l: { code: string }) => l.code);
  const core = [...read('crates/mm-core/src/app/i18n.rs').matchAll(/Lang::\w+ => "([a-zA-Z-]+)",\n/g)].map((m) => m[1]);
  for (const code of ui) assert.ok(core.includes(code), `the core has no ${code}`);
  for (const code of LANGS) assert.ok(ui.includes(code), `the window has no ${code}`);
  assert.equal(window.uiLang('pt-BR'), 'pt-BR');
  assert.equal(window.uiLang('de'), 'en');
});

for (const lang of LANGS) {
  test(`${lang}: every string fills what its Russian fills, keeps its tags and is not left in Russian`, () => {
    const native: [string, string][] = JSON.parse(read(`crates/mm-core/data/i18n-${lang}.json`));
    const entries = [...Object.entries(table(lang).strings), ...native];
    assert.ok(entries.length > 2000, 'a language file with almost nothing in it');
    for (const [ru, text] of entries) {
      assert.ok(typeof text === 'string' && text.trim(), `empty: ${ru}`);
      assert.equal(placeholders(text), placeholders(ru), `placeholders: ${ru}`);
      assert.equal(tags(text), tags(ru), `tags: ${ru}`);
      // Ukrainian is written in Cyrillic too, so for it only the letters Russian alone has
      if (lang === 'uk') assert.doesNotMatch(text, /[ЫыЭэЁёЪъ]/, `Russian left: ${ru}`);
      else assert.doesNotMatch(text, /[А-Яа-яЁё]/, `Cyrillic left: ${ru}`);
    }
  });

  test(`${lang}: plural() has a word for every count`, () => {
    const { plural } = table(lang);
    const categories = new Intl.PluralRules(lang).resolvedOptions().pluralCategories;
    for (const many of Object.keys(renderer('en').window.EN_PLURAL)) {
      for (const category of categories) assert.ok(plural[many]?.[category], `${many}: no ${category}`);
    }
  });
}

test('the window shows a language through the real entry points, and English for what it lacks', () => {
  const context = renderer('uk');
  assert.equal(context.window.tr('Настройки'), 'Налаштування');
  assert.equal(vm.runInContext('L`Язык переключён на ${"Polski"}`', context), 'Мову змінено на Polski');
  context.window.I18N_LANG = 'es';
  delete context.window.L10N.es.strings['Настройки'];
  assert.equal(context.window.tr('Настройки'), 'Settings');
});

test('the removal window carries its strings in every language', () => {
  assert.equal(fs.readFileSync(UNINSTALL_LANGS, 'utf8'), uninstallLangs(), 'run node tools/dev/uninstall-langs.mjs');
});
