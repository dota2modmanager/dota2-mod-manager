'use strict';
/* Every comparator the panicking sorts get, read out of the sources.

   Since Rust 1.81 `slice::sort_by` panics with "user-provided comparison function does not
   correctly implement a total order" when a comparator contradicts itself, and 4.8.1 shipped
   comparators that do: a NaN made `partial_cmp(...).unwrap_or(Equal)` answer Equal for every
   pair (crash reports BFRQSC, FZUWG2, JNEVYX, K53YV7, fixed by #1037). This test keeps the
   class out: it fails on any sort_by / sort_unstable_by / max_by / min_by / binary_search_by
   in crates/ and src-tauri/ whose comparator reaches a `partial_cmp` (None for a NaN, and
   every handling of that None breaks the order) or feeds a subtraction to a comparison (NaN
   for floats, overflow for integers). Allowed: total_cmp, integer and string cmp, and the
   merge sort `stable_sort` in item_builder_slots.rs, which takes any comparator the way
   Array.prototype.sort does and never panics on one.

   The comparator is followed into what it calls: a `let` closure in the same file, a `fn`
   anywhere in the scan, so naming a broken comparator does not hide it. Comments and string
   literals are masked out first, so only code is read. */
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.resolve(__dirname, '..');
const SCAN = ['crates', 'src-tauri'];

