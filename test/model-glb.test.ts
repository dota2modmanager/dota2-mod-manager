/* GLB files of the game's models for the 3D preview (src/model-glb.ts), with the toolchain
 * replaced by a stand-in that writes what the real one writes: the archive's layout, .glb for .vmdl_c. */
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createModelGlb, exportArgs, gameInfo, glbAt, modelFile, sourceOf } from '../src/model-glb.ts';

test('a model path in any spelling the table uses, and nothing that is not one', () => {
  assert.equal(modelFile('models/heroes/techies/techies.vmdl'), 'models/heroes/techies/techies.vmdl_c');
  assert.equal(modelFile('Models\\Items\\Techies\\Bigshot\\bigshot.vmdl_c'), 'models/items/techies/bigshot/bigshot.vmdl_c');
  assert.equal(modelFile('particles/x.vpcf'), null);
  assert.equal(modelFile('models/../../secret.vmdl'), null);
  assert.equal(modelFile(''), null);
});

test('one call for every model, its bones always, its clips only when some are asked for', () => {
  // without the animations switch the toolchain drops a wearable's skin, and it stands in its bind
  // pose while the body plays its idle
  assert.deepEqual(exportArgs('p.vpk', 'o', ['a.vmdl_c', 'b.vmdl_c'], []),
    ['-i', 'p.vpk', '-o', 'o', '-d', '-f', 'a.vmdl_c,b.vmdl_c', '--gltf_export_format', 'glb', '--gltf_export_materials',
      '--gltf_export_animations', '--gltf_animation_list', 'mm-no-clip']);
  assert.deepEqual(exportArgs('p.vpk', 'o', ['a.vmdl_c'], ['idle']).slice(-3), ['--gltf_export_animations', '--gltf_animation_list', 'idle']);
  // every clip: no list to narrow them, and no pictures the window already has
  const all = exportArgs('p.vpk', 'o', ['a.vmdl_c'], 'all');
  assert.ok(all.includes('--gltf_export_animations'));
  assert.ok(!all.includes('--gltf_animation_list') && !all.includes('--gltf_export_materials'));
});

test('a lone file is exported as itself, and its game folder sends the toolchain to the real game', () => {
  const args = exportArgs('C:/skin/model.vmdl_c', 'o.glb', [], []);
  assert.ok(!args.includes('-f'));
  assert.deepEqual(args.slice(0, 5), ['-i', 'C:/skin/model.vmdl_c', '-o', 'o.glb', '-d']);
  assert.match(gameInfo('C:\\Steam\\game\\dota'), /Game\t"C:\/Steam\/game\/dota"/);
});

function setup() {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-glb-'));
  const game = path.join(dir, 'game');
  fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
  fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), 'pak');
  const calls: string[][] = [];
  // writes a GLB for every model it is given, except the one the game lacks; for one model alone,
  // where -o says, as the real one does (it named the file after the folder, 2026-11-03)
  const run = async (_exe: string, args: string[]) => {
    calls.push(args);
    const out = args[args.indexOf('-o') + 1];
    const files = args[args.indexOf('-f') + 1].split(',');
    for (const f of files) {
      if (f.includes('missing')) continue;
      const at = files.length === 1 ? out : glbAt(out, f);
      fs.mkdirSync(path.dirname(at), { recursive: true });
      fs.writeFileSync(at, 'glb');
    }
  };
  return { dir, game, calls, run };
}

