/* The site mirror is a promise made in two places at once.
 *
 * net_mirrors.rs says "ask dota2modmanager.com for this file", and site/tools/mirror.mjs is what puts the
 * file there. The signatures were once added to one side only: the app would have asked our own site for
 * mods.json.sig on the one day it matters, and got the site's 404 page with a 200 in front of it. A
 * missing file is not the failure to guard against here; a present, wrong one is.
 */
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.resolve(__dirname, '..');
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8').replace(/\r\n/g, '\n');

test('every file the app expects from our own mirror is a file the site copies there, from the same place', () => {
  const table = /const MIRRORED:[^=]+= &\[\n([\s\S]*?)\n\];/.exec(read('gpui/crates/mm-core/src/catalog/net_mirrors.rs'))[1];
  const promised = [...table.matchAll(/^\s*\("([^"]+)", "([^"]+)"\),$/gm)].map((m) => [m[1], m[2]]);
  assert.ok(promised.length >= 10, 'the MIRRORED table got away from this test');

  const tool = read('site/tools/mirror.mjs');
  const bases = Object.fromEntries([...tool.matchAll(/^const (\w+) = '(https:[^']+)';$/gm)].map((m) => [m[1], m[2]]));
  const copied = new Map([...tool.matchAll(/^ {2}\['([^']+)', (?:'([^']+)'|`\$\{(\w+)\}([^`]+)`)\],$/gm)]
    .map((m) => [m[1], m[2] ?? bases[m[3]] + m[4]]));
  for (const [from, name] of promised) {
    assert.ok(copied.has(name), `site/tools/mirror.mjs never copies ${name}, so our mirror would answer with the 404 page`);
    // where copies before 2.8.0 ask for the fingerprints; the site copies the branch they moved to
    if (from.endsWith('/main/fingerprints.json')) continue;
    assert.equal(copied.get(name), `https://raw.githubusercontent.com/${from}`, `${name} is copied from another place`);
  }
});
