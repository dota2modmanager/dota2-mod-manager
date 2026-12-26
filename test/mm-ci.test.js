/* mm-ci, which answers for the app whatever the tools under tools/ ask: how a mod is fingerprinted, how
 * a hero is named, which toolchain is pinned, what the signed config says. The expected values were
 * written down from the TypeScript the tools used to import, so the published fingerprints and the
 * hashes in config/app.json go on matching. */
const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const { crc32 } = require('node:zlib');

const { findMmCi, mmCi, fingerprinter, BUILD_HINT } = require('../tools/lib/mm-ci.mjs');

/** A minimal single-file VPK v2 with these files in it: { 'folder/name.ext': bytes }. */
function vpk(files) {
  const z = Buffer.from([0]);
  const word = (s) => Buffer.concat([Buffer.from(s, 'utf8'), z]);
  const tree = [];
  const data = [];
  let offset = 0;
  for (const [file, bytes] of Object.entries(files)) {
    const { dir, name, ext } = path.posix.parse(file);
    const entry = Buffer.alloc(18);
    entry.writeUInt32LE(crc32(bytes) >>> 0, 0);
    entry.writeUInt16LE(0x7fff, 6);
    entry.writeUInt32LE(offset, 8);
    entry.writeUInt32LE(bytes.length, 12);
    entry.writeUInt16LE(0xffff, 16);
    tree.push(word(ext.slice(1)), word(dir || ' '), word(name), entry, z, z);
    data.push(bytes);
    offset += bytes.length;
  }
  tree.push(z);
  const body = Buffer.concat(tree);
  const head = Buffer.alloc(28);
  head.writeUInt32LE(0x55aa1234, 0);
  head.writeUInt32LE(2, 4);
  head.writeUInt32LE(body.length, 8);
  head.writeUInt32LE(offset, 12);
  return Buffer.concat([head, body, ...data]);
}

const skip = findMmCi() ? false : `mm-ci is not built, ${BUILD_HINT}`;

test('CI built it, so nothing below is skipped there', { skip: !process.env.CI }, () => assert.ok(findMmCi(), BUILD_HINT));

