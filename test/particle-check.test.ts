/* The particle functions the current game still has (src/particle-check.ts): a game folder with a
 * pak01 of compiled particles, and mods in its language folder that name a class the game has
 * and one it took away (report M8M75J: C_INIT_RandomLifeTime). */
import test, { type TestContext } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

import { buildVpk } from '../src/vpk.ts';
import { entry } from './helpers/vpk-entry.ts';
import { encodeKv3, particle as compiled } from './helpers/kv3-build.ts';
import { Library } from '../src/library.ts';
import { MIN_VANILLA, classesIn, createParticleCheck, flagRecords, markStale } from '../src/particle-check.ts';

const classes = (names: string[]) => ({ arr: names.map((n) => ({ obj: [['_class', { str: n }]] as [string, { str: string }][] })) });

/** A compiled particle with these initializers and operators. */
const particle = (inits: string[], ops: string[] = []) => compiled(encodeKv3({ obj: [['m_Initializers', classes(inits)], ['m_Operators', classes(ops)]] }));

/** A game folder with a pak01 of `count` particles, all knowing C_INIT_Known, and a steam.inf. */
function madeGame(root: string, build: string, count: number): string {
  const game = path.join(root, 'game');
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  fs.mkdirSync(path.join(game, 'dota_russian'), { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'steam.inf'), `ClientVersion=${build}\n`);
  const one = particle(['C_INIT_Known'], ['C_OP_Known']);
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), buildVpk(Array.from({ length: count }, (_, i) => entry(`particles/p${i}.vpcf_c`, one))));
  return game;
}

function folder(t: TestContext): string {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-particles-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  return root;
}

test('a particle\'s classes are read out of its factory lists, each once', () => {
  assert.deepEqual(classesIn(particle(['C_INIT_RandomLifeTime', 'C_INIT_Known'], ['C_OP_Known', 'C_OP_Known'])),
    ['C_OP_Known', 'C_INIT_RandomLifeTime', 'C_INIT_Known'], 'the lists in their order: operators before initializers');
  assert.equal(classesIn(Buffer.from('not a particle')), null);
  assert.deepEqual(classesIn(compiled(encodeKv3({ obj: [['m_Initializers', { int: 3 }]] }))), [], 'a list that is not one holds nothing');
});

test('the class set is scanned once per build, and a small pak01 is not trusted', async (t) => {
  const root = folder(t);
  const store = path.join(root, 'userdata', 'particle-classes.json');
  const lib = { list: () => [], update: () => null };

  const small = madeGame(path.join(root, 'small'), '100', 5);
  assert.equal(await createParticleCheck({ gamePath: () => small, langFolder: () => '', library: lib, storeFile: store }).known(), null);
  assert.equal(fs.existsSync(store), false, 'nothing cached from a scan not trusted');

  const game = madeGame(path.join(root, 'full'), '100', MIN_VANILLA);
  const check = createParticleCheck({ gamePath: () => game, langFolder: () => '', library: lib, storeFile: store });
  const known = await check.known();
  assert.deepEqual([...known!].sort(), ['C_INIT_Known', 'C_OP_Known']);
  fs.rmSync(path.join(game, 'dota', 'pak01_dir.vpk'));
  assert.deepEqual(await check.known(), known, 'from the cache: the pak is not read again');
  fs.writeFileSync(path.join(game, 'dota', 'steam.inf'), 'ClientVersion=101\n');
  await assert.rejects(check.known(), 'another build is another scan, and here there is no pak01 to scan');
  assert.equal(await createParticleCheck({ gamePath: () => null, langFolder: () => '', library: lib, storeFile: store }).known(), null);
});

test('an enabled mod with a gone class is marked, the player\'s own only, and the mark goes when it is clean', async (t) => {
  const root = folder(t);
  const game = madeGame(root, '100', MIN_VANILLA);
  const lang = path.join(game, 'dota_russian');
  fs.writeFileSync(path.join(lang, 'pak30_dir.vpk'), buildVpk([
    entry('particles/bad.vpcf_c', particle(['C_INIT_RandomLifeTime', 'C_INIT_Known'])),
    entry('particles/good.vpcf_c', particle(['C_INIT_Known'], ['C_OP_Known'])),
    entry('panorama/layout/play.vxml_c', 'layout'),
  ]));
  const lib = new Library(path.join(root, 'userdata'));
  const files = [{ root: 'lang', relPath: 'pak30_dir.vpk' }];
  const bad = lib.add({ name: 'Bad', categoryId: 'imported', files });
  lib.setEnabled(lib.add({ name: 'Off', categoryId: 'imported', files }).id, false);
  lib.update(lib.add({ name: 'Own', categoryId: 'imported', files }).id, { generated: { music: true } });
  lib.add({ name: 'Gone', categoryId: 'imported', files: [{ root: 'lang', relPath: 'pak31_dir.vpk' }, { root: 'game', relPath: 'x_dir.vpk' }] });

  const known = new Set(['C_INIT_Known', 'C_OP_Known']);
  const flags = flagRecords(lib.list(), lang, known);
  assert.deepEqual([...flags], [[bad.id, [{ file: 'particles/bad.vpcf_c', classes: ['C_INIT_RandomLifeTime'] }]]]);

  assert.deepEqual(markStale(lib, flags), ['Bad']);
  assert.deepEqual(lib.find(bad.id)?.staleParticles, flags.get(bad.id));
  assert.deepEqual(markStale(lib, flags), [], 'the same findings change nothing');
  assert.deepEqual(markStale(lib, new Map([[bad.id, [{ file: 'particles/bad.vpcf_c', classes: ['C_OP_Other'] }]]])), [], 'a new finding is not a new name');
  assert.deepEqual(markStale(lib, new Map()), []);
  assert.equal(lib.find(bad.id)?.staleParticles, undefined, 'rebuilt or off: the mark goes');

  const said: string[] = [];
  const store = path.join(root, 'userdata', 'particle-classes.json');
  const check = createParticleCheck({ gamePath: () => game, langFolder: () => lang, library: lib, storeFile: store, log: (m) => said.push(m) });
  await Promise.all([check.run(), check.run()]);
  assert.deepEqual(said, ['particle check: Bad names a function this game no longer has; it is marked'], 'two calls, one pass');

  const quiet = createParticleCheck({ gamePath: () => game, langFolder: () => lang, library: lib, storeFile: store, masterIsOff: () => true, log: (m) => said.push(m) });
  await quiet.run();
  const broken = createParticleCheck({ gamePath: () => game, langFolder: () => { throw new Error('no folder'); }, library: lib, storeFile: store, log: (m) => said.push(m) });
  await broken.run();
  assert.deepEqual(said.slice(1), ['particle check skipped: no folder'], 'the mods-off switch is nothing to check');
});
