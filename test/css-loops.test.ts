/* Infinite CSS animations repaint on every frame if they animate layout or paint properties
 * (box-shadow, filter, background-position, top/left, custom properties). Keep infinite loops
 * on the compositor allow-list so the WebView stays idle-cheap. */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const STYLES_DIR = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../renderer/styles');

const COMPOSITOR_PROPS = new Set([
  'transform',
  'opacity',
  'translate',
  'rotate',
  'scale',
  'offset-distance',
  'stroke-dashoffset',
]);

/* Keyframes that cannot be converted without changing TSX/SVG markup, each with its reason. */
const EXCEPTIONS = {
  // SVG <path> fill cycling through all 8 hero colours inside the secret rainbow pumpkin modal
  // (.pk-box.lit). SVG paths have no pseudo-elements and this modal is never mounted at rest.
  pkHue: 'pumpkin.css: SVG path fill in secret rainbow pumpkin modal (no pseudo-elements on <path>)',
};

function stripComments(css: string): string {
  return css.replace(/\/\*[\s\S]*?\*\//g, '');
}

function splitTopLevelCommas(value: string): string[] {
  const parts = [];
  let depth = 0;
  let start = 0;
  for (let i = 0; i < value.length; i++) {
    const ch = value[i];
    if (ch === '(') depth++;
    else if (ch === ')') depth = Math.max(0, depth - 1);
    else if (ch === ',' && depth === 0) {
      parts.push(value.slice(start, i));
      start = i + 1;
    }
  }
  parts.push(value.slice(start));
  return parts;
}

type Keyframe = { file: string; props: string[] };

function parseKeyframes(css: string, file: string, out: Map<string, Keyframe>) {
  const re = /@keyframes\s+([a-zA-Z0-9_-]+)\s*\{/g;
  let m;
  while ((m = re.exec(css))) {
    const name = m[1];
    let depth = 1;
    let i = m.index + m[0].length;
    while (i < css.length && depth > 0) {
      if (css[i] === '{') depth++;
      else if (css[i] === '}') depth--;
      i++;
    }
    const body = css.slice(m.index + m[0].length, i - 1);
    const props = new Set<string>();
    const blockRe = /\{([^{}]*)\}/g;
    let bm;
    while ((bm = blockRe.exec(body))) {
      for (const decl of bm[1].split(';')) {
        const colon = decl.indexOf(':');
        if (colon === -1) continue;
        const prop = decl.slice(0, colon).trim().toLowerCase();
        if (prop) props.add(prop);
      }
    }
    out.set(name, { file, props: [...props] });
  }
}

function stripKeyframes(css: string): string {
  let out = '';
  let last = 0;
  const re = /@keyframes\s+[a-zA-Z0-9_-]+\s*\{/g;
  let m;
  while ((m = re.exec(css))) {
    out += css.slice(last, m.index);
    let depth = 1;
    let i = m.index + m[0].length;
    while (i < css.length && depth > 0) {
      if (css[i] === '{') depth++;
      else if (css[i] === '}') depth--;
      i++;
    }
    last = i;
    re.lastIndex = i;
  }
  return out + css.slice(last);
}

function collectInfiniteNames(css: string, knownNames: { has(name: string): boolean }) {
  const used = new Set<string>();
  const withoutKf = stripKeyframes(css);
  const blockRe = /\{([^{}]*)\}/g;
  let bm;
  while ((bm = blockRe.exec(withoutKf))) {
    const decls = bm[1].split(';');
    let hasInfCount = false;
    const animNames = [];
    for (const rawDecl of decls) {
      const colon = rawDecl.indexOf(':');
      if (colon === -1) continue;
      const prop = rawDecl.slice(0, colon).trim().toLowerCase();
      const val = rawDecl.slice(colon + 1).trim();
      if (prop === 'animation-iteration-count' && /\binfinite\b/.test(val)) {
        hasInfCount = true;
      } else if (prop === 'animation-name') {
        for (const part of splitTopLevelCommas(val)) {
          const name = part.trim();
          if (knownNames.has(name)) animNames.push(name);
        }
      } else if (prop === 'animation' || prop.startsWith('--')) {
        for (const part of splitTopLevelCommas(val)) {
          if (!/\binfinite\b/.test(part)) continue;
          for (const token of part.match(/[a-zA-Z0-9_-]+/g) ?? []) {
            if (knownNames.has(token)) used.add(token);
          }
        }
      }
    }
    if (hasInfCount) {
      for (const name of animNames) used.add(name);
    }
  }
  return used;
}

function loadStyles() {
  const files = fs.readdirSync(STYLES_DIR).filter((f) => f.endsWith('.css')).sort();
  const texts = files.map((file) => ({
    file,
    css: stripComments(fs.readFileSync(path.join(STYLES_DIR, file), 'utf8')),
  }));
  const keyframes = new Map<string, Keyframe>();
  for (const { file, css } of texts) parseKeyframes(css, file, keyframes);
  const infinite = new Set<string>();
  for (const { css } of texts) {
    for (const name of collectInfiniteNames(css, keyframes)) infinite.add(name);
  }
  return { texts, keyframes, infinite };
}

test('infinite CSS animations only animate compositor properties', () => {
  const { keyframes, infinite } = loadStyles();
  assert.ok(infinite.size > 0, 'expected to find infinite animations in renderer/styles/*.css');

  const violations = [];
  const usedExceptions = new Set<string>();

  for (const name of [...infinite].sort()) {
    const info = keyframes.get(name);
    const bad = info ? info.props.filter((p) => !COMPOSITOR_PROPS.has(p)) : [];
    if (bad.length === 0) continue;
    if (Object.hasOwn(EXCEPTIONS, name)) {
      usedExceptions.add(name);
      continue;
    }
    violations.push(`${info?.file} @keyframes ${name}: ${bad.join(', ')}`);
  }

  assert.deepEqual(
    violations,
    [],
    `infinite animations must only animate compositor properties (${[...COMPOSITOR_PROPS].join(', ')})`,
  );

  const stale = Object.keys(EXCEPTIONS).filter((name) => !usedExceptions.has(name));
  assert.deepEqual(stale, [], 'remove stale entries from EXCEPTIONS once converted');
});

test('theme-card preview loops in themes.css stay paused until hovered or focused', () => {
  const css = stripComments(fs.readFileSync(path.join(STYLES_DIR, 'themes.css'), 'utf8'));
  assert.match(
    css,
    /\.theme-card:is\([^)]+\)\s+:is\(\.tl-btn,\s*\.tl-bar\)::before\s*\{[^}]*animation-play-state:\s*paused/s,
  );
  assert.match(
    css,
    /\.theme-card:is\([^)]+\)\s+:is\(\.tl-btn,\s*\.tl-bar\)::after\s*\{[^}]*animation-play-state:\s*paused/s,
  );
  assert.match(
    css,
    /\.theme-card:is\(:hover,\s*:focus-visible\)[^{]*\{[^}]*animation-play-state:\s*running/s,
  );
});
