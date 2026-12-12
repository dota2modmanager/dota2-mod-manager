/// <reference lib="dom" />
/// <reference path="../renderer/globals.d.ts" />
/* The one list of the window's languages, and the way a further language plugs in.
 *
 * renderer/i18n.js (window.UI_LANGS) and src/i18n.ts (Lang) name the same
 * languages, and a language on window.L10N reaches the screen through the real entry points, with
 * English for whatever it has not translated yet. */
import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const read = (file: string) => fs.readFileSync(new URL("../" + file, import.meta.url), "utf8");

function renderer(lang: string) {
  const context = vm.createContext({
    window: {},
    console,
    Intl,
    localStorage: { getItem: () => lang },
  });
  vm.runInContext(`{\n${read("renderer/locales/en-more.js")}\n}`, context);
  vm.runInContext(read("renderer/i18n.js"), context);
  return context;
}

test("the window and the core name the same languages", () => {
  const window = renderer("en").window;
  const ui: string[] = window.UI_LANGS.map((l: { code: string }) => l.code);
  // a Windows checkout has CRLF line ends, so the pattern stops at the comma, not at the newline
  const lang = read("src/i18n.ts").match(/export type Lang = ([^;]+);/);
  assert.ok(lang, "src/i18n.ts names its languages");
  const core = [...lang[1].matchAll(/'([a-zA-Z-]+)'/g)].map((m) => m[1]);
  for (const code of ui) assert.ok(core.includes(code), `the core has no ${code}`);
  for (const code of ["en", "ru", "zh-CN"])
    assert.ok(ui.includes(code), `the window has no ${code}`);
  assert.equal(window.uiLang("zh-CN"), "zh-CN");
  assert.equal(window.uiLang("de"), "en");
});

test("a saved language the window does not know opens in English", () => {
  assert.equal(renderer("de").window.I18N_LANG, "en");
  assert.equal(renderer("ru").window.I18N_LANG, "ru");
});

test("a language on window.L10N shows through tr and L, and English for what it lacks", () => {
  const context = renderer("en");
  context.window.I18N_LANG = "xx";
  context.window.L10N.xx = {
    strings: { Настройки: "Ajustes", "Язык переключён на {0}": "Idioma: {0}" },
    plural: {},
  };
  assert.equal(context.window.tr("Настройки"), "Ajustes");
  assert.equal(vm.runInContext('L`Язык переключён на ${"Xx"}`', context), "Idioma: Xx");
  delete context.window.L10N.xx.strings["Настройки"];
  assert.equal(context.window.tr("Настройки"), "Settings");
});
