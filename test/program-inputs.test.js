/* What goes into the program, against the list its cached build is kept under.
 *
 * Building mm-gpui takes minutes on every system, so gpui.yml, main-cache.yml and macos.yml keep it in the cache under the hash
 * of every file that goes into it, and rust.yml keeps the word that the Rust tests passed the same way.
 * A file built in and missing from that list would have a pull request that changes it check main's old
 * program, all green. Nobody would remember to add one, so the code is read here: whatever it includes,
 * whatever its build script takes, and whatever its tests open has to be in the key.
 */
const test = require('node:test');
const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path').posix;

const ROOT = path.join(__dirname.replace(/\\/g, '/'), '..');
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8').replace(/\r\n/g, '\n');
const files = execFileSync('git', ['ls-files', '-co', '--exclude-standard', '-z'], { cwd: ROOT, encoding: 'utf8', maxBuffer: 1 << 26 }).split('\0').filter(Boolean);
const tracked = new Set(files);

/** Every hashFiles key of the program or of its tests, by where it stands. */
const keys = ['gpui.yml', 'macos.yml', 'rust.yml', 'main-cache.yml'].flatMap((file) => [...read(`.github/workflows/${file}`)
  .matchAll(/^\s+key: (\S+?)-(?:\$\{\{ matrix\.arch \}\}-\d+-)?\$\{\{ hashFiles\(([^)]*)\) \}\}$/gm)]
  .map((m) => ({ where: `${file} ${m[1]}`, name: m[1], patterns: [...m[2].matchAll(/'([^']+)'/g)].map((p) => p[1]) })));
const programKeys = keys.filter((k) => k.name.startsWith('mm-gpui-'));
const testKeys = keys.filter((k) => k.name.startsWith('rust-'));

const covers = (pattern, file) => (pattern.endsWith('/**') ? file.startsWith(pattern.slice(0, -2)) : file === pattern);
const uncovered = (patterns, wanted) => wanted.filter(({ file }) => !patterns.some((p) => covers(p, file))).map(({ file, by }) => `${file} (${by})`);

/** The repository's files a path or the beginning of one stands for, seen from `dir`. */
function filesAt(dir, literal, whole) {
  const at = path.join(dir, literal);
  if (whole && tracked.has(at)) return [at];
  // a folder, or a name put together: "../effects/" and then the effect's
  return files.filter((f) => f.startsWith(whole ? `${at}/` : at));
}

/**
 * What one Rust file takes in from the repository: { file, by, tests }, `tests` when only the tests do.
 * A way of including this cannot read is an error, not a file left out.
 */
function taken(rel, text) {
  const found = [];
  const unread = [];
  const dir = path.dirname(rel);
  const lineOf = (at) => `${rel}:${text.slice(0, at).split('\n').length}`;
  const code = text.replace(/^\s*\/\/.*$/gm, (line) => ' '.repeat(line.length));
  const firstTests = code.search(/#\[cfg\(test\)\]\s*(pub(\([a-z]+\))? )?mod \w+ \{/);
  const inTests = (at) => rel.split('/').includes('tests') || rel.endsWith('_tests.rs') || (firstTests >= 0 && at > firstTests);
  const add = (list, at) => {
    if (!list.length) unread.push(`${lineOf(at)} takes in something that is not in the repository`);
    for (const file of list) found.push({ file, by: lineOf(at), tests: inTests(at) });
  };
  for (const m of code.matchAll(/\binclude(?:_str|_bytes|_dir|_wgsl|_flate|_image)?!\s*\(\s*([^;\n]*)/g)) {
    const [, arg] = m;
    const plain = /^r?"([^"]+)"/.exec(arg);
    const joined = /^concat!\(\s*"([^"]+)"/.exec(arg);
    if (plain) add(filesAt(dir, plain[1], true), m.index);
    else if (joined) add(filesAt(dir, joined[1], false), m.index);
    // what build.rs wrote, and the line of build.rs that writes it: build.rs is read below
    else if (!/^concat!\(env!\("OUT_DIR"\)/.test(arg) && path.basename(rel) !== 'build.rs') unread.push(`${lineOf(m.index)} ${m[0]}`);
  }
  for (const m of code.matchAll(/#\[path\s*=\s*"([^"]+)"\]/g)) add(filesAt(dir, m[1], true), m.index);
  for (const m of code.matchAll(/RustEmbed|#\[folder\s*=|include_dir::|\bglob!\(/g)) unread.push(`${lineOf(m.index)} ${m[0]}`);
  // a test that opens a file of the repository at run time; one that is not there is somebody's own copy of the game's
  for (const m of code.matchAll(/CARGO_MANIFEST_DIR"\)\)\s*\.join\("((?:\.\.\/)+[^"]+)"\)/g)) {
    if (!inTests(m.index)) continue;
    const crate = /^gpui\/(app|crates\/[^/]+)/.exec(rel)[0];
    for (const file of filesAt(crate, m[1], true)) found.push({ file, by: lineOf(m.index), tests: true });
  }
  if (path.basename(rel) === 'build.rs') {
    // every path it writes out, from the repository's root: a list of names, or a chain of joins
    for (const m of code.matchAll(/((?:\.join\("[^"]+"\))+)|"([^"\n]+)"/g)) {
      const name = m[1] ? [...m[1].matchAll(/"([^"]+)"/g)].map((p) => p[1]).join('/') : m[2];
      const at = path.normalize(name);
      if (tracked.has(at)) found.push({ file: at, by: lineOf(m.index), tests: false });
    }
  }
  return { found, unread };
}

const rust = files.filter((f) => /^gpui\/(app|crates)\/.*\.rs$/.test(f)).map((f) => taken(f, read(f)));
const all = rust.flatMap((r) => r.found);
const inProgram = all.filter((t) => !t.tests);

test('the test can read every way the code takes a file in', () => {
  assert.deepEqual(rust.flatMap((r) => r.unread), [], 'teach test/program-inputs.test.js what this includes');
  // what is known to be built in is what it finds
  for (const file of ['package.json', 'CHANGELOG.md', 'CHANGELOG.ru.md', 'build/icon.ico', 'build/icon.png', 'gpui/app/assets/themes.css']) {
    assert.ok(inProgram.some((t) => t.file === file), `${file} is built in, and the test did not see it`);
  }
  assert.ok(inProgram.filter((t) => t.file.startsWith('gpui/app/assets/effects/')).length > 10, 'nor the effect pictures');
});

test('everything built into the program is in the key its cached build is kept under', () => {
  assert.equal(programKeys.length, 5, 'Windows and Linux in gpui.yml and in main-cache.yml, the Macs in macos.yml');
  // what main keeps is what a pull request looks for
  const named = (file) => programKeys.filter((k) => k.where.startsWith(file)).map((k) => k.name);
  assert.deepEqual(named('main-cache.yml'), named('gpui.yml'));
  const known = ['gpui/Cargo.toml', 'gpui/Cargo.lock', 'gpui/rust-toolchain.toml', 'gpui/.cargo/config.toml', '.cargo/config.toml'].map((file) => ({ file, by: 'cargo' }));
  const code = files.filter((f) => /^gpui\/(app|crates)\//.test(f)).map((file) => ({ file, by: 'the code' }));
  for (const { where, patterns } of programKeys) {
    assert.deepEqual([...new Set(uncovered(patterns, [...known, ...code, ...inProgram]))], [], `${where}: a change to these would check an old program`);
    assert.deepEqual(patterns, programKeys[0].patterns, `${where} has a list of its own`);
  }
  // and a file taken off the list is noticed
  const without = programKeys[0].patterns.filter((p) => p !== 'CHANGELOG.md');
  assert.match(uncovered(without, inProgram).join(), /^CHANGELOG\.md \(gpui\/app\/build\.rs:\d+\)/);
});

test('every pattern of the key still stands for something', () => {
  // the two .cargo folders are there for the day somebody adds one
  const idle = programKeys[0].patterns.concat(testKeys[0].patterns)
    .filter((p) => !p.includes('.cargo/') && !files.some((f) => covers(p, f)));
  assert.deepEqual(idle, []);
});

test('everything the Rust tests open is in the key their answer is kept under', () => {
  assert.deepEqual(testKeys.map((k) => k.name), ['rust-tests-linux-2', 'rust-tests-windows-2', 'rust-tests-macos-12', 'rust-clippy-linux-2']);
  assert.ok(all.some((t) => t.tests && t.file.startsWith('config/')), 'the test did not see the tests of config/');
  for (const { where, patterns } of testKeys) {
    assert.deepEqual([...new Set(uncovered(patterns, all))], [], `${where}: a change to these would not be tested`);
    assert.deepEqual(patterns.slice(0, programKeys[0].patterns.length), programKeys[0].patterns, `${where} has a list of its own`);
  }
});

test('no crate is taken from outside the folders the key covers', () => {
  const bad = [];
  // the fuzz targets are a workspace of their own, and nothing of them is in the program
  for (const file of files.filter((f) => /^gpui\/.*Cargo\.toml$/.test(f) && !f.startsWith('gpui/fuzz/'))) {
    for (const m of read(file).matchAll(/\bpath\s*=\s*"([^"]+)"/g)) {
      const at = path.join(path.dirname(file), m[1]);
      if (!/^gpui\/(app|crates)(\/|$)/.test(at)) bad.push(`${file} takes ${at}`);
    }
  }
  assert.deepEqual(bad, []);
});

test('the Rust tests start for every file they read, and main keeps its build for every file of the key', () => {
  const pathsOf = (file) => [...read(`.github/workflows/${file}`).matchAll(/\n {4}paths:\n((?: {6}- [^\n]*\n)+)/g)].map((m) => [...m[1].matchAll(/'([^']+)'/g)].map((p) => p[1]));
  const [rust, ...more] = pathsOf('rust.yml');
  assert.deepEqual(more, []);
  assert.deepEqual(testKeys[0].patterns.filter((p) => !rust.includes(p)), []);
  const main = pathsOf('main-cache.yml')[0];
  assert.deepEqual(programKeys[0].patterns.filter((p) => !main.some((m) => covers(m, p.replace(/\*\*$/, 'x')))), []);
});

test('the reader knows what it is for', () => {
  const at = 'gpui/app/src/x.rs';
  const names = (text) => taken(at, text).found.map((t) => `${t.file}${t.tests ? ' in tests' : ''}`);
  assert.deepEqual(names('let a = include_str!("../../../package.json");'), ['package.json']);
  assert.deepEqual(names('let a = include_bytes!(\n    "../../../build/icon.png"\n);'), ['build/icon.png']);
  assert.deepEqual(names('// include_str!("../../../package.json")'), []);
  assert.deepEqual(names('#[cfg(test)]\nmod tests {\n  include_str!("../../../package.json");\n}'), ['package.json in tests']);
  assert.equal(taken(at, 'include_str!(NAME)').unread.length, 1);
  assert.equal(taken(at, '#[derive(RustEmbed)]').unread.length, 1);
  assert.equal(taken(at, 'include_str!("../gone.txt")').unread.length, 1);
});
