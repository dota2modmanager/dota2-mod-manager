import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

// One stray semicolon before an `else` and the statistics page shows its frame with no numbers.
test('the scripts of the statistics page can be read', () => {
  const page = readFileSync(new URL('../tools/ops/stats/tpl.html', import.meta.url), 'utf8');
  const scripts = [...page.matchAll(/<script>([\s\S]*?)<\/script>/g)].map((m) => m[1]);
  assert.ok(scripts.length > 0);
  for (const script of scripts) assert.doesNotThrow(() => new Function(script));
});
