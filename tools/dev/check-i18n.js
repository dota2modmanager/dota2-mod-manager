/* Every Russian string the app shows must have an English twin.
   Russian is the source language and a missing key silently falls back to Russian,
   so an English user sees Russian text and nothing crashes. This finds those.

   Scans call sites (L`...`, L('...'), tr('...') in renderer/, t("...") in the Rust of
   crates/mm-core and src-tauri) and checks each key against the matching EN dictionary.

   `npm test` runs this through test/i18n.test.js, so a missing twin fails a pull request
   rather than waiting for somebody to notice Cyrillic in an English window.

   Usage: node tools/dev/check-i18n.js        exit 1 if a key is missing
          node tools/dev/check-i18n.js --unused   also list EN keys nothing calls (advisory:
                                                data-driven tr(var) lookups look unused here) */
'use strict';
const fs = require('fs');
const path = require('path');

const ROOT = path.resolve(__dirname, '../..');
const rel = (p) => path.relative(ROOT, p).replace(/\\/g, '/');

// ---- the two dictionaries -------------------------------------------------
function readDict(file) {
  const src = fs.readFileSync(path.join(ROOT, file), 'utf8');
  const start = src.indexOf('const EN = {');
  if (start < 0) throw new Error(`no "const EN = {" in ${file}`);
  const open = src.indexOf('{', start);
  let depth = 0;
  let i = open;
  for (; i < src.length; i++) {
    const c = src[i];
    if (c === "'" || c === '"' || c === '`') { const q = c; i++; while (i < src.length && src[i] !== q) { if (src[i] === '\\') i++; i++; } continue; }
    if (c === '{') depth++;
    else if (c === '}' && --depth === 0) break;
  }
  // eslint-disable-next-line no-new-func
  return new Function(`return ${src.slice(open, i + 1)}`)();
}

// ---- call-site scanner ----------------------------------------------------
// Walks the source once, skipping comments, strings and regex literals, and picks up
// the string that L / tr / t is called with. Keys use {0},{1}… for interpolated values,
// exactly like canonKey() in renderer/i18n.js.
const IDENT = /[A-Za-z_$]/;
const IDENT_REST = /[\w$]/;

