/* Event badges (renderer/profile/EventBadge.tsx): the drawings live in a .tsx the test runner does
 * not load, so this reads the registry's source: Halloween 2026 has art of its own, the badge falls
 * back to the generic shield for any id not listed, and every drawing takes a unique id prefix. */
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const art = readFileSync(new URL('../renderer/profile/event-art.tsx', import.meta.url), 'utf8');
const badge = readFileSync(new URL('../renderer/profile/EventBadge.tsx', import.meta.url), 'utf8');
const registry = art.slice(art.indexOf('export const EVENT_ART'));

test("the registry has art for 'halloween-2026'", () => {
  assert.match(registry, /'halloween-2026':\s*Halloween/);
});

test('an id outside the registry falls back to the generic badge', () => {
  assert.match(badge, /hasOwnProperty\.call\(EVENT_ART, event\.id\) \? EVENT_ART\[event\.id\] : null/);
  assert.match(badge, /event\.icon \|\| \(event\.kind === 'award' \? 'workspace_premium' : 'celebration'\)/);
});

test('every gradient and filter id carries the instance prefix', () => {
  // one drawing after another: each has its own set of names
  const drawings = art.split('</svg>').slice(0, -1);
  assert.ok(drawings.length >= 2);
  for (const d of drawings) {
    const ids = [...d.matchAll(/\bid=\{`\$\{id\}(\w+)`\}/g)].map((m) => m[1]);
    assert.ok(ids.length >= 4);
    assert.equal(new Set(ids).size, ids.length);
  }
  assert.doesNotMatch(art, /\bid="/);
});
