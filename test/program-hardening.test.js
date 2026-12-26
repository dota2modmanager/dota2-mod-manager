/* The released program takes no code from beside itself.
 *
 * gpui/app is one executable with nothing of a runtime in it, so nobody can borrow it to run a script
 * of their own under this app's name. What is left to hold is where its libraries come from: each is
 * part of the exe, belongs to the system (mm-ci package-win refuses any other), or is loaded at run time.
 * A library asked for by a bare name is looked for beside the exe first, and Downloads is where people
 * keep a portable exe, so anything saved there under that name would run. A load at run time is
 * therefore by the full path, or held to System32.
 */
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const GPUI = path.join(__dirname, '..', 'gpui');
const read = (rel) => fs.readFileSync(path.join(GPUI, rel), 'utf8').replace(/\r\n/g, '\n');

/** Every library the code loads at run time, by how: 'full path', 'System32', or null for neither. */
function loads(text) {
  // comments aside, and a line for other systems than Windows: a bare name is not looked for beside the program there
  const code = text.replace(/^\s*\/\/.*$/gm, '').replace(/#\[cfg\(not\(windows\)\)\]\n[^\n]*/g, '');
  return [...code.matchAll(/\bLibrary::(new|open|load_with_flags)\(([^()]*)\)|\b(LoadLibrary\w*|dlopen)\(([^()]*)\)/g)]
    .map((m) => {
      const [what, flags = ''] = (m[2] ?? m[4]).split(',').map((s) => s.replace(/\/\*.*?\*\//g, '').trim());
      const known = m[1] === 'load_with_flags';
      if (known && /^(0x0*800|LOAD_LIBRARY_SEARCH_SYSTEM32)$/i.test(flags)) return { what, how: 'System32' };
      // with its neighbours looked for in its own folder rather than the program's
      if (known && what === 'path' && /^(0x0*8|LOAD_WITH_ALTERED_SEARCH_PATH)$/i.test(flags)) return { what, how: 'full path' };
      return { what, how: null };
    });
}

test('the program loads a library only by its full path or out of System32', () => {
  const found = {};
  for (const dir of ['app/src', 'crates/mm-core/src', 'crates/mm-render/src']) {
    for (const f of fs.readdirSync(path.join(GPUI, dir), { recursive: true }).filter((n) => n.endsWith('.rs'))) {
      const rel = `${dir}/${f.replace(/\\/g, '/')}`;
      const text = read(rel);
      if (!/\blibloading\b|\bLoadLibrary|\bdlopen\b/.test(text)) continue;
      found[rel] = loads(text);
    }
  }
  const bad = Object.entries(found).flatMap(([rel, list]) => list.filter((l) => !l.how).map((l) => `${rel}: ${l.what}`));
  assert.deepEqual(bad, [], 'a library asked for by a bare name is looked for beside the program first');
  // the game's FFmpeg, and the two of Media Foundation: the scan still sees them
  assert.deepEqual(found['app/src/video.rs']?.map((l) => l.how), ['full path']);
  assert.deepEqual(found['app/src/video/system.rs']?.map((l) => l.how), ['System32']);
});

test('a bare name without the System32 flag is caught', () => {
  const how = (code) => loads(code).map((l) => l.how);
  assert.deepEqual(how('Library::load_with_flags(name, 0x800 /* LOAD_LIBRARY_SEARCH_SYSTEM32 */)'), ['System32']);
  assert.deepEqual(how('Library::load_with_flags(name, 0x8)'), [null], 'only a path may use the other flag');
  assert.deepEqual(how('Library::load_with_flags(name, 0)'), [null]);
  assert.deepEqual(how('Library::new("mfplat.dll")'), [null]);
  assert.deepEqual(how('LoadLibraryW(name)'), [null]);
  assert.deepEqual(how('// Library::new("mfplat.dll")'), []);
});

test('what is released is stripped, and has none of the checkout\'s test switches in it', () => {
  const profile = /\n\[profile\.release\]\n([\s\S]*?)(\n\n|$)/.exec(read('Cargo.toml'))[1];
  assert.match(profile, /^strip = true$/m);
  assert.doesNotMatch(profile, /debug-assertions|^debug\b/m);
});