test('the models are exported once, in one call, and the second ask comes from the cache', async () => {
  const { dir, game, calls, run } = setup();
  try {
    const glb = createModelGlb({ userDataDir: dir, toolchain: { pathOf: () => 'vrf.exe' }, getGamePath: () => game, run });
    const want = ['models/heroes/techies/techies.vmdl', 'models/items/techies/missing.vmdl', 'particles/x.vpcf'];
    const first = await glb.glbs(want, ['idle']);
    assert.equal(calls.length, 1);
    assert.ok(first['models/heroes/techies/techies.vmdl']?.endsWith(path.join('models', 'heroes', 'techies', 'techies.glb')));
    assert.equal(first['models/items/techies/missing.vmdl'], null);
    assert.equal(first['particles/x.vpcf'], null);
    const again = await glb.glbs(want.slice(0, 1), ['idle']);
    assert.equal(calls.length, 1);
    assert.equal(again['models/heroes/techies/techies.vmdl'], first['models/heroes/techies/techies.vmdl']);
    // without the clips it is another file
    await glb.glbs(want.slice(0, 1));
    assert.equal(calls.length, 2);
    glb.clear();
    assert.equal(fs.existsSync(path.join(dir, 'models3d')), false);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('without the toolchain or the game, or when the export fails, every model is null', async () => {
  const { dir, game, calls, run } = setup();
  try {
    const none = createModelGlb({ userDataDir: dir, toolchain: { pathOf: () => null }, getGamePath: () => game, run });
    assert.deepEqual(await none.glbs(['models/a.vmdl']), { 'models/a.vmdl': null });
    const noGame = createModelGlb({ userDataDir: dir, toolchain: { pathOf: () => 'vrf.exe' }, getGamePath: () => null, run });
    assert.deepEqual(await noGame.glbs(['models/a.vmdl']), { 'models/a.vmdl': null });
    assert.equal(calls.length, 0);
    const logs: string[] = [];
    const failing = createModelGlb({
      userDataDir: dir, toolchain: { pathOf: () => 'vrf.exe' }, getGamePath: () => game,
      run: async () => { throw new Error('boom'); }, log: (m) => logs.push(m),
    });
    assert.deepEqual(await failing.glbs(['models/a.vmdl']), { 'models/a.vmdl': null });
    assert.match(logs.join('\n'), /export failed \(boom\)/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('a new game build empties the cache', async () => {
  const { dir, game, calls, run } = setup();
  try {
    const glb = createModelGlb({ userDataDir: dir, toolchain: { pathOf: () => 'vrf.exe' }, getGamePath: () => game, run });
    await glb.glbs(['models/a.vmdl']);
    // the build stamp is the size and time of the game's paks: a new pak01 is a new build
    fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), 'a newer pak');
    fs.utimesSync(path.join(game, 'dota', 'pak01_dir.vpk'), new Date(), new Date(Date.now() + 60000));
    await glb.glbs(['models/a.vmdl']);
    assert.equal(calls.length, 2);
    assert.equal(fs.readdirSync(path.join(dir, 'models3d')).length, 1);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('a body exported with its physics is found inside the folder -o became', async () => {
  const { dir, game, calls } = setup();
  try {
    // what the real toolchain did with Abaddon on 2026-11-04: two files, so -o was a folder
    const run = async (_exe: string, args: string[]) => {
      calls.push(args);
      const out = args[args.indexOf('-o') + 1];
      for (const f of ['models/heroes/abaddon/abaddon.vmdl_c', 'models/heroes/abaddon/abaddon_physics.vmdl_c']) {
        fs.mkdirSync(path.dirname(glbAt(out, f)), { recursive: true });
        fs.writeFileSync(glbAt(out, f), 'glb');
      }
    };
    const glb = createModelGlb({ userDataDir: dir, toolchain: { pathOf: () => 'vrf.exe' }, getGamePath: () => game, run });
    const body = 'models/heroes/abaddon/abaddon.vmdl';
    const first = (await glb.glbs([body], ['idle']))[body];
    assert.ok(first && fs.statSync(first).isFile(), `${first} is not a file`);
    assert.equal(path.basename(first), 'abaddon.glb');
    // the second ask finds it too, without exporting again
    assert.equal((await glb.glbs([body], ['idle']))[body], first);
    assert.equal(calls.length, 1);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('overlapping preview requests share a completed model export', async () => {
  const { dir, game, calls, run } = setup();
  try {
    const glb = createModelGlb({ userDataDir: dir, toolchain: { pathOf: () => 'vrf.exe' }, getGamePath: () => game, run });
    const models = ['models/heroes/techies/techies.vmdl'];
    const [first, second] = await Promise.all([glb.glbs(models), glb.glbs(models)]);
    assert.ok(first[models[0]]);
    assert.deepEqual(first, second);
    assert.equal(calls.length, 1);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('a mod\'s own model is exported out of its loose folder, once per set of clips, and none it lacks', async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'd2mm-glb-'));
  try {
    const game = path.join(dir, 'game');
    fs.mkdirSync(path.join(game, 'dota'), { recursive: true });
    fs.writeFileSync(path.join(game, 'dota', 'pak01_dir.vpk'), 'pak');
    const calls: string[][] = [];
    const run = async (_exe: string, args: string[]) => {
      calls.push(args);
      if (args.includes('--recursive')) {
        // the pictures: each vtex_c under -i decoded to a PNG under -o, in the same layout
        const from = args[args.indexOf('-i') + 1], to = args[args.indexOf('-o') + 1];
        const walk = (d: string): string[] => fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]));
        for (const f of walk(from)) {
          const out = path.join(to, path.relative(from, f).replace(/\.vtex_c$/, '.png'));
          fs.mkdirSync(path.dirname(out), { recursive: true });
          fs.writeFileSync(out, 'png');
        }
        return;
      }
      const out = args[args.indexOf('-o') + 1];
      fs.mkdirSync(path.dirname(out), { recursive: true });
      fs.writeFileSync(out, 'glb');
    };
    const logs: string[] = [];
    const glb = createModelGlb({ userDataDir: dir, toolchain: { pathOf: () => 'vrf.exe' }, getGamePath: () => game, run, log: (m) => logs.push(m) });
    const root = glb.looseRoot('look/wards/Ward.zip/1-2')!;
    assert.ok(root.includes(path.join('models3d')) && root.includes('mods'));
    assert.notEqual(glb.looseRoot('look/wards/Ward.zip/1-3'), root);
    const model = path.join(sourceOf(root), 'models', 'w.vmdl_c');
    fs.mkdirSync(path.dirname(model), { recursive: true });
    fs.writeFileSync(model, 'mine');

    const idle = await glb.looseGlb(root, 'models/w.vmdl', ['idle']);
    assert.ok(idle?.includes('glb-idle'));
    assert.deepEqual(calls[0].slice(0, 2), ['-i', model]);
    assert.equal(await glb.looseGlb(root, 'models/w.vmdl', ['idle']), idle);
    assert.equal(calls.length, 1, 'the second ask is the cache');
    const all = await glb.looseGlb(root, 'models/w.vmdl', 'all');
    assert.ok(all?.includes('glb-all') && calls[1].includes('--gltf_export_materials') && !calls[1].includes('--gltf_animation_list'));
    assert.ok((await glb.looseGlb(root, 'models/w.vmdl', []))?.includes(`${path.sep}glb${path.sep}`));
    assert.equal(await glb.looseGlb(root, 'models/none.vmdl', []), null);
    assert.equal(await glb.looseGlb(root, 'particles/x.vpcf', []), null);

    const tex = path.join(sourceOf(root), 'qizlik', 'body(2)_png.vtex_c');
    fs.mkdirSync(path.dirname(tex), { recursive: true });
    fs.writeFileSync(tex, 'vtex');
    const pics = await glb.looseSprites(root, ['qizlik/body(2)_png.vtex', 'qizlik/none.vtex', '../out.vtex']);
    assert.equal(pics['qizlik/body(2)_png.vtex']?.toString(), 'png');
    assert.equal(pics['qizlik/none.vtex'], null);
    assert.equal(pics['../out.vtex'], null);
    assert.ok(!fs.readdirSync(root).some((n) => n.startsWith('pending-')), 'the copies decoded go');
    assert.ok(logs.some((l) => /sprites: 1 of a mod/.test(l)));

    // a failing toolchain is logged, and nothing comes
    const broken = createModelGlb({ userDataDir: dir, toolchain: { pathOf: () => 'vrf.exe' }, getGamePath: () => game, run: async () => { throw new Error('boom'); }, log: (m) => logs.push(m) });
    fs.writeFileSync(path.join(sourceOf(root), 'models', 'v.vmdl_c'), 'v');
    assert.equal(await broken.looseGlb(root, 'models/v.vmdl', []), null);
    fs.writeFileSync(path.join(sourceOf(root), 'qizlik', 'other.vtex_c'), 'v');
    assert.equal((await broken.looseSprites(root, ['qizlik/other.vtex']))['qizlik/other.vtex'], null);
    assert.ok(logs.some((l) => /mod export failed \(boom\)/.test(l)));
    // no toolchain, no game
    const none = createModelGlb({ userDataDir: dir, toolchain: { pathOf: () => null }, getGamePath: () => null });
    assert.equal(none.looseRoot('x'), null);
    assert.equal(await none.looseGlb(root, 'models/w.vmdl', []), null);
    assert.deepEqual(await none.looseSprites(root, ['qizlik/body(2)_png.vtex']), { 'qizlik/body(2)_png.vtex': null });
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('a terrain pak\'s pictures come out in pieces side by side, once, and the map\'s cache folder is lent out', async () => {
  const { dir, game } = setup();
  try {
    const runs: string[][] = [];
    const logs: string[] = [];
    const run = async (_exe: string, args: string[]) => {
      runs.push(args);
      const out = args[args.indexOf('-o') + 1];
      for (const f of args[args.indexOf('-f') + 1].split(',')) {
        if (f.includes('missing')) continue;
        const at = path.join(out, f.replace(/\.vtex_c$/, '.png'));
        fs.mkdirSync(path.dirname(at), { recursive: true });
        fs.writeFileSync(at, 'png');
      }
    };
    const glb = createModelGlb({ userDataDir: dir, toolchain: { pathOf: () => 'vrf.exe' }, getGamePath: () => game, run, log: (m) => logs.push(m) });
    const wanted = Array.from({ length: 9 }, (_, i) => `materials/t${i}.vtex`);
    const pics = await glb.spritesIn('/pak.vpk', 'low', [...wanted, 'materials/missing.vtex', '../x.vtex', 'materials/a b.vtex']);
    assert.equal(pics['materials/t0.vtex']?.toString(), 'png');
    assert.equal(pics['materials/missing.vtex'], null);
    assert.equal(pics['../x.vtex'], null);
    assert.equal(pics['materials/a b.vtex'], null);
    assert.ok(runs.length > 1 && runs.every((a) => a[1] === '/pak.vpk'), 'more than one run, each out of the pak');
    assert.ok(logs.some((l) => /sprites: 10 of low in \d+ runs/.test(l)));
    const before = runs.length;
    await glb.spritesIn('/pak.vpk', 'low', wanted);
    assert.equal(runs.length, before, 'kept: nothing exported again');
    assert.ok(glb.cacheRoot('map')!.endsWith(`${path.sep}map`));
    // a failing run is logged; no toolchain, no pictures, no cache folder
    const broken = createModelGlb({ userDataDir: dir, toolchain: { pathOf: () => 'vrf.exe' }, getGamePath: () => game, run: async () => { throw new Error('boom'); }, log: (m) => logs.push(m) });
    assert.equal((await broken.spritesIn('/pak.vpk', 'other', ['materials/z.vtex']))['materials/z.vtex'], null);
    assert.ok(logs.some((l) => /sprites: export failed \(boom\)/.test(l)));
    const none = createModelGlb({ userDataDir: dir, toolchain: { pathOf: () => null }, getGamePath: () => null });
    assert.deepEqual(await none.spritesIn('/pak.vpk', 'low', ['materials/t0.vtex']), { 'materials/t0.vtex': null });
    assert.equal(none.cacheRoot('map'), null);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
