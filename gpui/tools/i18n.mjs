// Writes the web renderer's translation tables (renderer/i18n.js, renderer/locales/*.js) as one
// JSON file for the GPUI window, keyed by the Russian source as there: run after they change.
//   node gpui/tools/i18n.mjs
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';

const root = path.join(path.dirname(new URL(import.meta.url).pathname), '..', '..');
const window = { localStorage: { getItem: () => 'ru' } };
const ctx = vm.createContext({ window, localStorage: window.localStorage, console });
// each file in a scope of its own: they all declare a const EN
const run = (rel, tail = '') => vm.runInContext('{' + fs.readFileSync(path.join(root, rel), 'utf8') + tail + '\n}', ctx, { filename: rel });
// i18n.js keeps its main table in a const: hand it out
run('renderer/i18n.js', '\n;window.__EN = EN;');
// en-more.js sets window.EN_MORE and the other English files add to it: it goes first, as the
// page loads it
const files = fs.readdirSync(path.join(root, 'renderer/locales')).filter((f) => f.endsWith('.js')).sort();
for (const f of ['en-more.js', ...files.filter((f) => f !== 'en-more.js')]) run(`renderer/locales/${f}`);
const out = {
  en: { ...window.EN_MORE, ...window.__EN },
  enPlural: window.EN_PLURAL,
  zh: window.ZH_CN,
  zhPlural: window.ZH_CN_PLURAL ?? {},
};
const file = path.join(root, 'gpui/app/assets/i18n.json');
fs.writeFileSync(file, JSON.stringify(out));
console.log(file, Object.keys(out.en).length, 'en', Object.keys(out.zh).length, 'zh');