function scan(src, names, baseLine = 1) {
  const hits = [];
  const lineAt = (idx) => baseLine + src.slice(0, idx).split('\n').length - 1;
  // Code inside a template's ${…}: the UI builds its markup as one big template, so most
  // L`` calls in the app live in there. Skipping those regions (as this scanner did until
  // 2026-08-06) made the check pass while never looking at the banners at all.
  const nested = [];
  let i = 0;
  let prev = ''; // last significant code char, to tell division from a regex

  const readString = (k) => { // k at the quote; returns { value, end } or null
    const q = src[k];
    const from = k;
    k++;
    while (k < src.length && src[k] !== q) { if (src[k] === '\\') k++; k++; }
    if (k >= src.length) return null;
    try {
      // eslint-disable-next-line no-new-func
      return { value: new Function(`return ${src.slice(from, k + 1)}`)(), end: k + 1 };
    } catch { return null; }
  };

  // Advance past a template literal, nested ones and all, recording nothing. Used while
  // skipping over an interpolation that is going to be scanned properly in its own right.
  const skipTemplate = (k) => {
    k++;
    while (k < src.length) {
      const c = src[k];
      if (c === '\\') { k += 2; continue; }
      if (c === '`') return k + 1;
      if (c === '$' && src[k + 1] === '{') {
        let depth = 1;
        k += 2;
        while (k < src.length && depth) {
          const d = src[k];
          if (d === '{') depth++;
          else if (d === '}') { if (--depth === 0) { k++; break; } }
          else if (d === "'" || d === '"') { const q = d; k++; while (k < src.length && src[k] !== q) { if (src[k] === '\\') k++; k++; } }
          else if (d === '`') { k = skipTemplate(k) - 1; }
          k++;
        }
        continue;
      }
      k++;
    }
    return k;
  };

  const readTemplate = (k) => { // k at the backtick; ${…} becomes {0},{1}…
    let out = '';
    let n = 0;
    k++;
    while (k < src.length) {
      const c = src[k];
      if (c === '\\') {
        const e = src[k + 1];
        out += e === 'n' ? '\n' : e === 't' ? '\t' : e;
        k += 2;
        continue;
      }
      if (c === '`') return { value: out, end: k + 1 };
      if (c === '$' && src[k + 1] === '{') {
        let depth = 1;
        k += 2;
        const from = k;
        while (k < src.length && depth) {
          const d = src[k];
          if (d === '{') depth++;
          else if (d === '}') { if (--depth === 0) { nested.push({ from, to: k }); k++; break; } }
          else if (d === "'" || d === '"') { const q = d; k++; while (k < src.length && src[k] !== q) { if (src[k] === '\\') k++; k++; } }
          // Step over a template nested in this interpolation WITHOUT recording anything:
          // the whole region is scanned recursively below, and letting readTemplate run here
          // too would register its interpolations twice (and four times one level deeper).
          else if (d === '`') { k = skipTemplate(k) - 1; }
          k++;
        }
        out += `{${n++}}`;
        continue;
      }
      out += c;
      k++;
    }
    return null;
  };

  while (i < src.length) {
    const c = src[i];
    if (c === '/' && src[i + 1] === '/') { while (i < src.length && src[i] !== '\n') i++; continue; }
    if (c === '/' && src[i + 1] === '*') { i += 2; while (i < src.length && !(src[i] === '*' && src[i + 1] === '/')) i++; i += 2; continue; }
    // a regex literal; not JSX's "</tag>" or "/>", which read as one and swallowed every L``
    // up to the next slash on the line (three strings of the arcana window, 2026-10-10)
    if (c === '/' && !IDENT_REST.test(prev) && prev !== ')' && prev !== ']' && prev !== '<' && src[i + 1] !== '>') {
      i++;
      let inClass = false;
      while (i < src.length) {
        if (src[i] === '\\') { i += 2; continue; }
        if (src[i] === '[') inClass = true;
        else if (src[i] === ']') inClass = false;
        else if (src[i] === '/' && !inClass) { i++; break; }
        else if (src[i] === '\n') break;
        i++;
      }
      prev = '0';
      continue;
    }
    if (c === "'" || c === '"' || c === '`') {
      const r = c === '`' ? readTemplate(i) : readString(i);
      i = r ? r.end : i + 1;
      prev = '"';
      continue;
    }
    if (IDENT.test(c)) {
      const from = i;
      while (i < src.length && IDENT_REST.test(src[i])) i++;
      const name = src.slice(from, i);
      const isProp = /[.\w$]/.test(src[from - 1] || '');
      let j = i;
      while (j < src.length && /\s/.test(src[j])) j++;
      if (!isProp && names.includes(name)) {
        if (src[j] === '`') {
          const r = readTemplate(j);
          if (r) { hits.push({ line: lineAt(from), key: r.value, call: `${name}\`\`` }); i = r.end; prev = '"'; continue; }
        } else if (src[j] === '(') {
          let k = j + 1;
          while (k < src.length && /\s/.test(src[k])) k++;
          const r = src[k] === '`' ? readTemplate(k) : (src[k] === "'" || src[k] === '"') ? readString(k) : null;
          if (r) { hits.push({ line: lineAt(from), key: r.value, call: `${name}()` }); i = r.end; prev = '"'; continue; }
        }
      }
      prev = name.slice(-1);
      continue;
    }
    if (!/\s/.test(c)) prev = c;
    i++;
  }
  // Every ${…} found above is ordinary code: scan it the same way, with its own line offset
  // so a hit still points at the line the author wrote it on. Templates nested inside those
  // interpolations queue their own regions when this runs, so depth costs nothing extra.
  for (const r of nested) {
    hits.push(...scan(src.slice(r.from, r.to), names, lineAt(r.from)));
  }
  return hits;
}

// ---- what to check --------------------------------------------------------
/* JavaScript and TypeScript both, .tsx included for the window's React screens. Until 2026-09-30
 * this took .js only, and by then every module in src/ had become .ts: the main side of the check
 * was reading main.js and nothing else, and saying every string had its twin. */
