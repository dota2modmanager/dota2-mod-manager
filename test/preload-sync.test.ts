/* preload.js is written by tools/gen-preload.mjs from src/page/api.js. A change to api.js that was
 * not carried into preload.js is a window calling channels it can no longer reach. */
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';

const ROOT = path.resolve(import.meta.dirname, '..');

test('preload.js is what tools/gen-preload.mjs makes of src/page/api.js today', async () => {
  const { generate } = await import('../tools/gen-preload.mjs');
  // a Windows checkout may hold the file with CRLF (.gitattributes text=auto); the lines are what count
  const lf = (t: string) => t.replace(/\r\n/g, '\n');
  assert.equal(lf(fs.readFileSync(path.join(ROOT, 'preload.js'), 'utf8')), lf(generate()), 'run: node tools/gen-preload.mjs');
});

test('the page half runs in the page world, after window.__mm is there', () => {
  const src = fs.readFileSync(path.join(ROOT, 'preload.js'), 'utf8');
  const bridge = src.indexOf("exposeInMainWorld('__mm'");
  const page = src.indexOf('executeInMainWorld(');
  assert.ok(bridge > 0 && page > bridge);
});
