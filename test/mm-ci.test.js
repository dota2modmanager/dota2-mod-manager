/* mm-ci against the TypeScript the tools under tools/ used to import: the same mod, hero name, pin
 * and signed config must be read the same way, while both are still here. Goes away with src/. */
const test = require('node:test');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

const { findMmCi, mmCi, fingerprinter, BUILD_HINT } = require('../tools/lib/mm-ci.mjs');
const vpk = require('../src/vpk.ts');

const skip = findMmCi() ? false : `mm-ci is not built, ${BUILD_HINT}`;

test('CI built it, so nothing below is skipped there', { skip: !process.env.CI }, () => assert.ok(findMmCi(), BUILD_HINT));

function tmp(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-mmci-'));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

const pak = (paths) => vpk.buildVpk(paths.map((p) => vpk.entryAt(p, Buffer.from(p))));

const MODS = [
  ['models/heroes/pudge/pudge_weapon.vmdl_c', 'models/heroes/pudge/pudge.vmdl_c', 'materials/models/heroes/pudge/a.vmat_c'],
  ['models/items/antimage_female/set/antimage_female_head.vmdl_c', 'models/items/antimage_female/set/antimage_female_belt.vmdl_c'],
  ['models/items/axe/a/axe_armor.vmdl_c', 'models/items/axe/a/axe_weapon.vmdl_c', 'models/items/axe/a/axe_head.vmdl_c',
    'models/items/axe/a/axe_belt.vmdl_c', 'models/items/axe/a/axe_back.vmdl_c', 'models/items/pudge/prop/hook.vmdl_c'],
  ['models/props_gameplay/observer_ward/ward.vmdl_c'],
  ['models/courier/greevil/greevil.vmdl_c'],
  ['panorama/images/heroes/npc_dota_hero_axe_png.vtex_c', 'sounds/weapons/hero/axe/a.vsnd_c'],
  ['maps/dota.vmap_c', 'материалы/Юникод имя.vmat_c', 'README'],
];

test('an archive is fingerprinted, listed and read the same way', { skip }, async (t) => {
  const dir = tmp(t);
  const reader = fingerprinter();
  t.after(() => reader.close());
  for (const [i, paths] of MODS.entries()) {
    const buf = pak(paths);
    const file = path.join(dir, `${i}_dir.vpk`);
    fs.writeFileSync(file, buf);
    const r = await reader.ask(file);
    const listed = vpk.listVpkPaths(buf);
    const analysis = vpk.analyzeVpkPaths(listed);
    assert.equal(r.fp, vpk.fingerprintVpk(buf));
    assert.deepEqual(r.paths, listed);
    assert.equal(r.kind, analysis.kind);
    assert.deepEqual(r.subjects, vpk.subjectHeroes(analysis).map((h) => ({ id: h.id, name: h.name, slots: h.slots, models: h.models })));
    assert.deepEqual(mmCi(['vpk-paths', file]), vpk.listVpkPathsFile(file));
  }
});

test('what one side cannot read the other cannot either, and the run goes on', { skip }, async (t) => {
  const dir = tmp(t);
  const reader = fingerprinter();
  t.after(() => reader.close());
  const whole = pak(MODS[0]);
  for (const [i, buf] of [Buffer.alloc(0), Buffer.from('not an archive'), whole.subarray(0, 20), whole].entries()) {
    const file = path.join(dir, `${i}.vpk`);
    fs.writeFileSync(file, buf);
    let expected = null;
    try { expected = vpk.fingerprintVpk(buf); } catch { /* refused */ }
    const r = await reader.ask(file);
    assert.equal(r.error ? null : r.fp, expected, `file ${i}`);
  }
});

test('loose files are fingerprinted by name and content', { skip }, async (t) => {
  const dir = tmp(t);
  const reader = fingerprinter();
  t.after(() => reader.close());
  const files = [['b.cur', 'two'], ['a.cur', 'one'], ['a.cur', 'again'], ['я.ttf', '']]
    .map(([name, text], i) => ({ name, data: Buffer.from(text), held: path.join(dir, String(i)) }));
  for (const f of files) fs.writeFileSync(f.held, f.data);
  const r = await reader.ask({ files: files.map((f) => ({ name: f.name, path: f.held })) });
  assert.equal(r.fp, vpk.fingerprintFiles(files.map((f) => ({ path: f.name, data: f.data }))));
});

test('every hero spelling is folded and named the same way', { skip }, () => {
  const h = require('../src/hero-names.ts');
  const ids = [...new Set([...Object.keys(h.HERO_ALIAS), ...Object.keys(h.HERO_DISPLAY), 'axe', 'mars', 'tiny_05', 'some_new-hero'])];
  const got = mmCi(['hero-names'], ids.join('\n'));
  for (const id of ids) {
    assert.deepEqual(got[id], { canon: h.HERO_ALIAS[id] || id, name: h.heroDisplayName(id), key: h.heroKey(id) }, id);
  }
});

test('the pins the TypeScript knew are the ones mm-core has', { skip }, () => {
  const { BUILT_IN_PINS, fallbackName } = require('../src/toolchain.ts');
  const pins = mmCi(['toolchain-pins']).filter((p) => p.name in BUILT_IN_PINS);
  const expected = Object.entries(BUILT_IN_PINS).flatMap(([name, builds]) => Object.entries(builds).map(([build, pin]) => ({
    name, build, pin: { version: pin.version, url: pin.url, sha256: pin.sha256, bytes: pin.bytes }, fallback: fallbackName(name, pin.version, build),
  })));
  assert.deepEqual(pins, expected);
});

test('the signed config is held to the same rules', { skip }, () => {
  const config = require('../src/remote-config.ts');
  const { idHash } = require('../src/beta.ts');
  const ask = (request) => mmCi(['config', 'check'], JSON.stringify(request));

  assert.deepEqual(ask({}).constants, {
    switchable: [...config.SWITCHABLE], blocksSince: config.BLOCKS_SINCE, maxTesters: config.MAX_TESTERS,
    maxMirrors: config.MAX_MIRRORS, publicKey: config.CONFIG_PUBLIC_KEY,
  });
  for (const [a, b] of [['2.6.12', '2.6.13'], ['10.0.0', '2.0.0'], ['2.7', '2.7.0'], ['x', '0.0.1']]) {
    assert.equal(ask({ cmp: [a, b] }).cmp, config.cmpVersion(a, b), `${a} against ${b}`);
  }
  assert.equal(ask({ idHash: [' 123456789012345678 ', 'salt'] }).idHash, idHash(' 123456789012345678 ', 'salt'));

  const long = 'я'.repeat(600);
  const entry = { id: 'x', feature: 'install', until: '2026-02-31', en: long, ru: 'да', minVersion: '2.7.0', url: 'http://no' };
  const hostile = [
    null, 7, [], {},
    JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'config', 'app.json'), 'utf8')),
    { features: { install: { off: true, en: long }, other: { off: true }, voice: { off: 1 } } },
    { notices: [entry, { ...entry, url: 'HTTPS://yes', until: '2026-13-01' }, null, {}], blocks: [entry, { ...entry, feature: 'nope' }, { ...entry, until: 'soon' }] },
    { beta: { salt: 's', ids: [`  ${'A'.repeat(64)} `, 'short', 7] } },
    { mirrors: ['https://a.example/x/', 'https://a.example/x/', 'http://b.example/', 'https://u@c.example/', 'https://d.example/?q=1', 'https://raw.githubusercontent.com/x/', 'https://e.example/file', 'nonsense'].map((base) => ({ base })) },
    { issues: [{ cat: 'heroes', mod: 'A', en: 'e', revoked: true }, { cat: 'heroes', mod: '' }, { cat: 'h', mod: 'm', ru: 'р', until: '2026-12-01' }] },
    { cloud: { api: 'https://api.example/' } }, { cloud: { api: 'https://api.example/path' } },
  ];
  for (const raw of hostile) assert.deepEqual(ask({ normalize: raw }).normalize, config.normalize(raw), JSON.stringify(raw)?.slice(0, 120));

  const { verify } = require('../src/catalog-signature.ts');
  const { privateKey, publicKey } = crypto.generateKeyPairSync('ed25519');
  const key = publicKey.export({ format: 'der', type: 'spki' }).toString('base64');
  const bytes = Buffer.from('{"features":{}}\n');
  const sig = crypto.sign(null, bytes, privateKey).toString('base64');
  for (const [data, signature, pinned] of [[bytes, `${sig}\n`, key], [bytes, '', key], [Buffer.from('other'), sig, key], [bytes, sig, 'junk'], [bytes, sig, config.CONFIG_PUBLIC_KEY]]) {
    assert.equal(ask({ verify: { data: data.toString('base64'), sig: signature, key: pinned } }).verify, verify(data, signature, pinned));
  }
});

test('the catalog is asked for where the app asks', () => {
  const tool = fs.readFileSync(path.join(__dirname, '..', 'tools', 'gen-fingerprints.js'), 'utf8');
  assert.ok(tool.includes(`const RAW_BASE = '${require('../src/catalog.ts').RAW_BASE}';`));
});