function jsFiles(dir, skip) {
  const out = [];
  for (const e of fs.readdirSync(path.join(ROOT, dir), { withFileTypes: true })) {
    const p = `${dir}/${e.name}`;
    if (e.isDirectory()) out.push(...jsFiles(p, skip));
    else if (/\.[jt]sx?$/.test(e.name) && !e.name.endsWith('.d.ts') && !skip.includes(p)) out.push(p);
  }
  return out;
}

/** Every .rs file under these folders. */
function rsFiles(...dirs) {
  return dirs.flatMap((d) => fs.readdirSync(path.join(ROOT, d), { recursive: true })
    .map(String).filter((f) => f.endsWith('.rs')).map((f) => `${d}/${f.replace(/\\/g, '/')}`)).sort();
}

/** The Rust dictionary: crates/mm-core/data/i18n-en.json, a list of [Russian, English] pairs. */
function readPairs(file) {
  return JSON.parse(fs.readFileSync(path.join(ROOT, file), 'utf8'));
}

/* `t("...", &[...])` and `i18n::t("...")` in Rust: the key is the string literal right after the
   call's parenthesis. A key held in a variable is not a literal and is not seen, as in JS. */
function scanRust(src, names) {
  const hits = [];
  const call = new RegExp(String.raw`(?<![\w:"])(?:\w+::)*(${names.join('|')})\(\s*"((?:[^"\\]|\\.)*)"`, 'g');
  for (const m of src.matchAll(call)) {
    let key;
    try { key = JSON.parse(`"${m[2].replace(/\\u\{([0-9a-fA-F]+)\}/g, (_, h) => String.fromCodePoint(parseInt(h, 16)))}"`); } catch { continue; }
    hits.push({ key, call: m[1], line: src.slice(0, m.index).split('\n').length });
  }
  return hits;
}

const SIDES = [
  // the window's dictionary is i18n.js plus the screens 3.0 added (renderer/locales/en-more.js),
  // which i18n.js reads as a fallback: one table, kept in two files so neither outgrows its budget
  { name: 'renderer', dict: 'renderer/i18n.js', more: ['renderer/locales/en-more.js', 'renderer/locales/en-decor.js', 'renderer/locales/en-profile.js', 'renderer/locales/en-event.js'], calls: ['L', 'tr'], files: jsFiles('renderer', ['renderer/i18n.js', 'renderer/locales/en-more.js', 'renderer/locales/en-decor.js']) },
  // the native dialogs, tray and notices: Rust, keyed by the Russian text like the window
  { name: 'main', dict: 'crates/mm-core/data/i18n-en.json', rust: true, calls: ['t'], files: rsFiles('crates/mm-core/src', 'src-tauri/src') },
];

/* A key written twice in one dictionary.
 *
 * The table is a plain object literal, so the later entry wins and the earlier one is dead -
 * silently, because both halves look right when you read them. Found by CodeQL first:
 * 'Звук' meant the Audio category filter in one place and the player's sound control in
 * another, and English users got "Sound" on the category because it came second.
 *
 * Repeats where both sides say the same thing are only clutter, but they are how the harmful
 * kind hides, so they fail too. One Russian word that has to mean two English things needs two
 * source strings, not two rows.
 */
function duplicateKeys(file) {
  const lines = fs.readFileSync(path.join(ROOT, file), 'utf8').split('\n');
  const at = new Map();
  lines.forEach((line, i) => {
    for (const m of line.matchAll(/'((?:[^'\\]|\\.)*)'\s*:/g)) {
      if (!at.has(m[1])) at.set(m[1], []);
      at.get(m[1]).push(i + 1);
    }
  });
  return [...at].filter(([, seen]) => seen.length > 1);
}

/** The same for the Rust table: a Russian key in two pairs (line numbers of the JSON file). */
function duplicatePairs(file) {
  const at = new Map();
  readPairs(file).forEach(([ru], i) => at.set(ru, [...(at.get(ru) || []), i + 2]));
  return [...at].filter(([, seen]) => seen.length > 1);
}