function tmp(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-mmci-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

/** An archive whose files hold their own names. */
const pak = (paths) => vpk(Object.fromEntries(paths.map((p) => [p, Buffer.from(p)])));

const MODS = [
  {
    paths: ['models/heroes/pudge/pudge_weapon.vmdl_c', 'models/heroes/pudge/pudge.vmdl_c', 'materials/models/heroes/pudge/a.vmat_c'],
    fp: '0cd316216834d5cc54f771afdf11158f0daa032b', kind: 'hero',
    subjects: [{ id: 'pudge', name: 'Pudge', slots: ['weapon'], models: 2 }],
  },
  {
    paths: ['models/items/antimage_female/set/antimage_female_head.vmdl_c', 'models/items/antimage_female/set/antimage_female_belt.vmdl_c'],
    fp: 'ee1245eb30a71dd1ea744b4c9ce0d273b77225d7', kind: 'hero',
    subjects: [{ id: 'antimage_female', name: 'Anti-Mage', slots: ['head', 'belt'], models: 2 }],
  },
  {
    paths: ['models/items/axe/a/axe_armor.vmdl_c', 'models/items/axe/a/axe_weapon.vmdl_c', 'models/items/axe/a/axe_head.vmdl_c', 'models/items/axe/a/axe_belt.vmdl_c', 'models/items/axe/a/axe_back.vmdl_c', 'models/items/pudge/prop/hook.vmdl_c'],
    fp: '724bfb13cbf3584cbceb378320f5000a28360428', kind: 'hero',
    subjects: [{ id: 'axe', name: 'Axe', slots: ['arms', 'weapon', 'head', 'belt', 'back'], models: 5 }],
  },
  {
    paths: ['models/props_gameplay/observer_ward/ward.vmdl_c'],
    fp: '6ec5885a3f6841ac89b2122de2e8aebcf91d60da', kind: 'wards',
    subjects: [],
  },
  {
    paths: ['models/courier/greevil/greevil.vmdl_c'],
    fp: 'c656d64e1eb05054b0a0dcde8904db88b598cd41', kind: 'courier',
    subjects: [],
  },
  {
    paths: ['panorama/images/heroes/npc_dota_hero_axe_png.vtex_c', 'sounds/weapons/hero/axe/a.vsnd_c'],
    fp: '71b846febb473912f50ea08da9be1741fa6f04d7', kind: 'ui',
    subjects: [],
  },
  {
    paths: ['maps/dota.vmap_c', 'материалы/Юникод имя.vmat_c', 'README.txt'],
    fp: '4d6f4699e8bc9744eae35b9d819e9123ccb369ef', kind: 'terrain',
    subjects: [],
  },
];

test('an archive is fingerprinted, listed and read as it always was', { skip }, async (t) => {
  const dir = tmp(t);
  const reader = fingerprinter();
  t.after(() => reader.close());
  for (const [i, { paths, fp, kind, subjects }] of MODS.entries()) {
    const names = paths.map((p) => p.toLowerCase()).sort();
    const file = path.join(dir, `${i}_dir.vpk`);
    fs.writeFileSync(file, pak(paths));
    const r = await reader.ask(file);
    assert.equal(r.fp, fp, paths[0]);
    assert.deepEqual([...r.paths].sort(), names);
    assert.equal(r.kind, kind);
    assert.deepEqual(r.subjects, subjects);
    assert.deepEqual([...mmCi(['vpk-paths', file])].sort(), names);
  }
});

test('a file it cannot read is an error of its own, and the run goes on', { skip }, async (t) => {
  const dir = tmp(t);
  const reader = fingerprinter();
  t.after(() => reader.close());
  const whole = pak(MODS[0].paths);
  for (const [i, buf] of [Buffer.alloc(0), Buffer.from('not an archive'), whole.subarray(0, 20), whole].entries()) {
    const file = path.join(dir, `${i}.vpk`);
    fs.writeFileSync(file, buf);
    const r = await reader.ask(file);
    assert.equal(r.error ? null : r.fp, buf === whole ? MODS[0].fp : null, `file ${i}`);
  }
});

test('loose files are fingerprinted by name and content', { skip }, async (t) => {
  const dir = tmp(t);
  const reader = fingerprinter();
  t.after(() => reader.close());
  const files = [['b.cur', 'two'], ['a.cur', 'one'], ['a.cur', 'again'], ['я.ttf', '']]
    .map(([name, text], i) => ({ name, text, path: path.join(dir, String(i)) }));
  for (const f of files) fs.writeFileSync(f.path, f.text);
  const r = await reader.ask({ files: files.map((f) => ({ name: f.name, path: f.path })) });
  assert.equal(r.fp, '88a70c2c6bdb9e6944c207dc70d7dd9e663a2884');
});

test('a hero is folded and named the way the catalog and the window name it', { skip }, () => {
  const names = {
    axe: ['axe', 'Axe', 'axe'], antimage_female: ['antimage', 'Anti-Mage', 'antimage'], nevermore: ['nevermore', 'Shadow Fiend', 'shadowfiend'],
    wisp: ['wisp', 'Io', 'io'], tiny_05: ['tiny_05', 'Tiny 05', 'tiny05'], 'some_new-hero': ['some_new-hero', 'Some New-Hero', 'somenewhero'],
  };
  const got = mmCi(['hero-names'], Object.keys(names).join('\n'));
  for (const [id, [canon, name, key]] of Object.entries(names)) assert.deepEqual(got[id], { canon, name, key }, id);
});

test('every pinned toolchain is a fixed file with its hash and size', { skip }, () => {
  const pins = mmCi(['toolchain-pins']);
  assert.ok(pins.some((p) => p.name === 'vrf' && p.build === 'win32-x64'));
  for (const { name, build, pin, fallback } of pins) {
    const what = `${name} for ${build}`;
    assert.match(pin.sha256, /^[0-9a-f]{64}$/, what);
    assert.ok(Number.isInteger(pin.bytes) && pin.bytes > 0, what);
    assert.match(pin.url, /^https:\/\/github\.com\/[^/]+\/[^/]+\/releases\/download\//, what);
    assert.ok(pin.url.includes(`/${pin.version}/`) && fallback.startsWith(`${name}-${pin.version}`), what);
  }
});

test('the signed config is held to its rules', { skip }, () => {
  const ask = (request) => mmCi(['config', 'check'], JSON.stringify(request));
  const read = (raw) => ask({ normalize: raw }).normalize;
  for (const [a, b, sign] of [['2.6.12', '2.6.13', -1], ['10.0.0', '2.0.0', 1], ['2.7', '2.7.0', 0]]) {
    assert.equal(Math.sign(ask({ cmp: [a, b] }).cmp), sign, `${a} against ${b}`);
  }
  assert.equal(ask({ idHash: [' 123456789012345678 ', 'salt'] }).idHash, '1f875b2b55f806ac62083a2a28cb3c61caa00e5b875229e4ae84620e69a8c787');

  const nothing = { features: {}, notices: [], blocks: [], beta: null, mirrors: [], issues: [], cloud: null };
  for (const raw of [null, 7, [], {}]) assert.deepEqual(read(raw), nothing);
  assert.deepEqual(read({ features: { install: { off: true, en: 'x' }, other: { off: true }, voice: { off: 1 } } }).features, { install: { off: true, ru: '', en: 'x' } });
  assert.deepEqual(read({
    mirrors: ['https://a.example/x/', 'https://a.example/x/', 'http://b.example/', 'https://u@c.example/', 'https://d.example/?q=1',
      'https://raw.githubusercontent.com/x/', 'https://e.example/file', 'nonsense'].map((base) => ({ base })),
  }).mirrors.map((m) => m.base), ['https://a.example/x/']);
  assert.equal(read({ cloud: { api: 'http://api.example/' } }).cloud, null);
  assert.deepEqual(read({ beta: { salt: 's', ids: [`  ${'A'.repeat(64)} `, 'short', 7] } }).beta.ids, ['a'.repeat(64)]);

  const { privateKey, publicKey } = crypto.generateKeyPairSync('ed25519');
  const key = publicKey.export({ format: 'der', type: 'spki' }).toString('base64');
  const bytes = Buffer.from('{"features":{}}\n');
  const sig = crypto.sign(null, bytes, privateKey).toString('base64');
  const { publicKey: pinned } = ask({}).constants;
  for (const [data, signature, by, ok] of [[bytes, `${sig}\n`, key, true], [bytes, '', key, false], [Buffer.from('other'), sig, key, false],
    [bytes, sig, 'junk', false], [bytes, sig, pinned, false]]) {
    assert.equal(ask({ verify: { data: data.toString('base64'), sig: signature, key: by } }).verify, ok);
  }
});

test('the catalog is asked for where the app asks', () => {
  const read = (...parts) => fs.readFileSync(path.join(__dirname, '..', ...parts), 'utf8');
  const [, base] = /const RAW_BASE: &str = "([^"]+)";/.exec(read('gpui', 'crates', 'mm-core', 'src', 'catalog', 'mod.rs'));
  assert.ok(read('tools', 'gen-fingerprints.js').includes(`const RAW_BASE = '${base}';`));
});
