#!/usr/bin/env node
/**
 * A pull request that fixes something changes a test too, or says why it cannot.
 *
 * Between 2026-08-15 and 2026-09-15, 41 commits on main described a fix and 19 of them touched no
 * test at all. That is how the same class of bug came back: 2.6.5 and 2.6.6 shipped with Install
 * dead after a refactor, and the fix that followed did not add the test that would have caught
 * the next one, so 2.6.7 found a second instance of it by hand.
 *
 * The rule is deliberately small. A change counts as a fix when it carries the label bug or
 * regression, or when its title or a commit subject says fix, fixes, fixed, regression, broke or
 * broken. Such a change must modify something under test/ (or site/test/, the site's own browser
 * tests, for a fix to the site), or a Rust test: a file of tests (*_tests.rs, a tests/ folder) or a
 * line inside a `#[cfg(test)]` module, which is where most of the app's tests are. Or it carries a line
 *
 *   No-Test-Because: <reason>
 *
 * in a commit message or the pull request description. Typos in a sentence are real fixes with
 * nothing to test, and the trailer is for them; the radar lists every one used, so the escape
 * hatch stays visible instead of becoming a habit. Dependabot's pull requests are dependency bumps
 * and are left alone.
 *
 * Run by .github/workflows/pull-request.yml with the pull request's base and head.
 */
import { execFileSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const FIX_WORDS = /\b(fix(es|ed)?|regression|broke|broken)\b/i;
export const FIX_LABELS = ['bug', 'regression'];
export const TRAILER = /^No-Test-Because:[ \t]*\S.*$/im;

/** A Rust file that is tests from its first line to its last. */
export const RUST_TEST_FILE = /^gpui\/.*(\/tests\/|\/(\w+_)?tests?\.rs$)/;

/** The lines the new side of a `git diff -U0` adds or rewrites, numbered from 1. */
export function changedLines(diff) {
  const out = [];
  for (const m of diff.matchAll(/^@@ -\S+ \+(\d+)(?:,(\d+))? @@/gm)) {
    for (let i = 0; i < Number(m[2] ?? 1); i++) out.push(Number(m[1]) + i);
  }
  return out;
}

/** Whether any of these lines is inside a `#[cfg(test)]` module, which ends at a brace indented as the attribute is. */
export function insideRustTests(source, lines) {
  const text = source.split(/\r?\n/);
  for (let i = 0; i < text.length; i++) {
    const at = /^(\s*)#\[cfg\((?:test|all\(test\b.*)\)\]/.exec(text[i]);
    if (!at) continue;
    let head = i + 1;
    while (/^\s*#\[/.test(text[head] ?? '')) head++;
    if (!/^\s*(pub(\(\w+\))? )?mod \w+ \{/.test(text[head] ?? '')) continue;
    let end = head + 1;
    while (end < text.length && text[end] !== `${at[1]}}`) end++;
    if (lines.some((n) => n > head + 1 && n <= end)) return true;
    i = end;
  }
  return false;
}

/** `rustTests` are the changed .rs files whose own test module changed too. */
export function judge({ title = '', body = '', labels = [], author = '', commits = [], files = [], rustTests = [] }) {
  if (/^dependabot(\[bot\])?$/.test(author)) return { ok: true, reason: 'a dependency update from Dependabot' };

  const labelled = labels.filter((l) => FIX_LABELS.includes(l));
  const subjects = commits.map((c) => String(c.message || '').split('\n')[0]);
  const worded = [title, ...subjects].filter((s) => FIX_WORDS.test(s));
  const isFix = labelled.length > 0 || worded.length > 0;
  if (!isFix) return { ok: true, reason: 'not described as a fix' };

  const tests = files.filter((f) => f.startsWith('test/') || f.startsWith('site/test/') || RUST_TEST_FILE.test(f) || rustTests.includes(f));
  if (tests.length) return { ok: true, reason: `a fix, and it changes ${tests.length} test file${tests.length === 1 ? '' : 's'}` };

  const trailer = [body, ...commits.map((c) => c.message)].map((t) => TRAILER.exec(String(t || ''))).find(Boolean);
  if (trailer) return { ok: true, reason: `a fix with no test, and it says why: ${trailer[0].replace(/^No-Test-Because:\s*/i, '')}` };

  const why = labelled.length ? `it is labelled ${labelled.join(', ')}` : `"${worded[0]}" describes a fix`;
  return {
    ok: false,
    reason: `${why}, and nothing under test/ or site/test/ changed, nor any Rust test. Add the test that fails without this change, or put "No-Test-Because: <reason>" in a commit message or the pull request description.`,
  };
}

const invokedDirectly = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (invokedDirectly) {
  const { BASE, HEAD, TITLE = '', BODY = '', LABELS = '', AUTHOR = '' } = process.env;
  if (!BASE || !HEAD) {
    console.error('BASE and HEAD must be the pull request base and head commits');
    process.exit(64);
  }
  const git = (...args) => execFileSync('git', args, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, stdio: ['ignore', 'pipe', 'ignore'] });
  const commits = git('log', '--format=%B%x00', `${BASE}..${HEAD}`).split('\0').map((m) => m.trim()).filter(Boolean).map((message) => ({ message }));
  const files = git('diff', '--name-only', `${BASE}...${HEAD}`).split('\n').map((f) => f.trim()).filter(Boolean);
  const rustTests = files.filter((f) => /^gpui\/.*\.rs$/.test(f)).filter((f) => {
    let source;
    try { source = git('show', `${HEAD}:${f}`); } catch { return false; } // the change deleted it
    return insideRustTests(source, changedLines(git('diff', '-U0', `${BASE}...${HEAD}`, '--', f)));
  });
  const result = judge({ title: TITLE, body: BODY, labels: LABELS.split(',').filter(Boolean), author: AUTHOR, commits, files, rustTests });
  if (result.ok) {
    console.log(`ok: ${result.reason}`);
  } else {
    console.error(`::error::${result.reason}`);
    process.exitCode = 1;
  }
}