/* An English twin that is there and still not a translation: the Russian key copied across
 * unchanged, or English with Russian letters left in it. A missing twin was caught before; these
 * two looked translated to the checker and showed an English player Russian all the same. The
 * few strings that read the same in both languages are allowed by name. */
const SAME_IN_BOTH = ['Dota 2', 'VPK', '18+'];

/** @returns {{ unchanged: string[], cyrillic: Array<{ ru: string, en: string }> }} */
function checkTranslations(dict) {
  const unchanged = [];
  const cyrillic = [];
  for (const [ru, en] of Object.entries(dict)) {
    if (ru === en && !SAME_IN_BOTH.includes(en)) unchanged.push(ru);
    else if (/[А-Яа-яЁё]/.test(en)) cyrillic.push({ ru, en });
  }
  return { unchanged, cyrillic };
}

/** What checkTranslations found, as the lines the checker prints, and how many problems. */
function translationReport(dict, file) {
  const { unchanged, cyrillic } = checkTranslations(dict);
  const lines = [];
  if (unchanged.length) {
    lines.push(`\n${unchanged.length} English twin(s) in ${file} are the Russian key unchanged:`);
    for (const key of unchanged) lines.push(`  ${JSON.stringify(key)}`);
  }
  if (cyrillic.length) {
    lines.push(`\n${cyrillic.length} English twin(s) in ${file} still contain Cyrillic:`);
    for (const item of cyrillic) lines.push(`  ${JSON.stringify(item.ru)}: ${JSON.stringify(item.en)}`);
  }
  return { count: unchanged.length + cyrillic.length, lines };
}

function main() {
  let missing = 0;
  for (const side of SIDES) {
    const dupes = side.rust ? duplicatePairs(side.dict) : [side.dict, ...(side.more || [])].flatMap((f) => duplicateKeys(f));
    if (dupes.length) {
      missing += dupes.length;
      console.log(`\n${dupes.length} key(s) written more than once in ${side.dict}:`);
      for (const [key, seen] of dupes) console.log(`  ${JSON.stringify(key)}  lines ${seen.join(', ')}`);
    }
    const dict = side.rust ? Object.fromEntries(readPairs(side.dict)) : Object.assign({}, ...(side.more || []).map(readDict), readDict(side.dict));
    const used = new Set();
    const gaps = [];
    for (const file of side.files) {
      const src = fs.readFileSync(path.join(ROOT, file), 'utf8');
      for (const h of side.rust ? scanRust(src, side.calls) : scan(src, side.calls)) {
        used.add(h.key);
        // A key with no Russian letters is already language-neutral (a name, a number, a path).
        if (dict[h.key] == null && /[А-Яа-яЁё]/.test(h.key)) gaps.push({ ...h, file });
      }
    }
    if (gaps.length) {
      missing += gaps.length;
      console.log(`\n${gaps.length} string(s) with no English twin in ${side.dict}:`);
      for (const g of gaps) console.log(`  ${g.file}:${g.line}  ${g.call}  ${JSON.stringify(g.key)}`);
    }
    const untranslated = translationReport(dict, side.dict);
    missing += untranslated.count;
    for (const line of untranslated.lines) console.log(line);
    if (process.argv.includes('--unused')) {
      const dead = Object.keys(dict).filter((k) => !used.has(k));
      if (dead.length) console.log(`\n${dead.length} key(s) in ${side.dict} that no literal call site uses (data-driven lookups land here too):\n  ${dead.map((k) => JSON.stringify(k)).join('\n  ')}`);
    }
  }
  if (missing) {
    console.log(`\nAdd the English text to the EN dictionary, keyed by the exact Russian string.`);
    process.exit(1);
  }
  console.log(`i18n: every Russian string in ${rel(path.join(ROOT, 'renderer'))}/ and main has an English twin.`);
}

// Run as a command; required by a test, it only hands over the functions above.
if (require.main === module) main();

module.exports = { checkTranslations, translationReport, SIDES, scan, scanRust };