/// The sorts whose comparator the standard library holds to a total order.
const METHOD = /\.(sort_by|sort_unstable_by|max_by|min_by|binary_search_by)\s*\(/g;

const RULES = [
  {
    re: /partial_cmp\s*\(/,
    why: 'partial_cmp answers None for a NaN and no handling of that None is a total order; use total_cmp, or stable_sort where the JS order must be kept',
  },
  {
    re: /\((?:[^()]|\([^()]*\))*-(?:[^()]|\([^()]*\))*\)\s*\.\s*(total_cmp|partial_cmp|cmp)\s*\(/,
    why: 'a subtraction fed to a comparison: a NaN for floats, an overflow for integers; compare the values',
  },
];

/// Every .rs under the scanned folders, { at, src } with a repo-relative path.
function sources(dir, out = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    if (e.isDirectory()) {
      if (e.name !== 'target') sources(path.join(dir, e.name), out);
    } else if (e.name.endsWith('.rs')) {
      const p = path.join(dir, e.name);
      out.push({ at: path.relative(ROOT, p).split(path.sep).join('/'), src: fs.readFileSync(p, 'utf8') });
    }
  }
  return out;
}

/// The source with every comment and string/char literal blanked to spaces, same length and
/// same newlines, so offsets and line numbers stay and only code is scanned.
function mask(src) {
  const out = src.split('');
  const blank = (from, to) => {
    for (let i = from; i < to && i < out.length; i++) if (out[i] !== '\n') out[i] = ' ';
  };
  let i = 0;
  while (i < src.length) {
    const c = src[i];
    if (c === '/' && src[i + 1] === '/') {
      const nl = src.indexOf('\n', i);
      blank(i, nl < 0 ? src.length : nl);
      i = nl < 0 ? src.length : nl;
    } else if (c === '/' && src[i + 1] === '*') {
      let j = i + 2;
      let depth = 1;
      while (j < src.length && depth > 0) {
        if (src[j] === '/' && src[j + 1] === '*') (depth++, (j += 2));
        else if (src[j] === '*' && src[j + 1] === '/') (depth--, (j += 2));
        else j++;
      }
      blank(i, j);
      i = j;
    } else if (c === 'r' && !/[\w]/.test(src[i - 1] || '')) {
      let h = 0;
      while (src[i + 1 + h] === '#') h++;
      if (src[i + 1 + h] === '"') {
        const end = src.indexOf(`"${'#'.repeat(h)}`, i + 2 + h);
        const j = end < 0 ? src.length : end + 2 + h;
        blank(i, j);
        i = j;
      } else i++;
    } else if (c === '"') {
      let j = i + 1;
      while (j < src.length && src[j] !== '"') j += src[j] === '\\' ? 2 : 1;
      blank(i, j + 1);
      i = j + 1;
    } else if (c === "'" && (src[i + 1] === '\\' ? src[i + 3] === "'" : src[i + 2] === "'")) {
      const j = src[i + 1] === '\\' ? i + 4 : i + 3;
      blank(i, j);
      i = j;
    } else i++;
  }
  return out.join('');
}

/// The index of the bracket matching the one at `i`, or -1.
function matching(src, i) {
  let depth = 0;
  for (let j = i; j < src.length; j++) {
    const c = src[j];
    if (c === '(' || c === '[' || c === '{') depth++;
    else if (c === ')' || c === ']' || c === '}') {
      depth--;
      if (depth === 0) return j;
    }
  }
  return -1;
}

const lineOf = (src, i) => src.slice(0, i).split('\n').length;

/// Every `fn <name>` body in one masked source, [{ line, text }].
function fnBodies(masked, name) {
  const out = [];
  const re = new RegExp(String.raw`\bfn\s+${name}\b`, 'g');
  for (const m of masked.matchAll(re)) {
    const open = masked.indexOf('{', m.index + m[0].length);
    const semi = masked.indexOf(';', m.index + m[0].length);
    if (open < 0 || (semi >= 0 && semi < open)) continue; // a trait's declaration, no body
    const close = matching(masked, open);
    if (close > open) out.push({ line: lineOf(masked, open), text: masked.slice(open + 1, close) });
  }
  return out;
}

/// Every `let <name> = ...;` right-hand side in one masked source, [{ line, text }].
function letBodies(masked, name) {
  const out = [];
  const re = new RegExp(String.raw`\blet\s+(?:mut\s+)?${name}\s*(?::[^=;]+)?=`, 'g');
  for (const m of masked.matchAll(re)) {
    const from = m.index + m[0].length;
    let j = from;
    let depth = 0;
    while (j < masked.length) {
      const c = masked[j];
      if (c === '(' || c === '[' || c === '{') depth++;
      else if (c === ')' || c === ']' || c === '}') depth--;
      else if (c === ';' && depth === 0) break;
      j++;
    }
    out.push({ line: lineOf(masked, from), text: masked.slice(from, j) });
  }
  return out;
}

/// The rule hits in one comparator's text, and in the closures and fns it names directly -
/// one level only: deeper would chase a generic name like `build` or `read` across the whole
/// repo into code no comparator ever orders, and flag what is safe where it stands.
function check(text, where, masked, fns, bad) {
  const hit = (body, at) => {
    for (const rule of RULES) {
      if (rule.re.test(body)) bad.push(`${at}: ${rule.why}`);
    }
  };
  hit(text, where);
  const names = new Set();
  for (const m of text.matchAll(/(?<![.:\w])([a-z_][a-z0-9_]*)\s*\(/g)) names.add(m[1]);
  const whole = text.trim().match(/^(?:[\w]+::)*([A-Za-z_][\w]*)$/); // sort_by(was): a named comparator
  if (whole) names.add(whole[1]);
  for (const name of names) {
    for (const b of letBodies(masked, name)) hit(b.text, `${where}, let ${name} at line ${b.line}`);
    for (const f of fns.get(name) || []) {
      for (const b of fnBodies(f.masked, name)) hit(b.text, `${where}, fn ${name} at ${f.at}:${b.line}`);
    }
  }
  return bad;
}

/// Every comparator in `files` that breaks the total order the sorts ask for.
function violations(files) {
  const masked = files.map((f) => ({ ...f, masked: mask(f.src) }));
  const fns = new Map();
  for (const f of masked) {
    for (const m of f.masked.matchAll(/\bfn\s+([a-z_][a-z0-9_]*)\b/g)) {
      if (!fns.has(m[1])) fns.set(m[1], []);
      fns.get(m[1]).push(f);
    }
  }
  const bad = [];
  for (const f of masked) {
    for (const m of f.masked.matchAll(METHOD)) {
      const open = m.index + m[0].length - 1;
      const close = matching(f.masked, open);
      if (close < 0) continue;
      const arg = f.masked.slice(open + 1, close);
      const at = `${f.at}:${lineOf(f.src, m.index)}`;
      check(arg, at, f.masked, fns, bad);
    }
  }
  return bad;
}

test('no comparator of a panicking sort is a partial_cmp or a subtraction', () => {
  const files = SCAN.flatMap((d) => sources(path.join(ROOT, d)));
  assert.ok(files.length > 100, `the scan saw ${files.length} files`);
  assert.deepEqual(violations(files), []);
});

test('the scan sees a broken comparator, however it is passed', () => {
  const one = (src) => violations([{ at: 'fixture.rs', src }]);
  assert.ok(one('v.sort_by(|a, b| a.partial_cmp(b).unwrap());').length >= 1, 'partial_cmp().unwrap()');
  assert.ok(one('v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));').length >= 1, 'NaN as Equal');
  assert.ok(one('v.sort_by(|a, b| (a - b).partial_cmp(&0.0).unwrap_or(Ordering::Equal));').length >= 1, 'the JS subtraction');
  assert.ok(one('v.sort_by(|a, b| (a - b).total_cmp(&0.0));').length >= 1, 'a subtraction stays broken under total_cmp');
  assert.ok(one('v.sort_by(|a, b| (x.len() - y.len()).cmp(&0));').length >= 1, 'an overflowing integer subtraction too');
  assert.ok(one('v.min_by(|a, b| a.partial_cmp(b).unwrap()).ok_or("x")?;').length >= 1, 'min_by asks for the same order');
  assert.ok(one('v.binary_search_by(|a| a.partial_cmp(&k).unwrap());').length >= 1, 'and binary_search_by');
  assert.ok(
    one('let was = |a: &f64, b: &f64| (a - b).partial_cmp(&0.0).unwrap_or(Ordering::Equal);\nv.sort_by(was);').length >= 1,
    'a named closure is followed'
  );
  assert.ok(
    one('v.sort_by(cmpf);\nfn cmpf(a: &f64, b: &f64) -> Ordering { a.partial_cmp(b).unwrap_or(Ordering::Equal) }').length >= 1,
    'a named fn is followed'
  );
  assert.ok(
    one('v.sort_by(|a, b| helper(a).cmp(&helper(b)));\nfn helper(x: &f64) -> f64 { x.partial_cmp(&0.0).map_or(0.0, |_| *x) }').length >= 1,
    'and one level of calls inside the comparator'
  );
});

test('the scan leaves the allowed forms alone', () => {
  const one = (src) => violations([{ at: 'fixture.rs', src }]);
  assert.deepEqual(one('v.sort_by(|a, b| a.total_cmp(b));'), [], 'total_cmp');
  assert.deepEqual(one('v.sort_by(|a, b| a.cmp(b));'), [], 'integer cmp');
  assert.deepEqual(one('v.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.total_cmp(&b.id)));'), [], 'string then number');
  assert.deepEqual(one('v.sort_by_key(|a| a.partial_cmp(&0.0));'), [], 'sort_by_key extracts an Ord key, no comparator');
  assert.deepEqual(one('stable_sort(&mut v, |a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));'), [], 'the merge sort takes any comparator');
  assert.deepEqual(one('let asc = |a: &f64, b: &f64| a.total_cmp(b);\nv.sort_by(asc);'), [], 'a named total order');
  assert.deepEqual(one('// v.sort_by(|a, b| a.partial_cmp(b).unwrap());'), [], 'a comment is no code');
  assert.deepEqual(one('let s = "v.sort_by(|a, b| a.partial_cmp(b).unwrap());";'), [], 'a string is no code');
});
