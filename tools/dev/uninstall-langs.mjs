#!/usr/bin/env node
/* The removal window (renderer/uninstall.html) is classic scripts with no build, so it cannot import
 * locales/<code>.json the way the app does, and the whole files are 200 KB each for twenty strings.
 * This writes locales/uninstall-langs.js: the strings renderer/uninstall.js asks for, in every
 * language of locales/languages.ts. test/languages.test.ts fails when it is out of date.
 *
 *   node tools/dev/uninstall-langs.mjs           write it
 *   node tools/dev/uninstall-langs.mjs --check   exit 1 if what is there differs */
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
export const LANGS = ['uk', 'es', 'pt-BR', 'pl'];
export const OUT = path.join(root, 'renderer/locales/uninstall-langs.js');

/** The keys L`...` makes in a script: each ${...} becomes {0}, {1}... as canonKey in i18n.js does. */
export function templateKeys(source) {
  const keys = new Set();
  for (const [, body] of source.matchAll(/\bL`((?:[^`\\]|\\.)*)`/g)) {
    let i = 0;
    keys.add(body.replace(/\$\{[^}]*\}/g, () => `{${i++}}`));
  }
  return [...keys];
}

export function render() {
  const keys = templateKeys(fs.readFileSync(path.join(root, 'renderer/uninstall.js'), 'utf8'));
  const tables = {};
  for (const lang of LANGS) {
    const { strings } = JSON.parse(fs.readFileSync(path.join(root, `renderer/locales/${lang}.json`), 'utf8'));
    tables[lang] = { strings: Object.fromEntries(keys.filter((k) => strings[k]).map((k) => [k, strings[k]])), plural: {} };
  }
  return `/* Written by tools/dev/uninstall-langs.mjs from locales/<code>.json: the removal window's own
 * strings in the languages it cannot import. Do not edit; run the script. */
'use strict';
Object.assign((window.L10N ||= {}), ${JSON.stringify(tables, null, 1)});
`;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const text = render();
  if (process.argv.includes('--check')) {
    const now = fs.existsSync(OUT) ? fs.readFileSync(OUT, 'utf8') : '';
    if (now !== text) { console.error('uninstall-langs.js is out of date: run node tools/dev/uninstall-langs.mjs'); process.exit(1); }
  } else {
    fs.writeFileSync(OUT, text);
    console.log(`wrote ${path.relative(root, OUT)}`);
  }
}
